import { ENGINE_META } from '@/types/connection';
import type { ColumnMeta, EngineType, NullMode, QueryResult } from '@/types/ipc';

const UTF8_BOM_CHAR = '\uFEFF';
const JS_MAX_SAFE_INT = 9_007_199_254_740_991n;
const PLAIN_NUMBER_RE = /^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?$/;
const JSON_NUMBER_RE = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/;

export interface CsvFormatOptions {
  includeBom?: boolean;
  includeHeader?: boolean;
  nullMode?: NullMode;
}

export interface TsvFormatOptions {
  includeHeader?: boolean;
  nullMode?: NullMode;
}

export interface JsonFormatOptions {
  preserveBigNumbers?: boolean;
}

export interface SqlInsertFormatOptions {
  tableName?: string;
  batchSize?: number;
  engine?: EngineType;
}

function csvEscape(value: string): string {
  if (/[",\r\n]/.test(value)) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}

function tsvEscape(value: string): string {
  return value
    .replace(/\t/g, '\\t')
    .replace(/\r/g, '\\r')
    .replace(/\n/g, '\\n');
}

function resolveNull(value: string | null, nullMode: NullMode): string {
  if (value === null) return nullMode === 'literalNull' ? 'NULL' : '';
  return value;
}

export function formatResultAsCsv(
  result: QueryResult,
  rowIndices: readonly number[],
  opts?: CsvFormatOptions,
): string {
  const includeBom = opts?.includeBom ?? true;
  const includeHeader = opts?.includeHeader ?? true;
  const nullMode = opts?.nullMode ?? 'empty';
  const lines: string[] = [];
  if (includeHeader) {
    lines.push(result.columns.map((c) => csvEscape(c.name)).join(','));
  }
  for (const idx of rowIndices) {
    const row = result.rows[idx];
    if (!row) continue;
    lines.push(
      result.columns.map((_, cIdx) => csvEscape(resolveNull(row[cIdx] ?? null, nullMode))).join(','),
    );
  }
  const body = lines.length > 0 ? `${lines.join('\r\n')}\r\n` : '';
  return includeBom ? `${UTF8_BOM_CHAR}${body}` : body;
}

export function formatResultAsTsv(
  result: QueryResult,
  rowIndices: readonly number[],
  opts?: TsvFormatOptions,
): string {
  const includeHeader = opts?.includeHeader ?? true;
  const nullMode = opts?.nullMode ?? 'empty';
  const lines: string[] = [];
  if (includeHeader) {
    lines.push(result.columns.map((c) => tsvEscape(c.name)).join('\t'));
  }
  for (const idx of rowIndices) {
    const row = result.rows[idx];
    if (!row) continue;
    lines.push(
      result.columns.map((_, cIdx) => tsvEscape(resolveNull(row[cIdx] ?? null, nullMode))).join('\t'),
    );
  }
  return lines.length > 0 ? `${lines.join('\n')}\n` : '';
}

function jsonEncodeCell(
  value: string | null,
  col: ColumnMeta,
  preserveBigNumbers: boolean,
): string {
  if (value === null) return 'null';
  if (col.logicalType === 'boolean') {
    const lower = value.toLowerCase();
    if (lower === 'true' || lower === '1') return 'true';
    if (lower === 'false' || lower === '0') return 'false';
    return JSON.stringify(value);
  }
  if (col.logicalType === 'float') {
    if (JSON_NUMBER_RE.test(value) && Number.isFinite(Number(value))) {
      return value;
    }
    return JSON.stringify(value);
  }
  if (col.logicalType === 'decimal') {
    if (!preserveBigNumbers && JSON_NUMBER_RE.test(value)) {
      return value;
    }
    return JSON.stringify(value);
  }
  if (col.logicalType === 'integer' || col.logicalType === 'unsigned') {
    if (preserveBigNumbers) {
      if (JSON_NUMBER_RE.test(value) && /^-?\d+$/.test(value)) {
        try {
          const n = BigInt(value);
          if (n >= -JS_MAX_SAFE_INT && n <= JS_MAX_SAFE_INT) {
            return value;
          }
        } catch {
          return JSON.stringify(value);
        }
      }
      return JSON.stringify(value);
    }
    if (JSON_NUMBER_RE.test(value)) {
      return value;
    }
    return JSON.stringify(value);
  }
  return JSON.stringify(value);
}

function formatJsonRow(
  result: QueryResult,
  row: readonly (string | null)[],
  preserveBigNumbers: boolean,
): string {
  const pairs = result.columns.map(
    (col, cIdx) => `${JSON.stringify(col.name)}:${jsonEncodeCell(row[cIdx] ?? null, col, preserveBigNumbers)}`,
  );
  return `{${pairs.join(',')}}`;
}

export function formatResultAsJsonl(
  result: QueryResult,
  rowIndices: readonly number[],
  opts?: JsonFormatOptions,
): string {
  const preserveBigNumbers = opts?.preserveBigNumbers ?? true;
  const lines: string[] = [];
  for (const idx of rowIndices) {
    const row = result.rows[idx];
    if (!row) continue;
    lines.push(formatJsonRow(result, row, preserveBigNumbers));
  }
  return lines.length > 0 ? `${lines.join('\n')}\n` : '';
}

export function formatResultAsJson(
  result: QueryResult,
  rowIndices: readonly number[],
  opts?: JsonFormatOptions,
): string {
  const preserveBigNumbers = opts?.preserveBigNumbers ?? true;
  const rows: string[] = [];
  for (const idx of rowIndices) {
    const row = result.rows[idx];
    if (!row) continue;
    rows.push(`  ${formatJsonRow(result, row, preserveBigNumbers)}`);
  }
  if (rows.length === 0) return '[]\n';
  return `[\n${rows.join(',\n')}\n]\n`;
}

function sqlLiteral(
  value: string | null,
  col: ColumnMeta,
  backslashEscapes: boolean,
): string {
  if (value === null) return 'NULL';
  if (
    col.logicalType === 'integer' ||
    col.logicalType === 'unsigned' ||
    col.logicalType === 'decimal' ||
    col.logicalType === 'float'
  ) {
    if (PLAIN_NUMBER_RE.test(value)) {
      return value;
    }
  }
  if (col.logicalType === 'boolean') {
    const lower = value.toLowerCase();
    if (lower === 'true' || lower === '1') return 'TRUE';
    if (lower === 'false' || lower === '0') return 'FALSE';
  }
  if (!backslashEscapes) {
    return `'${value.replace(/'/g, "''")}'`;
  }
  return `'${value
    .replace(/\\/g, '\\\\')
    .replace(/'/g, "''")
    .replace(/\0/g, '\\0')
    .replace(/\r/g, '\\r')
    .replace(/\n/g, '\\n')}'`;
}

function escapeIdent(ident: string, engine: EngineType): string {
  if (ENGINE_META[engine].quoteStyle === 'doubleQuote') {
    return `"${ident.replace(/"/g, '""')}"`;
  }
  return `\`${ident.replace(/`/g, '``')}\``;
}

function escapeTableIdent(tableName: string, engine: EngineType): string {
  const trimmed = tableName.trim() || 'target_table';
  return trimmed
    .split('.')
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => escapeIdent(part, engine))
    .join('.');
}

