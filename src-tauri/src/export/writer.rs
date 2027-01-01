use std::io::{self, BufWriter, Write};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{ColumnMeta, EngineType, ExportFormat, ExportOptions, LogicalType, NullMode};

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const WRITER_BUF_CAPACITY: usize = 64 * 1024;
const JS_MAX_SAFE_INT: i64 = 9_007_199_254_740_991;

struct CountingWriter<W: Write> {
    inner: BufWriter<W>,
    bytes_written: u64,
}

impl<W: Write> CountingWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner: BufWriter::with_capacity(WRITER_BUF_CAPACITY, inner),
            bytes_written: 0,
        }
    }

    fn bytes_written(&self) -> u64 {
        self.bytes_written
    }

    fn flush_all(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.bytes_written = self.bytes_written.saturating_add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn map_io_err(err: io::Error) -> AppError {
    AppError::new(ErrorCode::FsError, "Failed to write export file").with_detail(err.to_string())
}

fn write_csv_field<W: Write>(out: &mut W, value: &str) -> io::Result<()> {
    let needs_quote = value
        .bytes()
        .any(|b| matches!(b, b',' | b'"' | b'\r' | b'\n'));
    if !needs_quote {
        return out.write_all(value.as_bytes());
    }
    out.write_all(b"\"")?;
    let mut start = 0;
    for (i, b) in value.bytes().enumerate() {
        if b == b'"' {
            out.write_all(&value.as_bytes()[start..i])?;
            out.write_all(b"\"\"")?;
            start = i + 1;
        }
    }
    out.write_all(&value.as_bytes()[start..])?;
    out.write_all(b"\"")
}

fn write_tsv_field<W: Write>(out: &mut W, value: &str) -> io::Result<()> {
    let mut start = 0;
    let bytes = value.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let replacement: Option<&[u8]> = match b {
            b'\t' => Some(b"\\t"),
            b'\r' => Some(b"\\r"),
            b'\n' => Some(b"\\n"),
            _ => None,
        };
        if let Some(rep) = replacement {
            out.write_all(&bytes[start..i])?;
            out.write_all(rep)?;
            start = i + 1;
        }
    }
    out.write_all(&bytes[start..])
}

fn escape_table_name(table_name: &str, engine: EngineType) -> String {
    let trimmed = table_name.trim();
    let effective = if trimmed.is_empty() {
        "target_table"
    } else {
        trimmed
    };
    effective
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|part| engine.escape_ident(part))
        .collect::<Vec<_>>()
        .join(".")
}

