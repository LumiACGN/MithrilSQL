import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch } from '../types';

const HTML_DECODE_MAP: Record<string, string> = {
  '&amp;': '&',
  '&lt;': '<',
  '&gt;': '>',
  '&quot;': '"',
  '&#39;': "'",
  '&apos;': "'",
  '&nbsp;': ' ',
};

const HTML_ENCODE_MAP: Record<string, string> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
};

/** Pure string HTML entity decoder — NEVER uses DOM `innerHTML` (zero XSS surface). */
export function decodeHtmlEntitiesSafe(input: string): string {
  return input
    .replace(/&#x([\da-fA-F]+);/g, (full, hex) => {
      const cp = parseInt(hex, 16);
      return Number.isFinite(cp) && cp >= 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : full;
    })
    .replace(/&#(\d+);/g, (full, dec) => {
      const cp = parseInt(dec, 10);
      return Number.isFinite(cp) && cp >= 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : full;
    })
    .replace(/&(?:amp|lt|gt|quot|apos|nbsp|#39);/gi, (ent) => HTML_DECODE_MAP[ent.toLowerCase()] ?? ent);
}

export function encodeHtmlEntities(input: string): string {
  return input.replace(/[&<>"']/g, (ch) => HTML_ENCODE_MAP[ch] ?? ch);
}

function decodeUnicode(input: string): string {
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

function encodeUnicode(input: string): string {
  let out = '';
  for (let i = 0; i < input.length; i++) {
    const code = input.charCodeAt(i);
    out += code > 127 ? `\\u${code.toString(16).padStart(4, '0')}` : input[i];
  }
  return out;
}

function detectWebEncoding(input: string): DetectMatch | null {
  if (/(?:%[\dA-Fa-f]{2}){2,}/.test(input)) {
    return { confidence: 86, badge: 'URL 编码', defaultAction: 'urlDecode' };
  }
  if (/\\u[\dA-Fa-f]{4}/.test(input)) {
    return { confidence: 85, badge: 'Unicode', defaultAction: 'unicodeDecode' };
  }
  if (/&(?:lt|gt|amp|quot|apos|nbsp|#\d+|#x[\da-fA-F]+);/i.test(input)) {
    return { confidence: 82, badge: 'HTML 实体', defaultAction: 'htmlDecode' };
  }
  return null;
}

export const webEncodingCodec: CodecPlugin = {
  id: 'web-encoding',
  name: 'URL / Unicode / HTML',
  category: 'encoding',
  priority: 76,
  detect: detectWebEncoding,
  actions: [
    { id: 'urlDecode', label: 'URL 解码' },
    { id: 'urlEncode', label: 'URL 编码' },
    { id: 'unicodeDecode', label: 'Unicode 解码' },
    { id: 'unicodeEncode', label: 'Unicode 编码' },
    { id: 'htmlDecode', label: 'HTML 实体解码' },
    { id: 'htmlEncode', label: 'HTML 实体编码' },
  ],
  transform(input, actionId) {
    switch (actionId) {
      case 'urlDecode':
        try {
          return { output: decodeURIComponent(input.replace(/\+/g, '%20')), language: 'text', canChain: true };
        } catch {
          throw safeCodecError('无效的 URL 百分号编码序列');
        }
      case 'urlEncode':
        return { output: encodeURIComponent(input), language: 'text', canChain: false };
      case 'unicodeDecode':
        return { output: decodeUnicode(input), language: 'text', canChain: true };
      case 'unicodeEncode':
        return { output: encodeUnicode(input), language: 'text', canChain: false };
      case 'htmlDecode':
        return { output: decodeHtmlEntitiesSafe(input), language: 'text', canChain: true };
      case 'htmlEncode':
        return { output: encodeHtmlEntities(input), language: 'text', canChain: false };
      default:
        throw safeCodecError(`Unsupported web encoding action: ${actionId}`);
    }
  },
};