export function formatResultAsInsertSql(
  result: QueryResult,
  rowIndices: readonly number[],
  tableNameOrOpts: string | SqlInsertFormatOptions = 'target_table',
): string {
  const opts: SqlInsertFormatOptions =
    typeof tableNameOrOpts === 'string' ? { tableName: tableNameOrOpts } : tableNameOrOpts;
  const engine: EngineType = opts.engine ?? 'mysql';
  const backslashEscapes = ENGINE_META[engine].backslashEscapesStrings;
  const safeTable = escapeTableIdent(opts.tableName ?? 'target_table', engine);
  const batchSize = Math.max(1, Math.min(5000, opts.batchSize ?? 500));
  const colNames = result.columns.map((c) => escapeIdent(c.name, engine)).join(', ');

  const statements: string[] = [];
  let batch: string[] = [];

  const flushBatch = () => {
    if (batch.length === 0) return;
    statements.push(`INSERT INTO ${safeTable} (${colNames}) VALUES\n  ${batch.join(',\n  ')};`);
    batch = [];
  };

  for (const idx of rowIndices) {
    const row = result.rows[idx];
    if (!row) continue;
    const values = result.columns
      .map((col, cIdx) => sqlLiteral(row[cIdx] ?? null, col, backslashEscapes))
      .join(', ');
    batch.push(`(${values})`);
    if (batch.length >= batchSize) {
      flushBatch();
    }
  }
  flushBatch();

  return statements.length > 0 ? `${statements.join('\n')}\n` : '';
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function downloadTextFile(filename: string, content: string, mime = 'text/plain;charset=utf-8'): void {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    let ok = false;
    try {
      ok = document.execCommand('copy');
    } catch {
      ok = false;
    }
    ta.remove();
    return ok;
  }
}
