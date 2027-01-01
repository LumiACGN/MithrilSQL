pub mod clickhouse;
pub mod duckdb;
pub mod explain;
pub mod guard;
pub mod limit;
pub mod mysql;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use crate::error::AppResult;
use crate::export::ExportSink;
use crate::models::{
    BrowseTableRequest, ConnectionTestResult, DatabaseInfo, EstimateTableRowsRequest,
    ExecuteQueryRequest, ExplainQueryRequest, ExplainResult, ExportSource, QueryResult,
    SchemaCacheSnapshot, TableBrowseResult, TableInfo, TableRowCountResult, TableSchema,
    TableStats,
};

pub use clickhouse::ClickHouseEngine;
pub use duckdb::DuckDbEngine;
pub use mysql::MysqlEngine;

/// Unified engine contract implemented by MySQL (`mysql_async`),
/// ClickHouse (HTTP 8123 streaming via `reqwest`), and embedded DuckDB.
#[async_trait]
pub trait DatabaseEngine: Send + Sync {
    async fn test_connection(&self) -> AppResult<ConnectionTestResult>;
    async fn list_databases(&self) -> AppResult<Vec<DatabaseInfo>>;
    async fn list_tables(&self, database: &str) -> AppResult<Vec<TableInfo>>;
    async fn get_table_schema(&self, database: &str, table: &str) -> AppResult<TableSchema>;
    async fn fetch_schema_snapshot(
        &self,
        connection_id: &str,
        target_database: Option<&str>,
    ) -> AppResult<SchemaCacheSnapshot>;
    async fn execute_query(
        &self,
        req: &ExecuteQueryRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<QueryResult>;
    async fn browse_table_data(
        &self,
        req: &BrowseTableRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<TableBrowseResult>;
    async fn estimate_table_rows(
        &self,
        req: &EstimateTableRowsRequest,
    ) -> AppResult<TableRowCountResult>;
    async fn explain_query(
        &self,
        req: &ExplainQueryRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<ExplainResult>;
    async fn get_table_stats(&self, database: &str, table: &str) -> AppResult<TableStats>;
    async fn export_stream(
        &self,
        export_id: &str,
        source: &ExportSource,
        sink: Arc<Mutex<ExportSink>>,
        cancel_token: CancellationToken,
    ) -> AppResult<()>;
    async fn cancel_query(&self, query_id: &str) -> AppResult<()>;
    async fn disconnect(&self) -> AppResult<()>;
}
