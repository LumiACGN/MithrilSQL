use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteQueryRequest {
    pub query_id: String,
    pub connection_id: String,
    pub database: Option<String>,
    pub sql: String,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogicalType {
    Integer,
    Unsigned,
    Decimal,
    Float,
    Boolean,
    String,
    Datetime,
    Json,
    Array,
    Tuple,
    Binary,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMeta {
    pub name: String,
    pub raw_type: String,
    pub logical_type: LogicalType,
    pub nullable: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QueryResultKind {
    Rows,
    Affected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryStats {
    pub elapsed_ms: u64,
    pub row_count: usize,
    pub affected_rows: Option<u64>,
    pub bytes_read: Option<u64>,
    pub rows_read: Option<u64>,
    pub applied_limit: Option<u32>,
    pub truncated: bool,
}

/// All non-NULL cell values are transmitted as `String` to preserve full
/// 64-bit integer and arbitrary-precision decimal accuracy across IPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub query_id: String,
    pub kind: QueryResultKind,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<Option<String>>>,
    pub stats: QueryStats,
    pub executed_sql: String,
}
