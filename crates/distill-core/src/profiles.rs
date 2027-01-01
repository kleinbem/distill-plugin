//! Persistent hardware-aware distillation profiles (`profiles.json`) shared by CLI and Web UI.
//!
//! Combines the three built-in hardware profiles (`edge`, `workstation`, `apple-silicon`) with
//! optional user-saved overrides and custom profiles stored atomically beside `jobs_dir`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::{DistillProfile, SecretPolicy, TrainRecipe};

/// Maximum length for a profile identifier (`[a-z0-9_-]`).
pub const MAX_PROFILE_ID_LEN: usize = 64;

/// Errors returned by [`ProfileStore`] operations.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ProfileError {
    /// Profile identifier was empty, too long, or contained unsafe characters.
    #[error("invalid profile id {0:?} (use 1..=64 lowercase ASCII letters, digits, '-' or '_')")]
    InvalidId(String),
    /// Profile parameters failed bounds validation.
    #[error("invalid profile configuration: {0}")]
    InvalidConfig(String),
    /// Requested profile did not exist.
    #[error("profile {0:?} not found")]
    NotFound(String),
    /// Attempted to delete a built-in profile that has no saved override.
    #[error("built-in profile {0:?} cannot be deleted (save an override first to customize it)")]
    BuiltinImmutable(String),
    /// Filesystem I/O failure.
    #[error("profile store I/O failed at {path}: {source}")]
    Io {
        /// Path where I/O failed.
        path: String,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// Malformed `profiles.json`.
    #[error("malformed profiles file {path}: {source}")]
    Json {
        /// Path of the malformed JSON file.
        path: String,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },
}

/// Complete editable hardware profile configuration shared between Rust CLI and Web UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistillProfileConfig {
    /// Stable lowercase identifier (`edge`, `workstation`, `apple-silicon`, or user-defined).
    pub id: String,
    /// Human-readable display title shown in cards and CLI output.
    pub label: String,
    /// Short hardware description shown beneath the title.
    #[serde(default)]
    pub hardware_hint: String,
    /// Whether this profile corresponds to one of the three built-in hardware presets.
    #[serde(default)]
    pub builtin: bool,
    /// Base Hugging Face model ID (e.g., `"Qwen/Qwen3-4B"`).
    pub base_model: String,
    /// Training recipe (`sft-lora` or `sft-dpo-lora`).
    pub recipe: TrainRecipe,
    /// Secret handling policy (`redact`, `drop`, or `off`).
    #[serde(default)]
    pub secret_policy: SecretPolicy,
    /// Whether `#3298` verified worker draft recovery is enabled.
    #[serde(default = "default_true")]
    pub recover_verified_drafts: bool,
    /// Minimum verified SFT examples required by the yield gate.
    #[serde(default = "default_min_examples")]
    pub min_examples: usize,
    /// Maximum sequence length in tokens.
    #[serde(default = "default_seq_len")]
    pub max_seq_len: u32,
    /// `LoRA` rank `r`.
    #[serde(default = "default_lora_r")]
    pub lora_r: u32,
    /// `LoRA` scaling factor `alpha`.
    #[serde(default = "default_lora_alpha")]
    pub lora_alpha: u32,
    /// Mid-epoch checkpoint save interval in optimizer steps.
    #[serde(default = "default_checkpoint_steps")]
    pub checkpoint_interval_steps: u32,
    /// Per-job wall-time ceiling in seconds (`60..=604800`).
    #[serde(default = "default_wall_secs")]
    pub max_wall_secs: u64,
    /// GGUF quantization scheme (e.g., `"Q4_K_M"`).
    #[serde(default = "default_quant_type")]
    pub quant_type: String,
    /// Whether post-train GGUF export is enabled.
    #[serde(default = "default_true")]
    pub export_gguf: bool,
}

const fn default_true() -> bool {
    true
}

const fn default_min_examples() -> usize {
    10
}

const fn default_seq_len() -> u32 {
    2048
}

const fn default_lora_r() -> u32 {
    16
}

const fn default_lora_alpha() -> u32 {
    32
}

const fn default_checkpoint_steps() -> u32 {
    25
}

const fn default_wall_secs() -> u64 {
    3_600
}

fn default_quant_type() -> String {
    "Q4_K_M".to_string()
}

