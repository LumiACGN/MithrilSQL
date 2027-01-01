import { isTauriRuntime } from '@/api/tauri';
import {
  LARGE_TEXT_THRESHOLD_BYTES,
  invokeRustCodec,
  utf8ByteLength,
} from '../ipcBridge';
import { formatSafeJsonError, safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch, TransformResult } from '../types';

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: false });
const MAX_DEPTH = 64;

/**
 * Pure-TS UTF-8 byte-accurate PHP unserializer.
 * Reads byte offsets via TextEncoder/TextDecoder so Chinese (3B) and Emoji (4B)
 * match native PHP `serialize()` length headers exactly.
 */
class PhpUnserializer {
  private readonly bytes: Uint8Array;
  private pos = 0;

  constructor(input: string) {
    this.bytes = encoder.encode(input.trim());
  }

  private fail(offset = this.pos): never {
    // Strictly omit raw bytes to prevent sensitive data leakage.
    throw safeCodecError(`Invalid PHP serialize syntax at byte offset ${offset}`);
  }

  private expect(code: number) {
    if (this.bytes[this.pos] !== code) this.fail();
    this.pos++;
  }

  private readUntil(delim: number): Uint8Array {
    const start = this.pos;
    const idx = this.bytes.indexOf(delim, start);
    if (idx < 0) this.fail(start);
    const slice = this.bytes.subarray(start, idx);
    this.pos = idx + 1;
    return slice;
  }

  private readAscii(delim: number): string {
    return decoder.decode(this.readUntil(delim));
  }

  private readUint(delim: number): number {
    const raw = this.readAscii(delim);
    if (!/^\d+$/.test(raw)) this.fail();
    const n = Number(raw);
    if (!Number.isSafeInteger(n) || n < 0) this.fail();
    return n;
  }

  private readStringPayload(byteLen: number): string {
    this.expect(34); // '"'
    const end = this.pos + byteLen;
    if (end > this.bytes.length) this.fail();
    const slice = this.bytes.subarray(this.pos, end);
    this.pos = end;
    this.expect(34); // '"'
    return decoder.decode(slice);
  }

  parse(): unknown {
    const value = this.readValue(0);
    if (this.pos !== this.bytes.length) this.fail();
    return value;
  }

  private readValue(depth: number): unknown {
    if (depth > MAX_DEPTH) {
      throw safeCodecError('PHP 序列化嵌套层级超过安全上限 (64)');
    }
    const tag = this.bytes[this.pos];
    if (tag === undefined) this.fail();
    this.pos++;

    switch (tag) {
      case 78: // 'N'
        this.expect(59); // ';'
        return null;
      case 98: { // 'b'
        this.expect(58); // ':'
        const raw = this.readAscii(59);
        if (raw === '1') return true;
        if (raw === '0') return false;
        this.fail();
      }
      case 105: { // 'i'
        this.expect(58);
        const raw = this.readAscii(59);
        if (!/^-?\d+$/.test(raw)) this.fail();
        const n = Number(raw);
        return Number.isSafeInteger(n) ? n : raw;
      }
      case 100: { // 'd'
        this.expect(58);
        const raw = this.readAscii(59);
        const n = Number(raw);
        return Number.isFinite(n) ? n : raw;
      }
      case 115: { // 's'
        this.expect(58);
        const len = this.readUint(58);
        const str = this.readStringPayload(len);
        this.expect(59);
        return str;
      }
      case 97: { // 'a'
        this.expect(58);
        const count = this.readUint(58);
        this.expect(123); // '{'
        const entries: [unknown, unknown][] = [];
        for (let i = 0; i < count; i++) {
          const k = this.readValue(depth + 1);
          const v = this.readValue(depth + 1);
          entries.push([k, v]);
        }
        this.expect(125); // '}'

        const isSequential = entries.every(([k], idx) => k === idx);
        if (isSequential) {
          return entries.map(([, v]) => v);
        }
        const obj: Record<string, unknown> = {};
        for (const [k, v] of entries) {
          const key = k === null ? '' : String(k);
          obj[key] = v;
        }
        return obj;
      }
      case 79: { // 'O'
        this.expect(58);
        const classLen = this.readUint(58);
        const className = this.readStringPayload(classLen);
        this.expect(58);
        const count = this.readUint(58);
        this.expect(123);
        const obj: Record<string, unknown> = { __class: className };
        for (let i = 0; i < count; i++) {
          const k = this.readValue(depth + 1);
          const v = this.readValue(depth + 1);
          const rawKey = k === null ? '' : String(k);
          // Strip PHP protected/private `\0*\0` or `\0Class\0` prefix
          const parts = rawKey.split('\0');
          const cleanKey = parts[parts.length - 1] ?? rawKey;
          obj[cleanKey] = v;
        }
        this.expect(125);
        return obj;
      }
      case 67: { // 'C' (Serializable custom payload)
        this.expect(58);
        const classLen = this.readUint(58);
        const className = this.readStringPayload(classLen);
        this.expect(58);
        const dataLen = this.readUint(58);
        this.expect(123);
        const end = this.pos + dataLen;
        if (end > this.bytes.length) this.fail();
        const rawData = decoder.decode(this.bytes.subarray(this.pos, end));
        this.pos = end;
        this.expect(125);
        return { __class: className, __data: rawData };
      }
      default:
        this.fail(this.pos - 1);
    }
  }
}

