/**
 * Pure SQL statement block detector for Ctrl+Enter and gutter highlighting.
 * Respects single/double-quoted strings, backticks, `--` line comments,
 * `#` MySQL line comments, and `/* ... *\/` block comments.
 */

export interface StatementRange {
  readonly from: number;
  readonly to: number;
  readonly text: string;
  readonly isSelection: boolean;
}

interface RawSegment {
  from: number;
  to: number;
}

function splitBySemicolonAndBlankLines(doc: string): RawSegment[] {
  const segments: RawSegment[] = [];
  const len = doc.length;

  let segStart = 0;
  let hasCode = false;
  let inSingle = false;
  let inDouble = false;
  let inBacktick = false;
  let inLineComment = false;
  let inBlockComment = false;

  const pushSegment = (end: number) => {
    // Trim leading/trailing whitespace & pure-comment edges
    let s = segStart;
    let e = end;
    while (s < e && /\s/.test(doc[s] ?? '')) s++;
    while (e > s && /\s/.test(doc[e - 1] ?? '')) e--;
    if (e > s && hasCode) {
      segments.push({ from: s, to: e });
    }
    segStart = end;
    hasCode = false;
  };

  for (let i = 0; i < len; i++) {
    const ch = doc[i] ?? '';
    const next = doc[i + 1] ?? '';

    if (inLineComment) {
      if (ch === '\n') inLineComment = false;
      continue;
    }

    if (inBlockComment) {
      if (ch === '*' && next === '/') {
        inBlockComment = false;
        i++;
      }
      continue;
    }

    if (inSingle) {
      if (ch === '\\' && i + 1 < len) {
        i++;
      } else if (ch === "'" && next === "'") {
        i++;
      } else if (ch === "'") {
        inSingle = false;
      }
      continue;
    }

    if (inDouble) {
      if (ch === '\\' && i + 1 < len) {
        i++;
      } else if (ch === '"' && next === '"') {
        i++;
      } else if (ch === '"') {
        inDouble = false;
      }
      continue;
    }

    if (inBacktick) {
      if (ch === '`' && next === '`') {
        i++;
      } else if (ch === '`') {
        inBacktick = false;
      }
      continue;
    }

    // Comments start
    if (ch === '-' && next === '-') {
      inLineComment = true;
      i++;
      continue;
    }
    if (ch === '#') {
      inLineComment = true;
      continue;
    }
    if (ch === '/' && next === '*') {
      inBlockComment = true;
      i++;
      continue;
    }

    // Quotes start
    if (ch === "'") {
      inSingle = true;
      hasCode = true;
      continue;
    }
    if (ch === '"') {
      inDouble = true;
      hasCode = true;
      continue;
    }
    if (ch === '`') {
      inBacktick = true;
      hasCode = true;
      continue;
    }

    // Statement terminator
    if (ch === ';') {
      pushSegment(i + 1);
      continue;
    }

    // Blank line terminator (two consecutive newlines outside quotes/comments)
    if (ch === '\n' && hasCode) {
      let j = i + 1;
      while (j < len && (doc[j] === ' ' || doc[j] === '\t' || doc[j] === '\r')) {
        j++;
      }
      if (j < len && doc[j] === '\n') {
        pushSegment(i);
        segStart = j + 1;
        i = j;
        continue;
      }
    }

    if (!/\s/.test(ch)) {
      hasCode = true;
    }
  }

  pushSegment(len);
  return segments;
}

export function getStatementRange(
  doc: string,
  selectionFrom: number,
  selectionTo: number,
): StatementRange | null {
  if (!doc.trim()) return null;

  if (selectionTo > selectionFrom) {
    const selected = doc.slice(selectionFrom, selectionTo).trim();
    if (selected.length > 0) {
      return {
        from: selectionFrom,
        to: selectionTo,
        text: selected,
        isSelection: true,
      };
    }
  }

  const segments = splitBySemicolonAndBlankLines(doc);
  if (segments.length === 0) return null;

  const cursor = Math.max(0, Math.min(selectionFrom, doc.length));

  // Exact hit inside a statement segment
  for (const seg of segments) {
    if (cursor >= seg.from && cursor <= seg.to) {
      return {
        from: seg.from,
        to: seg.to,
        text: doc.slice(seg.from, seg.to).trim(),
        isSelection: false,
      };
    }
  }

  // Otherwise pick the nearest segment before the cursor, else the first segment
  let best = segments[0]!;
  for (const seg of segments) {
    if (seg.from <= cursor) {
      best = seg;
    } else {
      break;
    }
  }

  return {
    from: best.from,
    to: best.to,
    text: doc.slice(best.from, best.to).trim(),
    isSelection: false,
  };
}

export function extractStatementAtCursor(
  doc: string,
  selectionFrom: number,
  selectionTo: number,
): string {
  return getStatementRange(doc, selectionFrom, selectionTo)?.text ?? '';
}

/**
 * Lightweight check for potentially destructive statements (used for PROD guard).
 */
export function isDestructiveSql(sql: string): boolean {
  const cleaned = sql
    .replace(/--[^\n]*/g, ' ')
    .replace(/#[^\n]*/g, ' ')
    .replace(/\/\*[\s\S]*?\*\//g, ' ')
    .trim();
  return /^(DELETE|UPDATE|DROP|TRUNCATE|ALTER|RENAME|INSERT|REPLACE)\b/i.test(cleaned);
}