/// Outcome of [`ProfileStore::delete`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteProfileOutcome {
    /// Identifier that was deleted or reset.
    pub deleted_id: String,
    /// `true` when deleting removed a saved override on a built-in profile (restoring defaults).
    pub reset_to_builtin: bool,
    /// Updated full list of available profiles after the operation.
    pub profiles: Vec<DistillProfileConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedProfilesFile {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    profiles: BTreeMap<String, DistillProfileConfig>,
}

const fn default_schema_version() -> u32 {
    1
}

/// Validate and normalize a profile identifier (`[a-z0-9_-]`, 1..=64 chars).
///
/// # Errors
///
/// Returns [`ProfileError::InvalidId`] if the identifier is empty, exceeds [`MAX_PROFILE_ID_LEN`],
/// or contains disallowed characters.
pub fn validate_profile_id(raw: &str) -> Result<String, ProfileError> {
    let id = raw.trim().to_ascii_lowercase();
    if id.is_empty()
        || id.len() > MAX_PROFILE_ID_LEN
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        || !id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
    {
        return Err(ProfileError::InvalidId(raw.to_string()));
    }
    Ok(id)
}

/// Construct the factory [`DistillProfileConfig`] for a built-in [`DistillProfile`].
#[must_use]
pub fn builtin_profile_config(profile: DistillProfile) -> DistillProfileConfig {
    let d = profile.defaults();
    let (label, hardware_hint) = match profile {
        DistillProfile::Edge => ("Edge / 8 GB GPU", "Jetson Orin Nano & 8–12 GB CUDA"),
        DistillProfile::Workstation => (
            "Workstation / 16+ GB GPU",
            "Desktop & server CUDA GPUs (16+ GiB VRAM)",
        ),
        DistillProfile::AppleSilicon => ("Apple Silicon (MLX)", "macOS arm64 unified memory"),
    };
    DistillProfileConfig {
        id: profile.as_str().to_string(),
        label: label.to_string(),
        hardware_hint: hardware_hint.to_string(),
        builtin: true,
        base_model: d.base_model.to_string(),
        recipe: d.recipe,
        secret_policy: SecretPolicy::Redact,
        recover_verified_drafts: d.recover_verified_drafts,
        min_examples: 10,
        max_seq_len: d.max_seq_len,
        lora_r: d.lora_r,
        lora_alpha: d.lora_alpha,
        checkpoint_interval_steps: d.checkpoint_interval_steps,
        max_wall_secs: d.max_wall_secs,
        quant_type: d.quant_type.to_string(),
        export_gguf: d.export_gguf,
    }
}

/// Return the canonical ordered list of all built-in hardware profiles.
#[must_use]
pub fn builtin_profiles() -> Vec<DistillProfileConfig> {
    vec![
        builtin_profile_config(DistillProfile::Edge),
        builtin_profile_config(DistillProfile::Workstation),
        builtin_profile_config(DistillProfile::AppleSilicon),
    ]
}

impl DistillProfileConfig {
    /// Validate all fields and normalize string fields before persisting.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileError::InvalidId`] or [`ProfileError::InvalidConfig`] on invalid input.
    pub fn validate_and_normalize(&mut self) -> Result<(), ProfileError> {
        self.id = validate_profile_id(&self.id)?;
        self.label = self.label.trim().to_string();
        if self.label.is_empty() {
            self.label.clone_from(&self.id);
        }
        if self.label.len() > 80 {
            return Err(ProfileError::InvalidConfig(
                "label must be <= 80 characters".to_string(),
            ));
        }
        self.hardware_hint = self.hardware_hint.trim().to_string();
        if self.hardware_hint.len() > 140 {
            return Err(ProfileError::InvalidConfig(
                "hardware_hint must be <= 140 characters".to_string(),
            ));
        }
        self.base_model = self.base_model.trim().to_string();
        if self.base_model.is_empty() {
            return Err(ProfileError::InvalidConfig(
                "base_model must be non-empty".to_string(),
            ));
        }
        if self.min_examples == 0 || self.min_examples > 1_000_000 {
            return Err(ProfileError::InvalidConfig(
                "min_examples must be in 1..=1000000".to_string(),
            ));
        }
        if self.max_seq_len < 128 || self.max_seq_len > 131_072 {
            return Err(ProfileError::InvalidConfig(
                "max_seq_len must be in 128..=131072".to_string(),
            ));
        }
        if self.lora_r == 0 || self.lora_r > 512 {
            return Err(ProfileError::InvalidConfig(
                "lora_r must be in 1..=512".to_string(),
            ));
        }
        if self.lora_alpha == 0 || self.lora_alpha > 2048 {
            return Err(ProfileError::InvalidConfig(
                "lora_alpha must be in 1..=2048".to_string(),
            ));
        }
        if self.checkpoint_interval_steps == 0 || self.checkpoint_interval_steps > 10_000 {
            return Err(ProfileError::InvalidConfig(
                "checkpoint_interval_steps must be in 1..=10000".to_string(),
            ));
        }
        if !(60..=604_800).contains(&self.max_wall_secs) {
            return Err(ProfileError::InvalidConfig(
                "max_wall_secs must be in 60..=604800".to_string(),
            ));
        }
        self.quant_type = self.quant_type.trim().to_string();
        if self.quant_type.is_empty() {
            return Err(ProfileError::InvalidConfig(
                "quant_type must be non-empty".to_string(),
            ));
        }
        self.builtin = is_builtin_id(&self.id);
        Ok(())
    }
}

