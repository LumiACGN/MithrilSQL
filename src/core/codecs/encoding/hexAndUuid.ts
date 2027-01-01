import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch } from '../types';

const encoder = new TextEncoder();
const strictDecoder = new TextDecoder('utf-8', { fatal: true });

const UUID_RE = /^[\da-fA-F]{8}-[\da-fA-F]{4}-[\da-fA-F]{4}-[\da-fA-F]{4}-[\da-fA-F]{12}$/;

function cleanHex(input: string): string {
  return input.trim().replace(/^0x/i, '').replace(/\s+/g, '');
}

function tryHexToUtf8(hex: string): string | null {
  if (!hex || hex.length % 2 !== 0 || !/^[\da-fA-F]+$/.test(hex)) return null;
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < bytes.length; i++) {
    bytes[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  try {
    return strictDecoder.decode(bytes);
  } catch {
    return null;
  }
}

function formatUuidFrom32Hex(hex: string): string {
  const h = hex.toLowerCase();
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20, 32)}`;
}

function detectHexUuid(input: string): DetectMatch | null {
  const t = input.trim();
  if (UUID_RE.test(t)) {
    return { confidence: 92, badge: 'UUID', defaultAction: 'uuidToHex' };
  }
  const h = cleanHex(t);
  if (h.length === 32 && /^[\da-fA-F]{32}$/.test(h)) {
    return { confidence: 84, badge: 'BINARY(16) UUID', defaultAction: 'hexToUuid' };
  }
  if (/^0x[\da-fA-F]{2,}$/i.test(t) && h.length % 2 === 0) {
    const utf8 = tryHexToUtf8(h);
    if (utf8 !== null) {
      return { confidence: 83, badge: 'Hex', defaultAction: 'hexToText' };
    }
  }
  return null;
}

export const hexUuidCodec: CodecPlugin = {
  id: 'hex-uuid',
  name: 'Hex / Binary UUID',
  category: 'encoding',
  priority: 74,
  detect: detectHexUuid,
  actions: [
    { id: 'hexToUuid', label: 'BINARY(16) → UUID' },
    { id: 'uuidToHex', label: 'UUID → 0x Hex' },
    { id: 'hexToText', label: 'Hex → UTF-8' },
    { id: 'textToHex', label: 'UTF-8 → 0x Hex' },
  ],
  transform(input, actionId) {
    switch (actionId) {
      case 'hexToUuid': {
        const h = cleanHex(input);
        if (!/^[\da-fA-F]{32}$/.test(h)) {
          throw safeCodecError('BINARY(16) 转 UUID 需要 32 位十六进制字符串');
        }
        const uuid = formatUuidFrom32Hex(h);
        return {
          output: uuid,
          language: 'text',
          meta: [{ label: '格式', value: 'UUID v4 / RFC 4122' }],
          canChain: false,
        };
      }
      case 'uuidToHex': {
        const t = input.trim();
        if (!UUID_RE.test(t)) throw safeCodecError('请输入合法的标准 UUID (8-4-4-4-12)');
        const hex = t.replace(/-/g, '').toLowerCase();
        return {
          output: `0x${hex}`,
          language: 'text',
          meta: [
            { label: '纯 Hex', value: hex },
            { label: 'MySQL', value: `UNHEX('${hex}')` },
          ],
          canChain: false,
        };
      }
      case 'hexToText': {
        const h = cleanHex(input);
        const text = tryHexToUtf8(h);
        if (text === null) throw safeCodecError('无效的 Hex 或非合法 UTF-8 字节序列');
        return {
          output: text,
          language: 'text',
          meta: [{ label: '字节数', value: `${h.length / 2} B` }],
          canChain: true,
        };
      }
      case 'textToHex': {
        const bytes = encoder.encode(input);
        const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
        return {
          output: `0x${hex}`,
          language: 'text',
          meta: [{ label: 'UTF-8 字节数', value: `${bytes.length} B` }],
          canChain: false,
        };
      }
      default:
        throw safeCodecError(`Unsupported hex/uuid action: ${actionId}`);
    }
  },
};
