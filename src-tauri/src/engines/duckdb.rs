use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta};
use duckdb::arrow::datatypes::{DataType, TimeUnit as ArrowTimeUnit};
use duckdb::types::{TimeUnit as DuckTimeUnit, Value, ValueRef};
use duckdb::{AccessMode, Config, Connection, Error as DuckError, InterruptHandle};
use serde_json::{Map as JsonMap, Value as JsonValue};
use tokio_util::sync::CancellationToken;

use crate::engines::explain::validate_explainable_sql;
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
use crate::tunnel::ssh::expand_tilde;

const MAX_RESULT_ROWS: usize = 50_000;
const MAX_RESULT_BYTES: usize = 64 * 1024 * 1024;

pub struct DuckDbEngine {
    config: ConnectionConfig,
    temp_dir: PathBuf,
    conn: Arc<Mutex<Option<Connection>>>,
    interrupts: Arc<Mutex<HashMap<String, Arc<InterruptHandle>>>>,
}

struct InterruptGuard {
    map: Arc<Mutex<HashMap<String, Arc<InterruptHandle>>>>,
    query_id: String,
}

impl Drop for InterruptGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.map.lock() {
            map.remove(&self.query_id);
        }
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn quote_literal(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn is_in_memory_target(host: &str) -> bool {
    let trimmed = host.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case(":memory:")
}

fn resolve_db_path(host: &str) -> PathBuf {
    expand_tilde(host.trim())
}

fn map_duck_err(err: DuckError, cancelled: bool) -> AppError {
    if cancelled {
        return AppError::new(ErrorCode::Cancelled, "Query cancelled");
    }
    let msg = err.to_string();
    let lower = msg.to_ascii_lowercase();
    if lower.contains("interrupt") {
        AppError::new(ErrorCode::Cancelled, "Query interrupted").with_detail(msg)
    } else if lower.contains("could not set lock") || lower.contains("lock conflict") {
        AppError::new(ErrorCode::ConnectionRefused, "DuckDB file is locked by another process")
            .with_detail(msg)
    } else {
        AppError::new(ErrorCode::SqlError, msg)
    }
}

fn arrow_type_to_display(dt: &DataType) -> String {
    match dt {
        DataType::Null => "NULL".to_string(),
        DataType::Boolean => "BOOLEAN".to_string(),
        DataType::Int8 => "TINYINT".to_string(),
        DataType::Int16 => "SMALLINT".to_string(),
        DataType::Int32 => "INTEGER".to_string(),
        DataType::Int64 => "BIGINT".to_string(),
        DataType::UInt8 => "UTINYINT".to_string(),
        DataType::UInt16 => "USMALLINT".to_string(),
        DataType::UInt32 => "UINTEGER".to_string(),
        DataType::UInt64 => "UBIGINT".to_string(),
        DataType::Float16 | DataType::Float32 => "FLOAT".to_string(),
        DataType::Float64 => "DOUBLE".to_string(),
        DataType::Decimal128(p, s) | DataType::Decimal256(p, s) => format!("DECIMAL({p},{s})"),
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "VARCHAR".to_string(),
        DataType::Binary
        | DataType::LargeBinary
        | DataType::BinaryView
        | DataType::FixedSizeBinary(_) => "BLOB".to_string(),
        DataType::Date32 | DataType::Date64 => "DATE".to_string(),
        DataType::Time32(_) | DataType::Time64(_) => "TIME".to_string(),
        DataType::Timestamp(ArrowTimeUnit::Second, tz) => {
            if tz.is_some() { "TIMESTAMPTZ".to_string() } else { "TIMESTAMP_S".to_string() }
        }
        DataType::Timestamp(ArrowTimeUnit::Millisecond, tz) => {
            if tz.is_some() { "TIMESTAMPTZ".to_string() } else { "TIMESTAMP_MS".to_string() }
        }
        DataType::Timestamp(ArrowTimeUnit::Microsecond, tz) => {
            if tz.is_some() { "TIMESTAMPTZ".to_string() } else { "TIMESTAMP".to_string() }
        }
        DataType::Timestamp(ArrowTimeUnit::Nanosecond, tz) => {
            if tz.is_some() { "TIMESTAMPTZ".to_string() } else { "TIMESTAMP_NS".to_string() }
        }
        DataType::Duration(_) | DataType::Interval(_) => "INTERVAL".to_string(),
        DataType::List(f) | DataType::LargeList(f) | DataType::FixedSizeList(f, _) => {
            format!("{}[]", arrow_type_to_display(f.data_type()))
        }
        DataType::Struct(fields) => {
            let inner = fields
                .iter()
                .map(|f| format!("{} {}", f.name(), arrow_type_to_display(f.data_type())))
                .collect::<Vec<_>>()
                .join(", ");
            format!("STRUCT({inner})")
        }
        DataType::Map(entry, _) => match entry.data_type() {
            DataType::Struct(fields) if fields.len() == 2 => format!(
                "MAP({}, {})",
                arrow_type_to_display(fields[0].data_type()),
                arrow_type_to_display(fields[1].data_type())
            ),
            _ => "MAP".to_string(),
        },
        DataType::Dictionary(_, val) => format!("ENUM({})", arrow_type_to_display(val)),
        DataType::Union(_, _) => "UNION".to_string(),
        other => other.to_string(),
    }
}

fn classify_arrow_type(dt: &DataType) -> LogicalType {
    match dt {
        DataType::Int8 | DataType::Int16 | DataType::Int32 | DataType::Int64 => {
            LogicalType::Integer
        }
        DataType::UInt8 | DataType::UInt16 | DataType::UInt32 | DataType::UInt64 => {
            LogicalType::Unsigned
        }
        DataType::Decimal128(_, _) | DataType::Decimal256(_, _) => LogicalType::Decimal,
        DataType::Float16 | DataType::Float32 | DataType::Float64 => LogicalType::Float,
        DataType::Boolean => LogicalType::Boolean,
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => LogicalType::String,
        DataType::Date32
        | DataType::Date64
        | DataType::Time32(_)
        | DataType::Time64(_)
        | DataType::Timestamp(_, _)
        | DataType::Duration(_)
        | DataType::Interval(_) => LogicalType::Datetime,
        DataType::List(_) | DataType::LargeList(_) | DataType::FixedSizeList(_, _) => {
            LogicalType::Array
        }
        DataType::Struct(_) | DataType::Map(_, _) | DataType::Union(_, _) => LogicalType::Tuple,
        DataType::Binary
        | DataType::LargeBinary
        | DataType::BinaryView
        | DataType::FixedSizeBinary(_) => LogicalType::Binary,
        _ => LogicalType::Other,
    }
}

fn format_date32(days: i32) -> String {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    epoch
        .checked_add_signed(TimeDelta::days(i64::from(days)))
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| days.to_string())
}

fn format_time64(unit: DuckTimeUnit, val: i64) -> String {
    let total_nanos = match unit {
        DuckTimeUnit::Second => val.saturating_mul(1_000_000_000),
        DuckTimeUnit::Millisecond => val.saturating_mul(1_000_000),
        DuckTimeUnit::Microsecond => val.saturating_mul(1_000),
        DuckTimeUnit::Nanosecond => val,
    };
    let secs = total_nanos.div_euclid(1_000_000_000);
    let nanos = total_nanos.rem_euclid(1_000_000_000) as u32;
    let Ok(secs_u32) = u32::try_from(secs.rem_euclid(86_400)) else {
        return val.to_string();
    };
    match NaiveTime::from_num_seconds_from_midnight_opt(secs_u32, nanos) {
        Some(t) if nanos == 0 => t.format("%H:%M:%S").to_string(),
        Some(t) => t.format("%H:%M:%S%.f").to_string(),
        None => val.to_string(),
    }
}

