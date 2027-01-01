use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, State};
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::export::ExportSink;
use crate::models::{
    ExportProgressEvent, ExportQueryRequest, ExportSource, ExportSummary, WriteTextExportRequest,
};
use crate::state::{ActiveQueryEntry, AppState};

const PROGRESS_EVENT_NAME: &str = "export:progress";
const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

struct ActiveExportGuard {
    map: Arc<RwLock<HashMap<String, ActiveQueryEntry>>>,
    export_id: Option<String>,
}

impl ActiveExportGuard {
    fn disarm(&mut self) {
        self.export_id = None;
    }
}

impl Drop for ActiveExportGuard {
    fn drop(&mut self) {
        if let Some(id) = self.export_id.take() {
            if let Ok(mut map) = self.map.try_write() {
                map.remove(&id);
            } else {
                let map = Arc::clone(&self.map);
                tokio::spawn(async move {
                    map.write().await.remove(&id);
                });
            }
        }
    }
}

fn validate_output_path(raw: &str) -> AppResult<&Path> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Export output path is empty",
        ));
    }
    let path = Path::new(trimmed);
    if path.exists() && path.is_dir() {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Export output path points to a directory",
        ));
    }
    Ok(path)
}

#[tauri::command]
pub async fn export_query_to_file(
    app: AppHandle,
    state: State<'_, AppState>,
    req: ExportQueryRequest,
) -> AppResult<ExportSummary> {
    let output_path = validate_output_path(&req.output_path)?.to_path_buf();

    // Enforce read-only guard on free-SQL exports as final backend barrier,
    // and capture the connection engine for dialect-aware SQL INSERT escaping.
    let mut conn_engine = crate::models::EngineType::Mysql;
    if let Some(conn) = state.sqlite.get_connection(&req.connection_id)? {
        conn_engine = conn.engine;
        if conn.read_only_guard {
            if let ExportSource::Sql { ref sql, .. } = req.source {
                crate::engines::guard::check_read_only_sql(sql)?;
            }
        }
    }

    let engine = state.get_or_create_engine(&req.connection_id).await?;
    let file = File::create(&output_path).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to create export file").with_detail(e.to_string())
    })?;

    let export_id = req.export_id.clone();
    let app_for_progress = app.clone();
    let id_for_progress = export_id.clone();
    let sink = Arc::new(Mutex::new(ExportSink::new_for_engine(
        file,
        req.options,
        conn_engine,
        move |rows_written, bytes_written, elapsed_ms| {
            let _ = app_for_progress.emit(
                PROGRESS_EVENT_NAME,
                ExportProgressEvent {
                    export_id: id_for_progress.clone(),
                    rows_written,
                    bytes_written,
                    elapsed_ms,
                    status: "running".to_string(),
                },
            );
        },
    )));

    let cancel_token = CancellationToken::new();
    {
        let mut map = state.active_queries.write().await;
        map.insert(
            export_id.clone(),
            ActiveQueryEntry {
                connection_id: req.connection_id.clone(),
                cancel_token: cancel_token.clone(),
            },
        );
    }
    let mut guard = ActiveExportGuard {
        map: Arc::clone(&state.active_queries),
        export_id: Some(export_id.clone()),
    };

    let outcome = engine
        .export_stream(&export_id, &req.source, Arc::clone(&sink), cancel_token)
        .await;

    {
        let mut map = state.active_queries.write().await;
        map.remove(&export_id);
    }
    guard.disarm();

    match outcome {
        Ok(()) => {
            let (rows_written, bytes_written, elapsed_ms) = {
                let mut sink_guard = sink
                    .lock()
                    .map_err(|_| AppError::internal("Export sink mutex poisoned"))?;
                let elapsed = sink_guard.elapsed_ms();
                let (rows, bytes) = sink_guard.finish()?;
                (rows, bytes, elapsed)
            };
            let _ = app.emit(
                PROGRESS_EVENT_NAME,
                ExportProgressEvent {
                    export_id: export_id.clone(),
                    rows_written,
                    bytes_written,
                    elapsed_ms,
                    status: "done".to_string(),
                },
            );
            Ok(ExportSummary {
                export_id,
                rows_written,
                bytes_written,
                elapsed_ms,
                output_path: output_path.to_string_lossy().into_owned(),
            })
        }
        Err(err) => {
            let elapsed_ms = if let Ok(mut sink_guard) = sink.lock() {
                let ms = sink_guard.elapsed_ms();
                sink_guard.abort_and_close();
                ms
            } else {
                0
            };
            drop(sink);
            // Delete partial output file after closing the OS handle (Windows safe).
            let _ = fs::remove_file(&output_path);

            let status = if err.code == ErrorCode::Cancelled {
                "cancelled"
            } else {
                "error"
            };
            let _ = app.emit(
                PROGRESS_EVENT_NAME,
                ExportProgressEvent {
                    export_id,
                    rows_written: 0,
                    bytes_written: 0,
                    elapsed_ms,
                    status: status.to_string(),
                },
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn write_text_export_file(req: WriteTextExportRequest) -> AppResult<u64> {
    let output_path = validate_output_path(&req.output_path)?.to_path_buf();
    let content = req.content;
    let include_bom = req.include_bom;

    tokio::task::spawn_blocking(move || {
        let file = File::create(&output_path).map_err(|e| {
            AppError::new(ErrorCode::FsError, "Failed to create export file")
                .with_detail(e.to_string())
        })?;
        let mut writer = BufWriter::with_capacity(64 * 1024, file);
        let mut bytes_written: u64 = 0;
        if include_bom {
            writer.write_all(UTF8_BOM).map_err(|e| {
                AppError::new(ErrorCode::FsError, "Failed to write BOM").with_detail(e.to_string())
            })?;
            bytes_written += UTF8_BOM.len() as u64;
        }
        writer.write_all(content.as_bytes()).map_err(|e| {
            AppError::new(ErrorCode::FsError, "Failed to write export content")
                .with_detail(e.to_string())
        })?;
        bytes_written += content.len() as u64;
        writer.flush().map_err(|e| {
            AppError::new(ErrorCode::FsError, "Failed to flush export file")
                .with_detail(e.to_string())
        })?;
        Ok(bytes_written)
    })
    .await
    .map_err(|e| AppError::internal(format!("Write export task join error: {e}")))?
}
