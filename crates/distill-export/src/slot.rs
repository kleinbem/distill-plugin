//! Gate-enforced atomic promoted model slot management (`active.json`, rollback, inspection).

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use distill_core::sha256_file;
use distill_verify::{Decision, GoNoGoVerdict};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::gguf::{ExportError, verify_gguf_header};

/// Active and rollback pointer metadata written during atomic GGUF promotion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotedSlot {
    /// Currently promoted verified GGUF path.
    pub active_gguf: PathBuf,
    /// Whole-file SHA-256 of `active_gguf`.
    pub active_sha256: String,
    /// Previously active GGUF retained for one-step atomic rollback.
    pub previous_gguf: Option<PathBuf>,
    /// Recorded whole-file SHA-256 of `previous_gguf` checked during rollback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_sha256: Option<String>,
    /// Optional job ID whose claim committed this slot promotion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promoted_by_job_id: Option<String>,
    /// Optional claim token authorizing this slot promotion for crash recovery attribution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promoted_by_claim_token: Option<String>,
}

fn write_bytes_atomic(
    dir: &Path,
    dest_path: &Path,
    prefix: &str,
    payload: &[u8],
) -> Result<(), ExportError> {
    let tmp_path = dir.join(format!(".{prefix}.{}.json.tmp", Uuid::new_v4()));
    let write_and_sync = || -> Result<(), std::io::Error> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(payload)?;
        f.sync_all()?;
        Ok(())
    };
    if let Err(source) = write_and_sync() {
        let _ = fs::remove_file(&tmp_path);
        return Err(ExportError::Io {
            path: tmp_path.display().to_string(),
            source,
        });
    }
    fs::rename(&tmp_path, dest_path).map_err(|source| {
        let _ = fs::remove_file(&tmp_path);
        ExportError::Io {
            path: dest_path.display().to_string(),
            source,
        }
    })?;
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

fn lock_slot_dir(slot_dir: &Path) -> Result<File, ExportError> {
    let lock_path = slot_dir.join(".slot.lock");
    let lock_file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|source| ExportError::Io {
            path: lock_path.display().to_string(),
            source,
        })?;
    lock_file.lock().map_err(|source| ExportError::Io {
        path: lock_path.display().to_string(),
        source,
    })?;
    Ok(lock_file)
}

fn write_slot_atomic(
    slot_dir: &Path,
    active_json_path: &Path,
    slot: &PromotedSlot,
) -> Result<(), ExportError> {
    let mut payload = serde_json::to_vec_pretty(slot)?;
    payload.push(b'\n');
    write_bytes_atomic(slot_dir, active_json_path, "active", &payload)
}

/// Promote `candidate_gguf` into `slot_dir/active.json` ONLY when `verdict.decision == Decision::Go`.
///
/// # Errors
///
/// Returns [`ExportError::GateRejected`] if `verdict` is `NO-GO`, or [`ExportError::Io`] on filesystem failure.
pub fn promote_if_go(
    candidate_gguf: impl AsRef<Path>,
    verdict: &GoNoGoVerdict,
    slot_dir: impl AsRef<Path>,
) -> Result<PromotedSlot, ExportError> {
    promote_verified_if_go(candidate_gguf, verdict, None, slot_dir)
}

/// Promote `candidate_gguf` into `slot_dir/active.json` when `verdict.decision == Decision::Go`
/// and (when `expected_sha256` is `Some`) `candidate_gguf`'s SHA-256 matches `expected_sha256`.
///
/// # Errors
///
/// Returns [`ExportError::GateRejected`], [`ExportError::DigestMismatch`], [`ExportError::InvalidGguf`],
/// or [`ExportError::Io`].
pub fn promote_verified_if_go(
    candidate_gguf: impl AsRef<Path>,
    verdict: &GoNoGoVerdict,
    expected_sha256: Option<&str>,
    slot_dir: impl AsRef<Path>,
) -> Result<PromotedSlot, ExportError> {
    promote_verified_if_go_with_attribution(
        candidate_gguf,
        verdict,
        expected_sha256,
        slot_dir,
        None,
        None,
    )
}

