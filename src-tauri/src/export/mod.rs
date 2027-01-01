pub mod writer;

use std::fs::File;
use std::time::{Duration, Instant};

use crate::error::AppResult;
use crate::models::{ColumnMeta, EngineType, ExportOptions};

pub use writer::StreamingExporter;

const PROGRESS_ROW_INTERVAL: u64 = 1_000;
const PROGRESS_TIME_INTERVAL: Duration = Duration::from_millis(200);

/// Wraps a `StreamingExporter<File>` with throttled progress reporting and safe
/// handle release so Windows can delete partial output files on cancellation/error.
pub struct ExportSink {
    exporter: Option<StreamingExporter<File>>,
    started: Instant,
    last_emit: Instant,
    last_emit_rows: u64,
    on_progress: Box<dyn FnMut(u64, u64, u64) + Send>,
}

impl ExportSink {
    pub fn new(
        file: File,
        options: ExportOptions,
        on_progress: impl FnMut(u64, u64, u64) + Send + 'static,
    ) -> Self {
        Self::new_for_engine(file, options, EngineType::Mysql, on_progress)
    }

    pub fn new_for_engine(
        file: File,
        options: ExportOptions,
        engine: EngineType,
        on_progress: impl FnMut(u64, u64, u64) + Send + 'static,
    ) -> Self {
        let now = Instant::now();
        Self {
            exporter: Some(StreamingExporter::new_for_engine(file, options, engine)),
            started: now,
            last_emit: now,
            last_emit_rows: 0,
            on_progress: Box::new(on_progress),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    pub fn on_columns(&mut self, columns: &[ColumnMeta]) -> AppResult<()> {
        if let Some(ref mut exp) = self.exporter {
            exp.write_header(columns)?;
        }
        Ok(())
    }

    pub fn on_row(&mut self, cells: &[Option<String>]) -> AppResult<()> {
        let (rows, bytes) = if let Some(ref mut exp) = self.exporter {
            exp.write_row(cells)?;
            (exp.rows_written(), exp.bytes_written())
        } else {
            return Ok(());
        };

        let should_emit = rows.saturating_sub(self.last_emit_rows) >= PROGRESS_ROW_INTERVAL
            || self.last_emit.elapsed() >= PROGRESS_TIME_INTERVAL;
        if should_emit {
            self.last_emit_rows = rows;
            self.last_emit = Instant::now();
            let elapsed = self.started.elapsed().as_millis() as u64;
            (self.on_progress)(rows, bytes, elapsed);
        }
        Ok(())
    }

    pub fn finish(&mut self) -> AppResult<(u64, u64)> {
        match self.exporter.take() {
            Some(exp) => exp.finish(),
            None => Ok((0, 0)),
        }
    }

    /// Drops the underlying `BufWriter<File>` immediately so the OS handle is
    /// closed before attempting to delete the partial output file.
    pub fn abort_and_close(&mut self) {
        self.exporter = None;
    }
}
