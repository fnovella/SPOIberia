use crate::api::spo::SpoClient;
use crate::api::spo_copy::compute_copy_dest_path;
use crate::clone_log::{ExecutionProgressEvent, VerificationResult, VerificationStatus};
use crate::db::Database;
use crate::i18n::Lang;
use crate::models::{
    FolderPermissionEntry, ReversePayload, SpoGroup, SpoLibrary, SpoRoleDefinition, SpoSite,
    SpoUser, StagingOp, TransactionOpRecord, TransactionRecord, SITE_COLLECTION_ADMINS_GROUP_ID,
};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Queue of pending changes in memory before the user clicks "Aplicar" (Apply) or executes via CLI.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct StagingQueue {
    pub ops: Vec<StagingOp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub status: String,
    pub dry_run: bool,
    pub transaction_id: Option<i64>,
    pub site_url: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_duration_ms: Option<u64>,
    pub operations: Vec<ExecutedOpSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutedOpSummary {
    pub op_id: Option<i64>,
    pub seq_order: i32,
    pub op_type: String,
    pub target: String,
    pub status: String,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_detail: Option<String>,
}


mod executor;
mod preflight;
mod queue;
mod rollback;
mod verify;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use preflight::{
    evaluate_preflight_access, queue_permission_requirements, QueuePermissionRequirements,
    TxLookupCache,
};
#[allow(unused_imports)]
pub(crate) use verify::{principal_matches, role_matches, user_matches_identifier};

pub struct TransactionExecutor {
    spo: SpoClient,
    db: Database,
}
