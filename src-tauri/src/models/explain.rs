use serde::{Deserialize, Serialize};

use super::connection::EngineType;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainQueryRequest {
    pub query_id: String,
    pub connection_id: String,
    pub database: Option<String>,
    pub sql: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainBadge {
    /// "danger" | "warn" | "positive"
    pub level: String,
    pub label: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MysqlExplainStep {
    pub id: Option<String>,
    pub select_type: Option<String>,
    pub table: String,
    pub access_type: Option<String>,
    pub possible_keys: Option<String>,
    pub key: Option<String>,
    pub key_len: Option<String>,
    pub rows: Option<u64>,
    pub filtered: Option<f64>,
    pub extra: Option<String>,
    pub cost: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickHouseEstimate {
    pub parts: u64,
    pub marks: u64,
    pub rows: u64,
    pub tables: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainResult {
    pub query_id: String,
    pub engine: EngineType,
    pub elapsed_ms: u64,
    /// "mysql_json" | "mysql_table" | "clickhouse_plan" | "duckdb_plan"
    pub format: String,
    pub warnings: Vec<ExplainBadge>,
    pub positives: Vec<ExplainBadge>,
    pub mysql_steps: Vec<MysqlExplainStep>,
    pub clickhouse_estimate: Option<ClickHouseEstimate>,
    pub plan_text: Option<String>,
    pub raw_text: String,
    pub executed_sql: String,
}
