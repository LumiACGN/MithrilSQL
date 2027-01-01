import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch } from '../types';

const encoder = new TextEncoder();
const strictDecoder = new TextDecoder('utf-8', { fatal: true });

function encodeBase64(text: string, urlSafe: boolean): string {
  const bytes = encoder.encode(text);
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]!);
  const b64 = btoa(bin);
  return urlSafe ? b64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : b64;
}

function decodeBase64ToUtf8(input: string): string | null {
  const compact = input.replace(/\s+/g, '');
  if (compact.length < 4 || !/^[A-Za-z0-9+/=_-]+$/.test(compact)) return null;
  if (compact.length % 4 === 1) return null;
  try {
    const normalized = compact.replace(/-/g, '+').replace(/_/g, '/');
    const padded = normalized.padEnd(normalized.length + ((4 - (normalized.length % 4)) % 4), '=');
    const bin = atob(padded);
    const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
    const decoded = strictDecoder.decode(bytes);
    // Reject binary garbage with excessive control characters
    let ctrl = 0;
    for (let i = 0; i < decoded.length; i++) {
      const code = decoded.charCodeAt(i);
      if (code < 9 || (code > 13 && code < 32)) ctrl++;
    }
    if (decoded.length > 0 && ctrl / decoded.length > 0.05) return null;
    return decoded;
  } catch {
    return null;
  }
}

function detectBase64(input: string): DetectMatch | null {
  const compact = input.trim().replace(/\s+/g, '');
  if (compact.length < 8) return null;
  // Avoid matching plain words or pure numbers
  if (/^\d+$/.test(compact) || /^[a-z]+$/.test(compact)) return null;
  const decoded = decodeBase64ToUtf8(compact);
  if (decoded === null || decoded.length === 0) return null;

  const looksStructured =
    decoded.startsWith('{') ||
    decoded.startsWith('[') ||
    decoded.startsWith('<') ||
    /^(?:a|O|s|C):\d+:/.test(decoded);

  return {
    confidence: looksStructured ? 92 : compact.endsWith('=') ? 86 : 74,
    badge: compact.includes('-') || compact.includes('_') ? 'Base64URL' : 'Base64',
    defaultAction: 'decode',
  };
}

export const base64Codec: CodecPlugin = {
  id: 'base64',
  name: 'Base64',
  category: 'encoding',
  priority: 72,
  detect: detectBase64,
  actions: [
    { id: 'decode', label: '解码 (UTF-8)' },
    { id: 'encode', label: '编码' },
    { id: 'encodeUrlSafe', label: 'URL-Safe 编码' },
  ],
  transform(input, actionId) {
    switch (actionId) {
      case 'decode': {
        const out = decodeBase64ToUtf8(input.trim());
        if (out === null) throw safeCodecError('无效的 Base64 或非合法 UTF-8 内容');
        return {
          output: out,
          language: 'text',
          meta: [{ label: 'UTF-8 字节数', value: `${encoder.encode(out).length} B` }],
          canChain: true,
        };
      }
      case 'encode':
        return { output: encodeBase64(input, false), language: 'text', canChain: false };
      case 'encodeUrlSafe':
        return { output: encodeBase64(input, true), language: 'text', canChain: false };
      default:
        throw safeCodecError(`Unsupported Base64 action: ${actionId}`);
    }
  },
};
