//! Read-only Hugging Face Hub catalog search (`search_hf`) for base models and datasets.
//!
//! Strictly targets `https://huggingface.co/api/{models,datasets}` with bounded timeouts,
//! bounded response size, and zero credential forwarding.

use std::fmt::Write as _;
use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const DEFAULT_TIMEOUT_SECS: u64 = 8;
const MAX_RESULTS: usize = 15;

/// Catalog kind queried on Hugging Face Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HfSearchKind {
    /// Search public model repositories (`https://huggingface.co/api/models`).
    Models,
    /// Search public dataset repositories (`https://huggingface.co/api/datasets`).
    Datasets,
}

/// Compact public Hugging Face Hub search result row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfSearchItem {
    /// Repository identifier (`org/name`).
    pub id: String,
    /// Total downloads reported by the Hub.
    pub downloads: u64,
    /// Total likes reported by the Hub.
    pub likes: u64,
    /// Optional primary task tag (for models, e.g. `text-generation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline_tag: Option<String>,
    /// Whether the repository requires license acceptance / gating.
    pub gated: bool,
    /// Public web URL on `huggingface.co`.
    pub url: String,
}

/// Errors returned by [`search_hf_hub`].
#[derive(Debug, Error)]
pub enum HfSearchError {
    /// Empty or whitespace-only search query.
    #[error("search query must not be empty")]
    EmptyQuery,
    /// Network or HTTP failure contacting Hugging Face Hub.
    #[error("Hugging Face Hub request failed: {0}")]
    Http(String),
    /// Non-2xx status returned by Hugging Face Hub.
    #[error("Hugging Face Hub returned HTTP {status}")]
    HttpStatus {
        /// HTTP status code.
        status: u16,
    },
    /// Unexpected or oversized JSON payload.
    #[error("failed to parse Hugging Face Hub response: {0}")]
    Parse(String),
}

#[derive(Debug, Deserialize)]
struct RawHfEntry {
    id: Option<String>,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    likes: u64,
    #[serde(default)]
    pipeline_tag: Option<String>,
    #[serde(default)]
    gated: serde_json::Value,
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

fn build_search_url(query: &str, kind: HfSearchKind, limit: usize) -> String {
    let endpoint = match kind {
        HfSearchKind::Models => "models",
        HfSearchKind::Datasets => "datasets",
    };
    let encoded = percent_encode_query(query.trim());
    let capped = limit.clamp(1, MAX_RESULTS);
    match kind {
        HfSearchKind::Models => format!(
            "https://huggingface.co/api/{endpoint}?search={encoded}&filter=text-generation&sort=downloads&direction=-1&limit={capped}"
        ),
        HfSearchKind::Datasets => format!(
            "https://huggingface.co/api/{endpoint}?search={encoded}&sort=downloads&direction=-1&limit={capped}"
        ),
    }
}

fn parse_hf_entries(raw: &str, kind: HfSearchKind) -> Result<Vec<HfSearchItem>, HfSearchError> {
    let entries: Vec<RawHfEntry> =
        serde_json::from_str(raw).map_err(|e| HfSearchError::Parse(e.to_string()))?;
    let base_prefix = match kind {
        HfSearchKind::Models => "https://huggingface.co/",
        HfSearchKind::Datasets => "https://huggingface.co/datasets/",
    };
    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(id) = entry
            .id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let gated = match &entry.gated {
            serde_json::Value::Bool(b) => *b,
            serde_json::Value::String(s) => !s.is_empty() && !s.eq_ignore_ascii_case("false"),
            _ => false,
        };
        items.push(HfSearchItem {
            url: format!("{base_prefix}{id}"),
            id,
            downloads: entry.downloads,
            likes: entry.likes,
            pipeline_tag: entry.pipeline_tag.filter(|s| !s.trim().is_empty()),
            gated,
        });
    }
    Ok(items)
}

/// Query public Hugging Face Hub models or datasets without forwarding credentials.
///
/// # Errors
///
/// Returns [`HfSearchError`] if `query` is blank, the Hub is unreachable/offline, or the JSON
/// response cannot be parsed.
pub fn search_hf_hub(
    query: &str,
    kind: HfSearchKind,
    limit: usize,
) -> Result<Vec<HfSearchItem>, HfSearchError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(HfSearchError::EmptyQuery);
    }
    let url = build_search_url(trimmed, kind, limit);
    #[expect(
        deprecated,
        reason = "ring avoids aws-lc-sys CMake/NASM build requirements across Windows ARM64 and 5-OS CI"
    )]
    let ring_provider = rustls::crypto::ring::default_provider();
    let tls_cfg = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(ring_provider))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(DEFAULT_TIMEOUT_SECS)))
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(tls_cfg)
        .build()
        .into();

    let mut resp = agent
        .get(&url)
        .header("User-Agent", "mesh-distill")
        .call()
        .map_err(|e| HfSearchError::Http(e.to_string()))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(HfSearchError::HttpStatus { status });
    }
    let mut raw = String::new();
    resp.body_mut()
        .as_reader()
        .take((MAX_RESPONSE_BYTES + 1) as u64)
        .read_to_string(&mut raw)
        .map_err(|e| HfSearchError::Parse(e.to_string()))?;
    if raw.len() > MAX_RESPONSE_BYTES {
        return Err(HfSearchError::Parse(
            "response exceeded 1 MiB limit".to_string(),
        ));
    }
    parse_hf_entries(&raw, kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encode_and_url_builder_encode_spaces_and_clamp_limit() {
        let url = build_search_url("Qwen 3/4B", HfSearchKind::Models, 50);
        assert!(url.starts_with("https://huggingface.co/api/models?search=Qwen%203%2F4B"));
        assert!(url.contains("&filter=text-generation"));
        assert!(url.ends_with("&limit=15"));

        let ds_url = build_search_url("sql pairs", HfSearchKind::Datasets, 0);
        assert!(ds_url.starts_with("https://huggingface.co/api/datasets?search=sql%20pairs"));
        assert!(!ds_url.contains("text-generation"));
        assert!(ds_url.ends_with("&limit=1"));
    }

    #[test]
    fn parse_hf_entries_handles_boolean_and_string_gated_values() {
        let raw = r#"[
          {"id":"Qwen/Qwen3-4B","downloads":123456,"likes":890,"pipeline_tag":"text-generation","gated":false},
          {"id":"meta-llama/Llama-3.2-3B-Instruct","downloads":99999,"likes":500,"pipeline_tag":"text-generation","gated":"manual"}
        ]"#;
        let items = parse_hf_entries(raw, HfSearchKind::Models).expect("parse");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "Qwen/Qwen3-4B");
        assert!(!items[0].gated);
        assert_eq!(items[0].url, "https://huggingface.co/Qwen/Qwen3-4B");
        assert!(items[1].gated);
    }
}
