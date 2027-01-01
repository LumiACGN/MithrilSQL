use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio_util::sync::CancellationToken;

use crate::engines::limit::apply_default_limit;
use crate::engines::DatabaseEngine;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{
    CachedColumnSnapshot, CachedDatabaseSnapshot, CachedTableSnapshot, ColumnMeta, ColumnSchema,
    ConnectionConfig, ConnectionTestResult, DatabaseInfo, ExecuteQueryRequest, IndexSchema,
    LogicalType, QueryResult, QueryResultKind, QueryStats, SchemaCacheSnapshot, TableInfo,
    TableSchema,
};

pub struct ClickHouseEngine {
    client: Client,
    base_url: String,
    username: String,
    password: String,
    default_database: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ClickHouseSummary {
    read_rows: Option<String>,
    read_bytes: Option<String>,
    written_rows: Option<String>,
}

const HARD_MAX_ROWS: usize = 50_000;
const HARD_MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 32 * 1024 * 1024;

fn escape_ch_str(s: &str) -> String {
    s.replace('\0', "")
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn escape_ident(name: &str) -> String {
    let cleaned = name.replace('\0', "");
    format!("`{}`", cleaned.replace('`', "``"))
}

fn is_valid_query_id(qid: &str) -> bool {
    !qid.is_empty()
        && qid.len() <= 128
        && qid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn unwrap_wrapper<'a>(raw: &'a str, wrapper: &str) -> Option<&'a str> {
    let trimmed = raw.trim();
    if trimmed.len() > wrapper.len() + 2
        && trimmed.starts_with(wrapper)
        && trimmed.as_bytes().get(wrapper.len()) == Some(&b'(')
        && trimmed.ends_with(')')
    {
        Some(&trimmed[wrapper.len() + 1..trimmed.len() - 1])
    } else {
        None
    }
}

fn classify_clickhouse_type(raw_type: &str) -> (LogicalType, bool) {
    let mut nullable = false;
    let mut current = raw_type.trim();
    loop {
        if let Some(inner) = unwrap_wrapper(current, "Nullable") {
            nullable = true;
            current = inner.trim();
        } else if let Some(inner) = unwrap_wrapper(current, "LowCardinality") {
            current = inner.trim();
        } else {
            break;
        }
    }

    let lower = current.to_ascii_lowercase();
    let logical = if lower.starts_with("uint") {
        LogicalType::Unsigned
    } else if lower.starts_with("int") {
        LogicalType::Integer
    } else if lower.starts_with("decimal") {
        LogicalType::Decimal
    } else if lower.starts_with("float") {
        LogicalType::Float
    } else if lower == "bool" || lower == "boolean" {
        LogicalType::Boolean
    } else if lower.starts_with("date") {
        LogicalType::Datetime
    } else if lower.starts_with("array(") {
        LogicalType::Array
    } else if lower.starts_with("tuple(") {
        LogicalType::Tuple
    } else if lower.starts_with("map(") || lower.starts_with("json") || lower.starts_with("object(") {
        LogicalType::Json
    } else if lower.starts_with("string")
        || lower.starts_with("fixedstring")
        || lower.starts_with("enum")
        || lower.starts_with("uuid")
        || lower.starts_with("ipv4")
        || lower.starts_with("ipv6")
    {
        LogicalType::String
    } else {
        LogicalType::Other
    };

    (logical, nullable)
}

fn raw_value_to_option_string(raw: &RawValue) -> Option<String> {
    let s = raw.get().trim();
    if s == "null" {
        return None;
    }
    if s.starts_with('"') && s.ends_with('"') {
        if let Ok(decoded) = serde_json::from_str::<String>(s) {
            return Some(decoded);
        }
    }
    Some(s.to_string())
}

fn parse_summary_header(headers: &HeaderMap) -> (Option<u64>, Option<u64>, Option<u64>) {
    let Some(val) = headers
        .get("x-clickhouse-summary")
        .and_then(|v| v.to_str().ok())
    else {
        return (None, None, None);
    };
    let Ok(summary) = serde_json::from_str::<ClickHouseSummary>(val) else {
        return (None, None, None);
    };
    let rows_read = summary.read_rows.and_then(|s| s.parse::<u64>().ok());
    let bytes_read = summary.read_bytes.and_then(|s| s.parse::<u64>().ok());
    let written = summary.written_rows.and_then(|s| s.parse::<u64>().ok());
    (rows_read, bytes_read, written)
}

impl ClickHouseEngine {
    pub fn new(config: ConnectionConfig, password: Option<String>) -> AppResult<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| {
                AppError::new(ErrorCode::Internal, "Failed to initialize HTTP client")
                    .with_detail(e.to_string())
            })?;
        let scheme = if config.use_tls { "https" } else { "http" };
        let base_url = format!("{scheme}://{}:{}/", config.host, config.port);
        Ok(Self {
            client,
            base_url,
            username: config.username,
            password: password.unwrap_or_default(),
            default_database: config.default_database,
        })
    }

    fn build_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Ok(u) = HeaderValue::from_str(&self.username) {
            headers.insert("X-ClickHouse-User", u);
        }
        if !self.password.is_empty() {
            if let Ok(p) = HeaderValue::from_str(&self.password) {
                headers.insert("X-ClickHouse-Key", p);
            }
        }
        headers
    }

    async fn send_post(
        &self,
        sql: &str,
        database: Option<&str>,
        query_id: Option<&str>,
        timeout: Option<Duration>,
    ) -> AppResult<reqwest::Response> {
        let mut params: Vec<(&str, &str)> = vec![
            ("default_format", "JSONCompactEachRowWithNamesAndTypes"),
            ("output_format_json_quote_64bit_integers", "1"),
            ("enable_http_compression", "1"),
        ];
        let target_db = database
            .filter(|s| !s.trim().is_empty())
            .or(self.default_database.as_deref());
        if let Some(db) = target_db {
            params.push(("database", db));
        }
        if let Some(qid) = query_id {
            params.push(("query_id", qid));
        }

        let mut req = self
            .client
            .post(&self.base_url)
            .headers(self.build_headers())
            .query(&params)
            .body(sql.to_string());
        if let Some(t) = timeout {
            req = req.timeout(t);
        }

        let resp = req.send().await.map_err(|e| {
            let code = if e.is_timeout() {
                ErrorCode::Timeout
            } else if e.is_connect() {
                ErrorCode::ConnectionRefused
            } else {
                ErrorCode::Internal
            };
            AppError::new(code, format!("ClickHouse HTTP error: {e}"))
        })?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let code = match status {
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ErrorCode::AuthFailed,
                StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT => ErrorCode::Timeout,
                _ => ErrorCode::SqlError,
            };
            let clean_msg = body.trim();
            return Err(AppError::new(
                code,
                if clean_msg.is_empty() {
                    format!("ClickHouse returned HTTP {status}")
                } else {
                    clean_msg.to_string()
                },
            ));
        }
        Ok(resp)
    }

    async fn query_compact_all(
        &self,
        sql: &str,
        database: Option<&str>,
    ) -> AppResult<(Vec<ColumnMeta>, Vec<Vec<Option<String>>>)> {
        let resp = self
            .send_post(sql, database, None, Some(Duration::from_secs(15)))
            .await?;
        let text = resp.text().await.map_err(|e| {
            AppError::new(ErrorCode::Internal, format!("Failed reading ClickHouse body: {e}"))
        })?;
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let Some(names_line) = lines.next() else {
            return Ok((Vec::new(), Vec::new()));
        };
        let Some(types_line) = lines.next() else {
            return Ok((Vec::new(), Vec::new()));
        };
        let names: Vec<String> = serde_json::from_str(names_line)
            .map_err(|e| AppError::internal(format!("ClickHouse column names parse error: {e}")))?;
        let types: Vec<String> = serde_json::from_str(types_line)
            .map_err(|e| AppError::internal(format!("ClickHouse column types parse error: {e}")))?;

        let columns: Vec<ColumnMeta> = names
            .into_iter()
            .zip(types.into_iter())
            .map(|(name, raw_type)| {
                let (logical_type, nullable) = classify_clickhouse_type(&raw_type);
                ColumnMeta {
                    name,
                    raw_type,
                    logical_type,
                    nullable,
                }
            })
            .collect();

        let mut rows = Vec::new();
        for line in lines {
            let raw_cells: Vec<&RawValue> = serde_json::from_str(line)
                .map_err(|e| AppError::internal(format!("ClickHouse row parse error: {e}")))?;
            rows.push(raw_cells.into_iter().map(raw_value_to_option_string).collect());
        }
        Ok((columns, rows))
    }
}

