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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    Asc,
    Desc,
}

impl SortDirection {
    pub fn as_sql(self) -> &'static str {
        match self {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseTableRequest {
    pub query_id: String,
    pub connection_id: String,
    pub database: String,
    pub table: String,
    pub page: u32,
    pub page_size: u32,
    pub sort_column: Option<String>,
    pub sort_dir: Option<SortDirection>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableBrowseResult {
    pub result: QueryResult,
    pub page: u32,
    pub page_size: u32,
    pub has_next_page: bool,
    pub sort_column: Option<String>,
    pub sort_dir: Option<SortDirection>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateTableRowsRequest {
    pub connection_id: String,
    pub database: String,
    pub table: String,
    pub exact: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRowCountResult {
    pub count: String,
    pub exact: bool,
    pub elapsed_ms: u64,
}
