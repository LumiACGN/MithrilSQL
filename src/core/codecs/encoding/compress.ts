import { isTauriRuntime } from '@/api/tauri';
import { MAX_DECOMPRESS_BYTES, invokeRustCodec } from '../ipcBridge';
import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch, TransformResult } from '../types';

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: false });

function isGzipMagic(bytes: Uint8Array): boolean {
  return bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b;
}

function isZlibMagic(bytes: Uint8Array): boolean {
  return (
    bytes.length >= 2 &&
    bytes[0] === 0x78 &&
    (bytes[1] === 0x01 || bytes[1] === 0x5e || bytes[1] === 0x9c || bytes[1] === 0xda)
  );
}

function tryDecodePrefix(input: string): { bytes: Uint8Array; enc: 'Base64' | 'Hex' } | null {
  const compact = input.replace(/\s+/g, '');
  if (compact.length < 4) return null;

  const hexCand = compact.replace(/^0x/i, '');
  if (hexCand.length >= 4 && hexCand.length % 2 === 0 && /^[\da-fA-F]+$/.test(hexCand)) {
    const sample = hexCand.slice(0, 8);
    const bytes = new Uint8Array(sample.length / 2);
    for (let i = 0; i < bytes.length; i++) {
      bytes[i] = parseInt(sample.slice(i * 2, i * 2 + 2), 16);
    }
    if (isGzipMagic(bytes) || isZlibMagic(bytes)) {
      return { bytes, enc: 'Hex' };
    }
  }

  if (/^[A-Za-z0-9+/=_-]{8,}$/.test(compact)) {
    try {
      const sample = compact.slice(0, 12).replace(/-/g, '+').replace(/_/g, '/');
      const padded = sample.padEnd(sample.length + ((4 - (sample.length % 4)) % 4), '=');
      const bin = atob(padded);
      const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
      if (isGzipMagic(bytes) || isZlibMagic(bytes)) {
        return { bytes, enc: 'Base64' };
      }
    } catch {
      return null;
    }
  }
  return null;
}

function decodeAllBytes(input: string): Uint8Array {
  const compact = input.replace(/\s+/g, '');
  const hexCand = compact.replace(/^0x/i, '');
  if (hexCand.length >= 4 && hexCand.length % 2 === 0 && /^[\da-fA-F]+$/.test(hexCand)) {
    const out = new Uint8Array(hexCand.length / 2);
    for (let i = 0; i < out.length; i++) {
      out[i] = parseInt(hexCand.slice(i * 2, i * 2 + 2), 16);
    }
    if (isGzipMagic(out) || isZlibMagic(out)) return out;
  }
  const normalized = compact.replace(/-/g, '+').replace(/_/g, '/');
  const padded = normalized.padEnd(normalized.length + ((4 - (normalized.length % 4)) % 4), '=');
  const bin = atob(padded);
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
}

function bytesToBase64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]!);
  return btoa(bin);
}

function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

async function webDecompressBounded(
  bytes: Uint8Array,
  format: 'gzip' | 'deflate',
): Promise<Uint8Array> {
  if (typeof DecompressionStream === 'undefined') {
    throw safeCodecError('当前环境不支持 DecompressionStream，请在桌面端运行');
  }
  const stream = new Blob([bytes.slice()]).stream().pipeThrough(new DecompressionStream(format));
  const reader = stream.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;

  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      if (value) {
        total += value.byteLength;
        if (total > MAX_DECOMPRESS_BYTES) {
          await reader.cancel();
          throw safeCodecError('解压结果超过 10 MB 安全上限，已中止以防止内存溢出');
        }
        chunks.push(value);
      }
    }
  } finally {
    reader.releaseLock();
  }

  const out = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    out.set(c, offset);
    offset += c.byteLength;
  }
  return out;
}

async function webCompress(
  text: string,
  format: 'gzip' | 'deflate',
  outputEncoding: string,
): Promise<TransformResult> {
  if (typeof CompressionStream === 'undefined') {
    throw safeCodecError('当前环境不支持 CompressionStream，请在桌面端运行');
  }
  const src = encoder.encode(text);
  const stream = new Blob([src]).stream().pipeThrough(new CompressionStream(format));
  const buf = new Uint8Array(await new Response(stream).arrayBuffer());
  const output = outputEncoding === 'hex' ? bytesToHex(buf) : bytesToBase64(buf);
  return {
    output,
    language: 'text',
    meta: [
      { label: '算法', value: format === 'gzip' ? 'Gzip' : 'Zlib' },
      { label: '原始体积', value: `${src.byteLength} B` },
      { label: '压缩体积', value: `${buf.byteLength} B` },
      { label: '输出编码', value: outputEncoding === 'hex' ? 'Hex' : 'Base64' },
    ],
    canChain: false,
  };
}

function detectCompress(input: string): DetectMatch | null {
  const probe = tryDecodePrefix(input);
  if (!probe) return null;
  if (isGzipMagic(probe.bytes)) {
    return {
      confidence: 96,
      badge: `Gzip(${probe.enc})`,
      defaultAction: 'gzipDecompress',
    };
  }
  return {
    confidence: 93,
    badge: `Zlib(${probe.enc})`,
    defaultAction: 'zlibDecompress',
  };
}

export const compressCodec: CodecPlugin = {
  id: 'compress',
  name: 'Gzip / Zlib',
  category: 'encoding',
  priority: 95,
  detect: detectCompress,
  actions: [
    { id: 'gzipDecompress', label: 'Gzip 解压' },
    { id: 'zlibDecompress', label: 'Zlib 解压' },
    {
      id: 'gzipCompress',
      label: 'Gzip 压缩',
      options: [
        {
          key: 'outputEncoding',
          label: '输出编码',
          type: 'select',
          defaultValue: 'base64',
          choices: [
            { label: 'Base64', value: 'base64' },
            { label: 'Hex', value: 'hex' },
          ],
        },
      ],
    },
    {
      id: 'zlibCompress',
      label: 'Zlib 压缩',
      options: [
        {
          key: 'outputEncoding',
          label: '输出编码',
          type: 'select',
          defaultValue: 'base64',
          choices: [
            { label: 'Base64', value: 'base64' },
            { label: 'Hex', value: 'hex' },
          ],
        },
      ],
    },
  ],
  async transform(input, actionId, options) {
    if (isTauriRuntime()) {
      return invokeRustCodec('compress', actionId, input, options);
    }

    const outEnc = String(options?.outputEncoding ?? 'base64');
    if (actionId === 'gzipDecompress' || actionId === 'zlibDecompress') {
      const bytes = decodeAllBytes(input);
      const dec = await webDecompressBounded(bytes, actionId === 'gzipDecompress' ? 'gzip' : 'deflate');
      const output = decoder.decode(dec);
      return {
        output,
        language: 'text',
        meta: [
          { label: '算法', value: actionId === 'gzipDecompress' ? 'Gzip (1F 8B)' : 'Zlib' },
          { label: '压缩体积', value: `${bytes.byteLength} B` },
          { label: '解压体积', value: `${dec.byteLength} B` },
        ],
        canChain: true,
      };
    }
    if (actionId === 'gzipCompress') return webCompress(input, 'gzip', outEnc);
    if (actionId === 'zlibCompress') return webCompress(input, 'deflate', outEnc);
    throw safeCodecError(`Unsupported compress action: ${actionId}`);
  },
};
