import { safeCodecError } from '../safeError';
import type { CodecPlugin, DetectMatch, TransformMeta } from '../types';

const WEEKDAYS = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'] as const;

function pad2(n: number): string {
  return String(n).padStart(2, '0');
}

function formatLocalDateTime(date: Date, showMs: boolean): string {
  const base = `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
  return showMs ? `${base}.${String(date.getMilliseconds()).padStart(3, '0')}` : base;
}

function formatRelative(targetMs: number, nowMs = Date.now()): string {
  const diffSec = Math.round((targetMs - nowMs) / 1000);
  const abs = Math.abs(diffSec);
  const suffix = diffSec >= 0 ? '后' : '前';
  if (abs < 5) return '刚刚';
  if (abs < 60) return `${abs} 秒${suffix}`;
  if (abs < 3600) return `${Math.floor(abs / 60)} 分钟${suffix}`;
  if (abs < 86400) return `${Math.floor(abs / 3600)} 小时${suffix}`;
  if (abs < 86400 * 30) return `${Math.floor(abs / 86400)} 天${suffix}`;
  if (abs < 86400 * 365) return `${Math.floor(abs / (86400 * 30))} 个月${suffix}`;
  return `${Math.floor(abs / (86400 * 365))} 年${suffix}`;
}

interface ParsedTimestamp {
  ms: number;
  subMsSuffix: string;
  precision: '10位秒' | '13位毫秒' | '16位微秒' | '19位纳秒';
  rawDigits: string;
}

function parseNumericTimestamp(input: string): ParsedTimestamp | null {
  const t = input.trim();
  if (!/^-?\d{10}$|^-?\d{13}$|^-?\d{16}$|^-?\d{19}$/.test(t)) return null;
  const digits = t.startsWith('-') ? t.slice(1) : t;
  const len = digits.length;

  const big = BigInt(t);
  let ms: number;
  let subMsSuffix = '';
  let precision: ParsedTimestamp['precision'];

  if (len === 10) {
    precision = '10位秒';
    ms = Number(big) * 1000;
  } else if (len === 13) {
    precision = '13位毫秒';
    ms = Number(big);
  } else if (len === 16) {
    precision = '16位微秒';
    ms = Number(big / 1000n);
    const rem = (big < 0n ? -big : big) % 1000n;
    subMsSuffix = `.${String(rem).padStart(3, '0')} µs`;
  } else {
    precision = '19位纳秒';
    ms = Number(big / 1_000_000n);
    const rem = (big < 0n ? -big : big) % 1_000_000n;
    subMsSuffix = `.${String(rem).padStart(6, '0')} ns`;
  }

  // Sanity guard for valid JS Date range (1970..2286 for auto-detect)
  if (!Number.isFinite(ms)) return null;
  const year = new Date(ms).getUTCFullYear();
  if (year < 1973 || year > 2286) return null;

  return { ms, subMsSuffix, precision, rawDigits: t };
}

function parseDateString(input: string): Date | null {
  const t = input.trim();
  if (
    !/^\d{4}[-/]\d{1,2}[-/]\d{1,2}(?:[ T]\d{1,2}:\d{2}(?::\d{2}(?:\.\d{1,9})?)?(?:Z|[+-]\d{2}:?\d{2})?)?$/.test(
      t,
    )
  ) {
    return null;
  }
  const normalized = t.includes('T') ? t : t.replace(' ', 'T').replace(/\//g, '-');
  const d = new Date(normalized);
  return Number.isNaN(d.getTime()) ? null : d;
}

function detectTimestamp(input: string): DetectMatch | null {
  const ts = parseNumericTimestamp(input);
  if (ts) {
    const confidence = ts.precision === '13位毫秒' ? 90 : ts.precision === '10位秒' ? 86 : 88;
    return {
      confidence,
      badge: ts.precision,
      defaultAction: 'toDateTime',
    };
  }
  const d = parseDateString(input);
  if (d) {
    return {
      confidence: 82,
      badge: '日期时间',
      defaultAction: 'toTimestamp',
    };
  }
  return null;
}

export const timestampCodec: CodecPlugin = {
  id: 'timestamp',
  name: 'Unix 时间戳',
  category: 'time',
  priority: 80,
  detect: detectTimestamp,
  actions: [
    { id: 'toDateTime', label: '时间戳 → 日期' },
    { id: 'toTimestamp', label: '日期 → 时间戳' },
  ],
  transform(input, actionId) {
    if (actionId === 'toDateTime') {
      const ts = parseNumericTimestamp(input);
      if (!ts) {
        const d = parseDateString(input);
        if (!d) throw safeCodecError('请输入合法的 10/13/16/19 位 Unix 时间戳');
        return timestampCodec.transform(input, 'toTimestamp');
      }
      const date = new Date(ts.ms);
      const localStr = formatLocalDateTime(date, ts.precision !== '10位秒');
      const utcIso = date.toISOString();
      const tzOffsetMin = -date.getTimezoneOffset();
      const tzSign = tzOffsetMin >= 0 ? '+' : '-';
      const tzH = pad2(Math.floor(Math.abs(tzOffsetMin) / 60));
      const tzM = pad2(Math.abs(tzOffsetMin) % 60);
      const meta: TransformMeta[] = [
        { label: '精度', value: ts.precision },
        { label: `本地 (UTC${tzSign}${tzH}:${tzM})`, value: localStr },
        { label: 'UTC ISO-8601', value: utcIso },
        { label: '星期', value: WEEKDAYS[date.getDay()] ?? '' },
        { label: '相对时间', value: formatRelative(ts.ms) },
      ];
      if (ts.subMsSuffix) {
        meta.push({ label: '亚毫秒尾数', value: ts.subMsSuffix });
      }
      return {
        output: `本地时间: ${localStr}\nUTC ISO:  ${utcIso}\n星期:     ${WEEKDAYS[date.getDay()] ?? ''}\n相对时间: ${formatRelative(ts.ms)}${ts.subMsSuffix ? `\n亚毫秒:   ${ts.subMsSuffix}` : ''}`,
        language: 'text',
        meta,
        canChain: false,
      };
    }

    if (actionId === 'toTimestamp') {
      const d = parseDateString(input);
      if (!d) throw safeCodecError('请输入合法的日期时间（如 2027-01-01 12:30:00）');
      const ms = d.getTime();
      const sec = Math.floor(ms / 1000);
      return {
        output: `秒 (10位):   ${sec}\n毫秒 (13位): ${ms}`,
        language: 'text',
        meta: [
          { label: '10位秒', value: String(sec) },
          { label: '13位毫秒', value: String(ms) },
          { label: 'UTC ISO-8601', value: d.toISOString() },
          { label: '相对时间', value: formatRelative(ms) },
        ],
        canChain: false,
      };
    }

    throw safeCodecError(`Unsupported timestamp action: ${actionId}`);
  },
};
