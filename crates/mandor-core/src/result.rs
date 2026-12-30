//! The worker result (`result.json`).

use serde::{Deserialize, Serialize};

use crate::error::{ErrorKind, MandorError};
use crate::event::{ModelUsage, Usage};
use crate::router::Route;
use crate::spec::{AuthMode, CliId};
use crate::write::WriteOutcome;

pub const RESULT_SCHEMA: &str = "mandor.result/v0";
pub const RECEIPT_SCHEMA: &str = "mandor.receipt/v0";

/// Verifiable provenance metadata recorded for every finished task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceReceipt {
    pub schema: String,
    pub task_id: String,
    pub mandor_version: String,
    pub cli: CliId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_passed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apply_state: Option<crate::write::ApplyState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Ok,
    Failed,
    Timeout,
    Cancelled,
    Denied,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummarySource {
    /// Taken from the worker's `<mandor-result>` block.
    Block,
    /// The first words of the final answer, because the block was missing.
    Truncated,
    /// No final answer at all.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    pub kind: ErrorKind,
    pub message: String,
    /// When a reached limit resets, in seconds since 1970, if the CLI said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_unix: Option<i64>,
}

impl From<&MandorError> for ErrorInfo {
    fn from(e: &MandorError) -> Self {
        Self {
            kind: e.kind,
            message: e.message.clone(),
            resets_unix: e.resets_unix,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitInfo {
    pub code: Option<i32>,
    /// Unix signal number, when the process was killed by one.
    pub signal: Option<i32>,
}

/// One run of a task that needed more than one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attempt {
    pub number: u32,
    /// Id in the catalog. A named worker has its CLI's name.
    pub worker: String,
    pub tier: u8,
    pub cli: CliId,
    /// The model asked for.
    pub model: Option<String>,
    pub auth_mode: AuthMode,
    pub error: Option<ErrorInfo>,
    pub usage: Usage,
    /// This run alone, with its accept check.
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerResult {
    pub schema: String,
    pub task_id: String,
    pub cli: CliId,
    pub model: Option<String>,
    pub auth_mode: AuthMode,
    pub status: RunStatus,
    pub error: Option<ErrorInfo>,
    pub summary: String,
    pub summary_source: SummarySource,
    pub final_text: Option<String>,
    pub session_id: Option<String>,
    pub files_changed: Vec<String>,
    /// Things the caller should know that did not make the run fail, for example
    /// files that changed during a read-only task.
    #[serde(default)]
    pub warnings: Vec<String>,
    pub usage: Usage,
    /// The same usage split by model, for CLIs that report it. Empty when they do not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usage_by_model: Vec<ModelUsage>,
    pub exit: Option<ExitInfo>,
    pub started_at: String,
    pub finished_at: String,
    pub duration_ms: u64,
    /// For tasks that write: their changes and where those stand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<WriteOutcome>,
    /// Why `auto` took this worker; `None` when the caller named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Route>,
    /// Every run in order, the last one included; empty when there was one run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attempts: Vec<Attempt>,
    /// The cost of all runs. Only set when `attempts` is not empty and every run's cost is
    /// known, because a sum with a missing part would look complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_cost_usd: Option<f64>,
    /// The name of the custom provider the task used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Verifiable provenance receipt matching `receipt.json` in the run folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<ProvenanceReceipt>,
}

impl WorkerResult {
    /// Exit code of `mandor run` for this result.
    pub fn exit_code(&self) -> i32 {
        match &self.error {
            Some(e) => e.kind.exit_code(),
            None => crate::error::EXIT_OK,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_info_without_a_reset_time_loads_and_none_is_not_written() {
        let old = r#"{"kind":"limit_reached","message":"limit"}"#;
        let info: ErrorInfo = serde_json::from_str(old).expect("old result");
        assert_eq!(info.resets_unix, None);
        assert_eq!(serde_json::to_string(&info).expect("json"), old);
    }

    #[test]
    fn a_result_without_a_ladder_has_no_new_fields_and_loads() {
        let r = WorkerResult {
            schema: RESULT_SCHEMA.into(),
            task_id: "01TEST".into(),
            cli: CliId::Claude,
            model: None,
            auth_mode: AuthMode::ApiKey,
            status: RunStatus::Ok,
            error: None,
            summary: String::new(),
            summary_source: SummarySource::None,
            final_text: None,
            session_id: None,
            files_changed: vec![],
            warnings: vec![],
            usage: Usage::default(),
            usage_by_model: vec![],
            exit: None,
            started_at: String::new(),
            finished_at: String::new(),
            duration_ms: 0,
            write: None,
            route: None,
            attempts: vec![],
            total_cost_usd: None,
            provider: None,
            receipt: None,
        };
        let json = serde_json::to_string(&r).expect("serialize");
        assert!(!json.contains("attempts"), "{json}");
        assert!(!json.contains("total_cost_usd"), "{json}");
        assert!(!json.contains("receipt"), "{json}");
        let back: WorkerResult = serde_json::from_str(&json).expect("load");
        assert_eq!(back, r);
    }

    #[test]
    fn provenance_receipt_round_trips_and_is_optional() {
        let receipt = ProvenanceReceipt {
            schema: RECEIPT_SCHEMA.into(),
            task_id: "01TEST".into(),
            mandor_version: "0.1.1".into(),
            cli: CliId::Codex,
            base_commit: Some("deadbeef".into()),
            spec_sha256: Some("aa".repeat(32)),
            patch_sha256: Some("bb".repeat(32)),
            accept_passed: Some(true),
            model: Some("gpt-5".into()),
            provider: None,
            apply_state: Some(crate::write::ApplyState::Applied),
            committed_id: None,
        };
        let json = serde_json::to_string(&receipt).expect("serialize");
        let back: ProvenanceReceipt = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, receipt);
    }
}