fn is_plain_numeric_literal(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut i = 0;
    if bytes[i] == b'-' {
        i += 1;
        if i == bytes.len() {
            return false;
        }
    }
    let int_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == int_start {
        return false;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == frac_start {
            return false;
        }
    }
    if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
        i += 1;
        if i < bytes.len() && matches!(bytes[i], b'+' | b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == bytes.len()
}

fn is_valid_json_number(s: &str) -> bool {
    if !is_plain_numeric_literal(s) {
        return false;
    }
    // Disallow leading zeros like "00" or "-01" which are invalid JSON.
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    if unsigned.len() >= 2 && unsigned.starts_with('0') {
        let second = unsigned.as_bytes()[1];
        if second.is_ascii_digit() {
            return false;
        }
    }
    true
}

fn write_json_value<W: Write>(
    out: &mut W,
    value: Option<&str>,
    col: Option<&ColumnMeta>,
    preserve_big_numbers: bool,
) -> io::Result<()> {
    let Some(s) = value else {
        return out.write_all(b"null");
    };
    let logical = col.map(|c| c.logical_type).unwrap_or(LogicalType::String);
    match logical {
        LogicalType::Boolean => match s.to_ascii_lowercase().as_str() {
            "true" | "1" => out.write_all(b"true"),
            "false" | "0" => out.write_all(b"false"),
            _ => serde_json::to_writer(out, s).map_err(|e| io::Error::new(io::ErrorKind::Other, e)),
        },
        LogicalType::Float => {
            if let Ok(f) = s.parse::<f64>() {
                if f.is_finite() && is_valid_json_number(s) {
                    return out.write_all(s.as_bytes());
                }
            }
            serde_json::to_writer(out, s).map_err(|e| io::Error::new(io::ErrorKind::Other, e))
        }
        LogicalType::Decimal => {
            if !preserve_big_numbers && is_valid_json_number(s) {
                out.write_all(s.as_bytes())
            } else {
                serde_json::to_writer(out, s).map_err(|e| io::Error::new(io::ErrorKind::Other, e))
            }
        }
        LogicalType::Integer | LogicalType::Unsigned => {
            if preserve_big_numbers {
                if let Ok(n) = s.parse::<i64>() {
                    if (-JS_MAX_SAFE_INT..=JS_MAX_SAFE_INT).contains(&n) && is_valid_json_number(s) {
                        return out.write_all(s.as_bytes());
                    }
                }
                serde_json::to_writer(out, s).map_err(|e| io::Error::new(io::ErrorKind::Other, e))
            } else if is_valid_json_number(s) {
                out.write_all(s.as_bytes())
            } else {
                serde_json::to_writer(out, s).map_err(|e| io::Error::new(io::ErrorKind::Other, e))
            }
        }
        _ => serde_json::to_writer(out, s).map_err(|e| io::Error::new(io::ErrorKind::Other, e)),
    }
}

fn write_sql_literal<W: Write>(
    out: &mut W,
    value: Option<&str>,
    col: Option<&ColumnMeta>,
    backslash_escapes: bool,
) -> io::Result<()> {
    let Some(s) = value else {
        return out.write_all(b"NULL");
    };
    let logical = col.map(|c| c.logical_type).unwrap_or(LogicalType::String);
    match logical {
        LogicalType::Integer | LogicalType::Unsigned | LogicalType::Decimal | LogicalType::Float => {
            if is_plain_numeric_literal(s) {
                return out.write_all(s.as_bytes());
            }
        }
        LogicalType::Boolean => match s.to_ascii_lowercase().as_str() {
            "true" | "1" => return out.write_all(b"TRUE"),
            "false" | "0" => return out.write_all(b"FALSE"),
            _ => {}
        },
        _ => {}
    }

    out.write_all(b"'")?;
    let bytes = s.as_bytes();
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let rep: Option<&[u8]> = if backslash_escapes {
            match b {
                b'\\' => Some(b"\\\\"),
                b'\'' => Some(b"''"),
                b'\0' => Some(b"\\0"),
                b'\r' => Some(b"\\r"),
                b'\n' => Some(b"\\n"),
                _ => None,
            }
        } else {
            match b {
                b'\'' => Some(b"''"),
                _ => None,
            }
        };
        if let Some(r) = rep {
            out.write_all(&bytes[start..i])?;
            out.write_all(r)?;
            start = i + 1;
        }
    }
    out.write_all(&bytes[start..])?;
    out.write_all(b"'")
}

pub struct StreamingExporter<W: Write> {
    out: CountingWriter<W>,
    options: ExportOptions,
    engine: EngineType,
    columns: Vec<ColumnMeta>,
    header_written: bool,
    rows_written: u64,
    sql_table: String,
    sql_col_list: String,
    sql_batch_count: u32,
}

impl<W: Write> StreamingExporter<W> {
    pub fn new(inner: W, options: ExportOptions) -> Self {
        Self::new_for_engine(inner, options, EngineType::Mysql)
    }

    pub fn new_for_engine(inner: W, options: ExportOptions, engine: EngineType) -> Self {
        let sql_table = escape_table_name(
            options.sql_table_name.as_deref().unwrap_or("target_table"),
            engine,
        );
        Self {
            out: CountingWriter::new(inner),
            options,
            engine,
            columns: Vec::new(),
            header_written: false,
            rows_written: 0,
            sql_table,
            sql_col_list: String::new(),
            sql_batch_count: 0,
        }
    }

    pub fn rows_written(&self) -> u64 {
        self.rows_written
    }

    pub fn bytes_written(&self) -> u64 {
        self.out.bytes_written()
    }

    pub fn write_header(&mut self, columns: &[ColumnMeta]) -> AppResult<()> {
        if self.header_written {
            return Ok(());
        }
        self.columns = columns.to_vec();
        self.header_written = true;

        match self.options.format {
            ExportFormat::Csv => {
                if self.options.include_bom {
                    self.out.write_all(UTF8_BOM).map_err(map_io_err)?;
                }
                if self.options.include_header && !columns.is_empty() {
                    for (i, col) in columns.iter().enumerate() {
                        if i > 0 {
                            self.out.write_all(b",").map_err(map_io_err)?;
                        }
                        write_csv_field(&mut self.out, &col.name).map_err(map_io_err)?;
                    }
                    self.out.write_all(b"\r\n").map_err(map_io_err)?;
                }
            }
            ExportFormat::Tsv => {
                if self.options.include_header && !columns.is_empty() {
                    for (i, col) in columns.iter().enumerate() {
                        if i > 0 {
                            self.out.write_all(b"\t").map_err(map_io_err)?;
                        }
                        write_tsv_field(&mut self.out, &col.name).map_err(map_io_err)?;
                    }
                    self.out.write_all(b"\n").map_err(map_io_err)?;
                }
            }
            ExportFormat::Json => {
                self.out.write_all(b"[\n").map_err(map_io_err)?;
            }
            ExportFormat::Jsonl => {}
            ExportFormat::SqlInsert => {
                self.sql_col_list = columns
                    .iter()
                    .map(|c| self.engine.escape_ident(&c.name))
                    .collect::<Vec<_>>()
                    .join(", ");
            }
        }
        Ok(())
    }

