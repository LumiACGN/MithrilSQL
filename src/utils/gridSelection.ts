import type { QueryResult } from '@/types/ipc';
import { isNumericLogicalType, type CellSelectionRange } from '@/types/query';

const MAX_STATS_CELLS = 50_000;
const STRICT_NUM_RE = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;

export interface NormalizedSelection {
  readonly minRow: number;
  readonly maxRow: number;
  readonly minCol: number;
  readonly maxCol: number;
  readonly cellCount: number;
}

export interface SelectionStats {
  readonly cellCount: number;
  readonly nonNullCount: number;
  readonly distinctCount: number;
  readonly numericCount: number;
  readonly isNumericMode: boolean;
  readonly sumText: string | null;
  readonly avgText: string | null;
  readonly minText: string | null;
  readonly maxText: string | null;
  readonly sampled: boolean;
}

export function normalizeRange(range: CellSelectionRange): NormalizedSelection {
  const minRow = Math.min(range.anchorRow, range.focusRow);
  const maxRow = Math.max(range.anchorRow, range.focusRow);
  const minCol = Math.min(range.anchorCol, range.focusCol);
  const maxCol = Math.max(range.anchorCol, range.focusCol);
  const cellCount = (maxRow - minRow + 1) * (maxCol - minCol + 1);
  return { minRow, maxRow, minCol, maxCol, cellCount };
}

export function isCellInRange(
  rowIdx: number,
  colIdx: number,
  norm: NormalizedSelection | null,
): boolean {
  if (!norm) return false;
  return (
    rowIdx >= norm.minRow &&
    rowIdx <= norm.maxRow &&
    colIdx >= norm.minCol &&
    colIdx <= norm.maxCol
  );
}

function formatStatNumber(n: number): string {
  if (!Number.isFinite(n)) return '—';
  if (Math.abs(n) >= 1e15 || (Math.abs(n) > 0 && Math.abs(n) < 1e-6)) {
    return n.toPrecision(6);
  }
  const rounded = Number(n.toFixed(6));
  return rounded.toLocaleString('en-US', { maximumFractionDigits: 6 });
}

export function computeSelectionStats(
  result: QueryResult,
  rowIndices: readonly number[],
  range: CellSelectionRange | null,
): SelectionStats | null {
  if (!range) return null;
  const norm = normalizeRange(range);
  if (norm.cellCount <= 1) return null;

  let nonNullCount = 0;
  let numericCount = 0;
  let sum = 0;
  let min = Number.POSITIVE_INFINITY;
  let max = Number.NEGATIVE_INFINITY;
  let inspected = 0;
  let sampled = false;
  const distinct = new Set<string>();

  outer: for (let r = norm.minRow; r <= norm.maxRow; r++) {
    const realRowIdx = rowIndices[r];
    if (realRowIdx === undefined) continue;
    const row = result.rows[realRowIdx];
    if (!row) continue;

    for (let c = norm.minCol; c <= norm.maxCol; c++) {
      if (inspected >= MAX_STATS_CELLS) {
        sampled = true;
        break outer;
      }
      inspected++;

      const val = row[c] ?? null;
      if (val === null) continue;
      nonNullCount++;
      distinct.add(val);

      if (val !== '' && STRICT_NUM_RE.test(val.trim())) {
        const n = Number(val);
        if (Number.isFinite(n)) {
          numericCount++;
          sum += n;
          if (n < min) min = n;
          if (n > max) max = n;
        }
      }
    }
  }

  const isNumericMode = nonNullCount > 0 && numericCount === nonNullCount;

  return {
    cellCount: norm.cellCount,
    nonNullCount,
    distinctCount: distinct.size,
    numericCount,
    isNumericMode,
    sumText: isNumericMode ? formatStatNumber(sum) : null,
    avgText: isNumericMode ? formatStatNumber(sum / numericCount) : null,
    minText: isNumericMode ? formatStatNumber(min) : null,
    maxText: isNumericMode ? formatStatNumber(max) : null,
    sampled,
  };
}

