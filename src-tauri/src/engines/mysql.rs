use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use futures_util::StreamExt;
use mysql_async::consts::{ColumnFlags, ColumnType};
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, OptsBuilder, Pool, PoolConstraints, PoolOpts, Row, SslOpts, Value};
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

use crate::engines::explain::{
    parse_mysql_explain_json, parse_mysql_explain_table, validate_explainable_sql,
};
use crate::engines::limit::resolve_limit_policy;
use crate::engines::DatabaseEngine;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::export::ExportSink;
use crate::models::{
    BrowseTableRequest, CachedColumnSnapshot, CachedDatabaseSnapshot, CachedTableSnapshot,
    ColumnMeta, ColumnSchema, ConnectionConfig, ConnectionTestResult, DatabaseInfo, EngineType,
    EstimateTableRowsRequest, ExecuteQueryRequest, ExplainQueryRequest, ExplainResult,
    ExportSource, IndexSchema, LogicalType, QueryResult, QueryResultKind, QueryStats,
    SchemaCacheSnapshot, TableBrowseResult, TableInfo, TableRowCountResult, TableSchema,
    TableStats,
};

const HARD_MAX_ROWS: usize = 50_000;
const HARD_MAX_BYTES: usize = 64 * 1024 * 1024;

pub struct MysqlEngine {
    pool: Pool,
    default_database: Option<String>,
    /// Active query_id -> MySQL server thread_id (used for zero-RTT `KILL QUERY`).
    active_threads: Arc<RwLock<HashMap<String, u32>>>,
}

struct ActiveThreadGuard {
    map: Arc<RwLock<HashMap<String, u32>>>,
    query_id: Option<String>,
}

impl ActiveThreadGuard {
    fn disarm(&mut self) {
        self.query_id = None;
    }
}

impl Drop for ActiveThreadGuard {
    fn drop(&mut self) {
        if let Some(qid) = self.query_id.take() {
            if let Ok(mut map) = self.map.try_write() {
                map.remove(&qid);
            } else {
                let map = Arc::clone(&self.map);
                tokio::spawn(async move {
                    map.write().await.remove(&qid);
                });
            }
        }
    }
}

fn map_mysql_err(err: mysql_async::Error) -> AppError {
    let msg = err.to_string();
    let code = match &err {
        mysql_async::Error::Server(srv) if srv.code == 1045 || srv.code == 1044 => {
            ErrorCode::AuthFailed
        }
        mysql_async::Error::Server(srv) if srv.code == 1317 || srv.code == 1028 => {
            ErrorCode::Cancelled
        }
        mysql_async::Error::Server(_) => ErrorCode::SqlError,
        mysql_async::Error::Io(_) => ErrorCode::ConnectionRefused,
        _ => ErrorCode::Internal,
    };
    AppError::new(code, msg)
}

fn escape_ident(name: &str) -> String {
    let cleaned = name.replace('\0', "");
    format!("`{}`", cleaned.replace('`', "``"))
}

fn classify_mysql_column(col: &mysql_async::Column) -> (String, LogicalType) {
    let flags = col.flags();
    let unsigned = flags.contains(ColumnFlags::UNSIGNED_FLAG);
    let is_binary_charset = col.character_set() == 63;

    match col.column_type() {
        ColumnType::MYSQL_TYPE_TINY => {
            if col.column_length() == 1 && !unsigned {
                ("tinyint(1)".to_string(), LogicalType::Boolean)
            } else if unsigned {
                ("tinyint unsigned".to_string(), LogicalType::Unsigned)
            } else {
                ("tinyint".to_string(), LogicalType::Integer)
            }
        }
        ColumnType::MYSQL_TYPE_SHORT => {
            if unsigned {
                ("smallint unsigned".to_string(), LogicalType::Unsigned)
            } else {
                ("smallint".to_string(), LogicalType::Integer)
            }
        }
        ColumnType::MYSQL_TYPE_INT24 => {
            if unsigned {
                ("mediumint unsigned".to_string(), LogicalType::Unsigned)
            } else {
                ("mediumint".to_string(), LogicalType::Integer)
            }
        }
        ColumnType::MYSQL_TYPE_LONG => {
            if unsigned {
                ("int unsigned".to_string(), LogicalType::Unsigned)
            } else {
                ("int".to_string(), LogicalType::Integer)
            }
        }
        ColumnType::MYSQL_TYPE_LONGLONG => {
            if unsigned {
                ("bigint unsigned".to_string(), LogicalType::Unsigned)
            } else {
                ("bigint".to_string(), LogicalType::Integer)
            }
        }
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => {
            let dec = col.decimals();
            if dec > 0 {
                (format!("decimal({}, {dec})", col.column_length()), LogicalType::Decimal)
            } else {
                ("decimal".to_string(), LogicalType::Decimal)
            }
        }
        ColumnType::MYSQL_TYPE_FLOAT => ("float".to_string(), LogicalType::Float),
        ColumnType::MYSQL_TYPE_DOUBLE => ("double".to_string(), LogicalType::Float),
        ColumnType::MYSQL_TYPE_JSON => ("json".to_string(), LogicalType::Json),
        ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE => {
            ("date".to_string(), LogicalType::Datetime)
        }
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_DATETIME2 => {
            ("datetime".to_string(), LogicalType::Datetime)
        }
        ColumnType::MYSQL_TYPE_TIMESTAMP | ColumnType::MYSQL_TYPE_TIMESTAMP2 => {
            ("timestamp".to_string(), LogicalType::Datetime)
        }
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => {
            ("time".to_string(), LogicalType::Datetime)
        }
        ColumnType::MYSQL_TYPE_YEAR => ("year".to_string(), LogicalType::Unsigned),
        ColumnType::MYSQL_TYPE_BIT => ("bit".to_string(), LogicalType::Binary),
        ColumnType::MYSQL_TYPE_TINY_BLOB
        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
        | ColumnType::MYSQL_TYPE_LONG_BLOB
        | ColumnType::MYSQL_TYPE_BLOB => {
            if is_binary_charset {
                ("blob".to_string(), LogicalType::Binary)
            } else {
                ("text".to_string(), LogicalType::String)
            }
        }
        ColumnType::MYSQL_TYPE_VAR_STRING | ColumnType::MYSQL_TYPE_VARCHAR => {
            if is_binary_charset {
                ("varbinary".to_string(), LogicalType::Binary)
            } else {
                ("varchar".to_string(), LogicalType::String)
            }
        }
        ColumnType::MYSQL_TYPE_STRING => {
            if is_binary_charset {
                ("binary".to_string(), LogicalType::Binary)
            } else {
                ("char".to_string(), LogicalType::String)
            }
        }
        ColumnType::MYSQL_TYPE_ENUM => ("enum".to_string(), LogicalType::String),
        ColumnType::MYSQL_TYPE_SET => ("set".to_string(), LogicalType::String),
        ColumnType::MYSQL_TYPE_NULL => ("null".to_string(), LogicalType::Other),
        other => (format!("{other:?}"), LogicalType::Other),
    }
}

