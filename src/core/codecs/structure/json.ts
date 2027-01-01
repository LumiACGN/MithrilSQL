import { isTauriRuntime } from '@/api/tauri';
import {
  LARGE_TEXT_THRESHOLD_BYTES,
  invokeRustCodec,
  utf8ByteLength,
} from '../ipcBridge';
import { formatSafeJsonError, safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch, TransformResult } from '../types';

function sortKeysDeep(val: unknown): unknown {
  if (Array.isArray(val)) return val.map(sortKeysDeep);
  if (val !== null && typeof val === 'object') {
    const rec = val as Record<string, unknown>;
    const sorted: Record<string, unknown> = {};
    for (const k of Object.keys(rec).sort()) {
      sorted[k] = sortKeysDeep(rec[k]);
    }
    return sorted;
  }
  return val;
}

function unescapeJsonString(input: string): string {
  const trimmed = input.trim();
  if (trimmed.startsWith('"') && trimmed.endsWith('"')) {
    try {
      const parsed = JSON.parse(trimmed);
      if (typeof parsed === 'string') return parsed;
    } catch {
      // fall through
    }
  }
  try {
    const wrapped = JSON.parse(`"${trimmed.replace(/(?<!\\)"/g, '\\"')}"`);
    if (typeof wrapped === 'string') return wrapped;
  } catch {
    // fall through
  }
  return trimmed
    .replace(/\\"/g, '"')
    .replace(/\\\\/g, '\\')
    .replace(/\\n/g, '\n')
    .replace(/\\r/g, '\r')
    .replace(/\\t/g, '\t');
}

function decodeUnicodeEscapes(input: string): string {
  return input
    .replace(/\\u([\dA-Fa-f]{4})\\u([\dA-Fa-f]{4})/g, (_, h, l) => {
      const high = parseInt(h, 16);
      const low = parseInt(l, 16);
      if (high >= 0xd800 && high <= 0xdbff && low >= 0xdc00 && low <= 0xdfff) {
        return String.fromCodePoint(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00));
      }
      return String.fromCharCode(high) + String.fromCharCode(low);
    })
    .replace(/\\u([\dA-Fa-f]{4})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
}

function looksEscapedJson(trimmed: string): boolean {
  if (trimmed.startsWith('"') && trimmed.endsWith('"') && trimmed.includes('\\"')) {
    return trimmed.includes('{\\"') || trimmed.includes('[\\"') || trimmed.includes('\\"');
  }
  return (
    (trimmed.startsWith('{\\"') || trimmed.startsWith('[\\"')) &&
    trimmed.includes('\\"')
  );
}

function detectJson(input: string): DetectMatch | null {
  const trimmed = input.trim();
  if (trimmed.length < 2) return null;

  if (
    (trimmed.startsWith('{') && trimmed.endsWith('}')) ||
    (trimmed.startsWith('[') && trimmed.endsWith(']'))
  ) {
    // Avoid full JSON.parse on huge strings during auto-detect
    if (trimmed.length > LARGE_TEXT_THRESHOLD_BYTES) {
      return { confidence: 88, badge: '大 JSON', defaultAction: 'format' };
    }
    try {
      const parsed = JSON.parse(trimmed);
      if (typeof parsed === 'object' && parsed !== null) {
        const badge = Array.isArray(parsed)
          ? `Array · ${parsed.length}`
          : `JSON · ${Object.keys(parsed).length}`;
        return { confidence: 95, badge, defaultAction: 'format' };
      }
    } catch {
      return null;
    }
  }

  if (looksEscapedJson(trimmed)) {
    const unescaped = unescapeJsonString(trimmed);
    const ut = unescaped.trim();
    if ((ut.startsWith('{') && ut.endsWith('}')) || (ut.startsWith('[') && ut.endsWith(']'))) {
      return { confidence: 91, badge: '转义 JSON', defaultAction: 'unescape' };
    }
  }

  return null;
}

export const jsonCodec: CodecPlugin = {
  id: 'json',
  name: 'JSON',
  category: 'structure',
  priority: 85,
  detect: detectJson,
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
        {
          key: 'sortKeys',
          label: 'Key 排序',
          type: 'toggle',
          defaultValue: false,
        },
      ],
    },
    { id: 'minify', label: '压缩' },
    { id: 'unescape', label: '去转义' },
    { id: 'escape', label: '加转义' },
    { id: 'unicodeToZh', label: '\\uXXXX → 中文' },
  ],
  transform(input, actionId, options): Promise<TransformResult> | TransformResult {
    if (isTauriRuntime() && utf8ByteLength(input) >= LARGE_TEXT_THRESHOLD_BYTES) {
      return invokeRustCodec('json', actionId, input, options);
    }

    const indent = String(options?.indent) === '4' ? 4 : 2;
    const sortKeys = Boolean(options?.sortKeys);

    switch (actionId) {
      case 'format': {
        let parsed: unknown;
        try {
          parsed = JSON.parse(input);
        } catch (err) {
          throw safeCodecError(formatSafeJsonError(err, input));
        }
        const normalized = sortKeys ? sortKeysDeep(parsed) : parsed;
        const output = JSON.stringify(normalized, null, indent);
        const meta =
          normalized && typeof normalized === 'object'
            ? [
                {
                  label: Array.isArray(normalized) ? '元素数量' : '顶层键数',
                  value: String(
                    Array.isArray(normalized)
                      ? normalized.length
                      : Object.keys(normalized).length,
                  ),
                },
                { label: '缩进', value: `${indent} 空格` },
              ]
            : undefined;
        return { output, language: 'json', meta, canChain: false };
      }
      case 'minify': {
        let parsed: unknown;
        try {
          parsed = JSON.parse(input);
        } catch (err) {
          throw safeCodecError(formatSafeJsonError(err, input));
        }
        const normalized = sortKeys ? sortKeysDeep(parsed) : parsed;
        return {
          output: JSON.stringify(normalized),
          language: 'json',
          canChain: false,
        };
      }
      case 'unescape': {
        const output = unescapeJsonString(input);
        let isValidJson = false;
        try {
          JSON.parse(output);
          isValidJson = true;
        } catch {
          isValidJson = false;
        }
        return {
          output,
          language: isValidJson ? 'json' : 'text',
          canChain: true,
        };
      }
      case 'escape':
        return {
          output: JSON.stringify(input),
          language: 'text',
          canChain: false,
        };
      case 'unicodeToZh': {
        const output = decodeUnicodeEscapes(input);
        let isValidJson = false;
        try {
          JSON.parse(output);
          isValidJson = true;
        } catch {
          isValidJson = false;
        }
        return {
          output,
          language: isValidJson ? 'json' : 'text',
          canChain: isValidJson,
        };
      }
      default:
        throw safeCodecError(`Unsupported JSON action: ${actionId}`);
    }
  },
};
