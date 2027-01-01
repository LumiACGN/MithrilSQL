import type { CodecPlugin, DetectMatch } from '../types';

function detectDelimiter(input: string): string | null {
  const trimmed = input.trim();
  if (!trimmed || trimmed.includes('\n')) return null;
  if (/^[{[<]/.test(trimmed)) return null;
  if (/^https?:\/\//i.test(trimmed)) return null;
  if (/^\s*(SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER)\b/i.test(trimmed)) return null;

  for (const delim of [',', '|', ';']) {
    const parts = trimmed.split(delim).map((p) => p.trim()).filter(Boolean);
    if (parts.length >= 3 && parts.every((p) => p.length <= 80)) {
      return delim;
    }
  }
  return null;
}

function detectList(input: string): DetectMatch | null {
  const delim = detectDelimiter(input);
  if (!delim) return null;
  const count = input
    .trim()
    .split(delim)
    .map((p) => p.trim())
    .filter(Boolean).length;
  return {
    confidence: 68,
    badge: `列表 · ${count} 项`,
    defaultAction: 'splitLines',
  };
}

function splitItems(input: string): string[] {
  const delim = detectDelimiter(input) ?? (input.includes('|') ? '|' : input.includes(';') ? ';' : ',');
  return input
    .split(new RegExp(`[${delim === '|' ? '\\|' : delim}\\r\\n]+`))
    .map((s) => s.trim())
    .filter(Boolean);
}

export const delimitedListCodec: CodecPlugin = {
  id: 'delimited-list',
  name: '分隔符列表',
  category: 'structure',
  priority: 30,
  detect: detectList,
  actions: [
    { id: 'splitLines', label: '按行拆解' },
    { id: 'dedupSort', label: '去重排序' },
    { id: 'toSqlIn', label: '转 SQL IN' },
  ],
  transform(input, actionId) {
    const items = splitItems(input);
    switch (actionId) {
      case 'splitLines': {
        const pad = String(items.length).length;
        const output = items
          .map((item, idx) => `${String(idx + 1).padStart(pad, ' ')}. ${item}`)
          .join('\n');
        return {
          output,
          language: 'text',
          meta: [{ label: '总项数', value: String(items.length) }],
          canChain: false,
        };
      }
      case 'dedupSort': {
        const unique = Array.from(new Set(items)).sort((a, b) => a.localeCompare(b));
        return {
          output: unique.join('\n'),
          language: 'text',
          meta: [
            { label: '原项数', value: String(items.length) },
            { label: '去重后', value: String(unique.length) },
          ],
          canChain: false,
        };
      }
      case 'toSqlIn': {
        const unique = Array.from(new Set(items));
        const allNum = unique.length > 0 && unique.every((v) => /^-?\d+(\.\d+)?$/.test(v));
        const body = unique
          .map((v) => (allNum ? v : `'${v.replace(/'/g, "''")}'`))
          .join(', ');
        return {
          output: `(${body})`,
          language: 'sql',
          meta: [
            { label: '去重项数', value: String(unique.length) },
            { label: '类型', value: allNum ? '数值型' : '字符串型' },
          ],
          canChain: false,
        };
      }
      default:
        throw new Error(`Unsupported list action: ${actionId}`);
    }
  },
};