fn format_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn value_to_option_string(val: Value, col: &ColumnMeta, col_type: ColumnType) -> Option<String> {
    match val {
        Value::NULL => None,
        Value::Bytes(bytes) => {
            if matches!(col.logical_type, LogicalType::Binary) {
                Some(format_hex(&bytes))
            } else {
                Some(String::from_utf8_lossy(&bytes).into_owned())
            }
        }
        Value::Int(i) => Some(i.to_string()),
        Value::UInt(u) => Some(u.to_string()),
        Value::Float(f) => Some(f.to_string()),
        Value::Double(d) => Some(d.to_string()),
        Value::Date(y, m, d, h, min, s, us) => {
            if matches!(col_type, ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE) {
                Some(format!("{y:04}-{m:02}-{d:02}"))
            } else if us > 0 {
                let frac = format!("{us:06}");
                let trimmed = frac.trim_end_matches('0');
                Some(format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}.{trimmed}"))
            } else {
                Some(format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}"))
            }
        }
        Value::Time(neg, d, h, min, s, us) => {
            let total_h = (d as u64) * 24 + (h as u64);
            let sign = if neg { "-" } else { "" };
            if us > 0 {
                let frac = format!("{us:06}");
                let trimmed = frac.trim_end_matches('0');
                Some(format!("{sign}{total_h:02}:{min:02}:{s:02}.{trimmed}"))
            } else {
                Some(format!("{sign}{total_h:02}:{min:02}:{s:02}"))
            }
        }
    }
}

fn row_str(row: &Row, idx: usize) -> Option<String> {
    match row.as_ref(idx)? {
        Value::NULL => None,
        Value::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::UInt(u) => Some(u.to_string()),
        Value::Float(f) => Some(f.to_string()),
        Value::Double(d) => Some(d.to_string()),
        Value::Date(y, m, d, h, min, s, _) => {
            Some(format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}"))
        }
        Value::Time(neg, d, h, min, s, _) => {
            let total_h = (*d as u64) * 24 + (*h as u64);
            Some(format!("{}{total_h:02}:{min:02}:{s:02}", if *neg { "-" } else { "" }))
        }
    }
}

