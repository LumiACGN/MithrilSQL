import { isTauriRuntime } from '@/api/tauri';
import { invokeRustCodec, utf8ByteLength } from '../ipcBridge';
import { safeCodecError } from '../safeError';
import type { CodecPlugin } from '../types';

const encoder = new TextEncoder();

// Compact pure-TS MD5 fallback (RFC 1321) used solely outside Tauri desktop runtime.
function md5Hex(input: string): string {
  const bytes = encoder.encode(input);
  const wordsLen = ((bytes.length + 8) >> 6) * 16 + 16;
  const x = new Uint32Array(wordsLen);
  for (let i = 0; i < bytes.length; i++) {
    x[i >> 2] = (x[i >> 2] ?? 0) | (bytes[i]! << ((i % 4) * 8));
  }
  x[bytes.length >> 2] = (x[bytes.length >> 2] ?? 0) | (0x80 << ((bytes.length % 4) * 8));
  const bitLen = bytes.length * 8;
  x[wordsLen - 2] = bitLen >>> 0;
  x[wordsLen - 1] = Math.floor(bitLen / 0x100000000) >>> 0;

  const s = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
    5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
  ];
  const k = Array.from({ length: 64 }, (_, i) => Math.floor(Math.abs(Math.sin(i + 1)) * 0x100000000) >>> 0);

  let a0 = 0x67452301;
  let b0 = 0xefcdab89;
  let c0 = 0x98badcfe;
  let d0 = 0x10325476;

  for (let i = 0; i < wordsLen; i += 16) {
    let a = a0;
    let b = b0;
    let c = c0;
    let d = d0;
    for (let j = 0; j < 64; j++) {
      let f = 0;
      let g = 0;
      if (j < 16) {
        f = (b & c) | (~b & d);
        g = j;
      } else if (j < 32) {
        f = (d & b) | (~d & c);
        g = (5 * j + 1) % 16;
      } else if (j < 48) {
        f = b ^ c ^ d;
        g = (3 * j + 5) % 16;
      } else {
        f = c ^ (b | ~d);
        g = (7 * j) % 16;
      }
      const temp = d;
      d = c;
      c = b;
      const sum = (a + f + (k[j] ?? 0) + (x[i + g] ?? 0)) >>> 0;
      const rot = s[j] ?? 0;
      b = (b + ((sum << rot) | (sum >>> (32 - rot)))) >>> 0;
      a = temp;
    }
    a0 = (a0 + a) >>> 0;
    b0 = (b0 + b) >>> 0;
    c0 = (c0 + c) >>> 0;
    d0 = (d0 + d) >>> 0;
  }

  return [a0, b0, c0, d0]
    .map((n) => {
      let h = '';
      for (let i = 0; i < 4; i++) {
        h += ((n >>> (i * 8)) & 0xff).toString(16).padStart(2, '0');
      }
      return h;
    })
    .join('');
}

async function webSubtleHex(algo: 'SHA-1' | 'SHA-256', input: string): Promise<string> {
  const buf = await crypto.subtle.digest(algo, encoder.encode(input));
  return Array.from(new Uint8Array(buf), (b) => b.toString(16).padStart(2, '0')).join('');
}

export const hashDigestCodec: CodecPlugin = {
  id: 'hash',
  name: '哈希摘要',
  category: 'sql',
  priority: 10,
  // Never hijack auto-detect; always invoked explicitly
  detect: () => null,
  actions: [
    {
      id: 'all',
      label: 'MD5 / SHA-1 / SHA-256',
      options: [{ key: 'uppercase', label: '大写输出', type: 'toggle', defaultValue: false }],
    },
    {
      id: 'md5',
      label: 'MD5',
      options: [{ key: 'uppercase', label: '大写输出', type: 'toggle', defaultValue: false }],
    },
    {
      id: 'sha1',
      label: 'SHA-1',
      options: [{ key: 'uppercase', label: '大写输出', type: 'toggle', defaultValue: false }],
    },
    {
      id: 'sha256',
      label: 'SHA-256',
      options: [{ key: 'uppercase', label: '大写输出', type: 'toggle', defaultValue: false }],
    },
  ],
  async transform(input, actionId, options) {
    if (isTauriRuntime()) {
      return invokeRustCodec('hash', actionId, input, options);
    }

    const upper = Boolean(options?.uppercase);
    const fmt = (h: string) => (upper ? h.toUpperCase() : h);
    const md5 = fmt(md5Hex(input));
    const sha1 = fmt(await webSubtleHex('SHA-1', input));
    const sha256 = fmt(await webSubtleHex('SHA-256', input));
    const meta = [
      { label: 'UTF-8 字节数', value: `${utf8ByteLength(input)} B` },
      { label: 'MD5', value: md5 },
      { label: 'SHA-1', value: sha1 },
      { label: 'SHA-256', value: sha256 },
    ];

    switch (actionId) {
      case 'all':
        return {
          output: `MD5:    ${md5}\nSHA-1:  ${sha1}\nSHA-256:${sha256}`,
          language: 'text',
          meta,
          canChain: false,
        };
      case 'md5':
        return { output: md5, language: 'text', meta, canChain: false };
      case 'sha1':
        return { output: sha1, language: 'text', meta, canChain: false };
      case 'sha256':
        return { output: sha256, language: 'text', meta, canChain: false };
      default:
        throw safeCodecError(`Unsupported hash action: ${actionId}`);
    }
  },
};
