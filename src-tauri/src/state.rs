use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sysinfo::{get_current_pid, ProcessesToUpdate, System};
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

use crate::engines::{ClickHouseEngine, DatabaseEngine, DuckDbEngine, MysqlEngine};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{ConnectionConfig, EngineType};
use crate::storage::{keyring, SchemaCacheStore, SqliteStore};
use crate::tunnel::{RusshTunnelProvider, TunnelProvider};

pub struct ActiveQueryEntry {
    pub connection_id: String,
    pub cancel_token: CancellationToken,
}

struct CachedEngine {
    engine: Arc<dyn DatabaseEngine>,
    tunnel_id: Option<String>,
    idle_ttl: Option<Duration>,
    last_used: Mutex<Instant>,
}

/// Shared application state injected into Tauri commands.
pub struct AppState {
    pub sqlite: Arc<SqliteStore>,
    pub schema_cache: Arc<SchemaCacheStore>,
    pub duckdb_temp_dir: PathBuf,
    pub tunnel_provider: Arc<RusshTunnelProvider>,
    engines: RwLock<HashMap<String, CachedEngine>>,
    pub active_queries: Arc<RwLock<HashMap<String, ActiveQueryEntry>>>,
    pub sys: Mutex<System>,
}

impl AppState {
    pub fn new(
        sqlite: SqliteStore,
        schema_cache: SchemaCacheStore,
        duckdb_temp_dir: PathBuf,
    ) -> Self {
        let sqlite = Arc::new(sqlite);
        Self {
            tunnel_provider: Arc::new(RusshTunnelProvider::new(Arc::clone(&sqlite))),
            sqlite,
            schema_cache: Arc::new(schema_cache),
            duckdb_temp_dir,
            engines: RwLock::new(HashMap::new()),
            active_queries: Arc::new(RwLock::new(HashMap::new())),
            sys: Mutex::new(System::new()),
        }
    }

    fn idle_ttl_for(config: &ConnectionConfig) -> Option<Duration> {
        if config.engine == EngineType::Duckdb {
            let trimmed = config.host.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(":memory:") {
                // Keep :memory: connections alive so user's temp tables aren't silently wiped.
                None
            } else {
                // Release file-backed DuckDB handles promptly on Windows (3 min idle).
                Some(Duration::from_secs(180))
            }
        } else {
            Some(Duration::from_secs(900))
        }
    }

    pub fn build_engine(
        &self,
        config: ConnectionConfig,
        password: Option<String>,
    ) -> AppResult<Arc<dyn DatabaseEngine>> {
        match config.engine {
            EngineType::Mysql => Ok(Arc::new(MysqlEngine::new(config, password)?)),
            EngineType::Clickhouse => Ok(Arc::new(ClickHouseEngine::new(config, password)?)),
            EngineType::Duckdb => Ok(Arc::new(DuckDbEngine::new_with_temp_dir(
                config,
                self.duckdb_temp_dir.clone(),
            )?)),
        }
    }