/**
 * Strictly computes PHP string lengths using UTF-8 byte length via `TextEncoder`.
 * NEVER uses JS UTF-16 `.length`!
 */
export function phpSerializeValue(value: unknown): string {
  if (value === null || value === undefined) return 'N;';
  if (typeof value === 'boolean') return value ? 'b:1;' : 'b:0;';
  if (typeof value === 'number') {
    if (Number.isInteger(value)) return `i:${value};`;
    return `d:${value};`;
  }
  if (typeof value === 'string') {
    const byteLen = encoder.encode(value).length;
    return `s:${byteLen}:"${value}";`;
  }
  if (Array.isArray(value)) {
    let body = '';
    for (let i = 0; i < value.length; i++) {
      body += `i:${i};${phpSerializeValue(value[i])}`;
    }
    return `a:${value.length}:{${body}}`;
  }
  if (typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>);
    let body = '';
    for (const [k, v] of entries) {
      const keyByteLen = encoder.encode(k).length;
      body += `s:${keyByteLen}:"${k}";${phpSerializeValue(v)}`;
    }
    return `a:${entries.length}:{${body}}`;
  }
  return 'N;';
}

function detectPhpSerialize(input: string): DetectMatch | null {
  const trimmed = input.trim();
  if (trimmed.length < 4) return null;
  if (!/^(?:a:\d+:\{|O:\d+:"|C:\d+:"|s:\d+:")/.test(trimmed)) return null;
  if (trimmed.length > LARGE_TEXT_THRESHOLD_BYTES) {
    return { confidence: 86, badge: 'PHP 序列化', defaultAction: 'unserialize' };
  }
  try {
    new PhpUnserializer(trimmed).parse();
    return { confidence: 94, badge: 'PHP 序列化', defaultAction: 'unserialize' };
  } catch {
    return null;
  }
}

export const phpSerializeCodec: CodecPlugin = {
  id: 'php-serialize',
  name: 'PHP 序列化',
  category: 'structure',
  priority: 90,
  detect: detectPhpSerialize,
  actions: [
    {
      id: 'unserialize',
      label: '反序列化 → JSON',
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
    { id: 'serialize', label: 'JSON → PHP 序列化' },
  ],
  transform(input, actionId, options): Promise<TransformResult> | TransformResult {
    if (isTauriRuntime() && utf8ByteLength(input) >= LARGE_TEXT_THRESHOLD_BYTES) {
      return invokeRustCodec('php-serialize', actionId, input, options);
    }

    switch (actionId) {
      case 'unserialize': {
        const indent = String(options?.indent) === '4' ? 4 : 2;
        const parsed = new PhpUnserializer(input).parse();
        const output = JSON.stringify(parsed, null, indent);
        const meta =
          parsed && typeof parsed === 'object'
            ? [
                {
                  label: Array.isArray(parsed) ? '数组长度' : '键数量',
                  value: String(
                    Array.isArray(parsed) ? parsed.length : Object.keys(parsed).length,
                  ),
                },
                { label: 'UTF-8 字节数', value: `${utf8ByteLength(input)} B` },
              ]
            : undefined;
        return { output, language: 'json', meta, canChain: true };
      }
      case 'serialize': {
        let parsed: unknown;
        try {
          parsed = JSON.parse(input);
        } catch (err) {
          throw safeCodecError(formatSafeJsonError(err, input));
        }
        const output = phpSerializeValue(parsed);
        return {
          output,
          language: 'text',
          meta: [
            { label: 'UTF-8 字节长度', value: `${utf8ByteLength(output)} B` },
          ],
          canChain: false,
        };
      }
      default:
        throw safeCodecError(`Unsupported PHP serialize action: ${actionId}`);
    }
  },
};
