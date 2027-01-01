import type { CodecPlugin, DetectMatch } from '../types';

function detectClickHouseLiteral(input: string): DetectMatch | null {
  const t = input.trim();
  if (t.length < 4) return null;
  const isTuple = t.startsWith('(') && t.endsWith(')') && t.includes(',') && !/^\s*select\b/i.test(t);
  const isMap = t.startsWith('{') && t.endsWith('}') && t.includes("'");
  const isArr = t.startsWith('[') && t.endsWith(']') && t.includes("'");
  if (!isTuple && !isMap && !isArr) return null;

  return {
    confidence: 82,
    badge: isTuple ? 'CH Tuple' : isMap ? 'CH Map' : 'CH Array',
    defaultAction: 'format',
  };
}

function formatLiteral(input: string, indentSize = 2): string {
  const pad = ' '.repeat(indentSize);
  let out = '';
  let depth = 0;
  let inSingle = false;
  let inDouble = false;

  for (let i = 0; i < input.length; i++) {
    const ch = input[i]!;
    const prev = i > 0 ? input[i - 1] : '';

    if (inSingle) {
      out += ch;
      if (ch === "'" && prev !== '\\') inSingle = false;
      continue;
    }
    if (inDouble) {
      out += ch;
      if (ch === '"' && prev !== '\\') inDouble = false;
      continue;
    }

    if (ch === "'") {
      inSingle = true;
      out += ch;
    } else if (ch === '"') {
      inDouble = true;
      out += ch;
    } else if (ch === '[' || ch === '{' || ch === '(') {
      depth++;
      out += `${ch}\n${pad.repeat(depth)}`;
    } else if (ch === ']' || ch === '}' || ch === ')') {
      depth = Math.max(0, depth - 1);
      out = out.trimEnd() + `\n${pad.repeat(depth)}${ch}`;
    } else if (ch === ',') {
      out = out.trimEnd() + `,\n${pad.repeat(depth)}`;
    } else if (ch === ':') {
      out = out.trimEnd() + ': ';
    } else if (/\s/.test(ch)) {
      if (out.length > 0 && !out.endsWith(' ') && !out.endsWith('\n')) {
        out += ' ';
      }
    } else {
      out += ch;
    }
  }
  return out.replace(/[ \t]+\n/g, '\n').trim();
}

function minifyLiteral(input: string): string {
  let out = '';
  let inSingle = false;
  let inDouble = false;
  for (let i = 0; i < input.length; i++) {
    const ch = input[i]!;
    const prev = i > 0 ? input[i - 1] : '';
    if (inSingle) {
      out += ch;
      if (ch === "'" && prev !== '\\') inSingle = false;
      continue;
    }
    if (inDouble) {
      out += ch;
      if (ch === '"' && prev !== '\\') inDouble = false;
      continue;
    }
    if (ch === "'") {
      inSingle = true;
      out += ch;
    } else if (ch === '"') {
      inDouble = true;
      out += ch;
    } else if (!/\s/.test(ch)) {
      out += ch;
    }
  }
  return out;
}

export const clickhouseLiteralCodec: CodecPlugin = {
  id: 'clickhouse-literal',
  name: 'ClickHouse 字面量',
  category: 'structure',
  priority: 65,
  detect: detectClickHouseLiteral,
  actions: [
    {
      id: 'format',
      label: '美化缩进',
      options: [
        {
          key: 'indent',
          label: '缩进',
          type: 'select',
          defaultValue: '2',
          choices: [
            { label: '2 空格', value: '2' },
            { label: '4 空格', value: '4' },
          ],
        },
      ],
    },
    { id: 'minify', label: '压缩单行' },
  ],
  transform(input, actionId, options) {
    if (actionId === 'minify') {
      return { output: minifyLiteral(input.trim()), language: 'text', canChain: false };
    }
    const indent = String(options?.indent) === '4' ? 4 : 2;
    return {
      output: formatLiteral(input.trim(), indent),
      language: 'text',
      canChain: false,
    };
  },
};
