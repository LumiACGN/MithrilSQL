import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch } from '../types';

function detectInt(input: string): DetectMatch | null {
  const t = input.trim();
  if (!/^\d{1,16}$/.test(t)) return null;
  // Don't hijack timestamps on auto-detect
  if (t.length === 10 || t.length === 13 || t.length === 16) return null;
  return { confidence: 35, badge: '数值位掩码', defaultAction: 'expand' };
}

export const bitmaskCodec: CodecPlugin = {
  id: 'bitmask',
  name: '位掩码展开',
  category: 'time',
  priority: 25,
  detect: detectInt,
  actions: [{ id: 'expand', label: '展开 Bit Flags' }],
  transform(input) {
    const t = input.trim();
    if (!/^\d+$/.test(t)) throw safeCodecError('请输入非负整数');
    const big = BigInt(t);
    const bin = big.toString(2);
    const paddedLen = Math.max(8, Math.ceil(bin.length / 4) * 4);
    const padded = bin.padStart(paddedLen, '0');
    const grouped = padded.replace(/(.{4})(?=.)/g, '$1 ');

    const activeBits: string[] = [];
    for (let i = 0; i < bin.length; i++) {
      if ((big & (1n << BigInt(i))) !== 0n) {
        const val = 1n << BigInt(i);
        activeBits.push(`bit ${String(i).padStart(2, ' ')}  →  ${val.toString()} (0x${val.toString(16)})`);
      }
    }

    return {
      output: [
        `BIN: 0b${grouped}`,
        `HEX: 0x${big.toString(16).toUpperCase()}`,
        `DEC: ${big.toString(10)}`,
        '',
        activeBits.length > 0 ? `置位 (${activeBits.length}):\n${activeBits.join('\n')}` : '无置位 (0)',
      ].join('\n'),
      language: 'text',
      meta: [
        { label: '二进制', value: `0b${grouped}` },
        { label: '十六进制', value: `0x${big.toString(16).toUpperCase()}` },
        { label: '置位个数', value: String(activeBits.length) },
      ],
      canChain: false,
    };
  },
};

function formatUnits(bytes: bigint, base: bigint, units: readonly string[]): string {
  if (bytes < base) return `${bytes} B`;
  let idx = 0;
  let scaled = Number(bytes);
  const b = Number(base);
  while (scaled >= b && idx < units.length - 1) {
    scaled /= b;
    idx++;
  }
  return `${scaled.toFixed(2)} ${units[idx]}`;
}

export const bytesCodec: CodecPlugin = {
  id: 'bytes',
  name: '字节换算',
  category: 'time',
  priority: 20,
  detect(input) {
    const t = input.trim();
    if (!/^\d{4,18}$/.test(t)) return null;
    if (t.length === 10 || t.length === 13 || t.length === 16) return null;
    return { confidence: 30, badge: 'Bytes', defaultAction: 'convert' };
  },
  actions: [{ id: 'convert', label: 'B / KB / MB / GB / TB' }],
  transform(input) {
    const t = input.trim();
    if (!/^\d+$/.test(t)) throw safeCodecError('请输入非负整数字节数');
    const bytes = BigInt(t);
    const iec = formatUnits(bytes, 1024n, ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB']);
    const si = formatUnits(bytes, 1000n, ['B', 'KB', 'MB', 'GB', 'TB', 'PB']);
    return {
      output: `二进制 (IEC 1024): ${iec}\n十进制 (SI  1000): ${si}\n原始字节:          ${bytes.toLocaleString('en-US')} B`,
      language: 'text',
      meta: [
        { label: 'IEC (1024)', value: iec },
        { label: 'SI (1000)', value: si },
      ],
      canChain: false,
    };
  },
};