/// Promote `candidate_gguf` into `slot_dir/active.json` with optional `(job_id, claim_token)`
/// attribution persisted atomically alongside the active slot pointer for restart reconciliation.
///
/// # Errors
///
/// Returns [`ExportError::GateRejected`], [`ExportError::DigestMismatch`], [`ExportError::InvalidGguf`],
/// or [`ExportError::Io`].
pub fn promote_verified_if_go_with_attribution(
    candidate_gguf: impl AsRef<Path>,
    verdict: &GoNoGoVerdict,
    expected_sha256: Option<&str>,
    slot_dir: impl AsRef<Path>,
    promoted_by_job_id: Option<&str>,
    promoted_by_claim_token: Option<&str>,
) -> Result<PromotedSlot, ExportError> {
    let candidate_gguf = candidate_gguf.as_ref();
    let slot_dir = slot_dir.as_ref();
    if verdict.decision != Decision::Go {
        return Err(ExportError::GateRejected);
    }
    let _header = verify_gguf_header(candidate_gguf)?;
    let canonical_candidate =
        fs::canonicalize(candidate_gguf).map_err(|source| ExportError::Io {
            path: candidate_gguf.display().to_string(),
            source,
        })?;
    let active_sha256 = sha256_file(&canonical_candidate).map_err(|source| ExportError::Io {
        path: canonical_candidate.display().to_string(),
        source,
    })?;
    if let Some(exp) = expected_sha256
        && !exp.eq_ignore_ascii_case(&active_sha256)
    {
        return Err(ExportError::DigestMismatch {
            expected: exp.to_string(),
            actual: active_sha256,
        });
    }

    fs::create_dir_all(slot_dir).map_err(|source| ExportError::Io {
        path: slot_dir.display().to_string(),
        source,
    })?;
    let _slot_lock = lock_slot_dir(slot_dir)?;

    let desired_job_id = promoted_by_job_id.map(str::to_string);
    let desired_claim_token = promoted_by_claim_token.map(str::to_string);
    let active_json_path = slot_dir.join("active.json");
    let (previous, previous_sha256) = if active_json_path.is_file() {
        let raw = fs::read_to_string(&active_json_path).map_err(|source| ExportError::Io {
            path: active_json_path.display().to_string(),
            source,
        })?;
        let old: PromotedSlot = serde_json::from_str(&raw)?;
        let old_was_canonical = old.active_gguf == canonical_candidate;
        let old_active = fs::canonicalize(&old.active_gguf).unwrap_or(old.active_gguf);
        if old_active == canonical_candidate {
            let attribution_unchanged = (desired_job_id.is_none() && desired_claim_token.is_none())
                || (old.promoted_by_job_id == desired_job_id
                    && old.promoted_by_claim_token == desired_claim_token);
            if old_was_canonical && old.active_sha256 == active_sha256 && attribution_unchanged {
                return Ok(PromotedSlot {
                    active_gguf: canonical_candidate,
                    active_sha256,
                    previous_gguf: old.previous_gguf,
                    previous_sha256: old.previous_sha256,
                    promoted_by_job_id: old.promoted_by_job_id,
                    promoted_by_claim_token: old.promoted_by_claim_token,
                });
            }
            (old.previous_gguf, old.previous_sha256)
        } else {
            (Some(old_active), Some(old.active_sha256))
        }
    } else {
        (None, None)
    };

    let slot = PromotedSlot {
        active_gguf: canonical_candidate,
        active_sha256,
        previous_gguf: previous,
        previous_sha256,
        promoted_by_job_id: desired_job_id,
        promoted_by_claim_token: desired_claim_token,
    };

    write_slot_atomic(slot_dir, &active_json_path, &slot)?;
    Ok(slot)
}

/// Atomically roll `slot_dir/active.json` back to `previous_gguf`.
///
/// # Errors
///
/// Returns [`ExportError::NoRollbackTarget`] if there is no previous model recorded,
/// [`ExportError::DigestMismatch`] if `previous_gguf` no longer matches its recorded digest,
/// or [`ExportError::InvalidGguf`] / [`ExportError::Io`].
pub fn rollback_promotion(slot_dir: impl AsRef<Path>) -> Result<PromotedSlot, ExportError> {
    let slot_dir = slot_dir.as_ref();
    let active_json_path = slot_dir.join("active.json");
    if !active_json_path.is_file() {
        return Err(ExportError::Io {
            path: active_json_path.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "active.json not found in slot directory",
            ),
        });
    }
    let _slot_lock = lock_slot_dir(slot_dir)?;
    let raw = fs::read_to_string(&active_json_path).map_err(|source| ExportError::Io {
        path: active_json_path.display().to_string(),
        source,
    })?;
    let current: PromotedSlot = serde_json::from_str(&raw)?;
    let Some(prev) = current.previous_gguf else {
        return Err(ExportError::NoRollbackTarget(
            slot_dir.display().to_string(),
        ));
    };
    let _header = verify_gguf_header(&prev)?;
    let active_sha256 = sha256_file(&prev).map_err(|source| ExportError::Io {
        path: prev.display().to_string(),
        source,
    })?;
    if let Some(expected_prev) = &current.previous_sha256
        && !expected_prev.eq_ignore_ascii_case(&active_sha256)
    {
        return Err(ExportError::DigestMismatch {
            expected: expected_prev.clone(),
            actual: active_sha256,
        });
    }
    let restored = PromotedSlot {
        active_gguf: prev,
        active_sha256,
        previous_gguf: None,
        previous_sha256: None,
        promoted_by_job_id: None,
        promoted_by_claim_token: None,
    };
    write_slot_atomic(slot_dir, &active_json_path, &restored)?;
    Ok(restored)
}