    pub fn write_row(&mut self, cells: &[Option<String>]) -> AppResult<()> {
        if !self.header_written {
            self.write_header(&[])?;
        }
        let null_str = match self.options.null_mode {
            NullMode::Empty => "",
            NullMode::LiteralNull => "NULL",
        };

        match self.options.format {
            ExportFormat::Csv => {
                let len = self.columns.len().max(cells.len());
                for i in 0..len {
                    if i > 0 {
                        self.out.write_all(b",").map_err(map_io_err)?;
                    }
                    let val = cells.get(i).and_then(|c| c.as_deref()).unwrap_or(null_str);
                    write_csv_field(&mut self.out, val).map_err(map_io_err)?;
                }
                self.out.write_all(b"\r\n").map_err(map_io_err)?;
            }
            ExportFormat::Tsv => {
                let len = self.columns.len().max(cells.len());
                for i in 0..len {
                    if i > 0 {
                        self.out.write_all(b"\t").map_err(map_io_err)?;
                    }
                    let val = cells.get(i).and_then(|c| c.as_deref()).unwrap_or(null_str);
                    write_tsv_field(&mut self.out, val).map_err(map_io_err)?;
                }
                self.out.write_all(b"\n").map_err(map_io_err)?;
            }
            ExportFormat::Jsonl | ExportFormat::Json => {
                let is_json = matches!(self.options.format, ExportFormat::Json);
                if is_json {
                    if self.rows_written > 0 {
                        self.out.write_all(b",\n  ").map_err(map_io_err)?;
                    } else {
                        self.out.write_all(b"  ").map_err(map_io_err)?;
                    }
                }
                self.out.write_all(b"{").map_err(map_io_err)?;
                let len = self.columns.len().max(cells.len());
                for i in 0..len {
                    if i > 0 {
                        self.out.write_all(b",").map_err(map_io_err)?;
                    }
                    let col = self.columns.get(i);
                    let fallback_name;
                    let key_name = match col {
                        Some(c) => c.name.as_str(),
                        None => {
                            fallback_name = format!("col_{i}");
                            fallback_name.as_str()
                        }
                    };
                    serde_json::to_writer(&mut self.out, key_name)
                        .map_err(|e| map_io_err(io::Error::new(io::ErrorKind::Other, e)))?;
                    self.out.write_all(b":").map_err(map_io_err)?;
                    let val = cells.get(i).and_then(|c| c.as_deref());
                    write_json_value(
                        &mut self.out,
                        val,
                        col,
                        self.options.json_preserve_big_numbers,
                    )
                    .map_err(map_io_err)?;
                }
                self.out.write_all(b"}").map_err(map_io_err)?;
                if !is_json {
                    self.out.write_all(b"\n").map_err(map_io_err)?;
                }
            }
            ExportFormat::SqlInsert => {
                let batch_limit = self.options.sql_batch_size.clamp(1, 5000);
                if self.sql_batch_count == 0 {
                    write!(
                        self.out,
                        "INSERT INTO {} ({}) VALUES\n  (",
                        self.sql_table, self.sql_col_list
                    )
                    .map_err(map_io_err)?;
                } else {
                    self.out.write_all(b",\n  (").map_err(map_io_err)?;
                }
                let len = self.columns.len().max(cells.len());
                for i in 0..len {
                    if i > 0 {
                        self.out.write_all(b", ").map_err(map_io_err)?;
                    }
                    let col = self.columns.get(i);
                    let val = cells.get(i).and_then(|c| c.as_deref());
                    write_sql_literal(
                        &mut self.out,
                        val,
                        col,
                        self.engine.backslash_escapes_strings(),
                    )
                    .map_err(map_io_err)?;
                }
                self.out.write_all(b")").map_err(map_io_err)?;
                self.sql_batch_count += 1;
                if self.sql_batch_count >= batch_limit {
                    self.out.write_all(b";\n").map_err(map_io_err)?;
                    self.sql_batch_count = 0;
                }
            }
        }

        self.rows_written = self.rows_written.saturating_add(1);
        Ok(())
    }

