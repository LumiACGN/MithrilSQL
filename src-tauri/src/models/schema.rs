use serde::{Deserialize, Serialize};

use super::connection::EngineType;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInfo {
    pub name: String,
    pub charset: Option<String>,
    pub table_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInfo {
    pub name: String,
    pub table_type: String,
    pub engine: Option<String>,
    pub approx_rows: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnSchema {
    pub name: String,
    pub raw_type: String,
    pub nullable: bool,
    pub key_role: Option<String>,
    pub default_value: Option<String>,
    pub extra: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSchema {
    pub name: String,
    pub columns: String,
    pub index_type: String,
    pub unique: bool,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSchema {
    pub database: String,
    pub table: String,
    pub engine: String,
    pub charset_or_collation: Option<String>,
    pub partition_by: Option<String>,
    pub order_by: Option<String>,
    pub primary_key: Option<String>,
    pub comment: Option<String>,
    pub columns: Vec<ColumnSchema>,
    pub indexes: Vec<IndexSchema>,
    pub ddl: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedColumnSnapshot {
    pub name: String,
    pub raw_type: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedTableSnapshot {
    pub name: String,
    pub comment: Option<String>,
    pub columns: Vec<CachedColumnSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedDatabaseSnapshot {
    pub name: String,
    pub tables: Vec<CachedTableSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaCacheSnapshot {
    pub connection_id: String,
    pub updated_at: i64,
    pub databases: Vec<CachedDatabaseSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStats {
    pub engine: EngineType,
    pub database: String,
    pub table: String,
    pub table_engine: Option<String>,
    pub approx_rows: Option<u64>,
    pub exact_rows: Option<u64>,
    pub data_bytes: Option<u64>,
    pub index_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub compressed_bytes: Option<u64>,
    pub uncompressed_bytes: Option<u64>,
    pub compression_ratio: Option<f64>,
    pub active_parts: Option<u64>,
    pub charset_or_collation: Option<String>,
    pub partition_by: Option<String>,
    pub order_by: Option<String>,
    pub comment: Option<String>,
    pub elapsed_ms: u64,
}
