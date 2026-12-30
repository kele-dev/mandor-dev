//! Core types for Mandor.
//!
//! This crate does no IO: it holds the task spec, the normalized worker events and
//! result, the error kinds with their exit codes, the ToS policy table and the worker
//! prompt template. Everything here can be tested without spawning a process.

pub mod catalog;
pub mod context;
pub mod date;
pub mod error;
pub mod event;
pub mod id;
pub mod ladder;
pub mod lang;
pub mod policy;
pub mod project_file;
pub mod prompt;
pub mod provider;
pub mod result;
pub mod role;
pub mod router;
pub mod scope;
pub mod sha256;
pub mod spec;
pub mod spending;
pub mod team;
pub mod tokens;
pub mod write;

pub use catalog::{Catalog, CatalogWorker, Price};
pub use context::{ContextRef, PastChanges, PastTask};
pub use date::Ymd;
pub use error::{ErrorKind, MandorError};
pub use event::{
    AgentEvent, ApprovalAnswer, ApprovalDecision, ApprovalKind, CostSource, FileChangeKind,
    ModelUsage, ToolOutput, Usage, plain_chars,
};
pub use lang::{Lang, lang, set_lang, tr};
pub use policy::{PolicyCtx, PolicyDecision};
pub use provider::{Provider, ProviderApi, is_provider_key_var, provider_id};
pub use result::{
    ErrorInfo, ExitInfo, ProvenanceReceipt, RECEIPT_SCHEMA, RunStatus, SummarySource, WorkerResult,
};
pub use role::{CustomRole, Role, RoleBrief};
pub use router::Route;
pub use sha256::sha256_hex;
pub use spec::{AuthMode, CliId, Effort, SPEC_SCHEMA, TaskKind, TaskSpec, Timeouts};
pub use spending::{SpendingGuard, SpendingMode};
pub use tokens::TokenSplit;
pub use write::{ApplyMode, ApplyState, WriteOutcome};
pub mod outcome;
pub use outcome::{Classified, Decoded, StopReason, classify};