    pub async fn get_or_create_engine(
        &self,
        connection_id: &str,
    ) -> AppResult<Arc<dyn DatabaseEngine>> {
        {
            let map = self.engines.read().await;
            if let Some(entry) = map.get(connection_id) {
                if let Ok(mut t) = entry.last_used.lock() {
                    *t = Instant::now();
                }
                return Ok(Arc::clone(&entry.engine));
            }
        }

        let config = self
            .sqlite
            .get_connection(connection_id)?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    format!("Connection '{connection_id}' not found"),
                )
            })?;
        let password = keyring::get_db_password(connection_id).unwrap_or(None);

        // Open SSH tunnel transparently before creating engine pool
        let mut effective_cfg = config.clone();
        let mut tunnel_id: Option<String> = None;
        if config.engine.supports_ssh_tunnel() {
            if let Some(ssh_cfg) = config.ssh.as_ref().filter(|s| s.enabled) {
                let ssh_secret = keyring::get_ssh_secret(connection_id).unwrap_or(None);
                let endpoint = self
                    .tunnel_provider
                    .open_tunnel(ssh_cfg, ssh_secret.as_deref(), &config.host, config.port)
                    .await?;
                effective_cfg.host = endpoint.local_host;
                effective_cfg.port = endpoint.local_port;
                tunnel_id = Some(endpoint.tunnel_id);
            }
        }

        let idle_ttl = Self::idle_ttl_for(&config);
        let engine = match self.build_engine(effective_cfg, password) {
            Ok(eng) => eng,
            Err(err) => {
                if let Some(tid) = tunnel_id {
                    let _ = self.tunnel_provider.close_tunnel(&tid).await;
                }
                return Err(err);
            }
        };

        let mut map = self.engines.write().await;
        if let Some(existing) = map.get(connection_id) {
            // Another task initialized first; cleanly tear down our duplicate
            let extra_engine = engine;
            let extra_tid = tunnel_id;
            let ret = Arc::clone(&existing.engine);
            drop(map);
            let _ = extra_engine.disconnect().await;
            if let Some(tid) = extra_tid {
                let _ = self.tunnel_provider.close_tunnel(&tid).await;
            }
            return Ok(ret);
        }

        map.insert(
            connection_id.to_string(),
            CachedEngine {
                engine: Arc::clone(&engine),
                tunnel_id,
                idle_ttl,
                last_used: Mutex::new(Instant::now()),
            },
        );
        Ok(engine)
    }

    pub async fn invalidate_engine(&self, connection_id: &str) {
        let removed = {
            let mut map = self.engines.write().await;
            map.remove(connection_id)
        };
        if let Some(entry) = removed {
            let _ = entry.engine.disconnect().await;
            if let Some(tid) = entry.tunnel_id {
                let _ = self.tunnel_provider.close_tunnel(&tid).await;
            }
        }
    }

    /// Evicts cached engine pools & SSH tunnels that exceed their per-engine idle TTL
    /// and do not currently have an executing query. `:memory:` DuckDB is exempt.
    pub async fn reap_idle_engines(&self) -> usize {
        let active_conns: std::collections::HashSet<String> = {
            let aq = self.active_queries.read().await;
            aq.values().map(|e| e.connection_id.clone()).collect()
        };

        let expired_ids: Vec<String> = {
            let map = self.engines.read().await;
            map.iter()
                .filter(|(id, entry)| {
                    if active_conns.contains(*id) {
                        return false;
                    }
                    let Some(max_idle) = entry.idle_ttl else {
                        return false;
                    };
                    entry
                        .last_used
                        .lock()
                        .map(|t| t.elapsed() > max_idle)
                        .unwrap_or(false)
                })
                .map(|(id, _)| id.clone())
                .collect()
        };

        let mut reaped = 0;
        for id in expired_ids {
            self.invalidate_engine(&id).await;
            reaped += 1;
        }
        reaped
    }

    /// Disconnects all cached engine pools and closes every SSH tunnel cleanly.
    pub async fn shutdown_all(&self) {
        let entries: Vec<CachedEngine> = {
            let mut map = self.engines.write().await;
            map.drain().map(|(_, v)| v).collect()
        };
        for entry in entries {
            let _ = entry.engine.disconnect().await;
            if let Some(tid) = entry.tunnel_id {
                let _ = self.tunnel_provider.close_tunnel(&tid).await;
            }
        }
        self.tunnel_provider.close_all().await;
    }

    /// Current backend process resident memory in megabytes.
    pub fn current_memory_mb(&self) -> f64 {
        let Ok(pid) = get_current_pid() else {
            return 0.0;
        };
        let Ok(mut sys) = self.sys.lock() else {
            return 0.0;
        };
        sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        sys.process(pid)
            .map(|p| (p.memory() as f64) / (1024.0 * 1024.0))
            .unwrap_or(0.0)
    }
}