/// Inspection snapshot of a promotion slot directory (`active.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotedSlotStatus {
    /// Promotion slot directory inspected.
    pub slot_dir: PathBuf,
    /// Whether `active.json` exists and points to a promoted GGUF.
    pub has_active: bool,
    /// Active promoted GGUF path, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_gguf: Option<PathBuf>,
    /// Recorded SHA-256 of `active_gguf`, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_sha256: Option<String>,
    /// Whether `active_gguf` currently exists on disk as a regular file.
    pub active_file_exists: bool,
    /// Size of `active_gguf` in bytes when present on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_file_bytes: Option<u64>,
    /// `Some(true)`/`Some(false)` when whole-file SHA-256 verification was requested; `None` when skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_sha256_verified: Option<bool>,
    /// Recorded rollback target path, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_gguf: Option<PathBuf>,
    /// Whether a rollback target is recorded and currently exists on disk.
    pub rollback_available: bool,
}

const MAX_ACTIVE_SLOT_JSON_BYTES: u64 = 1024 * 1024;

pub(crate) fn open_regular_readonly_nofollow(
    path: &Path,
) -> Result<(File, fs::Metadata), ExportError> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(ExportError::Io {
            path: path.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing symlinked slot file",
            ),
        });
    }
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = opts.open(path).map_err(|source| ExportError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let meta = file.metadata().map_err(|source| ExportError::Io {
        path: path.display().to_string(),
        source,
    })?;
    if !meta.file_type().is_file() {
        return Err(ExportError::Io {
            path: path.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing non-regular slot file",
            ),
        });
    }
    Ok((file, meta))
}

fn read_slot_active_json(slot_dir: &Path) -> Result<Option<PromotedSlot>, ExportError> {
    let lock_path = slot_dir.join(".slot.lock");
    let _shared_lock = match open_regular_readonly_nofollow(&lock_path) {
        Ok((lock_file, _)) => {
            lock_file.lock_shared().map_err(|source| ExportError::Io {
                path: lock_path.display().to_string(),
                source,
            })?;
            Some(lock_file)
        }
        Err(ExportError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            None
        }
        Err(err) => return Err(err),
    };
    let active_json_path = slot_dir.join("active.json");
    let (file, meta) = match open_regular_readonly_nofollow(&active_json_path) {
        Ok(pair) => pair,
        Err(ExportError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(err) => return Err(err),
    };
    if meta.len() > MAX_ACTIVE_SLOT_JSON_BYTES {
        return Err(ExportError::Io {
            path: active_json_path.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "active.json exceeds 1 MiB limit",
            ),
        });
    }
    let mut raw = String::new();
    file.take(MAX_ACTIVE_SLOT_JSON_BYTES)
        .read_to_string(&mut raw)
        .map_err(|source| ExportError::Io {
            path: active_json_path.display().to_string(),
            source,
        })?;
    let slot: PromotedSlot = serde_json::from_str(&raw)?;
    Ok(Some(slot))
}

/// Inspect `slot_dir/active.json` (optionally verifying whole-file SHA-256 of `active_gguf`).
///
/// # Errors
///
/// Returns [`ExportError`] if `active.json` exists but cannot be read or parsed.
pub fn inspect_promoted_slot(
    slot_dir: impl AsRef<Path>,
    verify_sha256: bool,
) -> Result<PromotedSlotStatus, ExportError> {
    let slot_dir = slot_dir.as_ref();
    let Some(slot) = read_slot_active_json(slot_dir)? else {
        return Ok(PromotedSlotStatus {
            slot_dir: slot_dir.to_path_buf(),
            has_active: false,
            active_gguf: None,
            active_sha256: None,
            active_file_exists: false,
            active_file_bytes: None,
            active_sha256_verified: None,
            previous_gguf: None,
            rollback_available: false,
        });
    };
    let (active_file_exists, active_file_bytes, active_sha256_verified) =
        match open_regular_readonly_nofollow(&slot.active_gguf) {
            Ok((mut file, meta)) => {
                let verified = if verify_sha256 {
                    Some(
                        distill_core::sha256_reader(&mut file)
                            .is_ok_and(|actual| actual.eq_ignore_ascii_case(&slot.active_sha256)),
                    )
                } else {
                    None
                };
                (true, Some(meta.len()), verified)
            }
            Err(_) => (false, None, verify_sha256.then_some(false)),
        };
    let rollback_available = slot
        .previous_gguf
        .as_ref()
        .is_some_and(|p| open_regular_readonly_nofollow(p).is_ok());
    Ok(PromotedSlotStatus {
        slot_dir: slot_dir.to_path_buf(),
        has_active: true,
        active_gguf: Some(slot.active_gguf),
        active_sha256: Some(slot.active_sha256),
        active_file_exists,
        active_file_bytes,
        active_sha256_verified,
        previous_gguf: slot.previous_gguf,
        rollback_available,
    })
}
