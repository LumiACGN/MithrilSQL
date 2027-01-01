import type { ColumnMeta, QueryResult, SortDirection } from '@/types/ipc';

const INT_RE = /^[+-]?\d+$/;
const DEC_RE = /^[+-]?\d+(?:\.\d+)?$/;

function splitDecimalParts(raw: string): { neg: boolean; intPart: string; fracPart: string } {
  let s = raw.trim();
  let neg = false;
  if (s.startsWith('-')) {
    neg = true;
    s = s.slice(1);
  } else if (s.startsWith('+')) {
    s = s.slice(1);
  }
  const dot = s.indexOf('.');
  const rawInt = dot >= 0 ? s.slice(0, dot) : s;
  const rawFrac = dot >= 0 ? s.slice(dot + 1) : '';
  const intPart = rawInt.replace(/^0+/, '') || '0';
  const fracPart = rawFrac.replace(/0+$/, '');
  if (intPart === '0' && fracPart === '') {
    neg = false;
  }
  return { neg, intPart, fracPart };
}

/**
 * Exact arbitrary-precision decimal string comparator.
 * Avoids IEEE-754 JS `Number` rounding on DECIMAL(38,10) / NUMERIC columns.
 */
export function compareDecimalStrings(a: string, b: string): number {
  const pa = splitDecimalParts(a);
  const pb = splitDecimalParts(b);
  if (pa.neg !== pb.neg) {
    return pa.neg ? -1 : 1;
  }

  let magCmp = 0;
  if (pa.intPart.length !== pb.intPart.length) {
    magCmp = pa.intPart.length < pb.intPart.length ? -1 : 1;
  } else if (pa.intPart !== pb.intPart) {
    magCmp = pa.intPart < pb.intPart ? -1 : 1;
  } else if (pa.fracPart !== pb.fracPart) {
    magCmp = pa.fracPart < pb.fracPart ? -1 : 1;
  }

  return pa.neg ? -magCmp : magCmp;
}

/**
 * Type-aware comparator for frozen string-backed query results.
 * NULL values are ALWAYS pinned to the bottom regardless of sort direction.
 */
export function compareCellValues(
  va: string | null,
  vb: string | null,
  colMeta: ColumnMeta | undefined,
  dir: SortDirection,
): number {
  if (va === null && vb === null) return 0;
  if (va === null) return 1;
  if (vb === null) return -1;

  const factor = dir === 'asc' ? 1 : -1;
  const type = colMeta?.logicalType;

  if (type === 'integer' || type === 'unsigned') {
    if (INT_RE.test(va) && INT_RE.test(vb)) {
      const ba = BigInt(va);
      const bb = BigInt(vb);
      return ba < bb ? -factor : ba > bb ? factor : 0;
    }
  }

  if (type === 'decimal' || type === 'float') {
    if (DEC_RE.test(va) && DEC_RE.test(vb)) {
      return compareDecimalStrings(va, vb) * factor;
    }
    const na = Number(va);
    const nb = Number(vb);
    if (!Number.isNaN(na) && !Number.isNaN(nb)) {
      if (na !== nb) return (na < nb ? -1 : 1) * factor;
      return 0;
    }
  }

  // Deterministic lexicographical comparison (empty string "" sorts before non-empty in ASC)
  if (va === vb) return 0;
  return (va < vb ? -1 : 1) * factor;
}

/**
 * Filters and sorts ONLY lightweight integer row indices.
 * The underlying frozen `QueryResult.rows` matrix is never copied or proxied.
 */
export function buildDisplayRowIndices(
  result: QueryResult,
  filterText: string,
  sortColIdx: number | null,
  sortDir: SortDirection,
): readonly number[] {
  const filter = filterText.trim().toLowerCase();
  const indices: number[] = [];

  for (let r = 0; r < result.rows.length; r++) {
    if (!filter) {
      indices.push(r);
      continue;
    }
    const row = result.rows[r];
    if (!row) continue;
    let hit = false;
    for (let c = 0; c < row.length; c++) {
      const cell = row[c];
      if (cell !== null && cell !== undefined && cell.toLowerCase().includes(filter)) {
        hit = true;
        break;
      }
    }
    if (hit) indices.push(r);
  }

  if (sortColIdx !== null && sortColIdx >= 0 && sortColIdx < result.columns.length) {
    const colMeta = result.columns[sortColIdx];
    indices.sort((aIdx, bIdx) => {
      const va = result.rows[aIdx]?.[sortColIdx] ?? null;
      const vb = result.rows[bIdx]?.[sortColIdx] ?? null;
      return compareCellValues(va, vb, colMeta, sortDir);
    });
  }

  return Object.freeze(indices);
}
