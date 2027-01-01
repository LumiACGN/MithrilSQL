use tauri::State;
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::{ConnectionConfig, ConnectionTestResult, SaveConnectionRequest};
use crate::state::AppState;
use crate::storage::keyring;
use crate::tunnel::TunnelProvider;

#[tauri::command]
pub async fn list_connections(state: State<'_, AppState>) -> AppResult<Vec<ConnectionConfig>> {
    state.sqlite.list_connections()
}

#[tauri::command]
pub async fn save_connection(
    state: State<'_, AppState>,
    req: SaveConnectionRequest,
) -> AppResult<ConnectionConfig> {
    let conn_id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let existing = state.sqlite.get_connection(&conn_id)?;

    let has_password = if let Some(ref pw) = req.password {
        if !pw.is_empty() {
            keyring::set_db_password(&conn_id, pw)?;
            true
        } else {
            existing.as_ref().map(|c| c.has_password).unwrap_or(false)
        }
    } else {
        existing.as_ref().map(|c| c.has_password).unwrap_or(false)
    };

    if let Some(ref secret) = req.ssh_secret {
        if !secret.is_empty() {
            keyring::set_ssh_secret(&conn_id, secret)?;
        }
    }

    let sort_order = req
        .sort_order
        .or_else(|| existing.as_ref().map(|c| c.sort_order))
        .unwrap_or(state.sqlite.next_sort_order()?);

    let config = ConnectionConfig {
        id: conn_id.clone(),
        name: req.name.trim().to_string(),
        engine: req.engine,
        env: req.env,
        color: req.color,
        host: req.host.trim().to_string(),
        port: req.port,
        username: req.username.trim().to_string(),
        default_database: req
            .default_database
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        use_tls: req.use_tls,
        has_password,
        ssh: req.ssh,
        read_only_guard: req.read_only_guard,
        sort_order,
    };

    state.sqlite.upsert_connection(&config)?;
    // Drop cached pool & SSH tunnel so updated settings take effect immediately.
    state.invalidate_engine(&conn_id).await;
    Ok(config)
}

#[tauri::command]
pub async fn delete_connection(
    state: State<'_, AppState>,
    connection_id: String,
) -> AppResult<()> {
    state.invalidate_engine(&connection_id).await;
    let _ = keyring::delete_db_password(&connection_id);
    let _ = keyring::delete_ssh_secret(&connection_id);
    let _ = state.schema_cache.delete_connection_cache(&connection_id);
    state.sqlite.delete_connection(&connection_id)
}

#[tauri::command]
pub async fn test_connection(
    state: State<'_, AppState>,
    req: SaveConnectionRequest,
) -> AppResult<ConnectionTestResult> {
    let existing_id = req.id.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let password = if let Some(ref pw) = req.password {
        if !pw.is_empty() {
            Some(pw.clone())
        } else if let Some(id) = existing_id {
            keyring::get_db_password(id).unwrap_or(None)
        } else {
            None
        }
    } else if let Some(id) = existing_id {
        keyring::get_db_password(id).unwrap_or(None)
    } else {
        None
    };

    let mut target_host = req.host.trim().to_string();
    let mut target_port = req.port;
    let mut temp_tunnel_id: Option<String> = None;

    if req.engine != crate::models::EngineType::Duckdb {
        if let Some(ssh_cfg) = req.ssh.as_ref().filter(|s| s.enabled) {
            let ssh_secret = if let Some(ref s) = req.ssh_secret {
                if !s.is_empty() {
                    Some(s.clone())
                } else if let Some(id) = existing_id {
                    keyring::get_ssh_secret(id).unwrap_or(None)
                } else {
                    None
                }
            } else if let Some(id) = existing_id {
                keyring::get_ssh_secret(id).unwrap_or(None)
            } else {
                None
            };

            let endpoint = state
                .tunnel_provider
                .open_tunnel(ssh_cfg, ssh_secret.as_deref(), &target_host, target_port)
                .await?;
            target_host = endpoint.local_host;
            target_port = endpoint.local_port;
            temp_tunnel_id = Some(endpoint.tunnel_id);
        }
    }

    let temp_cfg = ConnectionConfig {
        id: "__test__".to_string(),
        name: req.name,
        engine: req.engine,
        env: req.env,
        color: req.color,
        host: target_host,
        port: target_port,
        username: req.username.trim().to_string(),
        default_database: req
            .default_database
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        use_tls: req.use_tls,
        has_password: password.is_some(),
        ssh: req.ssh,
        read_only_guard: req.read_only_guard,
        sort_order: 0,
    };

    let res = match AppState::build_engine(temp_cfg, password) {
        Ok(engine) => {
            let test_res = engine.test_connection().await;
            let _ = engine.disconnect().await;
            test_res
        }
        Err(e) => Err(e),
    };

    if let Some(tid) = temp_tunnel_id {
        let _ = state.tunnel_provider.close_tunnel(&tid).await;
    }

    res
}

#[tauri::command]
pub async fn disconnect_connection(
    state: State<'_, AppState>,
    connection_id: String,
) -> AppResult<()> {
    state.invalidate_engine(&connection_id).await;
    Ok(())
}

#[tauri::command]
pub async fn disconnect_all_connections(state: State<'_, AppState>) -> AppResult<()> {
    state.shutdown_all().await;
    Ok(())
}

#[tauri::command]
pub async fn reset_ssh_host_key(
    state: State<'_, AppState>,
    host: String,
    port: u16,
) -> AppResult<()> {
    let host_port = format!("{}:{}", host.trim().to_ascii_lowercase(), port);
    state.sqlite.delete_ssh_host_fingerprint(&host_port)
}
