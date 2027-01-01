import type { LogicalType, QueryResult } from './ipc';

export type LimitOption = 200 | 500 | 1000 | null;

export const LIMIT_OPTIONS: readonly { label: string; value: LimitOption }[] = [
  { label: 'LIMIT 200', value: 200 },
  { label: 'LIMIT 500', value: 500 },
  { label: 'LIMIT 1000', value: 1000 },
  { label: '无限制', value: null },
];

export type PageSizeOption = 100 | 200 | 500;
export const PAGE_SIZE_OPTIONS: readonly PageSizeOption[] = [100, 200, 500];

export interface QueryMessage {
  readonly id: string;
  readonly time: string;
  readonly level: 'info' | 'success' | 'warn' | 'error';
  readonly text: string;
}

export interface SelectedCellRef {
  readonly rowIdx: number;
  readonly colIdx: number;
}

export interface CellSelectionRange {
  readonly anchorRow: number;
  readonly anchorCol: number;
  readonly focusRow: number;
  readonly focusCol: number;
}

/**
 * Deeply freezes a QueryResult slice so Vue's reactivity system cannot
 * attach Proxy wrappers to large row/column matrices.
 */
export function freezeQueryResult(result: QueryResult): QueryResult {
  for (let i = 0; i < result.rows.length; i++) {
    const row = result.rows[i];
    if (row && !Object.isFrozen(row)) {
      Object.freeze(row);
    }
  }
  if (!Object.isFrozen(result.rows)) Object.freeze(result.rows);
  for (let i = 0; i < result.columns.length; i++) {
    const col = result.columns[i];
    if (col && !Object.isFrozen(col)) {
      Object.freeze(col);
    }
  }
  if (!Object.isFrozen(result.columns)) Object.freeze(result.columns);
  if (!Object.isFrozen(result.stats)) Object.freeze(result.stats);
  if (!Object.isFrozen(result)) Object.freeze(result);
  return result;
}

export function isNumericLogicalType(type: LogicalType): boolean {
  return type === 'integer' || type === 'unsigned' || type === 'decimal' || type === 'float';
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatCompactCount(n: number): string {
  if (n < 1_000) return String(n);
  if (n < 1_000_000) return `${(n / 1_000).toFixed(1)}K`;
  if (n < 1_000_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  return `${(n / 1_000_000_000).toFixed(2)}B`;
}