export function formatSelectionAsTsv(
  result: QueryResult,
  rowIndices: readonly number[],
  range: CellSelectionRange,
): string {
  const norm = normalizeRange(range);
  if (norm.cellCount === 1) {
    const realIdx = rowIndices[norm.minRow];
    if (realIdx === undefined) return '';
    const v = result.rows[realIdx]?.[norm.minCol] ?? null;
    return v === null ? 'NULL' : v;
  }

  const lines: string[] = [];
  for (let r = norm.minRow; r <= norm.maxRow; r++) {
    const realIdx = rowIndices[r];
    if (realIdx === undefined) continue;
    const row = result.rows[realIdx];
    const cells: string[] = [];
    for (let c = norm.minCol; c <= norm.maxCol; c++) {
      const v = row?.[c] ?? null;
      cells.push(v === null ? '' : v.replace(/\r?\n/g, ' ').replace(/\t/g, ' '));
    }
    lines.push(cells.join('\t'));
  }
  return lines.join('\n');
}

export function formatSelectionAsSqlIn(
  result: QueryResult,
  rowIndices: readonly number[],
  range: CellSelectionRange,
): string {
  const norm = normalizeRange(range);
  const singleCol = norm.minCol === norm.maxCol;
  const colMeta = singleCol ? result.columns[norm.minCol] : undefined;
  const allNumericCol = colMeta ? isNumericLogicalType(colMeta.logicalType) : false;

  const seen = new Set<string>();
  const values: string[] = [];
  for (let r = norm.minRow; r <= norm.maxRow; r++) {
    const realIdx = rowIndices[r];
    if (realIdx === undefined) continue;
    const row = result.rows[realIdx];
    for (let c = norm.minCol; c <= norm.maxCol; c++) {
      const v = row?.[c] ?? null;
      if (v === null || seen.has(v)) continue;
      seen.add(v);
      const isNum = singleCol
        ? allNumericCol && STRICT_NUM_RE.test(v.trim())
        : STRICT_NUM_RE.test(v.trim()) && result.columns[c] !== undefined && isNumericLogicalType(result.columns[c]!.logicalType);
      values.push(isNum ? v.trim() : `'${v.replace(/'/g, "''")}'`);
    }
  }
  return `(${values.join(', ')})`;
}

export function formatSelectionAsJson(
  result: QueryResult,
  rowIndices: readonly number[],
  range: CellSelectionRange,
): string {
  const norm = normalizeRange(range);
  const objects: Record<string, string | null>[] = [];
  for (let r = norm.minRow; r <= norm.maxRow; r++) {
    const realIdx = rowIndices[r];
    if (realIdx === undefined) continue;
    const row = result.rows[realIdx];
    const obj: Record<string, string | null> = {};
    for (let c = norm.minCol; c <= norm.maxCol; c++) {
      const col = result.columns[c];
      if (!col) continue;
      obj[col.name] = row?.[c] ?? null;
    }
    objects.push(obj);
  }
  return JSON.stringify(objects.length === 1 ? objects[0] : objects, null, 2);
}

function mdEscape(val: string | null): string {
  if (val === null) return '*NULL*';
  return val.replace(/\|/g, '\\|').replace(/\r?\n/g, ' ');
}

export function formatSelectionAsMarkdown(
  result: QueryResult,
  rowIndices: readonly number[],
  range: CellSelectionRange,
): string {
  const norm = normalizeRange(range);
  const cols: number[] = [];
  for (let c = norm.minCol; c <= norm.maxCol; c++) {
    if (result.columns[c]) cols.push(c);
  }
  if (cols.length === 0) return '';

  const header = `| ${cols.map((c) => mdEscape(result.columns[c]!.name)).join(' | ')} |`;
  const sep = `| ${cols.map(() => '---').join(' | ')} |`;
  const body: string[] = [];
  for (let r = norm.minRow; r <= norm.maxRow; r++) {
    const realIdx = rowIndices[r];
    if (realIdx === undefined) continue;
    const row = result.rows[realIdx];
    body.push(`| ${cols.map((c) => mdEscape(row?.[c] ?? null)).join(' | ')} |`);
  }
  return [header, sep, ...body].join('\n');
}
