import type { LogicalType } from '@/types/ipc';

export type CellFormatKind = 'null' | 'empty' | 'json' | 'array' | 'tuple' | 'list' | 'text';

export interface InspectedCell {
  readonly kind: CellFormatKind;
  readonly label: string;
  readonly charCount: number;
  readonly prettyText: string;
  readonly rawText: string;
  readonly items?: readonly string[];
  readonly jsonKeyCount?: number;
}

function tryParseJson(value: string): unknown | undefined {
  const trimmed = value.trim();
  if (
    !(
      (trimmed.startsWith('{') && trimmed.endsWith('}')) ||
      (trimmed.startsWith('[') && trimmed.endsWith(']'))
    )
  ) {
    return undefined;
  }
  try {
    return JSON.parse(trimmed);
  } catch {
    return undefined;
  }
}

export function inspectCellValue(raw: string | null, logicalType: LogicalType): InspectedCell {
  if (raw === null) {
    return {
      kind: 'null',
      label: 'NULL',
      charCount: 0,
      prettyText: 'NULL',
      rawText: 'NULL',
    };
  }

  if (raw.length === 0) {
    return {
      kind: 'empty',
      label: '空字符串 ""',
      charCount: 0,
      prettyText: '(empty string)',
      rawText: '',
    };
  }

  // Try JSON parsing first for JSON/Array columns or JSON-shaped strings
  if (logicalType === 'json' || logicalType === 'array' || raw.startsWith('{') || raw.startsWith('[')) {
    const parsed = tryParseJson(raw);
    if (parsed !== undefined) {
      if (Array.isArray(parsed)) {
        const isSimple = parsed.every(
          (item) => typeof item === 'string' || typeof item === 'number' || typeof item === 'boolean',
        );
        return {
          kind: logicalType === 'array' ? 'array' : 'json',
          label: `Array · ${parsed.length} 项`,
          charCount: raw.length,
          prettyText: JSON.stringify(parsed, null, 2),
          rawText: raw,
          items: isSimple ? parsed.map((v) => String(v)) : undefined,
        };
      }
      if (parsed && typeof parsed === 'object') {
        const keys = Object.keys(parsed as Record<string, unknown>);
        return {
          kind: 'json',
          label: `JSON Object · ${keys.length} 字段`,
          charCount: raw.length,
          prettyText: JSON.stringify(parsed, null, 2),
          rawText: raw,
          jsonKeyCount: keys.length,
        };
      }
    }
  }

  // ClickHouse Tuple like ('Tmall', 428910) or ("a", "b")
  if (logicalType === 'tuple' || (raw.startsWith('(') && raw.endsWith(')') && raw.includes(','))) {
    const inner = raw.slice(1, -1);
    const items = inner
      .split(',')
      .map((s) => s.trim().replace(/^['"]|['"]$/g, ''))
      .filter(Boolean);
    if (items.length >= 2) {
      return {
        kind: 'tuple',
        label: `Tuple · ${items.length} 元素`,
        charCount: raw.length,
        prettyText: `(\n  ${items.join(',\n  ')}\n)`,
        rawText: raw,
        items,
      };
    }
  }

  // Comma-separated list values (very common in BI metadata tables)
  if (raw.includes(',') && !raw.includes('\n')) {
    const items = raw
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    if (items.length >= 2 && items.every((it) => it.length <= 64)) {
      return {
        kind: 'list',
        label: `列表项 · ${items.length} 个`,
        charCount: raw.length,
        prettyText: items.join('\n'),
        rawText: raw,
        items,
      };
    }
  }

  return {
    kind: 'text',
    label: raw.includes('\n') ? '多行文本' : '文本值',
    charCount: raw.length,
    prettyText: raw,
    rawText: raw,
  };
}

export interface SqlDdlToken {
  readonly text: string;
  readonly cls?: string;
}

/**
 * Pure data tokenizer for static DDL previews (rendered strictly via Vue text
 * interpolation — ZERO `v-html` / XSS surface anywhere in the app).
 */
export function tokenizeSqlDdl(sql: string): SqlDdlToken[] {
  const tokenRe =
    /(--[^\n]*|#[^\n]*|\/\*[\s\S]*?\*\/)|('(?:\\.|''|[^'\\])*')|(\b(?:CREATE|TABLE|VIEW|IF|NOT|EXISTS|PRIMARY|KEY|UNIQUE|ENGINE|DEFAULT|CHARSET|COLLATE|COMMENT|PARTITION|ORDER|BY|SETTINGS|AUTO_INCREMENT|UNSIGNED|NULL|SELECT|FROM|WHERE|AND|OR|GROUP|HAVING|LIMIT|ASC|DESC|AS|ON|JOIN|LEFT|RIGHT|INNER|INSERT|INTO|VALUES|UPDATE|SET|DELETE|DROP|ALTER|INDEX|TTL|CODEC)\b)|(\b(?:UInt8|UInt16|UInt32|UInt64|Int8|Int16|Int32|Int64|Float32|Float64|Decimal|String|FixedString|LowCardinality|Nullable|Array|Tuple|Date|Date32|DateTime|DateTime64|varchar|char|text|longtext|tinyint|smallint|int|bigint|json|timestamp|datetime)\b)|(\b\d+(?:\.\d+)?\b)/gi;

  const tokens: SqlDdlToken[] = [];
  let lastIndex = 0;

  for (const match of sql.matchAll(tokenRe)) {
    const start = match.index ?? 0;
    if (start > lastIndex) {
      tokens.push({ text: sql.slice(lastIndex, start) });
    }
    const text = match[0];
    if (match[1]) tokens.push({ text, cls: 'sql-comment' });
    else if (match[2]) tokens.push({ text, cls: 'sql-str' });
    else if (match[3]) tokens.push({ text, cls: 'sql-kw' });
    else if (match[4]) tokens.push({ text, cls: 'sql-type' });
    else if (match[5]) tokens.push({ text, cls: 'sql-num' });
    else tokens.push({ text });
    lastIndex = start + text.length;
  }

  if (lastIndex < sql.length) {
    tokens.push({ text: sql.slice(lastIndex) });
  }
  return tokens;
}