    pub fn finish(mut self) -> AppResult<(u64, u64)> {
        match self.options.format {
            ExportFormat::Json => {
                if !self.header_written {
                    self.out.write_all(b"[]\n").map_err(map_io_err)?;
                } else if self.rows_written > 0 {
                    self.out.write_all(b"\n]\n").map_err(map_io_err)?;
                } else {
                    self.out.write_all(b"]\n").map_err(map_io_err)?;
                }
            }
            ExportFormat::SqlInsert => {
                if self.sql_batch_count > 0 {
                    self.out.write_all(b";\n").map_err(map_io_err)?;
                    self.sql_batch_count = 0;
                }
            }
            ExportFormat::Csv | ExportFormat::Tsv | ExportFormat::Jsonl => {}
        }
        self.out.flush_all().map_err(map_io_err)?;
        Ok((self.rows_written, self.out.bytes_written()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::ExportSink;
    use std::fs::{self, File};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn sample_cols() -> Vec<ColumnMeta> {
        vec![
            ColumnMeta {
                name: "id".to_string(),
                raw_type: "bigint".to_string(),
                logical_type: LogicalType::Integer,
                nullable: false,
            },
            ColumnMeta {
                name: "name".to_string(),
                raw_type: "varchar".to_string(),
                logical_type: LogicalType::String,
                nullable: true,
            },
            ColumnMeta {
                name: "amount".to_string(),
                raw_type: "decimal(18,2)".to_string(),
                logical_type: LogicalType::Decimal,
                nullable: true,
            },
            ColumnMeta {
                name: "active".to_string(),
                raw_type: "tinyint(1)".to_string(),
                logical_type: LogicalType::Boolean,
                nullable: false,
            },
        ]
    }

    #[test]
    fn csv_bom_rfc4180_and_null_modes() {
        let mut buf = Vec::new();
        let mut exp = StreamingExporter::new(
            &mut buf,
            ExportOptions {
                format: ExportFormat::Csv,
                include_bom: true,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: None,
                sql_batch_size: 500,
            },
        );
        exp.write_header(&sample_cols()).unwrap();
        exp.write_row(&[
            Some("123".into()),
            Some("你好, \"世界\"\n行2".into()),
            None,
            Some("true".into()),
        ])
        .unwrap();
        let (rows, bytes) = exp.finish().unwrap();
        assert_eq!(rows, 1);
        assert_eq!(bytes as usize, buf.len());
        assert!(buf.starts_with(UTF8_BOM));
        let text = std::str::from_utf8(&buf[3..]).unwrap();
        assert_eq!(
            text,
            "id,name,amount,active\r\n123,\"你好, \"\"世界\"\"\n行2\",,true\r\n"
        );

        let mut buf2 = Vec::new();
        let mut exp2 = StreamingExporter::new(
            &mut buf2,
            ExportOptions {
                format: ExportFormat::Csv,
                include_bom: false,
                include_header: false,
                null_mode: NullMode::LiteralNull,
                json_preserve_big_numbers: true,
                sql_table_name: None,
                sql_batch_size: 500,
            },
        );
        exp2.write_header(&sample_cols()).unwrap();
        exp2.write_row(&[Some("1".into()), None, None, Some("false".into())])
            .unwrap();
        exp2.finish().unwrap();
        assert_eq!(String::from_utf8(buf2).unwrap(), "1,NULL,NULL,false\r\n");
    }

    #[test]
    fn tsv_escapes_tabs_and_newlines() {
        let mut buf = Vec::new();
        let mut exp = StreamingExporter::new(
            &mut buf,
            ExportOptions {
                format: ExportFormat::Tsv,
                include_bom: false,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: None,
                sql_batch_size: 500,
            },
        );
        exp.write_header(&sample_cols()[..2]).unwrap();
        exp.write_row(&[Some("1".into()), Some("a\tb\r\nc".into())])
            .unwrap();
        exp.finish().unwrap();
        assert_eq!(String::from_utf8(buf).unwrap(), "id\tname\n1\ta\\tb\\r\\nc\n");
    }

    #[test]
    fn json_and_jsonl_preserve_big_numbers() {
        let mut buf = Vec::new();
        let mut exp = StreamingExporter::new(
            &mut buf,
            ExportOptions {
                format: ExportFormat::Jsonl,
                include_bom: false,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: None,
                sql_batch_size: 500,
            },
        );
        exp.write_header(&sample_cols()).unwrap();
        exp.write_row(&[
            Some("9007199254740993".into()),
            Some("snowflake".into()),
            Some("12345.67".into()),
            Some("1".into()),
        ])
        .unwrap();
        exp.write_row(&[
            Some("42".into()),
            None,
            Some("0.01".into()),
            Some("0".into()),
        ])
        .unwrap();
        exp.finish().unwrap();
        let text = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            lines[0],
            r#"{"id":"9007199254740993","name":"snowflake","amount":"12345.67","active":true}"#
        );
        assert_eq!(
            lines[1],
            r#"{"id":42,"name":null,"amount":"0.01","active":false}"#
        );

        let mut jbuf = Vec::new();
        let mut jexp = StreamingExporter::new(
            &mut jbuf,
            ExportOptions {
                format: ExportFormat::Json,
                include_bom: false,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: false,
                sql_table_name: None,
                sql_batch_size: 500,
            },
        );
        jexp.write_header(&sample_cols()).unwrap();
        jexp.write_row(&[
            Some("9007199254740993".into()),
            Some("raw".into()),
            Some("12345.67".into()),
            Some("true".into()),
        ])
        .unwrap();
        jexp.finish().unwrap();
        let jtext = String::from_utf8(jbuf).unwrap();
        assert!(jtext.contains(r#"{"id":9007199254740993,"name":"raw","amount":12345.67,"active":true}"#));
        assert!(jtext.starts_with("[\n"));
        assert!(jtext.ends_with("\n]\n"));
    }

    #[test]
    fn sql_insert_batches_and_escapes() {
        let mut buf = Vec::new();
        let mut exp = StreamingExporter::new(
            &mut buf,
            ExportOptions {
                format: ExportFormat::SqlInsert,
                include_bom: false,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: Some("app.user`s".to_string()),
                sql_batch_size: 2,
            },
        );
        exp.write_header(&sample_cols()).unwrap();
        exp.write_row(&[
            Some("1".into()),
            Some("O'Brien\\x".into()),
            Some("12.34".into()),
            Some("true".into()),
        ])
        .unwrap();
        exp.write_row(&[Some("2".into()), None, None, Some("false".into())])
            .unwrap();
        exp.write_row(&[
            Some("3".into()),
            Some("line1\nline2".into()),
            Some("9.99".into()),
            Some("1".into()),
        ])
        .unwrap();
        exp.finish().unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert_eq!(
            text,
            "INSERT INTO `app`.`user``s` (`id`, `name`, `amount`, `active`) VALUES\n  (1, 'O''Brien\\\\x', 12.34, TRUE),\n  (2, NULL, NULL, FALSE);\nINSERT INTO `app`.`user``s` (`id`, `name`, `amount`, `active`) VALUES\n  (3, 'line1\\nline2', 9.99, TRUE);\n"
        );
    }

    #[test]
    fn sql_insert_uses_double_quotes_and_ansi_strings_for_duckdb() {
        let mut buf = Vec::new();
        let mut exp = StreamingExporter::new_for_engine(
            &mut buf,
            ExportOptions {
                format: ExportFormat::SqlInsert,
                include_bom: false,
                include_header: true,
                null_mode: NullMode::Empty,
                json_preserve_big_numbers: true,
                sql_table_name: Some("app.user\"s".to_string()),
                sql_batch_size: 10,
            },
            EngineType::Duckdb,
        );
        exp.write_header(&sample_cols()[..2]).unwrap();
        exp.write_row(&[Some("1".into()), Some(r"C:\data\O'Brien".into())])
            .unwrap();
        exp.finish().unwrap();
        assert_eq!(
            String::from_utf8(buf).unwrap(),
            "INSERT INTO \"app\".\"user\"\"s\" (\"id\", \"name\") VALUES\n  (1, 'C:\\data\\O''Brien');\n"
        );
    }

    #[test]
    fn export_sink_abort_closes_handle_for_cleanup() {
        let path = std::env::temp_dir().join(format!(
            "mithrilsql_export_abort_test_{}.csv",
            uuid::Uuid::new_v4()
        ));
        let file = File::create(&path).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let mut sink = ExportSink::new(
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
                calls_ref.fetch_add(1, Ordering::Relaxed);
            },
        );
        sink.on_columns(&sample_cols()[..2]).unwrap();
        for i in 0..1050 {
            sink.on_row(&[Some(i.to_string()), Some("payload".into())])
                .unwrap();
        }
        assert!(calls.load(Ordering::Relaxed) >= 1);
        sink.abort_and_close();
        drop(sink);
        fs::remove_file(&path).expect("Windows file handle must be released before remove_file");
        assert!(!path.exists());
    }
}