#[async_trait]
impl DatabaseEngine for ClickHouseEngine {
    async fn test_connection(&self) -> AppResult<ConnectionTestResult> {
        let start = Instant::now();
        let (_, rows) = self.query_compact_all("SELECT version()", None).await?;
        let latency_ms = start.elapsed().as_millis() as u64;
        let version = rows
            .first()
            .and_then(|r| r.first())
            .and_then(|v| v.clone())
            .map(|v| format!("ClickHouse {v}"));
        Ok(ConnectionTestResult {
            ok: true,
            latency_ms,
            server_version: version.clone(),
            message: format!(
                "Connected successfully ({})",
                version.unwrap_or_else(|| "ClickHouse".to_string())
            ),
        })
    }

    async fn list_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let sql = "SELECT d.name, countIf(t.name != '') AS table_count
                   FROM system.databases AS d
                   LEFT JOIN system.tables AS t ON t.database = d.name
                   GROUP BY d.name
                   ORDER BY d.name";
        match self.query_compact_all(sql, None).await {
            Ok((_, rows)) => Ok(rows
                .into_iter()
                .filter_map(|r| {
                    let name = r.first()?.clone()?;
                    let table_count = r.get(1).and_then(|v| v.as_deref()).and_then(|s| s.parse().ok());
                    Some(DatabaseInfo {
                        name,
                        charset: None,
                        table_count,
                    })
                })
                .collect()),
            Err(_) => {
                let (_, rows) = self.query_compact_all("SHOW DATABASES", None).await?;
                Ok(rows
                    .into_iter()
                    .filter_map(|r| {
                        let name = r.first()?.clone()?;
                        Some(DatabaseInfo {
                            name,
                            charset: None,
                            table_count: None,
                        })
                    })
                    .collect())
            }
        }
    }

    async fn list_tables(&self, database: &str) -> AppResult<Vec<TableInfo>> {
        let db_esc = escape_ch_str(database);
        let sql = format!(
            "SELECT name, engine, toString(total_rows) AS approx_rows, comment
             FROM system.tables
             WHERE database = '{db_esc}'
             ORDER BY name"
        );
        let (_, rows) = self.query_compact_all(&sql, None).await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                let name = r.first()?.clone()?;
                let engine = r.get(1).and_then(|v| v.clone());
                let table_type = match engine.as_deref() {
                    Some("View") | Some("MaterializedView") | Some("LiveView") => {
                        "VIEW".to_string()
                    }
                    _ => "BASE TABLE".to_string(),
                };
                Some(TableInfo {
                    name,
                    table_type,
                    engine,
                    approx_rows: r.get(2).and_then(|v| v.clone()),
                    comment: r.get(3).and_then(|v| v.clone()).filter(|c| !c.is_empty()),
                })
            })
            .collect())
    }

    async fn get_table_schema(&self, database: &str, table: &str) -> AppResult<TableSchema> {
        let db_esc = escape_ch_str(database);
        let tb_esc = escape_ch_str(table);

        let meta_sql = format!(
            "SELECT engine, partition_key, sorting_key, primary_key, comment, create_table_query
             FROM system.tables
             WHERE database = '{db_esc}' AND name = '{tb_esc}'
             LIMIT 1"
        );
        let (_, meta_rows) = self.query_compact_all(&meta_sql, None).await?;
        let meta = meta_rows.first();
        let engine = meta
            .and_then(|r| r.first())
            .and_then(|v| v.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let partition_by = meta
            .and_then(|r| r.get(1))
            .and_then(|v| v.clone())
            .filter(|s| !s.is_empty());
        let order_by = meta
            .and_then(|r| r.get(2))
            .and_then(|v| v.clone())
            .filter(|s| !s.is_empty());
        let primary_key = meta
            .and_then(|r| r.get(3))
            .and_then(|v| v.clone())
            .filter(|s| !s.is_empty());
        let comment = meta
            .and_then(|r| r.get(4))
            .and_then(|v| v.clone())
            .filter(|s| !s.is_empty());
        let mut ddl = meta
            .and_then(|r| r.get(5))
            .and_then(|v| v.clone())
            .unwrap_or_default();

        if ddl.trim().is_empty() {
            let show_sql = format!("SHOW CREATE TABLE {}.{}", escape_ident(database), escape_ident(table));
            if let Ok((_, ddl_rows)) = self.query_compact_all(&show_sql, None).await {
                if let Some(stmt) = ddl_rows.first().and_then(|r| r.first()).and_then(|v| v.clone()) {
                    ddl = stmt;
                }
            }
        }

        let cols_sql = format!(
            "SELECT name, type, default_kind, default_expression, comment,
                    is_in_partition_key, is_in_sorting_key, is_in_primary_key
             FROM system.columns
             WHERE database = '{db_esc}' AND table = '{tb_esc}'
             ORDER BY position"
        );
        let (_, col_rows) = self.query_compact_all(&cols_sql, None).await?;
        let columns: Vec<ColumnSchema> = col_rows
            .into_iter()
            .filter_map(|r| {
                let name = r.first()?.clone()?;
                let raw_type = r.get(1).and_then(|v| v.clone()).unwrap_or_default();
                let (_, nullable) = classify_clickhouse_type(&raw_type);
                let default_kind = r.get(2).and_then(|v| v.as_deref()).unwrap_or("");
                let default_expr = r.get(3).and_then(|v| v.clone()).filter(|s| !s.is_empty());
                let default_value = default_expr.map(|expr| {
                    if !default_kind.is_empty() {
                        format!("{default_kind} {expr}")
                    } else {
                        expr
                    }
                });
                let is_part = r.get(5).and_then(|v| v.as_deref()) == Some("1");
                let is_sort = r.get(6).and_then(|v| v.as_deref()) == Some("1");
                let is_pri = r.get(7).and_then(|v| v.as_deref()) == Some("1");
                let key_role = if is_part {
                    Some("PART".to_string())
                } else if is_sort {
                    Some("SORT".to_string())
                } else if is_pri {
                    Some("PRI".to_string())
                } else {
                    None
                };

                Some(ColumnSchema {
                    name,
                    raw_type,
                    nullable,
                    key_role,
                    default_value,
                    extra: None,
                    comment: r.get(4).and_then(|v| v.clone()).filter(|c| !c.is_empty()),
                })
            })
            .collect();

        let mut indexes = Vec::new();
        if let Some(ref p) = partition_by {
            indexes.push(IndexSchema {
                name: "PARTITION BY".to_string(),
                columns: p.clone(),
                index_type: "MergeTree Partition".to_string(),
                unique: false,
                comment: None,
            });
        }
        if let Some(ref o) = order_by {
            indexes.push(IndexSchema {
                name: "ORDER BY".to_string(),
                columns: o.clone(),
                index_type: "Sorting Key".to_string(),
                unique: false,
                comment: None,
            });
        }
        if let Some(ref pk) = primary_key {
            indexes.push(IndexSchema {
                name: "PRIMARY KEY".to_string(),
                columns: pk.clone(),
                index_type: "Sparse Primary Index".to_string(),
                unique: false,
                comment: None,
            });
        }

        // Best-effort data skipping indexes
        let skip_sql = format!(
            "SELECT name, expr, type_full, granularity
             FROM system.data_skipping_indices
             WHERE database = '{db_esc}' AND table = '{tb_esc}'"
        );
        if let Ok((_, skip_rows)) = self.query_compact_all(&skip_sql, None).await {
            for r in skip_rows {
                if let Some(name) = r.first().and_then(|v| v.clone()) {
                    let expr = r.get(1).and_then(|v| v.clone()).unwrap_or_default();
                    let kind = r.get(2).and_then(|v| v.clone()).unwrap_or_default();
                    let gran = r.get(3).and_then(|v| v.clone()).unwrap_or_default();
                    indexes.push(IndexSchema {
                        name,
                        columns: expr,
                        index_type: kind,
                        unique: false,
                        comment: if gran.is_empty() {
                            None
                        } else {
                            Some(format!("granularity = {gran}"))
                        },
                    });
                }
            }
        }

        Ok(TableSchema {
            database: database.to_string(),
            table: table.to_string(),
            engine,
            charset_or_collation: None,
            partition_by,
            order_by,
            primary_key,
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
        let where_clause = match target_database.map(str::trim).filter(|s| !s.is_empty()) {
            Some(db) => format!("database = '{}'", escape_ch_str(db)),
            None => "database NOT IN ('system','INFORMATION_SCHEMA','information_schema')".to_string(),
        };
        let sql = format!(
            "SELECT database, table, name, type, comment
             FROM system.columns
             WHERE {where_clause}
             ORDER BY database, table, position
             LIMIT 50000"
        );
        let (_, rows) = self.query_compact_all(&sql, None).await?;

        let mut db_map: BTreeMap<String, BTreeMap<String, Vec<CachedColumnSnapshot>>> =
            BTreeMap::new();
        for row in rows {
            let Some(db_name) = row.first().and_then(|v| v.clone()) else {
                continue;
            };
            let Some(tb_name) = row.get(1).and_then(|v| v.clone()) else {
                continue;
            };
            let Some(col_name) = row.get(2).and_then(|v| v.clone()) else {
                continue;
            };
            let col_type = row.get(3).and_then(|v| v.clone()).unwrap_or_default();
            let col_comment = row.get(4).and_then(|v| v.clone()).filter(|s| !s.is_empty());

            db_map
                .entry(db_name)
                .or_default()
                .entry(tb_name)
                .or_default()
                .push(CachedColumnSnapshot {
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
                    .map(|(tname, columns)| CachedTableSnapshot {
                        name: tname,
                        comment: None,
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
        let transformed = apply_default_limit(&req.sql, req.limit);
        let started = Instant::now();

        let resp = tokio::select! {
            r = self.send_post(&transformed.sql, req.database.as_deref(), Some(&req.query_id), None) => r?,
            _ = cancel_token.cancelled() => {
                return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
            }
        };

        let (rows_read, bytes_read, written_rows) = parse_summary_header(resp.headers());
        let mut byte_stream = resp.bytes_stream();
        let mut line_buf: Vec<u8> = Vec::with_capacity(4096);

        let mut names: Option<Vec<String>> = None;
        let mut columns: Option<Vec<ColumnMeta>> = None;
        let mut rows: Vec<Vec<Option<String>>> = Vec::new();
        let mut approx_bytes: usize = 0;
        let mut truncated = false;

        let process_line = |line: &[u8],
                            names: &mut Option<Vec<String>>,
                            columns: &mut Option<Vec<ColumnMeta>>,
                            rows: &mut Vec<Vec<Option<String>>>,
                            approx_bytes: &mut usize,
                            truncated: &mut bool|
         -> AppResult<bool> {
            let trimmed = match std::str::from_utf8(line) {
                Ok(s) => s.trim(),
                Err(e) => {
                    return Err(AppError::internal(format!("Invalid UTF-8 in ClickHouse row: {e}")))
                }
            };
            if trimmed.is_empty() {
                return Ok(false);
            }
            if names.is_none() {
                let parsed: Vec<String> = serde_json::from_str(trimmed)
                    .map_err(|e| AppError::internal(format!("ClickHouse header parse error: {e}")))?;
                *names = Some(parsed);
                return Ok(false);
            }
            if columns.is_none() {
                let raw_types: Vec<String> = serde_json::from_str(trimmed)
                    .map_err(|e| AppError::internal(format!("ClickHouse types parse error: {e}")))?;
                let col_names = names.take().unwrap_or_default();
                let meta: Vec<ColumnMeta> = col_names
                    .into_iter()
                    .zip(raw_types.into_iter())
                    .map(|(name, raw_type)| {
                        let (logical_type, nullable) = classify_clickhouse_type(&raw_type);
                        ColumnMeta {
                            name,
                            raw_type,
                            logical_type,
                            nullable,
                        }
                    })
                    .collect();
                *names = Some(Vec::new()); // mark header complete
                *columns = Some(meta);
                return Ok(false);
            }
            if let Some(cap) = transformed.fetch_limit {
                if rows.len() >= cap {
                    *truncated = true;
                    return Ok(true);
                }
            }
            if rows.len() >= HARD_MAX_ROWS || *approx_bytes >= HARD_MAX_BYTES {
                *truncated = true;
                return Ok(true);
            }
            let raw_cells: Vec<&RawValue> = serde_json::from_str(trimmed)
                .map_err(|e| AppError::internal(format!("ClickHouse row parse error: {e}")))?;
            let out_row: Vec<Option<String>> = raw_cells
                .into_iter()
                .map(|raw| {
                    let cell = raw_value_to_option_string(raw);
                    if let Some(ref s) = cell {
                        *approx_bytes = approx_bytes.saturating_add(s.len());
                    }
                    cell
                })
                .collect();
            rows.push(out_row);
            Ok(false)
        };

        loop {
            let chunk_opt = tokio::select! {
                c = byte_stream.next() => c,
                _ = cancel_token.cancelled() => {
                    return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
                }
            };
            let Some(chunk_res) = chunk_opt else {
                break;
            };
            let chunk = chunk_res.map_err(|e| {
                AppError::new(ErrorCode::Internal, format!("ClickHouse stream error: {e}"))
            })?;
            if line_buf.len().saturating_add(chunk.len()) > MAX_LINE_BYTES {
                return Err(AppError::new(
                    ErrorCode::Internal,
                    format!(
                        "ClickHouse response row exceeded safety limit ({} MiB)",
                        MAX_LINE_BYTES / (1024 * 1024)
                    ),
                ));
            }
            line_buf.extend_from_slice(&chunk);

            while let Some(pos) = line_buf.iter().position(|&b| b == b'\n') {
                let line = line_buf[..pos].to_vec();
                line_buf.drain(..=pos);
                let stop = process_line(
                    &line,
                    &mut names,
                    &mut columns,
                    &mut rows,
                    &mut approx_bytes,
                    &mut truncated,
                )?;
                if stop {
                    let elapsed_ms = started.elapsed().as_millis() as u64;
                    let row_count = rows.len();
                    return Ok(QueryResult {
                        query_id: req.query_id.clone(),
                        kind: QueryResultKind::Rows,
                        columns: columns.unwrap_or_default(),
                        rows,
                        stats: QueryStats {
                            elapsed_ms,
                            row_count,
                            affected_rows: None,
                            bytes_read,
                            rows_read,
                            applied_limit: transformed.applied_limit,
                            truncated: true,
                        },
                        executed_sql: transformed.sql.clone(),
                    });
                }
            }
        }

        // Flush remaining trailing line without newline
        if !line_buf.is_empty() {
            let _ = process_line(
                &line_buf,
                &mut names,
                &mut columns,
                &mut rows,
                &mut approx_bytes,
                &mut truncated,
            )?;
        }

        let elapsed_ms = started.elapsed().as_millis() as u64;
        let final_columns = columns.unwrap_or_default();

        if final_columns.is_empty() {
            return Ok(QueryResult {
                query_id: req.query_id.clone(),
                kind: QueryResultKind::Affected,
                columns: Vec::new(),
                rows: Vec::new(),
                stats: QueryStats {
                    elapsed_ms,
                    row_count: 0,
                    affected_rows: written_rows,
                    bytes_read,
                    rows_read,
                    applied_limit: None,
                    truncated: false,
                },
                executed_sql: transformed.sql.clone(),
            });
        }

        let row_count = rows.len();
        Ok(QueryResult {
            query_id: req.query_id.clone(),
            kind: QueryResultKind::Rows,
            columns: final_columns,
            rows,
            stats: QueryStats {
                elapsed_ms,
                row_count,
                affected_rows: None,
                bytes_read,
                rows_read,
                applied_limit: transformed.applied_limit,
                truncated,
            },
            executed_sql: transformed.sql.clone(),
        })
    }

    async fn cancel_query(&self, query_id: &str) -> AppResult<()> {
        if !is_valid_query_id(query_id) {
            return Ok(());
        }
        let escaped = escape_ch_str(query_id);
        let sql = format!("KILL QUERY WHERE query_id = '{escaped}' ASYNC");
        let _ = self
            .send_post(&sql, None, None, Some(Duration::from_secs(5)))
            .await;
        Ok(())
    }

    async fn disconnect(&self) -> AppResult<()> {
        Ok(())
    }
}
