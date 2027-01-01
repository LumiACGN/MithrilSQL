import type { CodecPlugin, DetectMatch } from '../types';

function detectMultilineIds(input: string): DetectMatch | null {
  const t = input.trim();
  if (/^[{[<]/.test(t) || /^\s*(SELECT|INSERT|UPDATE|DELETE|CREATE|WITH)\b/i.test(t)) {
    return null;
  }
  const lines = t
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length < 3 || !lines.every((l) => l.length <= 64)) return null;
  return { confidence: 62, badge: `${lines.length} 行 → IN`, defaultAction: 'stringIn' };
}

function parseValues(input: string, dedup: boolean): string[] {
  const raw = input
    .split(/[\r\n,;|\t]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  return dedup ? Array.from(new Set(raw)) : raw;
}

export const sqlInListCodec: CodecPlugin = {
  id: 'sql-in',
  name: 'SQL IN 生成器',
  category: 'sql',
  priority: 40,
  detect: detectMultilineIds,
  actions: [
    {
      id: 'stringIn',
      label: "字符串 IN ('a', 'b')",
      options: [
        { key: 'dedup', label: '自动去重', type: 'toggle', defaultValue: true },
        { key: 'multiline', label: '多行排版', type: 'toggle', defaultValue: false },
      ],
    },
    {
      id: 'numberIn',
      label: '数值 IN (1, 2)',
      options: [
        { key: 'dedup', label: '自动去重', type: 'toggle', defaultValue: true },
        { key: 'multiline', label: '多行排版', type: 'toggle', defaultValue: false },
      ],
    },
  ],
  transform(input, actionId, options) {
    const dedup = options?.dedup !== false;
    const multiline = Boolean(options?.multiline);
    const items = parseValues(input, dedup);
    const sep = multiline ? ',\n  ' : ', ';

    const formatted =
      actionId === 'numberIn'
        ? items.filter((v) => /^-?\d+(\.\d+)?$/.test(v))
        : items.map((v) => `'${v.replace(/'/g, "''")}'`);

    const output = multiline ? `(\n  ${formatted.join(sep)}\n)` : `(${formatted.join(sep)})`;

    return {
      output,
      language: 'sql',
      meta: [
        { label: '输出项数', value: String(formatted.length) },
        { label: '去重', value: dedup ? '已开启' : '未开启' },
      ],
      canChain: false,
    };
  },
};