impl MysqlEngine {
    pub fn new(config: ConnectionConfig, password: Option<String>) -> AppResult<Self> {
        let constraints = PoolConstraints::new(0, 4)
            .ok_or_else(|| AppError::internal("Invalid MySQL pool constraints"))?;
        let pool_opts = PoolOpts::default()
            .with_constraints(constraints)
            .with_inactive_connection_ttl(Duration::from_secs(120));

        let mut builder = OptsBuilder::default()
            .ip_or_hostname(config.host.clone())
            .tcp_port(config.port)
            .user(Some(config.username.clone()))
            .pass(password)
            .pool_opts(pool_opts)
            .conn_ttl(Some(Duration::from_secs(300)));

        if let Some(ref db) = config.default_database {
            if !db.trim().is_empty() {
                builder = builder.db_name(Some(db.clone()));
            }
        }
        if config.use_tls {
            builder = builder.ssl_opts(Some(SslOpts::default()));
        }

        let pool = Pool::new(builder);
        Ok(Self {
            pool,
            default_database: config.default_database,
            active_threads: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    async fn get_conn(&self) -> AppResult<Conn> {
        tokio::time::timeout(Duration::from_secs(10), self.pool.get_conn())
            .await
            .map_err(|_| {
                AppError::new(ErrorCode::Timeout, "Timed out connecting to MySQL server")
            })?
            .map_err(map_mysql_err)
    }

    async fn kill_thread(&self, thread_id: u32) {
        if let Ok(mut ctrl) = self.get_conn().await {
            let _ = ctrl.query_drop(format!("KILL QUERY {thread_id}")).await;
        }
    }

    /// Streams rows without rewriting SQL. Returns `(result, hit_row_cap, hit_hard_cap)`.
    /// When any mid-stream cut occurs (`hit_row_cap`, `hit_hard_cap`, `Cancelled`, or `Err`),
    /// the physical connection is destroyed rather than returned dirty to the pool.
    #[allow(clippy::too_many_arguments)]
    async fn stream_query(
        &self,
        query_id: &str,
        database: Option<&str>,
        sql: &str,
        applied_limit: Option<u32>,
        fetch_limit: Option<usize>,
        is_browse: bool,
        cancel_token: CancellationToken,
    ) -> AppResult<(QueryResult, bool, bool)> {
        let mut conn = self.get_conn().await?;
        let thread_id = conn.id();

        let target_db = database
            .filter(|s| !s.trim().is_empty())
            .or(self.default_database.as_deref());
        if let Some(db) = target_db {
            conn.query_drop(format!("USE {}", escape_ident(db)))
                .await
                .map_err(map_mysql_err)?;
        }

        let started = Instant::now();

        {
            let mut map = self.active_threads.write().await;
            map.insert(query_id.to_string(), thread_id);
        }
        let mut thread_guard = ActiveThreadGuard {
            map: Arc::clone(&self.active_threads),
            query_id: Some(query_id.to_string()),
        };

        let outcome: AppResult<(QueryResult, bool, bool)> = async {
            let mut result = tokio::select! {
                res = conn.query_iter(sql) => res.map_err(map_mysql_err)?,
                _ = cancel_token.cancelled() => {
                    return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
                }
            };

            let raw_cols: Vec<(ColumnMeta, ColumnType)> = result
                .columns_ref()
                .iter()
                .map(|c| {
                    let (raw_type, logical_type) = classify_mysql_column(c);
                    let nullable = !c.flags().contains(ColumnFlags::NOT_NULL_FLAG);
                    let meta = ColumnMeta {
                        name: c.name_str().into_owned(),
                        raw_type,
                        logical_type,
                        nullable,
                    };
                    (meta, c.column_type())
                })
                .collect();

            if raw_cols.is_empty() {
                let affected_rows = result.affected_rows();
                let _ = result.drop_result().await;
                let elapsed_ms = started.elapsed().as_millis() as u64;
                return Ok((
                    QueryResult {
                        query_id: query_id.to_string(),
                        kind: QueryResultKind::Affected,
                        columns: Vec::new(),
                        rows: Vec::new(),
                        stats: QueryStats {
                            elapsed_ms,
                            row_count: 0,
                            affected_rows: Some(affected_rows),
                            bytes_read: None,
                            rows_read: None,
                            applied_limit: None,
                            truncated: false,
                        },
                        executed_sql: sql.to_string(),
                    },
                    false,
                    false,
                ));
            }

            let columns: Vec<ColumnMeta> = raw_cols.iter().map(|(m, _)| m.clone()).collect();
            let col_types: Vec<ColumnType> = raw_cols.iter().map(|(_, t)| *t).collect();
            let mut rows: Vec<Vec<Option<String>>> = Vec::new();
            let mut approx_bytes: usize = 0;
            let mut hit_row_cap = false;
            let mut hit_hard_cap = false;

            {
                let mut stream = result
                    .stream::<Row>()
                    .await
                    .map_err(map_mysql_err)?
                    .ok_or_else(|| AppError::internal("Failed to open MySQL row stream"))?;

                loop {
                    let next_item = tokio::select! {
                        item = stream.next() => item,
                        _ = cancel_token.cancelled() => {
                            return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
                        }
                    };
                    let Some(row_res) = next_item else {
                        break;
                    };
                    let row = row_res.map_err(map_mysql_err)?;
                    if let Some(cap) = fetch_limit {
                        if rows.len() >= cap {
                            hit_row_cap = true;
                            break;
                        }
                    }
                    if rows.len() >= HARD_MAX_ROWS || approx_bytes >= HARD_MAX_BYTES {
                        hit_hard_cap = true;
                        break;
                    }
                    let mut out_row = Vec::with_capacity(columns.len());
                    for (i, col_meta) in columns.iter().enumerate() {
                        let val = row.get::<Value, _>(i).unwrap_or(Value::NULL);
                        let cell = value_to_option_string(val, col_meta, col_types[i]);
                        if let Some(ref s) = cell {
                            approx_bytes = approx_bytes.saturating_add(s.len());
                        }
                        out_row.push(cell);
                    }
                    rows.push(out_row);
                }
            }

            let elapsed_ms = started.elapsed().as_millis() as u64;
            let row_count = rows.len();
            let truncated = if is_browse {
                hit_hard_cap
            } else {
                hit_row_cap || hit_hard_cap
            };

            Ok((
                QueryResult {
                    query_id: query_id.to_string(),
                    kind: QueryResultKind::Rows,
                    columns,
                    rows,
                    stats: QueryStats {
                        elapsed_ms,
                        row_count,
                        affected_rows: None,
                        bytes_read: None,
                        rows_read: None,
                        applied_limit,
                        truncated,
                    },
                    executed_sql: sql.to_string(),
                },
                hit_row_cap,
                hit_hard_cap,
            ))
        }
        .await;

        {
            let mut map = self.active_threads.write().await;
            map.remove(query_id);
        }
        thread_guard.disarm();

        // Pool hygiene: never return a mid-stream / truncated / cancelled / errored
        // connection back into the pool where unread packets could block or corrupt later queries.
        let need_kill_and_drop = match &outcome {
            Ok((_, hit_row_cap, hit_hard_cap)) => *hit_row_cap || *hit_hard_cap,
            Err(e) => e.code == ErrorCode::Cancelled,
        };
        if need_kill_and_drop {
            self.kill_thread(thread_id).await;
            let _ = conn.disconnect().await;
        } else if outcome.is_err() {
            let _ = conn.disconnect().await;
        }

        outcome
    }
}

#[async_trait]
impl DatabaseEngine for MysqlEngine {
    async fn test_connection(&self) -> AppResult<ConnectionTestResult> {
        let start = Instant::now();
        let mut conn = self.get_conn().await?;
        let version: Option<String> = conn
            .query_first("SELECT VERSION()")
            .await
            .map_err(map_mysql_err)?;
        let latency_ms = start.elapsed().as_millis() as u64;
        let server_version = version.map(|v| format!("MySQL {v}"));
        Ok(ConnectionTestResult {
            ok: true,
            latency_ms,
            server_version: server_version.clone(),
            message: format!(
                "Connected successfully ({})",
                server_version.unwrap_or_else(|| "MySQL".to_string())
            ),
        })
    }

    async fn list_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let mut conn = self.get_conn().await?;
        let sql = "SELECT s.SCHEMA_NAME, s.DEFAULT_CHARACTER_SET_NAME, COUNT(t.TABLE_NAME) AS tbl_cnt
                   FROM information_schema.SCHEMATA s
                   LEFT JOIN information_schema.TABLES t ON t.TABLE_SCHEMA = s.SCHEMA_NAME
                   GROUP BY s.SCHEMA_NAME, s.DEFAULT_CHARACTER_SET_NAME
                   ORDER BY s.SCHEMA_NAME";
        match conn.query::<Row, _>(sql).await {
            Ok(rows) => {
                let mut out = Vec::with_capacity(rows.len());
                for row in rows {
                    let Some(name) = row_str(&row, 0) else {
                        continue;
                    };
                    let charset = row_str(&row, 1);
                    let table_count = row_str(&row, 2).and_then(|s| s.parse::<u32>().ok());
                    out.push(DatabaseInfo {
                        name,
                        charset,
                        table_count,
                    });
                }
                Ok(out)
            }
            Err(_) => {
                let names: Vec<String> = conn
                    .query("SHOW DATABASES")
                    .await
                    .map_err(map_mysql_err)?;
                Ok(names
                    .into_iter()
                    .map(|name| DatabaseInfo {
                        name,
                        charset: None,
                        table_count: None,
                    })
                    .collect())
            }
        }
    }

    async fn list_tables(&self, database: &str) -> AppResult<Vec<TableInfo>> {
        let mut conn = self.get_conn().await?;
        let rows: Vec<Row> = conn
            .exec(
                "SELECT TABLE_NAME, TABLE_TYPE, ENGINE, TABLE_ROWS, TABLE_COMMENT
                 FROM information_schema.TABLES
                 WHERE TABLE_SCHEMA = ?
                 ORDER BY TABLE_NAME",
                (database,),
            )
            .await
            .map_err(map_mysql_err)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(name) = row_str(&row, 0) else {
                continue;
            };
            out.push(TableInfo {
                name,
                table_type: row_str(&row, 1).unwrap_or_else(|| "BASE TABLE".to_string()),
                engine: row_str(&row, 2),
                approx_rows: row_str(&row, 3),
                comment: row_str(&row, 4).filter(|c| !c.is_empty()),
            });
        }
        Ok(out)
    }

    async fn get_table_schema(&self, database: &str, table: &str) -> AppResult<TableSchema> {
        let mut conn = self.get_conn().await?;

        // Table meta (parameterized)
        let meta_row: Option<Row> = conn
            .exec_first(
                "SELECT ENGINE, TABLE_COLLATION, TABLE_COMMENT
                 FROM information_schema.TABLES
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
                 LIMIT 1",
                (database, table),
            )
            .await
            .map_err(map_mysql_err)?;
        let engine = meta_row
            .as_ref()
            .and_then(|r| row_str(r, 0))
            .unwrap_or_else(|| "InnoDB".to_string());
        let charset_or_collation = meta_row.as_ref().and_then(|r| row_str(r, 1));
        let comment = meta_row
            .as_ref()
            .and_then(|r| row_str(r, 2))
            .filter(|c| !c.is_empty());

        // Columns (parameterized)
        let col_rows: Vec<Row> = conn
            .exec(
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY, COLUMN_DEFAULT, EXTRA, COLUMN_COMMENT
                 FROM information_schema.COLUMNS
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
                 ORDER BY ORDINAL_POSITION",
                (database, table),
            )
            .await
            .map_err(map_mysql_err)?;
        let mut columns = Vec::with_capacity(col_rows.len());
        let mut primary_cols = Vec::new();
        for row in col_rows {
            let name = row_str(&row, 0).unwrap_or_default();
            let key_role = row_str(&row, 3).filter(|k| !k.is_empty());
            if key_role.as_deref() == Some("PRI") {
                primary_cols.push(name.clone());
            }
            columns.push(ColumnSchema {
                name,
                raw_type: row_str(&row, 1).unwrap_or_default(),
                nullable: row_str(&row, 2).as_deref() == Some("YES"),
                key_role,
                default_value: row_str(&row, 4),
                extra: row_str(&row, 5).filter(|e| !e.is_empty()),
                comment: row_str(&row, 6).filter(|c| !c.is_empty()),
            });
        }

        // Indexes (parameterized)
        let idx_rows: Vec<Row> = conn
            .exec(
                "SELECT INDEX_NAME, COLUMN_NAME, INDEX_TYPE, NON_UNIQUE, INDEX_COMMENT
                 FROM information_schema.STATISTICS
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
                 ORDER BY INDEX_NAME, SEQ_IN_INDEX",
                (database, table),
            )
            .await
            .map_err(map_mysql_err)?;
        let mut idx_map: Vec<(String, Vec<String>, String, bool, Option<String>)> = Vec::new();
        for row in idx_rows {
            let idx_name = row_str(&row, 0).unwrap_or_default();
            let col_name = row_str(&row, 1).unwrap_or_default();
            let idx_type = row_str(&row, 2).unwrap_or_else(|| "BTREE".to_string());
            let unique = row_str(&row, 3).as_deref() == Some("0");
            let idx_comment = row_str(&row, 4).filter(|c| !c.is_empty());
            if let Some(entry) = idx_map.iter_mut().find(|e| e.0 == idx_name) {
                entry.1.push(col_name);
            } else {
                idx_map.push((idx_name, vec![col_name], idx_type, unique, idx_comment));
            }
        }
        let indexes = idx_map
            .into_iter()
            .map(|(name, cols, index_type, unique, comment)| IndexSchema {
                name,
                columns: cols.join(", "),
                index_type,
                unique,
                comment,
            })
            .collect();

        // Exact DDL via SHOW CREATE TABLE
        let ddl_sql = format!("SHOW CREATE TABLE {}.{}", escape_ident(database), escape_ident(table));
        let ddl_row: Option<Row> = conn.query_first(ddl_sql).await.map_err(map_mysql_err)?;
        let ddl = ddl_row
            .as_ref()
            .and_then(|r| row_str(r, 1))
            .unwrap_or_default();

        Ok(TableSchema {
            database: database.to_string(),
            table: table.to_string(),
            engine,
            charset_or_collation,
            partition_by: None,
            order_by: None,
            primary_key: if primary_cols.is_empty() {
                None
            } else {
                Some(primary_cols.join(", "))
            },
            comment,
            columns,
            indexes,
            ddl,
        })
    }

    async fn fetch_schema_snapshot(
        &self,
        connection_id: &str,
        target_database: Option<&str>,
    ) -> AppResult<SchemaCacheSnapshot> {
        let mut conn = self.get_conn().await?;
        let rows: Vec<Row> = match target_database.map(str::trim).filter(|s| !s.is_empty()) {
            Some(db) => conn
                .exec(
                    "SELECT c.TABLE_SCHEMA, c.TABLE_NAME, t.TABLE_COMMENT, c.COLUMN_NAME, c.COLUMN_TYPE, c.COLUMN_COMMENT
                     FROM information_schema.COLUMNS c
                     LEFT JOIN information_schema.TABLES t
                       ON t.TABLE_SCHEMA = c.TABLE_SCHEMA AND t.TABLE_NAME = c.TABLE_NAME
                     WHERE c.TABLE_SCHEMA = ?
                     ORDER BY c.TABLE_SCHEMA, c.TABLE_NAME, c.ORDINAL_POSITION
                     LIMIT 50000",
                    (db,),
                )
                .await
                .map_err(map_mysql_err)?,
            None => conn
                .query(
                    "SELECT c.TABLE_SCHEMA, c.TABLE_NAME, t.TABLE_COMMENT, c.COLUMN_NAME, c.COLUMN_TYPE, c.COLUMN_COMMENT
                     FROM information_schema.COLUMNS c
                     LEFT JOIN information_schema.TABLES t
                       ON t.TABLE_SCHEMA = c.TABLE_SCHEMA AND t.TABLE_NAME = c.TABLE_NAME
                     WHERE c.TABLE_SCHEMA NOT IN ('information_schema','mysql','performance_schema','sys')
                     ORDER BY c.TABLE_SCHEMA, c.TABLE_NAME, c.ORDINAL_POSITION
                     LIMIT 50000",
                )
                .await
                .map_err(map_mysql_err)?,
        };

        let mut db_map: BTreeMap<String, BTreeMap<String, (Option<String>, Vec<CachedColumnSnapshot>)>> =
            BTreeMap::new();
        for row in rows {
            let Some(db_name) = row_str(&row, 0) else {
                continue;
            };
            let Some(tb_name) = row_str(&row, 1) else {
                continue;
            };
            let tb_comment = row_str(&row, 2).filter(|s| !s.is_empty());
            let Some(col_name) = row_str(&row, 3) else {
                continue;
            };
            let col_type = row_str(&row, 4).unwrap_or_default();
            let col_comment = row_str(&row, 5).filter(|s| !s.is_empty());

            let tables = db_map.entry(db_name).or_default();
            let entry = tables.entry(tb_name).or_insert((tb_comment, Vec::new()));
            entry.1.push(CachedColumnSnapshot {
                name: col_name,
                raw_type: col_type,
                comment: col_comment,
            });
        }

        let databases = db_map
            .into_iter()
            .map(|(name, tables)| CachedDatabaseSnapshot {
                name,
                tables: tables
                    .into_iter()
                    .map(|(tname, (comment, columns))| CachedTableSnapshot {
                        name: tname,
                        comment,
                        columns,
                    })
                    .collect(),
            })
            .collect();

        Ok(SchemaCacheSnapshot {
            connection_id: connection_id.to_string(),
            updated_at: Utc::now().timestamp_millis(),
            databases,
        })
    }

    async fn execute_query(
        &self,
        req: &ExecuteQueryRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<QueryResult> {
        let policy = resolve_limit_policy(&req.sql, req.limit);
        let (result, _, _) = self
            .stream_query(
                &req.query_id,
                req.database.as_deref(),
                &policy.sql,
                policy.applied_limit,
                policy.fetch_limit,
                false,
                cancel_token,
            )
            .await?;
        Ok(result)
    }

    async fn browse_table_data(
        &self,
        req: &BrowseTableRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<TableBrowseResult> {
        let page = req.page.max(1);
        let page_size = req.page_size.clamp(1, 2000);
        let offset = u64::from(page - 1) * u64::from(page_size);
        let probe_limit = u64::from(page_size) + 1;

        let order_clause = if let Some(ref col) = req.sort_column.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let mut meta_conn = self.get_conn().await?;
            let exists: Option<i64> = meta_conn
                .exec_first(
                    "SELECT 1 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND COLUMN_NAME = ? LIMIT 1",
                    (&req.database, &req.table, *col),
                )
                .await
                .map_err(map_mysql_err)?;
            if exists.is_none() {
                return Err(AppError::new(
                    ErrorCode::SqlError,
                    format!("Column '{col}' does not exist in table '{}'.'{}'", req.database, req.table),
                ));
            }
            let dir = req.sort_dir.map(|d| d.as_sql()).unwrap_or("ASC");
            format!(" ORDER BY {} {dir}", escape_ident(col))
        } else {
            String::new()
        };

        let sql = format!(
            "SELECT * FROM {}.{}{order_clause} LIMIT {probe_limit} OFFSET {offset}",
            escape_ident(&req.database),
            escape_ident(&req.table),
        );

        let (result, has_next_page, _) = self
            .stream_query(
                &req.query_id,
                Some(&req.database),
                &sql,
                None,
                Some(page_size as usize),
                true,
                cancel_token,
            )
            .await?;

        Ok(TableBrowseResult {
            result,
            page,
            page_size,
            has_next_page,
            sort_column: req.sort_column.clone().filter(|s| !s.trim().is_empty()),
            sort_dir: req.sort_dir,
        })
    }

    async fn estimate_table_rows(
        &self,
        req: &EstimateTableRowsRequest,
    ) -> AppResult<TableRowCountResult> {
        let started = Instant::now();
        let mut conn = self.get_conn().await?;
        if !req.exact {
            let est: Option<Row> = conn
                .exec_first(
                    "SELECT TABLE_ROWS FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? LIMIT 1",
                    (&req.database, &req.table),
                )
                .await
                .map_err(map_mysql_err)?;
            if let Some(count) = est.as_ref().and_then(|r| row_str(r, 0)) {
                return Ok(TableRowCountResult {
                    count,
                    exact: false,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                });
            }
        }

        let sql = format!(
            "SELECT COUNT(*) FROM {}.{}",
            escape_ident(&req.database),
            escape_ident(&req.table),
        );
        let row: Option<Row> = conn.query_first(sql).await.map_err(map_mysql_err)?;
        let count = row
            .as_ref()
            .and_then(|r| row_str(r, 0))
            .unwrap_or_else(|| "0".to_string());
        Ok(TableRowCountResult {
            count,
            exact: true,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn explain_query(
        &self,
        req: &ExplainQueryRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<ExplainResult> {
        let clean_sql = validate_explainable_sql(&req.sql)?;
        let started = Instant::now();
        let json_sql = format!("EXPLAIN FORMAT=JSON {clean_sql}");

        match self
            .stream_query(
                &req.query_id,
                req.database.as_deref(),
                &json_sql,
                None,
                Some(10),
                false,
                cancel_token.clone(),
            )
            .await
        {
            Ok((res, _, _)) => {
                let raw_json = res
                    .rows
                    .first()
                    .and_then(|r| r.first())
                    .and_then(|c| c.clone())
                    .unwrap_or_default();
                let (mysql_steps, warnings, positives) = parse_mysql_explain_json(&raw_json)?;
                return Ok(ExplainResult {
                    query_id: req.query_id.clone(),
                    engine: EngineType::Mysql,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    format: "mysql_json".to_string(),
                    warnings,
                    positives,
                    mysql_steps,
                    clickhouse_estimate: None,
                    plan_text: None,
                    raw_text: raw_json,
                    executed_sql: json_sql,
                });
            }
            Err(err) if err.code == ErrorCode::Cancelled => return Err(err),
            Err(err) if err.code != ErrorCode::SqlError => return Err(err),
            Err(_) => {
                // Fallback to classic EXPLAIN for older MySQL versions / unsupported statements.
            }
        }

        let fallback_sql = format!("EXPLAIN {clean_sql}");
        let (res, _, _) = self
            .stream_query(
                &req.query_id,
                req.database.as_deref(),
                &fallback_sql,
                None,
                Some(200),
                false,
                cancel_token,
            )
            .await?;
        let (mysql_steps, warnings, positives) = parse_mysql_explain_table(&res.columns, &res.rows);
        let mut raw_lines = Vec::with_capacity(res.rows.len() + 1);
        raw_lines.push(
            res.columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join("\t"),
        );
        for row in &res.rows {
            raw_lines.push(
                row.iter()
                    .map(|c| c.as_deref().unwrap_or("NULL"))
                    .collect::<Vec<_>>()
                    .join("\t"),
            );
        }

        Ok(ExplainResult {
            query_id: req.query_id.clone(),
            engine: EngineType::Mysql,
            elapsed_ms: started.elapsed().as_millis() as u64,
            format: "mysql_table".to_string(),
            warnings,
            positives,
            mysql_steps,
            clickhouse_estimate: None,
            plan_text: None,
            raw_text: raw_lines.join("\n"),
            executed_sql: fallback_sql,
        })
    }

    async fn get_table_stats(&self, database: &str, table: &str) -> AppResult<TableStats> {
        let started = Instant::now();
        let mut conn = self.get_conn().await?;
        let row: Option<Row> = conn
            .exec_first(
                "SELECT ENGINE, TABLE_ROWS, DATA_LENGTH, INDEX_LENGTH, TABLE_COLLATION, TABLE_COMMENT
                 FROM information_schema.TABLES
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
                 LIMIT 1",
                (database, table),
            )
            .await
            .map_err(map_mysql_err)?;

        let Some(r) = row else {
            return Err(AppError::new(
                ErrorCode::NotFound,
                format!("Table '{database}'.'{table}' not found"),
            ));
        };

        let table_engine = row_str(&r, 0);
        let approx_rows = row_str(&r, 1).and_then(|s| s.parse::<u64>().ok());
        let data_bytes = row_str(&r, 2).and_then(|s| s.parse::<u64>().ok());
        let index_bytes = row_str(&r, 3).and_then(|s| s.parse::<u64>().ok());
        let total_bytes = match (data_bytes, index_bytes) {
            (Some(d), Some(i)) => Some(d.saturating_add(i)),
            (Some(d), None) => Some(d),
            (None, Some(i)) => Some(i),
            (None, None) => None,
        };
        let charset_or_collation = row_str(&r, 4);
        let comment = row_str(&r, 5).filter(|s| !s.is_empty());

        Ok(TableStats {
            engine: EngineType::Mysql,
            database: database.to_string(),
            table: table.to_string(),
            table_engine,
            approx_rows,
            exact_rows: None,
            data_bytes,
            index_bytes,
            total_bytes,
            compressed_bytes: None,
            uncompressed_bytes: None,
            compression_ratio: None,
            active_parts: None,
            charset_or_collation,
            partition_by: None,
            order_by: None,
            comment,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn export_stream(
        &self,
        export_id: &str,
        source: &ExportSource,
        sink: Arc<std::sync::Mutex<ExportSink>>,
        cancel_token: CancellationToken,
    ) -> AppResult<()> {
        let (target_db, sql) = match source {
            ExportSource::Sql { database, sql } => (
                database
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| self.default_database.clone()),
                sql.clone(),
            ),
            ExportSource::TableBrowse {
                database,
                table,
                sort_column,
                sort_dir,
            } => {
                let order_clause = if let Some(col) = sort_column
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let mut meta_conn = self.get_conn().await?;
                    let exists: Option<i64> = meta_conn
                        .exec_first(
                            "SELECT 1 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND COLUMN_NAME = ? LIMIT 1",
                            (database, table, col),
                        )
                        .await
                        .map_err(map_mysql_err)?;
                    if exists.is_none() {
                        return Err(AppError::new(
                            ErrorCode::SqlError,
                            format!("Column '{col}' does not exist in table '{database}'.'{table}'"),
                        ));
                    }
                    let dir = sort_dir.map(|d| d.as_sql()).unwrap_or("ASC");
                    format!(" ORDER BY {} {dir}", escape_ident(col))
                } else {
                    String::new()
                };
                (
                    Some(database.clone()),
                    format!(
                        "SELECT * FROM {}.{}{order_clause}",
                        escape_ident(database),
                        escape_ident(table),
                    ),
                )
            }
        };

        let mut conn = self.get_conn().await?;
        let thread_id = conn.id();
        if let Some(ref db) = target_db {
            conn.query_drop(format!("USE {}", escape_ident(db)))
                .await
                .map_err(map_mysql_err)?;
        }

        {
            let mut map = self.active_threads.write().await;
            map.insert(export_id.to_string(), thread_id);
        }
        let mut thread_guard = ActiveThreadGuard {
            map: Arc::clone(&self.active_threads),
            query_id: Some(export_id.to_string()),
        };

        let outcome: AppResult<()> = async {
            let mut result = tokio::select! {
                res = conn.query_iter(&sql) => res.map_err(map_mysql_err)?,
                _ = cancel_token.cancelled() => {
                    return Err(AppError::new(ErrorCode::Cancelled, "Export cancelled"));
                }
            };

            let raw_cols: Vec<(ColumnMeta, ColumnType)> = result
                .columns_ref()
                .iter()
                .map(|c| {
                    let (raw_type, logical_type) = classify_mysql_column(c);
                    let nullable = !c.flags().contains(ColumnFlags::NOT_NULL_FLAG);
                    (
                        ColumnMeta {
                            name: c.name_str().into_owned(),
                            raw_type,
                            logical_type,
                            nullable,
                        },
                        c.column_type(),
                    )
                })
                .collect();

            if raw_cols.is_empty() {
                let _ = result.drop_result().await;
                return Err(AppError::new(
                    ErrorCode::SqlError,
                    "Export query returned no result columns",
                ));
            }

            let columns: Vec<ColumnMeta> = raw_cols.iter().map(|(m, _)| m.clone()).collect();
            let col_types: Vec<ColumnType> = raw_cols.iter().map(|(_, t)| *t).collect();
            {
                let mut guard = sink
                    .lock()
                    .map_err(|_| AppError::internal("Export sink mutex poisoned"))?;
                guard.on_columns(&columns)?;
            }

            let mut stream = result
                .stream::<Row>()
                .await
                .map_err(map_mysql_err)?
                .ok_or_else(|| AppError::internal("Failed to open MySQL export row stream"))?;

            let mut out_row: Vec<Option<String>> = Vec::with_capacity(columns.len());
            loop {
                let next_item = tokio::select! {
                    item = stream.next() => item,
                    _ = cancel_token.cancelled() => {
                        return Err(AppError::new(ErrorCode::Cancelled, "Export cancelled"));
                    }
                };
                let Some(row_res) = next_item else {
                    break;
                };
                let row = row_res.map_err(map_mysql_err)?;
                out_row.clear();
                for (i, col_meta) in columns.iter().enumerate() {
                    let val = row.get::<Value, _>(i).unwrap_or(Value::NULL);
                    out_row.push(value_to_option_string(val, col_meta, col_types[i]));
                }
                let mut guard = sink
                    .lock()
                    .map_err(|_| AppError::internal("Export sink mutex poisoned"))?;
                guard.on_row(&out_row)?;
            }
            Ok(())
        }
        .await;

        {
            let mut map = self.active_threads.write().await;
            map.remove(export_id);
        }
        thread_guard.disarm();

        if outcome.is_err() {
            self.kill_thread(thread_id).await;
            let _ = conn.disconnect().await;
        }
        outcome
    }

    async fn cancel_query(&self, query_id: &str) -> AppResult<()> {
        let thread_id = {
            let map = self.active_threads.read().await;
            map.get(query_id).copied()
        };
        if let Some(tid) = thread_id {
            self.kill_thread(tid).await;
        }
        Ok(())
    }

    async fn disconnect(&self) -> AppResult<()> {
        self.pool
            .clone()
            .disconnect()
            .await
            .map_err(map_mysql_err)
    }
}
