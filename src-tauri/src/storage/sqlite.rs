use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{
    ClearLocalDataResult, ConnectionConfig, EngineType, EnvTag, QueryHistoryEntry,
    SchemaCacheSnapshot, ScriptBinding, ScriptRoot, SshTunnelConfig, WorkspaceDraftSnapshot,
    WorkspaceDraftTab,
};

const MAX_HISTORY_ENTRIES: i64 = 2000;
const MAX_DRAFT_TABS: usize = 30;
const MAX_DRAFT_SQL_BYTES: usize = 512 * 1024;

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

fn map_sqlite_err(ctx: &str, err: rusqlite::Error) -> AppError {
    AppError::new(ErrorCode::Internal, format!("SQLite error during {ctx}"))
        .with_detail(err.to_string())
}

fn engine_to_str(engine: EngineType) -> &'static str {
    match engine {
        EngineType::Mysql => "mysql",
        EngineType::Clickhouse => "clickhouse",
        EngineType::Duckdb => "duckdb",
    }
}

fn str_to_engine(s: &str) -> EngineType {
    match s {
        "clickhouse" => EngineType::Clickhouse,
        "duckdb" => EngineType::Duckdb,
        _ => EngineType::Mysql,
    }
}

fn env_to_str(env: EnvTag) -> &'static str {
    match env {
        EnvTag::Prod => "prod",
        EnvTag::Staging => "staging",
        EnvTag::Bi => "bi",
        EnvTag::Test => "test",
        EnvTag::Dev => "dev",
        EnvTag::Local => "local",
    }
}

fn str_to_env(s: &str) -> EnvTag {
    match s {
        "prod" => EnvTag::Prod,
        "staging" => EnvTag::Staging,
        "bi" => EnvTag::Bi,
        "test" => EnvTag::Test,
        "local" => EnvTag::Local,
        _ => EnvTag::Dev,
    }
}