fn is_builtin_id(id: &str) -> bool {
    matches!(id, "edge" | "workstation" | "apple-silicon")
}

/// Atomic file-backed store for user-defined and overridden distillation profiles.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    path: PathBuf,
}

impl ProfileStore {
    /// Open a profile store backed by a specific `profiles.json` file path.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Derive the default `profiles.json` path sitting alongside `jobs_dir`
    /// (`<jobs_dir>/../profiles.json`, or `<jobs_dir>/profiles.json` if `jobs_dir` has no parent).
    #[must_use]
    pub fn for_jobs_dir(jobs_dir: &Path) -> Self {
        let base = jobs_dir
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(jobs_dir);
        Self::new(base.join("profiles.json"))
    }

    /// Path to the backing `profiles.json` file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_persisted(&self) -> Result<PersistedProfilesFile, ProfileError> {
        if !self.path.exists() {
            return Ok(PersistedProfilesFile::default());
        }
        let raw = fs::read_to_string(&self.path).map_err(|source| ProfileError::Io {
            path: self.path.display().to_string(),
            source,
        })?;
        serde_json::from_str(&raw).map_err(|source| ProfileError::Json {
            path: self.path.display().to_string(),
            source,
        })
    }

    fn write_persisted(&self, doc: &PersistedProfilesFile) -> Result<(), ProfileError> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| ProfileError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let encoded = serde_json::to_string_pretty(doc).map_err(|source| ProfileError::Json {
            path: self.path.display().to_string(),
            source,
        })?;
        let tmp = self.path.with_extension(format!("tmp.{}", Uuid::new_v4()));
        {
            let mut file = File::create(&tmp).map_err(|source| ProfileError::Io {
                path: tmp.display().to_string(),
                source,
            })?;
            file.write_all(encoded.as_bytes())
                .and_then(|()| file.write_all(b"\n"))
                .and_then(|()| file.sync_all())
                .map_err(|source| ProfileError::Io {
                    path: tmp.display().to_string(),
                    source,
                })?;
        }
        fs::rename(&tmp, &self.path).map_err(|source| {
            let _ = fs::remove_file(&tmp);
            ProfileError::Io {
                path: self.path.display().to_string(),
                source,
            }
        })
    }

    /// Return all built-in profiles (with any saved overrides applied) plus all custom profiles.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileError`] if `profiles.json` exists and cannot be read or parsed.
    pub fn list(&self) -> Result<Vec<DistillProfileConfig>, ProfileError> {
        let persisted = self.load_persisted()?;
        let mut out = Vec::with_capacity(3 + persisted.profiles.len());
        for builtin in builtin_profiles() {
            if let Some(override_cfg) = persisted.profiles.get(&builtin.id) {
                let mut merged = override_cfg.clone();
                merged.id.clone_from(&builtin.id);
                merged.builtin = true;
                out.push(merged);
            } else {
                out.push(builtin);
            }
        }
        for (id, cfg) in &persisted.profiles {
            if !is_builtin_id(id) {
                let mut custom = cfg.clone();
                custom.id.clone_from(id);
                custom.builtin = false;
                out.push(custom);
            }
        }
        Ok(out)
    }

    /// Resolve a profile by identifier (checking custom/override entries first, then built-ins
    /// and aliases like `"mlx"` -> `"apple-silicon"`).
    ///
    /// # Errors
    ///
    /// Returns [`ProfileError::NotFound`] if no built-in or saved profile matches `raw_id`.
    pub fn get(&self, raw_id: &str) -> Result<DistillProfileConfig, ProfileError> {
        let normalized = raw_id.trim().to_ascii_lowercase();
        let canonical = DistillProfile::from_str(&normalized)
            .map_or(normalized, |builtin| builtin.as_str().to_string());
        let list = self.list()?;
        list.into_iter()
            .find(|p| p.id == canonical)
            .ok_or_else(|| ProfileError::NotFound(raw_id.to_string()))
    }

    /// Create or update a profile atomically in `profiles.json`.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileError`] if validation or atomic persistence fails.
    pub fn save(
        &self,
        mut config: DistillProfileConfig,
    ) -> Result<DistillProfileConfig, ProfileError> {
        config.validate_and_normalize()?;
        let mut persisted = self.load_persisted()?;
        persisted.profiles.insert(config.id.clone(), config.clone());
        self.write_persisted(&persisted)?;
        Ok(config)
    }

    /// Delete a custom profile, or reset an overridden built-in profile back to factory defaults.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileError::BuiltinImmutable`] for an unmodified built-in profile or
    /// [`ProfileError::NotFound`] if `raw_id` does not exist.
    pub fn delete(&self, raw_id: &str) -> Result<DeleteProfileOutcome, ProfileError> {
        let id = validate_profile_id(raw_id)?;
        let mut persisted = self.load_persisted()?;
        let existed = persisted.profiles.remove(&id).is_some();
        if !existed {
            if is_builtin_id(&id) {
                return Err(ProfileError::BuiltinImmutable(id));
            }
            return Err(ProfileError::NotFound(id));
        }
        self.write_persisted(&persisted)?;
        let profiles = self.list()?;
        Ok(DeleteProfileOutcome {
            deleted_id: id.clone(),
            reset_to_builtin: is_builtin_id(&id),
            profiles,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_store_lists_builtins_saves_custom_and_resets_override() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = ProfileStore::for_jobs_dir(&dir.path().join("jobs"));

        let initial = store.list().expect("list builtins");
        assert_eq!(initial.len(), 3);
        assert_eq!(initial[0].id, "edge");
        assert_eq!(initial[2].id, "apple-silicon");
        assert_eq!(store.get("mlx").expect("mlx alias").id, "apple-silicon");

        let mut custom = builtin_profile_config(DistillProfile::Workstation);
        custom.id = "rtx4090-8b".to_string();
        custom.label = "RTX 4090 8B Nightly".to_string();
        custom.base_model = "Qwen/Qwen3-8B".to_string();
        custom.max_wall_secs = 10_800;
        let saved = store.save(custom).expect("save custom");
        assert!(!saved.builtin);
        assert_eq!(store.list().expect("list after save").len(), 4);
        assert_eq!(
            store.get("rtx4090-8b").expect("load custom").base_model,
            "Qwen/Qwen3-8B"
        );

        // Override built-in edge and then reset it via delete.
        let mut edge_override = builtin_profile_config(DistillProfile::Edge);
        edge_override.base_model = "Qwen/Qwen3-1.7B".to_string();
        store.save(edge_override).expect("override edge");
        assert_eq!(
            store.get("edge").expect("overridden edge").base_model,
            "Qwen/Qwen3-1.7B"
        );

        let reset = store.delete("edge").expect("reset edge override");
        assert!(reset.reset_to_builtin);
        assert_eq!(
            store.get("edge").expect("restored edge").base_model,
            "Qwen/Qwen3-4B"
        );
        assert!(matches!(
            store.delete("edge"),
            Err(ProfileError::BuiltinImmutable(_))
        ));

        let deleted = store.delete("rtx4090-8b").expect("delete custom");
        assert!(!deleted.reset_to_builtin);
        assert_eq!(deleted.profiles.len(), 3);
    }

    #[test]
    fn profile_store_rejects_unsafe_ids_and_out_of_range_bounds() {
        assert!(validate_profile_id("../escape").is_err());
        assert!(validate_profile_id("bad space").is_err());
        assert!(validate_profile_id("").is_err());

        let dir = tempfile::tempdir().expect("tempdir");
        let store = ProfileStore::new(dir.path().join("profiles.json"));
        let mut bad = builtin_profile_config(DistillProfile::Edge);
        bad.max_wall_secs = 10;
        assert!(matches!(
            store.save(bad),
            Err(ProfileError::InvalidConfig(_))
        ));
    }
}
