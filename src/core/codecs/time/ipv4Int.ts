import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch } from '../types';

const IPV4_RE = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;

export function ipv4ToUint32(ip: string): number {
  const parts = ip.trim().split('.').map(Number);
  if (parts.length !== 4 || parts.some((p) => !Number.isInteger(p) || p < 0 || p > 255)) {
    throw safeCodecError('Invalid IPv4 address');
  }
  return (((parts[0]! << 24) | (parts[1]! << 16) | (parts[2]! << 8) | parts[3]!) >>> 0);
}

export function uint32ToIpv4(num: number): string {
  if (!Number.isInteger(num) || num < 0 || num > 0xffffffff) {
    throw safeCodecError('整型 IPv4 必须在 0 ~ 4294967295 范围内');
  }
  const u = num >>> 0;
  return `${(u >>> 24) & 255}.${(u >>> 16) & 255}.${(u >>> 8) & 255}.${u & 255}`;
}

function detectIpv4(input: string): DetectMatch | null {
  const t = input.trim();
  if (IPV4_RE.test(t)) {
    return { confidence: 88, badge: 'IPv4', defaultAction: 'ipv4ToInt' };
  }
  if (/^\d{8,10}$/.test(t)) {
    const n = Number(t);
    if (n >= 16777216 && n <= 0xffffffff) {
      // Lower confidence than 10-digit timestamp so Unix timestamps win by default
      return { confidence: 52, badge: '整型 IPv4', defaultAction: 'intToIpv4' };
    }
  }
  return null;
}

export const ipv4IntCodec: CodecPlugin = {
  id: 'ipv4-int',
  name: '整型 IPv4',
  category: 'time',
  priority: 55,
  detect: detectIpv4,
  actions: [
    { id: 'intToIpv4', label: '整数 → IPv4' },
    { id: 'ipv4ToInt', label: 'IPv4 → 整数' },
  ],
  transform(input, actionId) {
    const t = input.trim();
    if (actionId === 'ipv4ToInt') {
      if (!IPV4_RE.test(t)) throw safeCodecError('请输入合法的 IPv4 地址（如 192.168.1.1）');
      const val = ipv4ToUint32(t);
      return {
        output: String(val),
        language: 'text',
        meta: [
          { label: 'INET_ATON', value: String(val) },
          { label: 'Hex', value: `0x${val.toString(16).padStart(8, '0')}` },
        ],
        canChain: false,
      };
    }
    if (actionId === 'intToIpv4') {
      if (!/^\d+$/.test(t)) throw safeCodecError('请输入合法的无符号 32 位整数');
      const val = Number(t);
      const ip = uint32ToIpv4(val);
      return {
        output: ip,
        language: 'text',
        meta: [
          { label: 'INET_NTOA', value: ip },
          { label: 'Hex', value: `0x${(val >>> 0).toString(16).padStart(8, '0')}` },
        ],
        canChain: false,
      };
    }
    throw safeCodecError(`Unsupported ipv4 action: ${actionId}`);
  },
};
