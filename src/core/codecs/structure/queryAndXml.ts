import { formatSafeJsonError, safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch } from '../types';

function extractQueryString(input: string): string {
  const trimmed = input.trim();
  const qIdx = trimmed.indexOf('?');
  if (qIdx >= 0 && trimmed.includes('=')) {
    const afterQ = trimmed.slice(qIdx + 1);
    const hashIdx = afterQ.indexOf('#');
    return hashIdx >= 0 ? afterQ.slice(0, hashIdx) : afterQ;
  }
  return trimmed.startsWith('?') ? trimmed.slice(1) : trimmed;
}

function detectQueryString(input: string): DetectMatch | null {
  const trimmed = input.trim();
  if (!trimmed || trimmed.includes('\n')) return null;
  const qs = extractQueryString(trimmed);
  if (!qs.includes('=') || !qs.includes('&')) return null;
  const params = new URLSearchParams(qs);
  const count = Array.from(params.keys()).length;
  if (count < 2) return null;
  return { confidence: 80, badge: `QueryString · ${count}`, defaultAction: 'toJson' };
}

export const queryStringCodec: CodecPlugin = {
  id: 'querystring',
  name: 'QueryString',
  category: 'structure',
  priority: 62,
  detect: detectQueryString,
  actions: [
    {
      id: 'toJson',
      label: '转 JSON',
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
    { id: 'fromJson', label: 'JSON → QueryString' },
  ],
  transform(input, actionId, options) {
    if (actionId === 'toJson') {
      const qs = extractQueryString(input);
      const params = new URLSearchParams(qs);
      const obj: Record<string, string | string[]> = {};
      for (const [k, v] of params.entries()) {
        const existing = obj[k];
        if (existing === undefined) obj[k] = v;
        else if (Array.isArray(existing)) existing.push(v);
        else obj[k] = [existing, v];
      }
      const indent = String(options?.indent) === '4' ? 4 : 2;
      return {
        output: JSON.stringify(obj, null, indent),
        language: 'json',
        meta: [{ label: '参数个数', value: String(Object.keys(obj).length) }],
        canChain: true,
      };
    }

    if (actionId === 'fromJson') {
      let parsed: unknown;
      try {
        parsed = JSON.parse(input);
      } catch (err) {
        throw safeCodecError(formatSafeJsonError(err, input));
      }
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        throw safeCodecError('QueryString 需要 JSON 对象');
      }
      const params = new URLSearchParams();
      for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
        if (Array.isArray(v)) {
          v.forEach((item) => params.append(k, String(item ?? '')));
        } else if (v !== null && v !== undefined) {
          params.append(k, String(v));
        }
      }
      return { output: params.toString(), language: 'text', canChain: false };
    }
    throw safeCodecError(`Unsupported QueryString action: ${actionId}`);
  },
};

function detectXml(input: string): DetectMatch | null {
  const trimmed = input.trim();
  if (trimmed.length < 7) return null;
  if (!trimmed.startsWith('<') || !trimmed.endsWith('>')) return null;
  if (!/<\/?[a-zA-Z_][\w:.-]*[^>]*>/.test(trimmed)) return null;
  return { confidence: 86, badge: 'XML', defaultAction: 'format' };
}

function formatXml(xml: string, indentSize = 2): string {
  const pad = ' '.repeat(indentSize);
  const compact = xml.trim().replace(/>\s+</g, '><');
  const tokens = compact.match(/(<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<![\s\S]*?>|<\/?[^>]+>|[^<]+)/g);
  if (!tokens) return xml;

  const lines: string[] = [];
  let depth = 0;

  for (const tok of tokens) {
    if (tok.startsWith('</')) {
      depth = Math.max(0, depth - 1);
      lines.push(`${pad.repeat(depth)}${tok}`);
    } else if (tok.startsWith('<?') || tok.startsWith('<!') || tok.endsWith('/>')) {
      lines.push(`${pad.repeat(depth)}${tok}`);
    } else if (tok.startsWith('<')) {
      lines.push(`${pad.repeat(depth)}${tok}`);
      depth++;
    } else {
      const text = tok.trim();
      if (text) {
        lines.push(`${pad.repeat(depth)}${text}`);
      }
    }
  }
  return lines.join('\n');
}

export const xmlCodec: CodecPlugin = {
  id: 'xml',
  name: 'XML',
  category: 'structure',
  priority: 78,
  detect: detectXml,
  actions: [
    {
      id: 'format',
      label: '格式化',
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
    { id: 'minify', label: '压缩' },
  ],
  transform(input, actionId, options) {
    if (actionId === 'minify') {
      return {
        output: input.trim().replace(/>\s+</g, '><'),
        language: 'xml',
        canChain: false,
      };
    }
    const indent = String(options?.indent) === '4' ? 4 : 2;
    return {
      output: formatXml(input, indent),
      language: 'xml',
      canChain: false,
    };
  },
};
