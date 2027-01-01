import type { ColumnMeta, LogicalType } from '@/types/ipc';

export interface ColumnPartition {
  readonly frozen: readonly number[];
  readonly unfrozen: readonly number[];
}

export interface FrozenOffsets {
  readonly offsets: readonly number[];
  readonly totalWidth: number;
}

export interface ColumnJumpItem {
  readonly colIdx: number;
  readonly name: string;
  readonly rawType: string;
  readonly logicalType: LogicalType;
  readonly comment: string | null;
  readonly score: number;
}

export interface RecordFieldEntry {
  readonly colIdx: number;
  readonly column: ColumnMeta;
  readonly value: string | null;
  readonly comment: string | null;
}

/**
 * Splits column indices into unique, in-bounds `frozen` columns (preserving user pin order)
 * and remaining `unfrozen` columns (preserving original ascending table order).
 */
export function partitionColumns(colCount: number, frozenCols: readonly number[]): ColumnPartition {
  const seen = new Set<number>();
  const frozen: number[] = [];

  for (const idx of frozenCols) {
    if (!Number.isInteger(idx) || idx < 0 || idx >= colCount || seen.has(idx)) continue;
    seen.add(idx);
    frozen.push(idx);
  }

  const unfrozen: number[] = [];
  for (let i = 0; i < colCount; i++) {
    if (!seen.has(i)) unfrozen.push(i);
  }

  return { frozen, unfrozen };
}

/**
 * Computes sticky `left` pixel offset for each frozen column and the total sticky gutter width
 * (`indexColWidth + sum of frozen column widths`).
 */
export function computeFrozenOffsets(
  frozenCols: readonly number[],
  columnWidths: readonly number[],
  indexColWidth: number,
  fallbackWidth = 140,
): FrozenOffsets {
  const offsets: number[] = [];
  let cursor = indexColWidth;
  for (const colIdx of frozenCols) {
    offsets.push(cursor);
    cursor += columnWidths[colIdx] ?? fallbackWidth;
  }
  return { offsets, totalWidth: cursor };
}

function fuzzySubsequenceScore(text: string, query: string): number {
  let qi = 0;
  let consecutive = 0;
  let bonus = 0;
  for (let ti = 0; ti < text.length && qi < query.length; ti++) {
    if (text[ti] === query[qi]) {
      consecutive++;
      bonus += consecutive > 1 ? 3 : 1;
      qi++;
    } else {
      consecutive = 0;
    }
  }
  return qi === query.length ? 20 + bonus : 0;
}

/**
 * Ranks columns by exact, prefix, substring, or fuzzy match across column name
 * and optional cached column comment.
 */
export function filterColumnsForJump(
  columns: readonly ColumnMeta[],
  query: string,
  commentMap?: ReadonlyMap<string, string>,
): ColumnJumpItem[] {
  const q = query.trim().toLowerCase();
  const items: ColumnJumpItem[] = [];

  for (let i = 0; i < columns.length; i++) {
    const col = columns[i]!;
    const nameLower = col.name.toLowerCase();
    const comment = commentMap?.get(col.name) ?? null;
    const commentLower = comment?.toLowerCase() ?? '';

    let score = 1;
    if (q.length > 0) {
      if (nameLower === q) score = 1000;
      else if (nameLower.startsWith(q)) score = 800 - (nameLower.length - q.length);
      else if (nameLower.includes(q)) score = 500 - nameLower.indexOf(q);
      else if (commentLower && commentLower.includes(q)) score = 350 - commentLower.indexOf(q);
      else {
        score = fuzzySubsequenceScore(nameLower, q);
        if (score === 0 && commentLower) {
          score = Math.floor(fuzzySubsequenceScore(commentLower, q) * 0.6);
        }
      }
      if (score <= 0) continue;
    }

    items.push({
      colIdx: i,
      name: col.name,
      rawType: col.rawType,
      logicalType: col.logicalType,
      comment,
      score,
    });
  }

  if (q.length > 0) {
    items.sort((a, b) => b.score - a.score || a.colIdx - b.colIdx);
  }
  return items;
}

/**
 * Filters fields of a single row for the Vertical Record View.
 * `nonNullOnly` hides both SQL `NULL` and empty string `""` cells.
 */
export function filterRecordFields(
  columns: readonly ColumnMeta[],
  row: readonly (string | null)[],
  filterText: string,
  nonNullOnly: boolean,
  commentMap?: ReadonlyMap<string, string>,
): RecordFieldEntry[] {
  const q = filterText.trim().toLowerCase();
  const out: RecordFieldEntry[] = [];

  for (let i = 0; i < columns.length; i++) {
    const column = columns[i]!;
    const value = row[i] ?? null;
    if (nonNullOnly && (value === null || value === '')) {
      continue;
    }
    const comment = commentMap?.get(column.name) ?? null;
    if (q.length > 0) {
      const hitName = column.name.toLowerCase().includes(q);
      const hitVal = value !== null && value.toLowerCase().includes(q);
      const hitComment = comment !== null && comment.toLowerCase().includes(q);
      if (!hitName && !hitVal && !hitComment) continue;
    }
    out.push({ colIdx: i, column, value, comment });
  }

  return out;
}