fn format_timestamp(unit: DuckTimeUnit, val: i64) -> String {
    let dt = match unit {
        DuckTimeUnit::Second => DateTime::from_timestamp(val, 0),
        DuckTimeUnit::Millisecond => DateTime::from_timestamp_millis(val),
        DuckTimeUnit::Microsecond => DateTime::from_timestamp_micros(val),
        DuckTimeUnit::Nanosecond => Some(DateTime::from_timestamp_nanos(val)),
    };
    match dt {
        Some(ts) => {
            if ts.timestamp_subsec_nanos() == 0 {
                ts.format("%Y-%m-%d %H:%M:%S").to_string()
            } else {
                ts.format("%Y-%m-%d %H:%M:%S%.f").to_string()
            }
        }
        None => val.to_string(),
    }
}

fn format_interval(months: i32, days: i32, nanos: i64) -> String {
    let mut parts = Vec::new();
    if months != 0 {
        parts.push(format!("{months} months"));
    }
    if days != 0 {
        parts.push(format!("{days} days"));
    }
    if nanos != 0 || parts.is_empty() {
        let secs = nanos / 1_000_000_000;
        let rem = (nanos % 1_000_000_000).abs();
        if rem == 0 {
            parts.push(format!("{secs}s"));
        } else {
            parts.push(format!("{secs}.{rem:09}s"));
        }
    }
    parts.join(" ")
}

fn format_hex_blob(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode_upper(bytes))
}

fn duck_value_to_json(v: &Value) -> JsonValue {
    match v {
        Value::Null => JsonValue::Null,
        Value::Boolean(b) => JsonValue::Bool(*b),
        Value::TinyInt(n) => JsonValue::from(*n),
        Value::SmallInt(n) => JsonValue::from(*n),
        Value::Int(n) => JsonValue::from(*n),
        // Preserve 64-bit / 128-bit integers as JSON strings to prevent JS precision loss.
        Value::BigInt(n) => JsonValue::String(n.to_string()),
        Value::HugeInt(n) => JsonValue::String(n.to_string()),
        Value::UHugeInt(n) => JsonValue::String(n.to_string()),
        Value::UTinyInt(n) => JsonValue::from(*n),
        Value::USmallInt(n) => JsonValue::from(*n),
        Value::UInt(n) => JsonValue::from(*n),
        Value::UBigInt(n) => JsonValue::String(n.to_string()),
        Value::Float(f) => serde_json::Number::from_f64(f64::from(*f))
            .map(JsonValue::Number)
            .unwrap_or_else(|| JsonValue::String(f.to_string())),
        Value::Double(f) => serde_json::Number::from_f64(*f)
            .map(JsonValue::Number)
            .unwrap_or_else(|| JsonValue::String(f.to_string())),
        Value::Decimal(d) => JsonValue::String(d.to_string()),
        Value::Timestamp(unit, n) => JsonValue::String(format_timestamp(*unit, *n)),
        Value::Text(s) => JsonValue::String(s.clone()),
        Value::Blob(b) | Value::Geometry(b) => JsonValue::String(format_hex_blob(b)),
        Value::Date32(d) => JsonValue::String(format_date32(*d)),
        Value::Time64(unit, n) => JsonValue::String(format_time64(*unit, *n)),
        Value::Interval { months, days, nanos } => {
            JsonValue::String(format_interval(*months, *days, *nanos))
        }
        Value::Enum(s) => JsonValue::String(s.clone()),
        Value::List(items) | Value::Array(items) => {
            JsonValue::Array(items.iter().map(duck_value_to_json).collect())
        }
        Value::Struct(map) => {
            let mut obj = JsonMap::new();
            for (k, val) in map.iter() {
                obj.insert(k.clone(), duck_value_to_json(val));
            }
            JsonValue::Object(obj)
        }
        Value::Map(map) => {
            let mut obj = JsonMap::new();
            for (k, val) in map.iter() {
                let key = match duck_value_to_json(k) {
                    JsonValue::String(s) => s,
                    other => other.to_string(),
                };
                obj.insert(key, duck_value_to_json(val));
            }
            JsonValue::Object(obj)
        }
        Value::Union(inner) => duck_value_to_json(inner),
        other => JsonValue::String(format!("{other:?}")),
    }
}

fn format_value_ref(v: ValueRef<'_>) -> Option<String> {
    match v {
        ValueRef::Null => None,
        ValueRef::Boolean(b) => Some(if b { "true" } else { "false" }.to_string()),
        ValueRef::TinyInt(n) => Some(n.to_string()),
        ValueRef::SmallInt(n) => Some(n.to_string()),
        ValueRef::Int(n) => Some(n.to_string()),
        ValueRef::BigInt(n) => Some(n.to_string()),
        ValueRef::HugeInt(n) => Some(n.to_string()),
        ValueRef::UHugeInt(n) => Some(n.to_string()),
        ValueRef::UTinyInt(n) => Some(n.to_string()),
        ValueRef::USmallInt(n) => Some(n.to_string()),
        ValueRef::UInt(n) => Some(n.to_string()),
        ValueRef::UBigInt(n) => Some(n.to_string()),
        ValueRef::Float(f) => Some(f.to_string()),
        ValueRef::Double(f) => Some(f.to_string()),
        ValueRef::Decimal(d) => Some(d.to_string()),
        ValueRef::Timestamp(unit, n) => Some(format_timestamp(unit, n)),
        ValueRef::Text(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        ValueRef::Blob(bytes) | ValueRef::Geometry(bytes) => Some(format_hex_blob(bytes)),
        ValueRef::Date32(d) => Some(format_date32(d)),
        ValueRef::Time64(unit, n) => Some(format_time64(unit, n)),
        ValueRef::Interval { months, days, nanos } => Some(format_interval(months, days, nanos)),
        complex => {
            let owned = complex.to_owned();
            Some(match duck_value_to_json(&owned) {
                JsonValue::String(s) => s,
                JsonValue::Null => "NULL".to_string(),
                other => other.to_string(),
            })
        }
    }
}

fn build_duckdb_config(temp_dir: &Path, read_only: bool) -> AppResult<Config> {
    let max_threads = std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(2, 4))
        .unwrap_or(2);
    let mut cfg = Config::default()
        .with("memory_limit", "512MB")
        .map_err(|e| map_duck_err(e, false))?
        .with("threads", max_threads.to_string())
        .map_err(|e| map_duck_err(e, false))?
        .with("autoinstall_known_extensions", "false")
        .map_err(|e| map_duck_err(e, false))?
        .with("autoload_known_extensions", "false")
        .map_err(|e| map_duck_err(e, false))?;

    if read_only {
        cfg = cfg
            .access_mode(AccessMode::ReadOnly)
            .map_err(|e| map_duck_err(e, false))?;
    } else {
        let _ = std::fs::create_dir_all(temp_dir);
        cfg = cfg
            .with("temp_directory", temp_dir.to_string_lossy())
            .map_err(|e| map_duck_err(e, false))?;
    }
    Ok(cfg)
}

fn open_connection(config: &ConnectionConfig, temp_dir: &Path) -> AppResult<Connection> {
    if is_in_memory_target(&config.host) {
        let flags = build_duckdb_config(temp_dir, false)?;
        return Connection::open_in_memory_with_flags(flags).map_err(|e| map_duck_err(e, false));
    }

    let path = resolve_db_path(&config.host);
    if !path.is_absolute() {
        return Err(AppError::new(
            ErrorCode::FsError,
            "DuckDB 文件路径必须为绝对路径，请通过文件选择器选择或使用 :memory:",
        ));
    }
    if config.read_only_guard && !path.exists() {
        return Err(AppError::new(
            ErrorCode::NotFound,
            "只读模式下目标 DuckDB 文件不存在，不会自动创建新文件",
        ));
    }

    let flags = build_duckdb_config(temp_dir, config.read_only_guard)?;
    Connection::open_with_flags(&path, flags).map_err(|e| map_duck_err(e, false))
}

fn ensure_conn<'a>(
    guard: &'a mut Option<Connection>,
    config: &ConnectionConfig,
    temp_dir: &Path,
) -> AppResult<&'a Connection> {
    if guard.is_none() {
        *guard = Some(open_connection(config, temp_dir)?);
    }
    guard
        .as_ref()
        .ok_or_else(|| AppError::internal("DuckDB connection unavailable"))
}

