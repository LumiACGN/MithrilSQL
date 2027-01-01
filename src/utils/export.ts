import type { ColumnMeta, QueryResult } from '@/types/ipc';

function csvEscape(value: string | null): string {
  if (value === null) return '';
  if (/[",\r\n]/.test(value)) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}

export function formatResultAsCsv(result: QueryResult, rowIndices: readonly number[]): string {
  const header = result.columns.map((c) => csvEscape(c.name)).join(',');
  const lines = rowIndices.map((idx) => {
    const row = result.rows[idx];
    if (!row) return '';
    return result.columns.map((_, cIdx) => csvEscape(row[cIdx] ?? null)).join(',');
  });
  return [header, ...lines].join('\n');
}

export function formatResultAsJson(result: QueryResult, rowIndices: readonly number[]): string {
  const out = rowIndices.map((idx) => {
    const row = result.rows[idx];
    const obj: Record<string, string | null> = {};
    if (row) {
      result.columns.forEach((col, cIdx) => {
        obj[col.name] = row[cIdx] ?? null;
      });
    }
    return obj;
  });
  return JSON.stringify(out, null, 2);
}

function sqlLiteral(value: string | null, col: ColumnMeta): string {
  if (value === null) return 'NULL';
  if (
    col.logicalType === 'integer' ||
    col.logicalType === 'unsigned' ||
    col.logicalType === 'decimal' ||
    col.logicalType === 'float'
  ) {
    return value;
  }
  return `'${value.replace(/\\/g, '\\\\').replace(/'/g, "''")}'`;
}

export function formatResultAsInsertSql(
  result: QueryResult,
  rowIndices: readonly number[],
  tableName = 'target_table',
): string {
  const safeTable = tableName
    .split('.')
    .map((part) => `\`${part.replace(/`/g, '``')}\``)
    .join('.');
  const colNames = result.columns.map((c) => `\`${c.name.replace(/`/g, '``')}\``).join(', ');
  return rowIndices
    .map((idx) => {
      const row = result.rows[idx];
      if (!row) return '';
      const values = result.columns.map((col, cIdx) => sqlLiteral(row[cIdx] ?? null, col)).join(', ');
      return `INSERT INTO ${safeTable} (${colNames}) VALUES (${values});`;
    })
    .filter(Boolean)
    .join('\n');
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
