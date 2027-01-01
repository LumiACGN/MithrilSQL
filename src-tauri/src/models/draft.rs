use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDraftTab {
    pub id: String,
    pub title: String,
    pub connection_id: String,
    pub database: String,
    pub sql: String,
    pub limit: Option<u32>,
    pub script_path: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDraftSnapshot {
    pub tabs: Vec<WorkspaceDraftTab>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearLocalDataResult {
    pub cleared_history: u64,
    pub cleared_drafts: u64,
}
