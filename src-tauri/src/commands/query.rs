use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use tauri::State;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::{AppResult, ErrorCode};
use crate::models::{
    BrowseTableRequest, EstimateTableRowsRequest, ExecuteQueryRequest, ExplainQueryRequest,
    ExplainResult, QueryHistoryEntry, QueryResult, TableBrowseResult, TableRowCountResult,
};
use crate::state::{ActiveQueryEntry, AppState};

struct ActiveQueryGuard {
    map: Arc<RwLock<HashMap<String, ActiveQueryEntry>>>,
    query_id: Option<String>,
}

impl ActiveQueryGuard {
    fn disarm(&mut self) {
        self.query_id = None;
    }
}

impl Drop for ActiveQueryGuard {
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

#[tauri::command]
pub async fn execute_query(
    state: State<'_, AppState>,
    req: ExecuteQueryRequest,
) -> AppResult<QueryResult> {
    // Authoritative backend read-only enforcement (before acquiring engine / executing SQL)
    if let Some(conn) = state.sqlite.get_connection(&req.connection_id)? {
        if conn.read_only_guard {
            crate::engines::guard::check_read_only_sql(&req.sql)?;
        }
    }

    let engine = state.get_or_create_engine(&req.connection_id).await?;
    let cancel_token = CancellationToken::new();
    let started = Instant::now();

    {
        let mut map = state.active_queries.write().await;
        map.insert(
            req.query_id.clone(),
            ActiveQueryEntry {
                connection_id: req.connection_id.clone(),
                cancel_token: cancel_token.clone(),
            },
        );
    }
    let mut query_guard = ActiveQueryGuard {
        map: Arc::clone(&state.active_queries),
        query_id: Some(req.query_id.clone()),
    };

    let outcome = engine.execute_query(&req, cancel_token).await;

    {
        let mut map = state.active_queries.write().await;
        map.remove(&req.query_id);
    }
    query_guard.disarm();

    // Record query history best-effort
    let elapsed_ms = match &outcome {
        Ok(res) => res.stats.elapsed_ms,
        Err(_) => started.elapsed().as_millis() as u64,
    };
    let (status, row_count, error_message) = match &outcome {
        Ok(res) => ("ok", Some(res.stats.row_count), None),
        Err(err) if err.code == ErrorCode::Cancelled => {
            ("cancelled", None, Some(err.message.clone()))
        }
        Err(err) => ("error", None, Some(err.message.clone())),
    };
    let _ = state.sqlite.insert_query_history(&QueryHistoryEntry {
        id: Uuid::new_v4().to_string(),
        connection_id: req.connection_id,
        database: req.database,
        sql: req.sql,
        elapsed_ms,
        row_count,
        status: status.to_string(),
        error_message,
        executed_at: Utc::now().timestamp_millis(),
    });

    outcome
}

#[tauri::command]
pub async fn browse_table_data(
    state: State<'_, AppState>,
    req: BrowseTableRequest,
) -> AppResult<TableBrowseResult> {
    let engine = state.get_or_create_engine(&req.connection_id).await?;
    let cancel_token = CancellationToken::new();

    {
        let mut map = state.active_queries.write().await;
        map.insert(
            req.query_id.clone(),
            ActiveQueryEntry {
                connection_id: req.connection_id.clone(),
                cancel_token: cancel_token.clone(),
            },
        );
    }
    let mut query_guard = ActiveQueryGuard {
        map: Arc::clone(&state.active_queries),
        query_id: Some(req.query_id.clone()),
    };

    let outcome = engine.browse_table_data(&req, cancel_token).await;

    {
        let mut map = state.active_queries.write().await;
        map.remove(&req.query_id);
    }
    query_guard.disarm();

    outcome
}

#[tauri::command]
pub async fn estimate_table_rows(
    state: State<'_, AppState>,
    req: EstimateTableRowsRequest,
) -> AppResult<TableRowCountResult> {
    let engine = state.get_or_create_engine(&req.connection_id).await?;
    engine.estimate_table_rows(&req).await
}

#[tauri::command]
pub async fn explain_query(
    state: State<'_, AppState>,
    req: ExplainQueryRequest,
) -> AppResult<ExplainResult> {
    let engine = state.get_or_create_engine(&req.connection_id).await?;
    let cancel_token = CancellationToken::new();

    {
        let mut map = state.active_queries.write().await;
        map.insert(
            req.query_id.clone(),
            ActiveQueryEntry {
                connection_id: req.connection_id.clone(),
                cancel_token: cancel_token.clone(),
            },
        );
    }
    let mut query_guard = ActiveQueryGuard {
        map: Arc::clone(&state.active_queries),
        query_id: Some(req.query_id.clone()),
    };

    let outcome = engine.explain_query(&req, cancel_token).await;

    {
        let mut map = state.active_queries.write().await;
        map.remove(&req.query_id);
    }
    query_guard.disarm();

    outcome
}

#[tauri::command]
pub async fn cancel_query(state: State<'_, AppState>, query_id: String) -> AppResult<bool> {
    let entry = {
        let map = state.active_queries.read().await;
        map.get(&query_id).map(|e| (e.connection_id.clone(), e.cancel_token.clone()))
    };
    if let Some((connection_id, token)) = entry {
        token.cancel();
        if let Ok(engine) = state.get_or_create_engine(&connection_id).await {
            let _ = engine.cancel_query(&query_id).await;
        }
        Ok(true)
    } else {
        Ok(false)
    }
}