impl SqliteStore {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                AppError::new(ErrorCode::FsError, "Failed to create app data directory")
                    .with_detail(e.to_string())
            })?;
        }
        let conn = Connection::open(db_path).map_err(|e| map_sqlite_err("open", e))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory().map_err(|e| map_sqlite_err("open_in_memory", e))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS connections (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                engine TEXT NOT NULL,
                env TEXT NOT NULL,
                color TEXT,
                host TEXT NOT NULL,
                port INTEGER NOT NULL,
                username TEXT NOT NULL,
                default_database TEXT,
                use_tls INTEGER NOT NULL DEFAULT 0,
                has_password INTEGER NOT NULL DEFAULT 0,
                ssh_json TEXT,
                read_only_guard INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS query_history (
                id TEXT PRIMARY KEY,
                connection_id TEXT NOT NULL,
                database_name TEXT,
                sql TEXT NOT NULL,
                elapsed_ms INTEGER NOT NULL,
                row_count INTEGER,
                status TEXT NOT NULL,
                error_message TEXT,
                executed_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_history_conn_time
                ON query_history (connection_id, executed_at DESC);

            CREATE TABLE IF NOT EXISTS script_roots (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS script_bindings (
                path TEXT PRIMARY KEY,
                connection_id TEXT NOT NULL,
                database_name TEXT,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ssh_known_hosts (
                host_port TEXT PRIMARY KEY,
                algorithm TEXT NOT NULL,
                fingerprint TEXT NOT NULL,
                first_seen_at INTEGER NOT NULL,
                last_seen_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS workspace_drafts (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                connection_id TEXT NOT NULL,
                database_name TEXT NOT NULL,
                sql_text TEXT NOT NULL,
                limit_value INTEGER,
                script_path TEXT,
                is_active INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_preferences (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            "#,
        )
        .map_err(|e| map_sqlite_err("init_schema", e))?;
        Ok(())
    }

    fn row_to_connection(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConnectionConfig> {
        let engine_str: String = row.get(2)?;
        let env_str: String = row.get(3)?;
        let ssh_json: Option<String> = row.get(11)?;
        let ssh: Option<SshTunnelConfig> = ssh_json
            .as_deref()
            .and_then(|s| serde_json::from_str::<SshTunnelConfig>(s).ok());

        Ok(ConnectionConfig {
            id: row.get(0)?,
            name: row.get(1)?,
            engine: str_to_engine(&engine_str),
            env: str_to_env(&env_str),
            color: row.get(4)?,
            host: row.get(5)?,
            port: row.get::<_, i64>(6)? as u16,
            username: row.get(7)?,
            default_database: row.get(8)?,
            use_tls: row.get::<_, i64>(9)? != 0,
            has_password: row.get::<_, i64>(10)? != 0,
            ssh,
            read_only_guard: row.get::<_, i64>(12)? != 0,
            sort_order: row.get(13)?,
        })
    }

    pub fn list_connections(&self) -> AppResult<Vec<ConnectionConfig>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, engine, env, color, host, port, username, default_database,
                        use_tls, has_password, ssh_json, read_only_guard, sort_order
                 FROM connections
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(|e| map_sqlite_err("list_connections prepare", e))?;
        let rows = stmt
            .query_map([], Self::row_to_connection)
            .map_err(|e| map_sqlite_err("list_connections query", e))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| map_sqlite_err("list_connections row", e))?);
        }
        Ok(out)
    }

    pub fn get_connection(&self, id: &str) -> AppResult<Option<ConnectionConfig>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.query_row(
            "SELECT id, name, engine, env, color, host, port, username, default_database,
                    use_tls, has_password, ssh_json, read_only_guard, sort_order
             FROM connections
             WHERE id = ?1",
            params![id],
            Self::row_to_connection,
        )
        .optional()
        .map_err(|e| map_sqlite_err("get_connection", e))
    }

    pub fn upsert_connection(&self, cfg: &ConnectionConfig) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let now = Utc::now().timestamp_millis();
        let ssh_json = cfg
            .ssh
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| AppError::internal(format!("Failed to serialize SSH config: {e}")))?;

        conn.execute(
            "INSERT INTO connections (
                id, name, engine, env, color, host, port, username, default_database,
                use_tls, has_password, ssh_json, read_only_guard, sort_order, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                engine = excluded.engine,
                env = excluded.env,
                color = excluded.color,
                host = excluded.host,
                port = excluded.port,
                username = excluded.username,
                default_database = excluded.default_database,
                use_tls = excluded.use_tls,
                has_password = excluded.has_password,
                ssh_json = excluded.ssh_json,
                read_only_guard = excluded.read_only_guard,
                sort_order = excluded.sort_order,
                updated_at = excluded.updated_at",
            params![
                cfg.id,
                cfg.name,
                engine_to_str(cfg.engine),
                env_to_str(cfg.env),
                cfg.color,
                cfg.host,
                cfg.port as i64,
                cfg.username,
                cfg.default_database,
                if cfg.use_tls { 1i64 } else { 0i64 },
                if cfg.has_password { 1i64 } else { 0i64 },
                ssh_json,
                if cfg.read_only_guard { 1i64 } else { 0i64 },
                cfg.sort_order,
                now,
            ],
        )
        .map_err(|e| map_sqlite_err("upsert_connection", e))?;
        Ok(())
    }

    pub fn delete_connection(&self, id: &str) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.execute("DELETE FROM connections WHERE id = ?1", params![id])
            .map_err(|e| map_sqlite_err("delete_connection", e))?;
        Ok(())
    }

    pub fn next_sort_order(&self) -> AppResult<i32> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let max_order: Option<i32> = conn
            .query_row("SELECT MAX(sort_order) FROM connections", [], |r| r.get(0))
            .map_err(|e| map_sqlite_err("next_sort_order", e))?;
        Ok(max_order.unwrap_or(0) + 1)
    }

    pub fn insert_query_history(&self, entry: &QueryHistoryEntry) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.execute(
            "INSERT INTO query_history (
                id, connection_id, database_name, sql, elapsed_ms, row_count, status, error_message, executed_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                entry.id,
                entry.connection_id,
                entry.database,
                entry.sql,
                entry.elapsed_ms as i64,
                entry.row_count.map(|c| c as i64),
                entry.status,
                entry.error_message,
                entry.executed_at,
            ],
        )
        .map_err(|e| map_sqlite_err("insert_query_history", e))?;
        // Keep history table bounded so long-term disk & memory usage stay minimal.
        let _ = conn.execute(
            "DELETE FROM query_history
             WHERE id NOT IN (
                 SELECT id FROM query_history ORDER BY executed_at DESC LIMIT ?1
             )",
            params![MAX_HISTORY_ENTRIES],
        );
        Ok(())
    }

    pub fn list_query_history(
        &self,
        connection_id: Option<&str>,
        limit: usize,
    ) -> AppResult<Vec<QueryHistoryEntry>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let cap = limit.clamp(1, 500) as i64;
        let mut out = Vec::new();

        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<QueryHistoryEntry> {
            Ok(QueryHistoryEntry {
                id: row.get(0)?,
                connection_id: row.get(1)?,
                database: row.get(2)?,
                sql: row.get(3)?,
                elapsed_ms: row.get::<_, i64>(4)?.max(0) as u64,
                row_count: row.get::<_, Option<i64>>(5)?.map(|n| n.max(0) as usize),
                status: row.get(6)?,
                error_message: row.get(7)?,
                executed_at: row.get(8)?,
            })
        };

        if let Some(cid) = connection_id {
            let mut stmt = conn
                .prepare(
                    "SELECT id, connection_id, database_name, sql, elapsed_ms, row_count, status, error_message, executed_at
                     FROM query_history
                     WHERE connection_id = ?1
                     ORDER BY executed_at DESC
                     LIMIT ?2",
                )
                .map_err(|e| map_sqlite_err("list_query_history prepare", e))?;
            let rows = stmt
                .query_map(params![cid, cap], map_row)
                .map_err(|e| map_sqlite_err("list_query_history query", e))?;
            for item in rows {
                out.push(item.map_err(|e| map_sqlite_err("list_query_history row", e))?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, connection_id, database_name, sql, elapsed_ms, row_count, status, error_message, executed_at
                     FROM query_history
                     ORDER BY executed_at DESC
                     LIMIT ?1",
                )
                .map_err(|e| map_sqlite_err("list_query_history prepare all", e))?;
            let rows = stmt
                .query_map(params![cap], map_row)
                .map_err(|e| map_sqlite_err("list_query_history query all", e))?;
            for item in rows {
                out.push(item.map_err(|e| map_sqlite_err("list_query_history row all", e))?);
            }
        }

        Ok(out)
    }

    pub fn clear_query_history(&self, connection_id: Option<&str>) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        if let Some(cid) = connection_id {
            conn.execute(
                "DELETE FROM query_history WHERE connection_id = ?1",
                params![cid],
            )
            .map_err(|e| map_sqlite_err("clear_query_history by conn", e))?;
        } else {
            conn.execute("DELETE FROM query_history", [])
                .map_err(|e| map_sqlite_err("clear_query_history all", e))?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------------
    // One-time Migration: Drain legacy `schema_cache` table out of Roaming DB
    // ---------------------------------------------------------------------

    pub fn drain_legacy_schema_cache(&self) -> AppResult<Vec<SchemaCacheSnapshot>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_cache'",
                [],
                |_| Ok(true),
            )
            .optional()
            .map_err(|e| map_sqlite_err("check legacy schema_cache", e))?
            .unwrap_or(false);
        if !exists {
            return Ok(Vec::new());
        }

        let mut snapshots = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT snapshot_json FROM schema_cache")
                .map_err(|e| map_sqlite_err("drain_legacy_schema_cache prepare", e))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| map_sqlite_err("drain_legacy_schema_cache query", e))?;
            for raw in rows.flatten() {
                if let Ok(snap) = serde_json::from_str::<SchemaCacheSnapshot>(&raw) {
                    snapshots.push(snap);
                }
            }
        }
        let _ = conn.execute_batch("DROP TABLE IF EXISTS schema_cache;");
        Ok(snapshots)
    }

    // ---------------------------------------------------------------------
    // Local .sql Script Roots & Bindings (Phase 3)
    // ---------------------------------------------------------------------

    pub fn list_script_roots(&self) -> AppResult<Vec<ScriptRoot>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let mut stmt = conn
            .prepare("SELECT id, name, path FROM script_roots ORDER BY created_at ASC, name ASC")
            .map_err(|e| map_sqlite_err("list_script_roots prepare", e))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ScriptRoot {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    path: r.get(2)?,
                })
            })
            .map_err(|e| map_sqlite_err("list_script_roots query", e))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| map_sqlite_err("list_script_roots row", e))?);
        }
        Ok(out)
    }

    pub fn add_script_root(&self, root: &ScriptRoot) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO script_roots (id, name, path, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET name = excluded.name",
            params![root.id, root.name, root.path, now],
        )
        .map_err(|e| map_sqlite_err("add_script_root", e))?;
        Ok(())
    }

    pub fn remove_script_root(&self, root_id: &str) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.execute("DELETE FROM script_roots WHERE id = ?1", params![root_id])
            .map_err(|e| map_sqlite_err("remove_script_root", e))?;
        Ok(())
    }

    pub fn list_script_bindings(&self) -> AppResult<HashMap<String, ScriptBinding>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let mut stmt = conn
            .prepare("SELECT path, connection_id, database_name FROM script_bindings")
            .map_err(|e| map_sqlite_err("list_script_bindings prepare", e))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ScriptBinding {
                    path: r.get(0)?,
                    connection_id: r.get(1)?,
                    database: r.get(2)?,
                })
            })
            .map_err(|e| map_sqlite_err("list_script_bindings query", e))?;
        let mut out = HashMap::new();
        for item in rows {
            let binding = item.map_err(|e| map_sqlite_err("list_script_bindings row", e))?;
            out.insert(binding.path.clone(), binding);
        }
        Ok(out)
    }

    pub fn upsert_script_binding(&self, binding: &ScriptBinding) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO script_bindings (path, connection_id, database_name, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET
                 connection_id = excluded.connection_id,
                 database_name = excluded.database_name,
                 updated_at = excluded.updated_at",
            params![binding.path, binding.connection_id, binding.database, now],
        )
        .map_err(|e| map_sqlite_err("upsert_script_binding", e))?;
        Ok(())
    }

    pub fn rename_script_bindings(&self, old_path: &str, new_path: &str) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let now = Utc::now().timestamp_millis();
        // Exact match
        conn.execute(
            "UPDATE script_bindings SET path = ?2, updated_at = ?3 WHERE path = ?1",
            params![old_path, new_path, now],
        )
        .map_err(|e| map_sqlite_err("rename_script_bindings exact", e))?;

        // Child paths under renamed folder
        let old_prefix = format!("{}/", old_path.trim_end_matches('/'));
        let new_prefix = format!("{}/", new_path.trim_end_matches('/'));
        let mut stmt = conn
            .prepare("SELECT path FROM script_bindings")
            .map_err(|e| map_sqlite_err("rename_script_bindings scan", e))?;
        let paths: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| map_sqlite_err("rename_script_bindings rows", e))?
            .filter_map(Result::ok)
            .filter(|p| p.starts_with(&old_prefix))
            .collect();
        drop(stmt);

        for p in paths {
            let updated = format!("{new_prefix}{}", &p[old_prefix.len()..]);
            conn.execute(
                "UPDATE script_bindings SET path = ?2, updated_at = ?3 WHERE path = ?1",
                params![p, updated, now],
            )
            .map_err(|e| map_sqlite_err("rename_script_bindings child", e))?;
        }
        Ok(())
    }

    pub fn delete_script_bindings(&self, path: &str) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let prefix = format!("{}/%", path.trim_end_matches('/'));
        conn.execute(
            "DELETE FROM script_bindings WHERE path = ?1 OR path LIKE ?2",
            params![path, prefix],
        )
        .map_err(|e| map_sqlite_err("delete_script_bindings", e))?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // SSH Known Hosts (TOFU Fingerprint Pinning)
    // ---------------------------------------------------------------------

    pub fn get_ssh_host_fingerprint(
        &self,
        host_port: &str,
    ) -> AppResult<Option<(String, String)>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.query_row(
            "SELECT algorithm, fingerprint FROM ssh_known_hosts WHERE host_port = ?1",
            params![host_port],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|e| map_sqlite_err("get_ssh_host_fingerprint", e))
    }

    pub fn upsert_ssh_host_fingerprint(
        &self,
        host_port: &str,
        algorithm: &str,
        fingerprint: &str,
    ) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO ssh_known_hosts (host_port, algorithm, fingerprint, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(host_port) DO UPDATE SET
                 algorithm = excluded.algorithm,
                 fingerprint = excluded.fingerprint,
                 last_seen_at = excluded.last_seen_at",
            params![host_port, algorithm, fingerprint, now],
        )
        .map_err(|e| map_sqlite_err("upsert_ssh_host_fingerprint", e))?;
        Ok(())
    }

    pub fn delete_ssh_host_fingerprint(&self, host_port: &str) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.execute(
            "DELETE FROM ssh_known_hosts WHERE host_port = ?1",
            params![host_port],
        )
        .map_err(|e| map_sqlite_err("delete_ssh_host_fingerprint", e))?;
        Ok(())
    }

    pub fn load_workspace_drafts(&self) -> AppResult<WorkspaceDraftSnapshot> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, connection_id, database_name, sql_text, limit_value,
                        script_path, is_active, updated_at
                 FROM workspace_drafts
                 ORDER BY sort_order ASC",
            )
            .map_err(|e| map_sqlite_err("load_workspace_drafts prepare", e))?;
        let rows = stmt
            .query_map([], |row| {
                let lim: Option<i64> = row.get(5)?;
                let updated: i64 = row.get(8)?;
                Ok((
                    WorkspaceDraftTab {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        connection_id: row.get(2)?,
                        database: row.get(3)?,
                        sql: row.get(4)?,
                        limit: lim.map(|n| n.max(0) as u32),
                        script_path: row.get(6)?,
                        is_active: row.get::<_, i64>(7)? != 0,
                    },
                    updated,
                ))
            })
            .map_err(|e| map_sqlite_err("load_workspace_drafts query", e))?;

        let mut tabs = Vec::new();
        let mut latest_updated = 0i64;
        for item in rows {
            let (tab, updated) = item.map_err(|e| map_sqlite_err("load_workspace_drafts row", e))?;
            if updated > latest_updated {
                latest_updated = updated;
            }
            tabs.push(tab);
        }
        Ok(WorkspaceDraftSnapshot {
            tabs,
            updated_at: latest_updated,
        })
    }

    pub fn save_workspace_drafts(&self, snapshot: &WorkspaceDraftSnapshot) -> AppResult<()> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let tx = conn
            .transaction()
            .map_err(|e| map_sqlite_err("save_workspace_drafts tx", e))?;
        tx.execute("DELETE FROM workspace_drafts", [])
            .map_err(|e| map_sqlite_err("save_workspace_drafts clear", e))?;

        let now = Utc::now().timestamp_millis();
        for (idx, tab) in snapshot.tabs.iter().take(MAX_DRAFT_TABS).enumerate() {
            let sql_slice = if tab.sql.len() > MAX_DRAFT_SQL_BYTES {
                let mut end = MAX_DRAFT_SQL_BYTES;
                while end > 0 && !tab.sql.is_char_boundary(end) {
                    end -= 1;
                }
                &tab.sql[..end]
            } else {
                tab.sql.as_str()
            };
            tx.execute(
                "INSERT INTO workspace_drafts (
                    id, title, connection_id, database_name, sql_text, limit_value,
                    script_path, is_active, sort_order, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    tab.id,
                    tab.title,
                    tab.connection_id,
                    tab.database,
                    sql_slice,
                    tab.limit.map(i64::from),
                    tab.script_path,
                    if tab.is_active { 1 } else { 0 },
                    idx as i32,
                    now,
                ],
            )
            .map_err(|e| map_sqlite_err("save_workspace_drafts insert", e))?;
        }
        tx.commit()
            .map_err(|e| map_sqlite_err("save_workspace_drafts commit", e))?;
        Ok(())
    }

    /// Clears query history and workspace SQL drafts while keeping connections & OS keyring intact.
    pub fn clear_local_history_and_drafts(&self) -> AppResult<ClearLocalDataResult> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        let tx = conn
            .transaction()
            .map_err(|e| map_sqlite_err("clear_local_history_and_drafts tx", e))?;
        let cleared_history = tx
            .execute("DELETE FROM query_history", [])
            .map_err(|e| map_sqlite_err("clear_local_history_and_drafts history", e))?
            as u64;
        let cleared_drafts = tx
            .execute("DELETE FROM workspace_drafts", [])
            .map_err(|e| map_sqlite_err("clear_local_history_and_drafts drafts", e))?
            as u64;
        tx.commit()
            .map_err(|e| map_sqlite_err("clear_local_history_and_drafts commit", e))?;
        Ok(ClearLocalDataResult {
            cleared_history,
            cleared_drafts,
        })
    }

    pub fn get_preference(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        conn.query_row(
            "SELECT value FROM app_preferences WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| map_sqlite_err("get_preference", e))
    }

    pub fn set_preference(&self, key: &str, value: Option<&str>) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("SQLite mutex poisoned"))?;
        match value.map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => {
                let now = Utc::now().timestamp_millis();
                conn.execute(
                    "INSERT INTO app_preferences (key, value, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET
                         value = excluded.value,
                         updated_at = excluded.updated_at",
                    params![key, v, now],
                )
                .map_err(|e| map_sqlite_err("set_preference upsert", e))?;
            }
            None => {
                conn.execute("DELETE FROM app_preferences WHERE key = ?1", params![key])
                    .map_err(|e| map_sqlite_err("set_preference delete", e))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_conn(id: &str, name: &str, sort_order: i32) -> ConnectionConfig {
        ConnectionConfig {
            id: id.to_string(),
            name: name.to_string(),
            engine: EngineType::Mysql,
            env: EnvTag::Dev,
            color: None,
            host: "127.0.0.1".to_string(),
            port: 3306,
            username: "root".to_string(),
            default_database: Some("test".to_string()),
            use_tls: false,
            has_password: true,
            ssh: None,
            read_only_guard: false,
            sort_order,
        }
    }

    #[test]
    fn connection_crud_roundtrip() {
        let store = SqliteStore::open_in_memory().unwrap();
        let mut c1 = sample_conn("c1", "First", 1);
        store.upsert_connection(&c1).unwrap();
        store
            .upsert_connection(&ConnectionConfig {
                engine: EngineType::Clickhouse,
                port: 8123,
                ..sample_conn("c2", "Second CH", 2)
            })
            .unwrap();
        store
            .upsert_connection(&ConnectionConfig {
                engine: EngineType::Duckdb,
                env: EnvTag::Local,
                host: ":memory:".to_string(),
                port: 0,
                username: String::new(),
                default_database: Some("main".to_string()),
                ..sample_conn("c3", "Third DuckDB", 3)
            })
            .unwrap();

        let list = store.list_connections().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, "c1");
        assert_eq!(list[1].engine, EngineType::Clickhouse);
        assert_eq!(list[2].engine, EngineType::Duckdb);
        assert_eq!(list[2].host, ":memory:");

        c1.name = "First Updated".to_string();
        store.upsert_connection(&c1).unwrap();
        let fetched = store.get_connection("c1").unwrap().unwrap();
        assert_eq!(fetched.name, "First Updated");

        store.delete_connection("c1").unwrap();
        assert!(store.get_connection("c1").unwrap().is_none());
        assert_eq!(store.list_connections().unwrap().len(), 2);
    }

    #[test]
    fn query_history_ordering_and_clear() {
        let store = SqliteStore::open_in_memory().unwrap();
        for i in 0..3 {
            store
                .insert_query_history(&QueryHistoryEntry {
                    id: format!("h{i}"),
                    connection_id: if i == 2 { "c2" } else { "c1" }.to_string(),
                    database: Some("db".to_string()),
                    sql: format!("SELECT {i}"),
                    elapsed_ms: 10 + i,
                    row_count: Some(i as usize),
                    status: "ok".to_string(),
                    error_message: None,
                    executed_at: 1000 + i as i64,
                })
                .unwrap();
        }

        let all = store.list_query_history(None, 10).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "h2");

        let c1_only = store.list_query_history(Some("c1"), 10).unwrap();
        assert_eq!(c1_only.len(), 2);
        assert_eq!(c1_only[0].id, "h1");

        store.clear_query_history(Some("c1")).unwrap();
        assert_eq!(store.list_query_history(None, 10).unwrap().len(), 1);
        store.clear_query_history(None).unwrap();
        assert!(store.list_query_history(None, 10).unwrap().is_empty());
    }

    #[test]
    fn drain_legacy_schema_cache_is_noop_on_fresh_db() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert!(store.drain_legacy_schema_cache().unwrap().is_empty());
    }

    #[test]
    fn script_roots_and_bindings_rename_delete() {
        let store = SqliteStore::open_in_memory().unwrap();
        store
            .add_script_root(&ScriptRoot {
                id: "r1".to_string(),
                name: "sql".to_string(),
                path: "/demo/sql".to_string(),
            })
            .unwrap();
        assert_eq!(store.list_script_roots().unwrap().len(), 1);

        store
            .upsert_script_binding(&ScriptBinding {
                path: "/demo/sql/bi/daily.sql".to_string(),
                connection_id: "c1".to_string(),
                database: Some("analytics".to_string()),
            })
            .unwrap();
        store
            .rename_script_bindings("/demo/sql/bi", "/demo/sql/bi_v2")
            .unwrap();

        let bindings = store.list_script_bindings().unwrap();
        assert!(!bindings.contains_key("/demo/sql/bi/daily.sql"));
        assert_eq!(
            bindings.get("/demo/sql/bi_v2/daily.sql").unwrap().connection_id,
            "c1"
        );

        store.delete_script_bindings("/demo/sql/bi_v2").unwrap();
        assert!(store.list_script_bindings().unwrap().is_empty());

        store.remove_script_root("r1").unwrap();
        assert!(store.list_script_roots().unwrap().is_empty());
    }

    #[test]
    fn ssh_known_hosts_roundtrip() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert!(store
            .get_ssh_host_fingerprint("bastion.example.com:22")
            .unwrap()
            .is_none());

        store
            .upsert_ssh_host_fingerprint("bastion.example.com:22", "ssh-ed25519", "SHA256:abc123")
            .unwrap();
        let saved = store
            .get_ssh_host_fingerprint("bastion.example.com:22")
            .unwrap()
            .unwrap();
        assert_eq!(saved, ("ssh-ed25519".to_string(), "SHA256:abc123".to_string()));

        store
            .upsert_ssh_host_fingerprint("bastion.example.com:22", "ssh-ed25519", "SHA256:xyz789")
            .unwrap();
        let updated = store
            .get_ssh_host_fingerprint("bastion.example.com:22")
            .unwrap()
            .unwrap();
        assert_eq!(updated.1, "SHA256:xyz789");

        store
            .delete_ssh_host_fingerprint("bastion.example.com:22")
            .unwrap();
        assert!(store
            .get_ssh_host_fingerprint("bastion.example.com:22")
            .unwrap()
            .is_none());
    }

    #[test]
    fn workspace_drafts_roundtrip_and_privacy_clear() {
        let store = SqliteStore::open_in_memory().unwrap();
        store.upsert_connection(&sample_conn("c1", "Keep Me", 0)).unwrap();
        store
            .insert_query_history(&QueryHistoryEntry {
                id: "h1".to_string(),
                connection_id: "c1".to_string(),
                database: Some("app".to_string()),
                sql: "SELECT 1".to_string(),
                elapsed_ms: 5,
                row_count: Some(1),
                status: "ok".to_string(),
                error_message: None,
                executed_at: 1000,
            })
            .unwrap();

        let snap = WorkspaceDraftSnapshot {
            tabs: vec![
                WorkspaceDraftTab {
                    id: "t1".to_string(),
                    title: "查询 1".to_string(),
                    connection_id: "c1".to_string(),
                    database: "app".to_string(),
                    sql: "SELECT id FROM users LIMIT 10;".to_string(),
                    limit: Some(200),
                    script_path: None,
                    is_active: true,
                },
                WorkspaceDraftTab {
                    id: "t2".to_string(),
                    title: "报表.sql".to_string(),
                    connection_id: "c1".to_string(),
                    database: "bi".to_string(),
                    sql: "SELECT count(*) FROM orders;".to_string(),
                    limit: None,
                    script_path: Some("/demo/sql/报表.sql".to_string()),
                    is_active: false,
                },
            ],
            updated_at: 0,
        };
        store.save_workspace_drafts(&snap).unwrap();

        let loaded = store.load_workspace_drafts().unwrap();
        assert_eq!(loaded.tabs.len(), 2);
        assert_eq!(loaded.tabs[0].id, "t1");
        assert!(loaded.tabs[0].is_active);
        assert_eq!(loaded.tabs[1].limit, None);

        let cleared = store.clear_local_history_and_drafts().unwrap();
        assert_eq!(cleared.cleared_history, 1);
        assert_eq!(cleared.cleared_drafts, 2);
        assert!(store.load_workspace_drafts().unwrap().tabs.is_empty());
        assert!(store.list_query_history(None, 10).unwrap().is_empty());
        // Connection metadata must be preserved!
        assert!(store.get_connection("c1").unwrap().is_some());
    }

    #[test]
    fn app_preferences_roundtrip_and_clear() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert_eq!(store.get_preference("ignored_update_version").unwrap(), None);

        store
            .set_preference("ignored_update_version", Some("0.6.0"))
            .unwrap();
        assert_eq!(
            store.get_preference("ignored_update_version").unwrap().as_deref(),
            Some("0.6.0")
        );

        store
            .set_preference("ignored_update_version", Some("0.7.0"))
            .unwrap();
        assert_eq!(
            store.get_preference("ignored_update_version").unwrap().as_deref(),
            Some("0.7.0")
        );

        store.set_preference("ignored_update_version", None).unwrap();
        assert_eq!(store.get_preference("ignored_update_version").unwrap(), None);
    }
}
