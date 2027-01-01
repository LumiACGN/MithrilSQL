import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch, TransformMeta } from '../types';

const decoder = new TextDecoder('utf-8', { fatal: false });

function base64UrlToJson(segment: string): Record<string, unknown> | null {
  try {
    const normalized = segment.replace(/-/g, '+').replace(/_/g, '/');
    const padded = normalized.padEnd(normalized.length + ((4 - (normalized.length % 4)) % 4), '=');
    const bin = atob(padded);
    const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
    const text = decoder.decode(bytes);
    const parsed = JSON.parse(text);
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed)
      ? (parsed as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

function fmtEpoch(sec: unknown): string | null {
  if (typeof sec !== 'number' || !Number.isFinite(sec)) return null;
  const d = new Date(sec * 1000);
  if (Number.isNaN(d.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function parseJwtParts(input: string) {
  const trimmed = input.trim().replace(/^Bearer\s+/i, '');
  const parts = trimmed.split('.');
  if (parts.length !== 3) return null;
  if (!parts.every((p) => /^[A-Za-z0-9_-]+$/.test(p) && p.length >= 2)) return null;
  const header = base64UrlToJson(parts[0]!);
  const payload = base64UrlToJson(parts[1]!);
  if (!header || !payload) return null;
  return { header, payload, signature: parts[2]! };
}

function detectJwt(input: string): DetectMatch | null {
  const parsed = parseJwtParts(input);
  if (!parsed) return null;
  const exp = parsed.payload.exp;
  let badge = 'JWT';
  if (typeof exp === 'number' && Number.isFinite(exp)) {
    badge = exp * 1000 < Date.now() ? 'JWT · 已过期' : 'JWT · 有效';
  }
  return { confidence: 99, badge, defaultAction: 'decode' };
}

export const jwtCodec: CodecPlugin = {
  id: 'jwt',
  name: 'JWT Token',
  category: 'encoding',
  priority: 98,
  detect: detectJwt,
  actions: [{ id: 'decode', label: '解析 Header / Payload' }],
  transform(input) {
    const parsed = parseJwtParts(input);
    if (!parsed) throw safeCodecError('无效的 JWT Token 格式');

    const meta: TransformMeta[] = [];
    if (typeof parsed.header.alg === 'string') {
      meta.push({ label: '算法', value: parsed.header.alg });
    }
    if (typeof parsed.header.typ === 'string') {
      meta.push({ label: '类型', value: parsed.header.typ });
    }
    const iat = fmtEpoch(parsed.payload.iat);
    if (iat) meta.push({ label: '签发 (iat)', value: iat });
    const nbf = fmtEpoch(parsed.payload.nbf);
    if (nbf) meta.push({ label: '生效 (nbf)', value: nbf });
    const exp = fmtEpoch(parsed.payload.exp);
    if (exp && typeof parsed.payload.exp === 'number') {
      const expired = parsed.payload.exp * 1000 < Date.now();
      meta.push({ label: '过期 (exp)', value: `${exp} (${expired ? '已过期' : '有效'})` });
      meta.push({ label: '状态', value: expired ? '已过期' : '有效' });
    }

    return {
      output: JSON.stringify(parsed, null, 2),
      language: 'json',
      meta,
      canChain: false,
    };
  },
};
