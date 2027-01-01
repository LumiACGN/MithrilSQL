use serde::{Deserialize, Serialize};

use super::query::SortDirection;

fn default_true() -> bool {
    true
}

fn default_sql_batch_size() -> u32 {
    500
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Csv,
    Tsv,
    Jsonl,
    Json,
    SqlInsert,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NullMode {
    #[default]
    Empty,
    LiteralNull,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportSource {
    Sql {
        database: Option<String>,
        sql: String,
    },
    TableBrowse {
        database: String,
        table: String,
        sort_column: Option<String>,
        sort_dir: Option<SortDirection>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub format: ExportFormat,
    #[serde(default = "default_true")]
    pub include_bom: bool,
    #[serde(default = "default_true")]
    pub include_header: bool,
    #[serde(default)]
    pub null_mode: NullMode,
    #[serde(default = "default_true")]
    pub json_preserve_big_numbers: bool,
    pub sql_table_name: Option<String>,
    #[serde(default = "default_sql_batch_size")]
    pub sql_batch_size: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportQueryRequest {
    pub export_id: String,
    pub connection_id: String,
    pub source: ExportSource,
    pub output_path: String,
    pub options: ExportOptions,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteTextExportRequest {
    pub output_path: String,
    pub content: String,
    #[serde(default)]
    pub include_bom: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProgressEvent {
    pub export_id: String,
    pub rows_written: u64,
    pub bytes_written: u64,
    pub elapsed_ms: u64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary {
    pub export_id: String,
    pub rows_written: u64,
    pub bytes_written: u64,
    pub elapsed_ms: u64,
    pub output_path: String,
}
