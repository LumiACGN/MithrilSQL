use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{CachedDatabaseSnapshot, SchemaCacheSnapshot};

/// Dedicated local-only SQLite store for rebuildable autocomplete schema cache.
/// Stored under `app_local_data_dir()` (`AppData\Local\...` on Windows) so it is
/// physically separated from durable user metadata/history in `AppData\Roaming`.
pub struct SchemaCacheStore {
    conn: Mutex<Connection>,
}

fn map_cache_err(ctx: &str, err: rusqlite::Error) -> AppError {
    AppError::new(ErrorCode::Internal, format!("Schema cache SQLite error during {ctx}"))
        .with_detail(err.to_string())
}

impl SchemaCacheStore {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                AppError::new(ErrorCode::FsError, "Failed to create local cache directory")
                    .with_detail(e.to_string())
            })?;
        }
        let conn = Connection::open(db_path).map_err(|e| map_cache_err("open", e))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory().map_err(|e| map_cache_err("open_in_memory", e))?;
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
            .map_err(|_| AppError::internal("Schema cache mutex poisoned"))?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;

            CREATE TABLE IF NOT EXISTS schema_cache (
                connection_id TEXT PRIMARY KEY,
                snapshot_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            "#,
        )
        .map_err(|e| map_cache_err("init_schema", e))?;
        Ok(())
    }

    pub fn get_schema_cache_snapshot(
        &self,
        connection_id: &str,
    ) -> AppResult<Option<SchemaCacheSnapshot>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("Schema cache mutex poisoned"))?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT snapshot_json FROM schema_cache WHERE connection_id = ?1",
                params![connection_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| map_cache_err("get_schema_cache_snapshot", e))?;
        let Some(json) = raw else {
            return Ok(None);
        };
        let snapshot = serde_json::from_str::<SchemaCacheSnapshot>(&json)
            .map_err(|e| AppError::internal(format!("Corrupt schema cache JSON: {e}")))?;
        Ok(Some(snapshot))
    }

    pub fn upsert_schema_cache_snapshot(&self, snapshot: &SchemaCacheSnapshot) -> AppResult<()> {
        let json = serde_json::to_string(snapshot)
            .map_err(|e| AppError::internal(format!("Failed to serialize schema cache: {e}")))?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("Schema cache mutex poisoned"))?;
        conn.execute(
            "INSERT INTO schema_cache (connection_id, snapshot_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(connection_id) DO UPDATE SET
                 snapshot_json = excluded.snapshot_json,
                 updated_at = excluded.updated_at",
            params![snapshot.connection_id, json, snapshot.updated_at],
        )
        .map_err(|e| map_cache_err("upsert_schema_cache_snapshot", e))?;
        Ok(())
    }

    pub fn merge_database_schema_cache(
        &self,
        connection_id: &str,
        db_snapshot: CachedDatabaseSnapshot,
    ) -> AppResult<SchemaCacheSnapshot> {
        let now = Utc::now().timestamp_millis();
        let mut current = self
            .get_schema_cache_snapshot(connection_id)?
            .unwrap_or(SchemaCacheSnapshot {
                connection_id: connection_id.to_string(),
                updated_at: now,
                databases: Vec::new(),
            });

        if let Some(existing) = current
            .databases
            .iter_mut()
            .find(|d| d.name == db_snapshot.name)
        {
            *existing = db_snapshot;
        } else {
            current.databases.push(db_snapshot);
            current.databases.sort_by(|a, b| a.name.cmp(&b.name));
        }
        current.updated_at = now;
        self.upsert_schema_cache_snapshot(&current)?;
        Ok(current)
    }

    pub fn delete_connection_cache(&self, connection_id: &str) -> AppResult<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("Schema cache mutex poisoned"))?;
        conn.execute(
            "DELETE FROM schema_cache WHERE connection_id = ?1",
            params![connection_id],
        )
        .map_err(|e| map_cache_err("delete_connection_cache", e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CachedColumnSnapshot, CachedTableSnapshot};

    #[test]
    fn schema_cache_save_merge_reload_and_delete() {
        let store = SchemaCacheStore::open_in_memory().unwrap();
        assert!(store.get_schema_cache_snapshot("c1").unwrap().is_none());

        let snap = SchemaCacheSnapshot {
            connection_id: "c1".to_string(),
            updated_at: 100,
            databases: vec![CachedDatabaseSnapshot {
                name: "alpha".to_string(),
                tables: vec![CachedTableSnapshot {
                    name: "users".to_string(),
                    comment: Some("Users table".to_string()),
                    columns: vec![CachedColumnSnapshot {
                        name: "id".to_string(),
                        raw_type: "bigint".to_string(),
                        comment: None,
                    }],
                }],
            }],
        };
        store.upsert_schema_cache_snapshot(&snap).unwrap();

        let merged = store
            .merge_database_schema_cache(
                "c1",
                CachedDatabaseSnapshot {
                    name: "beta".to_string(),
                    tables: vec![CachedTableSnapshot {
                        name: "orders".to_string(),
                        comment: None,
                        columns: vec![],
                    }],
                },
            )
            .unwrap();
        assert_eq!(merged.databases.len(), 2);
        assert_eq!(merged.databases[0].name, "alpha");
        assert_eq!(merged.databases[1].name, "beta");

        let reloaded = store.get_schema_cache_snapshot("c1").unwrap().unwrap();
        assert_eq!(reloaded.databases.len(), 2);

        store.delete_connection_cache("c1").unwrap();
        assert!(store.get_schema_cache_snapshot("c1").unwrap().is_none());
    }
}