fn synthesize_ddl(database: &str, table: &str, cols: &[ColumnSchema]) -> String {
    let body = cols
        .iter()
        .map(|c| {
            let mut line = format!("  {} {}", quote_ident(&c.name), c.raw_type);
            if !c.nullable {
                line.push_str(" NOT NULL");
            }
            if let Some(ref def) = c.default_value {
                if !def.is_empty() {
                    line.push_str(&format!(" DEFAULT {def}"));
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join(",\n");
    format!(
        "CREATE TABLE {}.{} (\n{body}\n);",
        quote_ident(database),
        quote_ident(table)
    )
}

impl DuckDbEngine {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        let default_tmp = std::env::temp_dir().join("mithrilsql_duckdb_tmp");
        Self::new_with_temp_dir(config, default_tmp)
    }

    pub fn new_with_temp_dir(config: ConnectionConfig, temp_dir: PathBuf) -> AppResult<Self> {
        Ok(Self {
            config,
            temp_dir,
            conn: Arc::new(Mutex::new(None)),
            interrupts: Arc::new(Mutex::new(HashMap::new())),
        })
    }
}

#[async_trait]
impl DatabaseEngine for DuckDbEngine {
    async fn test_connection(&self) -> AppResult<ConnectionTestResult> {
        let cfg = self.config.clone();
        let temp_dir = self.temp_dir.clone();
        let conn_arc = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;
            let ver: String = conn
                .query_row("SELECT version()", [], |r| r.get(0))
                .map_err(|e| map_duck_err(e, false))?;
            let label = format!("DuckDB {ver}");
            let mode = if is_in_memory_target(&cfg.host) {
                ":memory:"
            } else if cfg.read_only_guard {
                "Read-Only"
            } else {
                "Read-Write"
            };
            Ok(ConnectionTestResult {
                ok: true,
                latency_ms: started.elapsed().as_millis() as u64,
                server_version: Some(label.clone()),
                message: format!("已连接 {label} ({mode})"),
            })
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn list_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let cfg = self.config.clone();
        let temp_dir = self.temp_dir.clone();
        let conn_arc = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;
            let sql = r#"
                SELECT
                    s.schema_name,
                    COUNT(t.table_name)::BIGINT AS table_count
                FROM information_schema.schemata s
                LEFT JOIN information_schema.tables t
                    ON t.table_catalog = s.catalog_name AND t.table_schema = s.schema_name
                WHERE s.catalog_name = current_catalog()
                  AND s.schema_name NOT IN ('information_schema', 'pg_catalog')
                GROUP BY s.schema_name
                ORDER BY CASE WHEN s.schema_name = 'main' THEN 0 ELSE 1 END, s.schema_name
            "#;
            let mut stmt = conn.prepare(sql).map_err(|e| map_duck_err(e, false))?;
            let rows = stmt
                .query_map([], |r| {
                    let name: String = r.get(0)?;
                    let cnt: i64 = r.get(1)?;
                    Ok(DatabaseInfo {
                        name,
                        charset: None,
                        table_count: Some(cnt.max(0) as u32),
                    })
                })
                .map_err(|e| map_duck_err(e, false))?;
            let mut out = Vec::new();
            for item in rows {
                out.push(item.map_err(|e| map_duck_err(e, false))?);
            }
            if out.is_empty() {
                out.push(DatabaseInfo {
                    name: "main".to_string(),
                    charset: None,
                    table_count: Some(0),
                });
            }
            Ok(out)
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn list_tables(&self, database: &str) -> AppResult<Vec<TableInfo>> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let schema = if database.trim().is_empty() {
            "main".to_string()
        } else {
            database.trim().to_string()
        };
        let temp_dir = self.temp_dir.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;
            let sql = r#"
                SELECT
                    t.table_name,
                    t.table_type,
                    dt.estimated_size,
                    COALESCE(dt.comment, dv.comment) AS comment
                FROM information_schema.tables t
                LEFT JOIN duckdb_tables() dt
                    ON dt.database_name = current_catalog()
                   AND dt.schema_name = t.table_schema
                   AND dt.table_name = t.table_name
                LEFT JOIN duckdb_views() dv
                    ON dv.database_name = current_catalog()
                   AND dv.schema_name = t.table_schema
                   AND dv.view_name = t.table_name
                WHERE t.table_catalog = current_catalog()
                  AND t.table_schema = ?1
                ORDER BY t.table_name
            "#;
            let mut stmt = conn.prepare(sql).map_err(|e| map_duck_err(e, false))?;
            let rows = stmt
                .query_map([&schema], |r| {
                    let name: String = r.get(0)?;
                    let raw_type: String = r.get(1)?;
                    let est_rows: Option<i64> = r.get(2)?;
                    let comment: Option<String> = r.get(3)?;
                    let table_type = if raw_type.eq_ignore_ascii_case("VIEW") {
                        "VIEW".to_string()
                    } else {
                        "BASE TABLE".to_string()
                    };
                    Ok(TableInfo {
                        name,
                        table_type,
                        engine: Some("DuckDB".to_string()),
                        approx_rows: est_rows.map(|v| v.to_string()),
                        comment: comment.filter(|s| !s.is_empty()),
                    })
                })
                .map_err(|e| map_duck_err(e, false))?;
            let mut out = Vec::new();
            for item in rows {
                out.push(item.map_err(|e| map_duck_err(e, false))?);
            }
            Ok(out)
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn get_table_schema(&self, database: &str, table: &str) -> AppResult<TableSchema> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let schema = if database.trim().is_empty() {
            "main".to_string()
        } else {
            database.trim().to_string()
        };
        let table_name = table.trim().to_string();
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            // 1. Primary / Unique constraints
            let mut pk_cols: Vec<String> = Vec::new();
            let mut uni_cols: Vec<String> = Vec::new();
            let mut pk_expr: Option<String> = None;
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT constraint_type, constraint_column_names, constraint_text \
                         FROM duckdb_constraints() \
                         WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2",
                    )
                    .map_err(|e| map_duck_err(e, false))?;
                let mut rows = stmt
                    .query([&schema, &table_name])
                    .map_err(|e| map_duck_err(e, false))?;
                while let Some(row) = rows.next().map_err(|e| map_duck_err(e, false))? {
                    let ctype: String = row.get(0).unwrap_or_default();
                    let col_val = row
                        .get_ref(1)
                        .ok()
                        .map(|v| v.to_owned())
                        .unwrap_or(Value::Null);
                    let cols_vec: Vec<String> = match col_val {
                        Value::List(items) | Value::Array(items) => items
                            .into_iter()
                            .filter_map(|it| match it {
                                Value::Text(s) => Some(s),
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    if ctype.eq_ignore_ascii_case("PRIMARY KEY") {
                        if !cols_vec.is_empty() {
                            pk_expr = Some(cols_vec.join(", "));
                        }
                        pk_cols.extend(cols_vec);
                    } else if ctype.eq_ignore_ascii_case("UNIQUE") {
                        uni_cols.extend(cols_vec);
                    }
                }
            }

            // 2. Columns
            let mut columns: Vec<ColumnSchema> = Vec::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT column_name, data_type, is_nullable, column_default, comment \
                         FROM duckdb_columns() \
                         WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2 \
                         ORDER BY column_index",
                    )
                    .map_err(|e| map_duck_err(e, false))?;
                let mut rows = stmt
                    .query([&schema, &table_name])
                    .map_err(|e| map_duck_err(e, false))?;
                while let Some(row) = rows.next().map_err(|e| map_duck_err(e, false))? {
                    let name: String = row.get(0).map_err(|e| map_duck_err(e, false))?;
                    let raw_type: String = row.get(1).unwrap_or_else(|_| "ANY".to_string());
                    let nullable: bool = row.get(2).unwrap_or(true);
                    let default_value: Option<String> = row.get(3).ok().flatten();
                    let comment: Option<String> = row.get(4).ok().flatten();
                    let key_role = if pk_cols.iter().any(|p| p == &name) {
                        Some("PRI".to_string())
                    } else if uni_cols.iter().any(|u| u == &name) {
                        Some("UNI".to_string())
                    } else {
                        None
                    };
                    columns.push(ColumnSchema {
                        name,
                        raw_type,
                        nullable,
                        key_role,
                        default_value,
                        extra: None,
                        comment: comment.filter(|s| !s.is_empty()),
                    });
                }
            }

            // 3. Indexes
            let mut indexes: Vec<IndexSchema> = Vec::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT index_name, expressions, is_unique, sql \
                         FROM duckdb_indexes() \
                         WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2 \
                         ORDER BY index_name",
                    )
                    .map_err(|e| map_duck_err(e, false))?;
                let mut rows = stmt
                    .query([&schema, &table_name])
                    .map_err(|e| map_duck_err(e, false))?;
                while let Some(row) = rows.next().map_err(|e| map_duck_err(e, false))? {
                    let name: String = row.get(0).unwrap_or_default();
                    let exprs: String = row
                        .get_ref(1)
                        .ok()
                        .and_then(format_value_ref)
                        .unwrap_or_default();
                    let unique: bool = row.get(2).unwrap_or(false);
                    let sql: Option<String> = row.get(3).ok().flatten();
                    indexes.push(IndexSchema {
                        name,
                        columns: exprs,
                        index_type: "ART".to_string(),
                        unique,
                        comment: sql.filter(|s| !s.is_empty()),
                    });
                }
            }

            // 4. Table comment & original DDL
            let table_meta: Option<(Option<String>, Option<String>)> = conn
                .query_row(
                    "SELECT sql, comment FROM duckdb_tables() \
                     WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2",
                    [&schema, &table_name],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            let view_meta: Option<(Option<String>, Option<String>)> = if table_meta.is_none() {
                conn.query_row(
                    "SELECT sql, comment FROM duckdb_views() \
                     WHERE database_name = current_catalog() AND schema_name = ?1 AND view_name = ?2",
                    [&schema, &table_name],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok()
            } else {
                None
            };

            let (raw_ddl, comment) = table_meta
                .or(view_meta)
                .unwrap_or((None, None));
            let ddl = raw_ddl
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| synthesize_ddl(&schema, &table_name, &columns));

            Ok(TableSchema {
                database: schema,
                table: table_name,
                engine: "DuckDB".to_string(),
                charset_or_collation: None,
                partition_by: None,
                order_by: None,
                primary_key: pk_expr,
                comment: comment.filter(|s| !s.is_empty()),
                columns,
                indexes,
                ddl,
            })
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn fetch_schema_snapshot(
        &self,
        connection_id: &str,
        target_database: Option<&str>,
    ) -> AppResult<SchemaCacheSnapshot> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let conn_id = connection_id.to_string();
        let target_db = target_database
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            let mut db_map: std::collections::BTreeMap<
                String,
                std::collections::BTreeMap<String, Vec<CachedColumnSnapshot>>,
            > = std::collections::BTreeMap::new();

            let mut stmt = if target_db.is_some() {
                conn.prepare(
                    "SELECT schema_name, table_name, column_name, data_type, comment \
                     FROM duckdb_columns() \
                     WHERE database_name = current_catalog() AND schema_name = ?1 \
                     ORDER BY schema_name, table_name, column_index",
                )
                .map_err(|e| map_duck_err(e, false))?
            } else {
                conn.prepare(
                    "SELECT schema_name, table_name, column_name, data_type, comment \
                     FROM duckdb_columns() \
                     WHERE database_name = current_catalog() \
                       AND schema_name NOT IN ('information_schema', 'pg_catalog') \
                     ORDER BY schema_name, table_name, column_index",
                )
                .map_err(|e| map_duck_err(e, false))?
            };

            let mut collect = |rows: &mut duckdb::Rows<'_>| -> AppResult<()> {
                while let Some(row) = rows.next().map_err(|e| map_duck_err(e, false))? {
                    let db: String = row.get(0).map_err(|e| map_duck_err(e, false))?;
                    let tb: String = row.get(1).map_err(|e| map_duck_err(e, false))?;
                    let col: String = row.get(2).map_err(|e| map_duck_err(e, false))?;
                    let raw_type: String = row.get(3).unwrap_or_else(|_| "ANY".to_string());
                    let comment: Option<String> = row.get(4).ok().flatten();
                    db_map
                        .entry(db)
                        .or_default()
                        .entry(tb)
                        .or_default()
                        .push(CachedColumnSnapshot {
                            name: col,
                            raw_type,
                            comment: comment.filter(|s| !s.is_empty()),
                        });
                }
                Ok(())
            };

            if let Some(ref db_filter) = target_db {
                let mut rows = stmt
                    .query([db_filter])
                    .map_err(|e| map_duck_err(e, false))?;
                collect(&mut rows)?;
            } else {
                let mut rows = stmt.query([]).map_err(|e| map_duck_err(e, false))?;
                collect(&mut rows)?;
            }

            let databases = db_map
                .into_iter()
                .map(|(name, tables)| CachedDatabaseSnapshot {
                    name,
                    tables: tables
                        .into_iter()
                        .map(|(tb_name, columns)| CachedTableSnapshot {
                            name: tb_name,
                            comment: None,
                            columns,
                        })
                        .collect(),
                })
                .collect();

            Ok(SchemaCacheSnapshot {
                connection_id: conn_id,
                updated_at: chrono::Utc::now().timestamp_millis(),
                databases,
            })
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn execute_query(
        &self,
        req: &ExecuteQueryRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<QueryResult> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let interrupts_arc = Arc::clone(&self.interrupts);
        let query_id = req.query_id.clone();
        let database = req
            .database
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let policy = resolve_limit_policy(&req.sql, req.limit);
        let exec_sql = policy.sql.clone();
        let applied_limit = policy.applied_limit;
        let fetch_limit = policy.fetch_limit;
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            if cancel_token.is_cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
            }

            let ih = conn.interrupt_handle();
            if let Ok(mut map) = interrupts_arc.lock() {
                map.insert(query_id.clone(), Arc::clone(&ih));
            }
            let _interrupt_guard = InterruptGuard {
                map: Arc::clone(&interrupts_arc),
                query_id: query_id.clone(),
            };

            let watcher_token = cancel_token.clone();
            let watcher_ih = Arc::clone(&ih);
            let done_token = CancellationToken::new();
            let done_clone = done_token.clone();
            let handle = tokio::runtime::Handle::try_current().ok();
            let watcher = handle.map(|rt| {
                rt.spawn(async move {
                    tokio::select! {
                        _ = watcher_token.cancelled() => {
                            watcher_ih.interrupt();
                        }
                        _ = done_clone.cancelled() => {}
                    }
                })
            });

            let result = (|| -> AppResult<QueryResult> {
                if let Some(ref db) = database {
                    let _ = conn.execute_batch(&format!("SET schema = {};", quote_literal(db)));
                }

                let mut stmt = conn
                    .prepare(&exec_sql)
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?;
                let mut rows_cursor = stmt
                    .query([])
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?;

                // CRITICAL: column metadata is only valid AFTER stmt.query() executes.
                let col_count = rows_cursor
                    .as_ref()
                    .map(|s| s.column_count())
                    .unwrap_or(0);

                if col_count == 0 {
                    // Drain any remaining chunks for DDL/DML statements
                    while rows_cursor
                        .next()
                        .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?
                        .is_some()
                    {}
                    return Ok(QueryResult {
                        query_id: query_id.clone(),
                        kind: QueryResultKind::Affected,
                        columns: Vec::new(),
                        rows: Vec::new(),
                        stats: QueryStats {
                            elapsed_ms: started.elapsed().as_millis() as u64,
                            row_count: 0,
                            affected_rows: Some(0),
                            bytes_read: None,
                            rows_read: None,
                            applied_limit: None,
                            truncated: false,
                        },
                        executed_sql: exec_sql.clone(),
                    });
                }

                let columns: Vec<ColumnMeta> = {
                    let stmt_ref = rows_cursor.as_ref().unwrap();
                    (0..col_count)
                        .map(|i| {
                            let name = stmt_ref
                                .column_name(i)
                                .map(|s| s.to_owned())
                                .unwrap_or_else(|_| format!("col_{i}"));
                            let dt = stmt_ref.column_type(i);
                            ColumnMeta {
                                name,
                                raw_type: arrow_type_to_display(&dt),
                                logical_type: classify_arrow_type(&dt),
                                nullable: true,
                            }
                        })
                        .collect()
                };

                let mut rows: Vec<Vec<Option<String>>> = Vec::new();
                let mut truncated = false;
                let mut approx_bytes: usize = 0;

                while let Some(row) = rows_cursor
                    .next()
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?
                {
                    if cancel_token.is_cancelled() {
                        return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
                    }

                    if let Some(lim) = fetch_limit {
                        if rows.len() >= lim {
                            truncated = true;
                            break;
                        }
                    } else if rows.len() >= MAX_RESULT_ROWS {
                        truncated = true;
                        break;
                    }

                    let mut out_row = Vec::with_capacity(col_count);
                    for i in 0..col_count {
                        let cell = match row.get_ref(i) {
                            Ok(val_ref) => format_value_ref(val_ref),
                            Err(e) => return Err(map_duck_err(e, cancel_token.is_cancelled())),
                        };
                        if let Some(ref s) = cell {
                            approx_bytes = approx_bytes.saturating_add(s.len());
                        }
                        out_row.push(cell);
                    }
                    rows.push(out_row);

                    if approx_bytes >= MAX_RESULT_BYTES {
                        truncated = true;
                        break;
                    }
                }

                let row_count = rows.len();
                Ok(QueryResult {
                    query_id: query_id.clone(),
                    kind: QueryResultKind::Rows,
                    columns,
                    rows,
                    stats: QueryStats {
                        elapsed_ms: started.elapsed().as_millis() as u64,
                        row_count,
                        affected_rows: None,
                        bytes_read: None,
                        rows_read: None,
                        applied_limit,
                        truncated,
                    },
                    executed_sql: exec_sql.clone(),
                })
            })();

            done_token.cancel();
            if let Some(jh) = watcher {
                jh.abort();
            }
            result
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn browse_table_data(
        &self,
        req: &BrowseTableRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<TableBrowseResult> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let interrupts_arc = Arc::clone(&self.interrupts);
        let query_id = req.query_id.clone();
        let schema = if req.database.trim().is_empty() {
            "main".to_string()
        } else {
            req.database.trim().to_string()
        };
        let table = req.table.trim().to_string();
        let page = req.page.max(1);
        let page_size = req.page_size.clamp(1, 2000);
        let offset = u64::from(page - 1) * u64::from(page_size);
        let probe_limit = u64::from(page_size) + 1;
        let sort_col_opt = req
            .sort_column
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let sort_dir = req.sort_dir;
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            let order_clause = if let Some(ref col) = sort_col_opt {
                let exists: Option<i64> = conn
                    .query_row(
                        "SELECT 1 FROM duckdb_columns() \
                         WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2 AND column_name = ?3 \
                         LIMIT 1",
                        [&schema, &table, col],
                        |r| r.get(0),
                    )
                    .ok();
                if exists.is_none() {
                    return Err(AppError::new(
                        ErrorCode::SqlError,
                        format!("Column '{col}' does not exist in table '{schema}'.'{table}'"),
                    ));
                }
                let dir = sort_dir.map(|d| d.as_sql()).unwrap_or("ASC");
                format!(" ORDER BY {} {dir}", quote_ident(col))
            } else {
                String::new()
            };

            if cancel_token.is_cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
            }

            let ih = conn.interrupt_handle();
            if let Ok(mut map) = interrupts_arc.lock() {
                map.insert(query_id.clone(), Arc::clone(&ih));
            }
            let _interrupt_guard = InterruptGuard {
                map: Arc::clone(&interrupts_arc),
                query_id: query_id.clone(),
            };

            let watcher_token = cancel_token.clone();
            let watcher_ih = Arc::clone(&ih);
            let done_token = CancellationToken::new();
            let done_clone = done_token.clone();
            let watcher = tokio::runtime::Handle::try_current().ok().map(|rt| {
                rt.spawn(async move {
                    tokio::select! {
                        _ = watcher_token.cancelled() => {
                            watcher_ih.interrupt();
                        }
                        _ = done_clone.cancelled() => {}
                    }
                })
            });

            let exec_sql = format!(
                "SELECT * FROM {}.{}{order_clause} LIMIT {probe_limit} OFFSET {offset}",
                quote_ident(&schema),
                quote_ident(&table),
            );

            let res = (|| -> AppResult<TableBrowseResult> {
                let mut stmt = conn
                    .prepare(&exec_sql)
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?;
                let mut rows_cursor = stmt
                    .query([])
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?;
                let col_count = rows_cursor.as_ref().map(|s| s.column_count()).unwrap_or(0);
                let columns: Vec<ColumnMeta> = if col_count > 0 {
                    let stmt_ref = rows_cursor.as_ref().unwrap();
                    (0..col_count)
                        .map(|i| {
                            let name = stmt_ref
                                .column_name(i)
                                .map(|s| s.to_owned())
                                .unwrap_or_else(|_| format!("col_{i}"));
                            let dt = stmt_ref.column_type(i);
                            ColumnMeta {
                                name,
                                raw_type: arrow_type_to_display(&dt),
                                logical_type: classify_arrow_type(&dt),
                                nullable: true,
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };

                let mut rows: Vec<Vec<Option<String>>> = Vec::new();
                let mut has_next_page = false;
                let mut hit_hard_cap = false;
                let mut approx_bytes: usize = 0;

                while let Some(row) = rows_cursor
                    .next()
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?
                {
                    if cancel_token.is_cancelled() {
                        return Err(AppError::new(ErrorCode::Cancelled, "Query cancelled"));
                    }
                    if rows.len() >= page_size as usize {
                        has_next_page = true;
                        break;
                    }
                    let mut out_row = Vec::with_capacity(col_count);
                    for i in 0..col_count {
                        let cell = match row.get_ref(i) {
                            Ok(val_ref) => format_value_ref(val_ref),
                            Err(e) => return Err(map_duck_err(e, cancel_token.is_cancelled())),
                        };
                        if let Some(ref s) = cell {
                            approx_bytes = approx_bytes.saturating_add(s.len());
                        }
                        out_row.push(cell);
                    }
                    rows.push(out_row);
                    if approx_bytes >= MAX_RESULT_BYTES {
                        hit_hard_cap = true;
                        break;
                    }
                }

                let row_count = rows.len();
                Ok(TableBrowseResult {
                    result: QueryResult {
                        query_id: query_id.clone(),
                        kind: QueryResultKind::Rows,
                        columns,
                        rows,
                        stats: QueryStats {
                            elapsed_ms: started.elapsed().as_millis() as u64,
                            row_count,
                            affected_rows: None,
                            bytes_read: None,
                            rows_read: None,
                            applied_limit: None,
                            truncated: hit_hard_cap,
                        },
                        executed_sql: exec_sql,
                    },
                    page,
                    page_size,
                    has_next_page,
                    sort_column: sort_col_opt,
                    sort_dir,
                })
            })();

            done_token.cancel();
            if let Some(jh) = watcher {
                jh.abort();
            }
            res
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn estimate_table_rows(
        &self,
        req: &EstimateTableRowsRequest,
    ) -> AppResult<TableRowCountResult> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let schema = if req.database.trim().is_empty() {
            "main".to_string()
        } else {
            req.database.trim().to_string()
        };
        let table = req.table.trim().to_string();
        let exact = req.exact;
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            if !exact {
                let est: Option<Option<i64>> = conn
                    .query_row(
                        "SELECT estimated_size FROM duckdb_tables() \
                         WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2 \
                         LIMIT 1",
                        [&schema, &table],
                        |r| r.get(0),
                    )
                    .ok();
                if let Some(Some(n)) = est {
                    return Ok(TableRowCountResult {
                        count: n.to_string(),
                        exact: false,
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    });
                }
            }

            let sql = format!(
                "SELECT COUNT(*) FROM {}.{}",
                quote_ident(&schema),
                quote_ident(&table),
            );
            let cnt: i64 = conn
                .query_row(&sql, [], |r| r.get(0))
                .map_err(|e| map_duck_err(e, false))?;
            Ok(TableRowCountResult {
                count: cnt.to_string(),
                exact: true,
                elapsed_ms: started.elapsed().as_millis() as u64,
            })
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB task join error: {e}")))?
    }

    async fn explain_query(
        &self,
        req: &ExplainQueryRequest,
        cancel_token: CancellationToken,
    ) -> AppResult<ExplainResult> {
        let clean_sql = validate_explainable_sql(&req.sql)?;
        let started = Instant::now();
        let explain_sql = format!("EXPLAIN {clean_sql}");
        let res = self
            .execute_query(
                &ExecuteQueryRequest {
                    query_id: req.query_id.clone(),
                    connection_id: req.connection_id.clone(),
                    database: req.database.clone(),
                    sql: explain_sql.clone(),
                    limit: None,
                },
                cancel_token,
            )
            .await?;

        let plan_text = res
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .filter_map(|c| c.as_deref())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>()
            .join("\n\n");

        Ok(ExplainResult {
            query_id: req.query_id.clone(),
            engine: EngineType::Duckdb,
            elapsed_ms: started.elapsed().as_millis() as u64,
            format: "duckdb_plan".to_string(),
            warnings: Vec::new(),
            positives: Vec::new(),
            mysql_steps: Vec::new(),
            clickhouse_estimate: None,
            plan_text: Some(plan_text.clone()),
            raw_text: plan_text,
            executed_sql: explain_sql,
        })
    }

    async fn get_table_stats(&self, database: &str, table: &str) -> AppResult<TableStats> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let schema = if database.trim().is_empty() {
            "main".to_string()
        } else {
            database.trim().to_string()
        };
        let table = table.trim().to_string();
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            let est_rows: Option<u64> = conn
                .query_row(
                    "SELECT estimated_size FROM duckdb_tables()
                     WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2
                     LIMIT 1",
                    [&schema, &table],
                    |r| r.get::<_, Option<i64>>(0),
                )
                .ok()
                .flatten()
                .map(|n| n.max(0) as u64);

            let table_engine = if est_rows.is_some() {
                Some("DuckDB Table".to_string())
            } else {
                Some("DuckDB View".to_string())
            };

            let comment: Option<String> = conn
                .query_row(
                    "SELECT comment FROM duckdb_tables()
                     WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2
                     LIMIT 1",
                    [&schema, &table],
                    |r| r.get::<_, Option<String>>(0),
                )
                .ok()
                .flatten()
                .filter(|s| !s.is_empty());

            let storage_bytes: Option<u64> = if !is_in_memory_target(&cfg.host) && est_rows.is_some() {
                let target_tbl = if schema == "main" {
                    table.clone()
                } else {
                    format!("{schema}.{table}")
                };
                let size_sql = format!(
                    "SELECT CAST(COUNT(DISTINCT block_id) AS BIGINT) * COALESCE((SELECT block_size FROM pragma_database_size() LIMIT 1), 262144) \
                     FROM pragma_storage_info({}) WHERE block_id >= 0",
                    quote_literal(&target_tbl),
                );
                conn.query_row(&size_sql, [], |r| r.get::<_, Option<i64>>(0))
                    .ok()
                    .flatten()
                    .filter(|&b| b > 0)
                    .map(|b| b as u64)
            } else {
                None
            };

            Ok(TableStats {
                engine: EngineType::Duckdb,
                database: schema,
                table,
                table_engine,
                approx_rows: est_rows,
                exact_rows: None,
                data_bytes: storage_bytes,
                index_bytes: None,
                total_bytes: storage_bytes,
                compressed_bytes: None,
                uncompressed_bytes: None,
                compression_ratio: None,
                active_parts: None,
                charset_or_collation: None,
                partition_by: None,
                order_by: None,
                comment,
                elapsed_ms: started.elapsed().as_millis() as u64,
            })
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB stats task join error: {e}")))?
    }

    async fn export_stream(
        &self,
        export_id: &str,
        source: &ExportSource,
        sink: Arc<Mutex<ExportSink>>,
        cancel_token: CancellationToken,
    ) -> AppResult<()> {
        let cfg = self.config.clone();
        let conn_arc = Arc::clone(&self.conn);
        let interrupts_arc = Arc::clone(&self.interrupts);
        let export_id = export_id.to_string();
        let source = source.clone();
        let temp_dir = self.temp_dir.clone();

        tokio::task::spawn_blocking(move || {
            let mut guard = conn_arc
                .lock()
                .map_err(|_| AppError::internal("DuckDB connection mutex poisoned"))?;
            let conn = ensure_conn(&mut guard, &cfg, &temp_dir)?;

            if cancel_token.is_cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled, "Export cancelled"));
            }

            let (schema_opt, exec_sql) = match &source {
                ExportSource::Sql { database, sql } => (
                    database
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned),
                    sql.clone(),
                ),
                ExportSource::TableBrowse {
                    database,
                    table,
                    sort_column,
                    sort_dir,
                } => {
                    let schema = if database.trim().is_empty() {
                        "main".to_string()
                    } else {
                        database.trim().to_string()
                    };
                    let table = table.trim();
                    let order_clause = if let Some(col) = sort_column
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let exists: Option<i64> = conn
                            .query_row(
                                "SELECT 1 FROM duckdb_columns() \
                                 WHERE database_name = current_catalog() AND schema_name = ?1 AND table_name = ?2 AND column_name = ?3 \
                                 LIMIT 1",
                                [&schema, table, col],
                                |r| r.get(0),
                            )
                            .ok();
                        if exists.is_none() {
                            return Err(AppError::new(
                                ErrorCode::SqlError,
                                format!("Column '{col}' does not exist in table '{schema}'.'{table}'"),
                            ));
                        }
                        let dir = sort_dir.map(|d| d.as_sql()).unwrap_or("ASC");
                        format!(" ORDER BY {} {dir}", quote_ident(col))
                    } else {
                        String::new()
                    };
                    let sql = format!(
                        "SELECT * FROM {}.{}{order_clause}",
                        quote_ident(&schema),
                        quote_ident(table),
                    );
                    (Some(schema), sql)
                }
            };

            let ih = conn.interrupt_handle();
            if let Ok(mut map) = interrupts_arc.lock() {
                map.insert(export_id.clone(), Arc::clone(&ih));
            }
            let _interrupt_guard = InterruptGuard {
                map: Arc::clone(&interrupts_arc),
                query_id: export_id.clone(),
            };

            let watcher_token = cancel_token.clone();
            let watcher_ih = Arc::clone(&ih);
            let done_token = CancellationToken::new();
            let done_clone = done_token.clone();
            let watcher = tokio::runtime::Handle::try_current().ok().map(|rt| {
                rt.spawn(async move {
                    tokio::select! {
                        _ = watcher_token.cancelled() => {
                            watcher_ih.interrupt();
                        }
                        _ = done_clone.cancelled() => {}
                    }
                })
            });

            let outcome = (|| -> AppResult<()> {
                if let Some(ref db) = schema_opt {
                    let _ = conn.execute_batch(&format!("SET schema = {};", quote_literal(db)));
                }
                let mut stmt = conn
                    .prepare(&exec_sql)
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?;
                let mut rows_cursor = stmt
                    .query([])
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?;
                let col_count = rows_cursor.as_ref().map(|s| s.column_count()).unwrap_or(0);
                if col_count == 0 {
                    return Err(AppError::new(
                        ErrorCode::SqlError,
                        "Export query returned no result columns",
                    ));
                }
                let columns: Vec<ColumnMeta> = {
                    let stmt_ref = rows_cursor.as_ref().unwrap();
                    (0..col_count)
                        .map(|i| {
                            let name = stmt_ref
                                .column_name(i)
                                .map(|s| s.to_owned())
                                .unwrap_or_else(|_| format!("col_{i}"));
                            let dt = stmt_ref.column_type(i);
                            ColumnMeta {
                                name,
                                raw_type: arrow_type_to_display(&dt),
                                logical_type: classify_arrow_type(&dt),
                                nullable: true,
                            }
                        })
                        .collect()
                };
                {
                    let mut sink_guard = sink
                        .lock()
                        .map_err(|_| AppError::internal("Export sink mutex poisoned"))?;
                    sink_guard.on_columns(&columns)?;
                }

                let mut out_row: Vec<Option<String>> = Vec::with_capacity(col_count);
                while let Some(row) = rows_cursor
                    .next()
                    .map_err(|e| map_duck_err(e, cancel_token.is_cancelled()))?
                {
                    if cancel_token.is_cancelled() {
                        return Err(AppError::new(ErrorCode::Cancelled, "Export cancelled"));
                    }
                    out_row.clear();
                    for i in 0..col_count {
                        let cell = match row.get_ref(i) {
                            Ok(val_ref) => format_value_ref(val_ref),
                            Err(e) => return Err(map_duck_err(e, cancel_token.is_cancelled())),
                        };
                        out_row.push(cell);
                    }
                    let mut sink_guard = sink
                        .lock()
                        .map_err(|_| AppError::internal("Export sink mutex poisoned"))?;
                    sink_guard.on_row(&out_row)?;
                }
                Ok(())
            })();

            done_token.cancel();
            if let Some(jh) = watcher {
                jh.abort();
            }
            outcome
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB export task join error: {e}")))?
    }

    async fn cancel_query(&self, query_id: &str) -> AppResult<()> {
        let ih = self
            .interrupts
            .lock()
            .ok()
            .and_then(|map| map.get(query_id).cloned());
        if let Some(handle) = ih {
            handle.interrupt();
        }
        Ok(())
    }

    async fn disconnect(&self) -> AppResult<()> {
        let conn_arc = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            if let Ok(mut guard) = conn_arc.lock() {
                *guard = None;
            }
        })
        .await
        .map_err(|e| AppError::internal(format!("DuckDB disconnect join error: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{EngineType, EnvTag};

    fn make_cfg(host: &str, read_only_guard: bool) -> ConnectionConfig {
        ConnectionConfig {
            id: "duck-test".to_string(),
            name: "DuckDB Test".to_string(),
            engine: EngineType::Duckdb,
            env: EnvTag::Local,
            color: None,
            host: host.to_string(),
            port: 0,
            username: String::new(),
            default_database: Some("main".to_string()),
            use_tls: false,
            has_password: false,
            ssh: None,
            read_only_guard,
            sort_order: 0,
        }
    }

    fn exec_req(sql: &str, limit: Option<u32>) -> ExecuteQueryRequest {
        ExecuteQueryRequest {
            query_id: uuid::Uuid::new_v4().to_string(),
            connection_id: "duck-test".to_string(),
            database: Some("main".to_string()),
            sql: sql.to_string(),
            limit,
        }
    }

    #[tokio::test]
    async fn memory_db_types_precision_and_complex_values() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        let test_res = engine.test_connection().await.unwrap();
        assert!(test_res.ok);
        assert!(test_res.server_version.unwrap().starts_with("DuckDB "));

        engine
            .execute_query(
                &exec_req(
                    "CREATE TABLE type_lab (
                        id BIGINT PRIMARY KEY,
                        huge HUGEINT,
                        amt DECIMAL(18,4),
                        name VARCHAR,
                        active BOOLEAN,
                        dt DATE,
                        ts TIMESTAMP,
                        raw BLOB,
                        tags VARCHAR[],
                        meta STRUCT(k VARCHAR, v INT),
                        empty_col VARCHAR
                    )",
                    None,
                ),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        engine
            .execute_query(
                &exec_req(
                    "INSERT INTO type_lab VALUES (
                        9007199254740993,
                        170141183460469231731687303715884105727,
                        12345678901234.5678,
                        '秘银SQL',
                        true,
                        DATE '2027-01-01',
                        TIMESTAMP '2027-01-01 12:34:56',
                        '\\xDE\\xAD'::BLOB,
                        ['duck', 'sql'],
                        {'k': 'mode', 'v': 42},
                        NULL
                    )",
                    None,
                ),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let res = engine
            .execute_query(&exec_req("SELECT * FROM type_lab", Some(200)), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(res.kind, QueryResultKind::Rows);
        assert_eq!(res.rows.len(), 1);
        let row = &res.rows[0];
        assert_eq!(row[0].as_deref(), Some("9007199254740993"));
        assert_eq!(row[1].as_deref(), Some("170141183460469231731687303715884105727"));
        assert_eq!(row[2].as_deref(), Some("12345678901234.5678"));
        assert_eq!(row[3].as_deref(), Some("秘银SQL"));
        assert_eq!(row[4].as_deref(), Some("true"));
        assert_eq!(row[5].as_deref(), Some("2027-01-01"));
        assert_eq!(row[6].as_deref(), Some("2027-01-01 12:34:56"));
        assert_eq!(row[7].as_deref(), Some("0xDEAD"));
        assert_eq!(row[8].as_deref(), Some("[\"duck\",\"sql\"]"));
        assert_eq!(row[9].as_deref(), Some("{\"k\":\"mode\",\"v\":42}"));
        assert_eq!(row[10], None);
    }

    #[tokio::test]
    async fn introspection_schema_and_cache_snapshot() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        engine
            .execute_query(
                &exec_req("CREATE TABLE orders (order_id BIGINT PRIMARY KEY, note VARCHAR)", None),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let dbs = engine.list_databases().await.unwrap();
        assert!(dbs.iter().any(|d| d.name == "main"));

        let tables = engine.list_tables("main").await.unwrap();
        assert!(tables.iter().any(|t| t.name == "orders"));

        let schema = engine.get_table_schema("main", "orders").await.unwrap();
        assert_eq!(schema.engine, "DuckDB");
        assert_eq!(schema.columns.len(), 2);
        assert_eq!(schema.columns[0].key_role.as_deref(), Some("PRI"));
        assert!(schema.ddl.to_ascii_uppercase().contains("CREATE TABLE"));

        let snap = engine.fetch_schema_snapshot("duck-test", None).await.unwrap();
        assert_eq!(snap.databases.len(), 1);
        assert_eq!(snap.databases[0].tables[0].columns.len(), 2);
    }

    #[tokio::test]
    async fn default_limit_truncates_safely() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        let res = engine
            .execute_query(&exec_req("SELECT range AS n FROM range(5)", Some(2)), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(res.executed_sql, "SELECT range AS n FROM range(5)");
        assert_eq!(res.stats.applied_limit, Some(2));
        assert!(res.stats.truncated);
        assert_eq!(res.rows.len(), 2);
    }

    #[tokio::test]
    async fn explicit_limit_is_respected_without_rewriting() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        let res = engine
            .execute_query(
                &exec_req("SELECT range AS n FROM range(10) LIMIT 4;", Some(2)),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(res.executed_sql, "SELECT range AS n FROM range(10) LIMIT 4");
        assert_eq!(res.stats.applied_limit, None);
        assert!(!res.stats.truncated);
        assert_eq!(res.rows.len(), 4);
    }

    #[tokio::test]
    async fn browse_table_pagination_sorting_and_sqli_guard() {
        use crate::models::SortDirection;

        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        engine
            .execute_query(
                &exec_req(
                    "CREATE TABLE scores (id INT PRIMARY KEY, score INT);
                     INSERT INTO scores VALUES (1, 50), (2, 10), (3, 90), (4, 30), (5, 70);",
                    None,
                ),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let p1 = engine
            .browse_table_data(
                &BrowseTableRequest {
                    query_id: uuid::Uuid::new_v4().to_string(),
                    connection_id: "duck-test".to_string(),
                    database: "main".to_string(),
                    table: "scores".to_string(),
                    page: 1,
                    page_size: 2,
                    sort_column: Some("score".to_string()),
                    sort_dir: Some(SortDirection::Desc),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(p1.has_next_page);
        assert_eq!(p1.result.rows.len(), 2);
        assert_eq!(p1.result.rows[0][1].as_deref(), Some("90"));
        assert_eq!(p1.result.rows[1][1].as_deref(), Some("70"));

        let p3 = engine
            .browse_table_data(
                &BrowseTableRequest {
                    query_id: uuid::Uuid::new_v4().to_string(),
                    connection_id: "duck-test".to_string(),
                    database: "main".to_string(),
                    table: "scores".to_string(),
                    page: 3,
                    page_size: 2,
                    sort_column: Some("score".to_string()),
                    sort_dir: Some(SortDirection::Desc),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!p3.has_next_page);
        assert_eq!(p3.result.rows.len(), 1);
        assert_eq!(p3.result.rows[0][1].as_deref(), Some("10"));

        let sqli = engine
            .browse_table_data(
                &BrowseTableRequest {
                    query_id: uuid::Uuid::new_v4().to_string(),
                    connection_id: "duck-test".to_string(),
                    database: "main".to_string(),
                    table: "scores".to_string(),
                    page: 1,
                    page_size: 2,
                    sort_column: Some("id; DROP TABLE scores--".to_string()),
                    sort_dir: Some(SortDirection::Asc),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(sqli.code, ErrorCode::SqlError);

        let est = engine
            .estimate_table_rows(&EstimateTableRowsRequest {
                connection_id: "duck-test".to_string(),
                database: "main".to_string(),
                table: "scores".to_string(),
                exact: false,
            })
            .await
            .unwrap();
        assert_eq!(est.count, "5");

        let exact = engine
            .estimate_table_rows(&EstimateTableRowsRequest {
                connection_id: "duck-test".to_string(),
                database: "main".to_string(),
                table: "scores".to_string(),
                exact: true,
            })
            .await
            .unwrap();
        assert_eq!(exact.count, "5");
        assert!(exact.exact);
    }

    #[tokio::test]
    async fn file_db_disconnect_and_reopen_read_only() {
        let dir = std::env::temp_dir().join(format!("mithrilsql-duck-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_file = dir.join("sample.duckdb");
        let db_path_str = db_file.to_string_lossy().to_string();

        {
            let rw = DuckDbEngine::new(make_cfg(&db_path_str, false)).unwrap();
            rw.execute_query(
                &exec_req("CREATE TABLE kv AS SELECT 1 AS k, 'mithril' AS v", None),
                CancellationToken::new(),
            )
            .await
            .unwrap();
            rw.disconnect().await.unwrap();
        }

        {
            let ro = DuckDbEngine::new(make_cfg(&db_path_str, true)).unwrap();
            let res = ro
                .execute_query(&exec_req("SELECT v FROM kv", Some(10)), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(res.rows[0][0].as_deref(), Some("mithril"));
            let err = ro
                .execute_query(&exec_req("INSERT INTO kv VALUES (2, 'nope')", None), CancellationToken::new())
                .await;
            assert!(err.is_err());
            ro.disconnect().await.unwrap();
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn cancellation_stops_query_cleanly() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        let token = CancellationToken::new();
        token.cancel();
        let err = engine
            .execute_query(&exec_req("SELECT 1", Some(10)), token)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Cancelled);
    }

    #[tokio::test]
    async fn export_stream_writes_csv_and_reports_progress() {
        use crate::models::{ExportFormat, ExportOptions, NullMode, SortDirection};
        use std::fs::File;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        engine
            .execute_query(
                &exec_req(
                    "CREATE TABLE big_t AS SELECT range AS id, 'row_' || range AS label FROM range(2500)",
                    None,
                ),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let path = std::env::temp_dir().join(format!(
            "mithrilsql_duck_export_{}.csv",
            uuid::Uuid::new_v4()
        ));
        let file = File::create(&path).unwrap();
        let progress_calls = Arc::new(AtomicUsize::new(0));
        let progress_ref = Arc::clone(&progress_calls);
        let sink = Arc::new(Mutex::new(ExportSink::new(
            file,
            ExportOptions {
                format: ExportFormat::Csv,
                include_bom: true,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: None,
                sql_batch_size: 500,
            },
            move |_, _, _| {
                progress_ref.fetch_add(1, Ordering::Relaxed);
            },
        )));

        engine
            .export_stream(
                "exp-1",
                &ExportSource::TableBrowse {
                    database: "main".to_string(),
                    table: "big_t".to_string(),
                    sort_column: Some("id".to_string()),
                    sort_dir: Some(SortDirection::Asc),
                },
                Arc::clone(&sink),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let (rows, bytes) = sink.lock().unwrap().finish().unwrap();
        assert_eq!(rows, 2500);
        assert!(bytes > 20_000);
        assert!(progress_calls.load(Ordering::Relaxed) >= 2);

        let content = std::fs::read(&path).unwrap();
        assert!(content.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = std::str::from_utf8(&content[3..]).unwrap();
        assert_eq!(text.lines().count(), 2501);
        assert!(text.starts_with("id,label\r\n0,row_0\r\n"));
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn export_stream_cancelled_returns_cancelled() {
        use crate::models::{ExportFormat, ExportOptions, NullMode};
        use std::fs::File;

        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        let path = std::env::temp_dir().join(format!(
            "mithrilsql_duck_export_cancel_{}.csv",
            uuid::Uuid::new_v4()
        ));
        let file = File::create(&path).unwrap();
        let sink = Arc::new(Mutex::new(ExportSink::new(
            file,
            ExportOptions {
                format: ExportFormat::Csv,
                include_bom: true,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: None,
                sql_batch_size: 500,
            },
            |_, _, _| {},
        )));
        let token = CancellationToken::new();
        token.cancel();
        let err = engine
            .export_stream(
                "exp-cancel",
                &ExportSource::Sql {
                    database: None,
                    sql: "SELECT 1".to_string(),
                },
                Arc::clone(&sink),
                token,
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Cancelled);
        sink.lock().unwrap().abort_and_close();
        drop(sink);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn explain_and_table_stats_work_on_duckdb() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        engine
            .execute_query(
                &exec_req("CREATE TABLE demo_stats AS SELECT range AS id FROM range(120)", None),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let plan = engine
            .explain_query(
                &ExplainQueryRequest {
                    query_id: uuid::Uuid::new_v4().to_string(),
                    connection_id: "duck-test".to_string(),
                    database: Some("main".to_string()),
                    sql: "SELECT * FROM demo_stats WHERE id > 10".to_string(),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(plan.engine, EngineType::Duckdb);
        assert_eq!(plan.format, "duckdb_plan");
        assert!(!plan.raw_text.is_empty());

        let stats = engine.get_table_stats("main", "demo_stats").await.unwrap();
        assert_eq!(stats.engine, EngineType::Duckdb);
        assert_eq!(stats.approx_rows, Some(120));
    }

    #[tokio::test]
    async fn duckdb_applies_memory_limit_threads_and_disables_extension_autoinstall() {
        let engine = DuckDbEngine::new(make_cfg(":memory:", false)).unwrap();
        let res = engine
            .execute_query(
                &exec_req(
                    "SELECT current_setting('autoinstall_known_extensions') AS ai, \
                     current_setting('autoload_known_extensions') AS al, \
                     current_setting('memory_limit') AS mem, \
                     current_setting('threads') AS th, \
                     json_object('k', 1)::VARCHAR AS j",
                    Some(10),
                ),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let row = &res.rows[0];
        assert_eq!(row[0].as_deref(), Some("false"));
        assert_eq!(row[1].as_deref(), Some("false"));
        assert!(row[2].as_deref().unwrap_or("").contains("MiB"));
        let threads: usize = row[3].as_deref().unwrap().parse().unwrap();
        assert!((2..=4).contains(&threads));
        assert!(row[4].as_deref().unwrap_or("").contains("\"k\":1"));
    }

    #[tokio::test]
    async fn duckdb_rejects_relative_paths_and_readonly_nonexistent_file() {
        let rel_engine = DuckDbEngine::new(make_cfg("relative_leak.duckdb", false)).unwrap();
        let rel_err = rel_engine.test_connection().await.unwrap_err();
        assert_eq!(rel_err.code, ErrorCode::FsError);

        let missing = std::env::temp_dir().join(format!(
            "mithrilsql_duck_missing_{}.duckdb",
            uuid::Uuid::new_v4()
        ));
        let ro_engine =
            DuckDbEngine::new(make_cfg(&missing.to_string_lossy(), true)).unwrap();
        let ro_err = ro_engine.test_connection().await.unwrap_err();
        assert_eq!(ro_err.code, ErrorCode::NotFound);
        assert!(!missing.exists());
    }
}
