import { describe, expect, it } from 'vitest';
import {
  findNestedChainTarget,
  runCodecTransform,
  sniffNextChain,
} from '../engine';
import { LARGE_TEXT_THRESHOLD_BYTES, utf8ByteLength } from '../ipcBridge';
import { detectCodecs } from '../registry';
import { phpSerializeValue } from '../structure/phpSerialize';

describe('Mithril Transmuter Codec Engine', () => {
  it('handles PHP bidirectional serialization with exact UTF-8 byte lengths (Chinese + Emoji)', async () => {
    const sample = {
      msg: '秘银SQL🚀✨',
      nums: [1, 2, 3],
      ratio: 3.14,
      ok: true,
      none: null,
    };
    const jsonIn = JSON.stringify(sample);

    // 秘(3)+银(3)+S(1)+Q(1)+L(1)+🚀(4)+✨(3) = 16 UTF-8 bytes (NOT JS .length 10!)
    expect(utf8ByteLength('秘银SQL🚀✨')).toBe(16);
    expect('秘银SQL🚀✨'.length).not.toBe(16);

    const ser = await runCodecTransform('php-serialize', 'serialize', jsonIn);
    expect(ser.output).toContain('s:16:"秘银SQL🚀✨";');

    const detected = detectCodecs(ser.output);
    expect(detected[0]?.plugin.id).toBe('php-serialize');

    const back = await runCodecTransform('php-serialize', 'unserialize', ser.output, {
      indent: '2',
    });
    expect(back.language).toBe('json');
    expect(JSON.parse(back.output)).toEqual(sample);
  });

  it('unserializes PHP objects and sanitizes malformed syntax errors', async () => {
    const phpObj = 'O:4:"User":2:{s:2:"id";i:42;s:4:"name";s:6:"秘银";}';
    const res = await runCodecTransform('php-serialize', 'unserialize', phpObj);
    expect(JSON.parse(res.output)).toEqual({
      __class: 'User',
      id: 42,
      name: '秘银',
    });

    await expect(
      runCodecTransform('php-serialize', 'unserialize', 's:999:"DO_NOT_LEAK_SECRET"'),
    ).rejects.toThrow(/byte offset/);
    await expect(
      runCodecTransform('php-serialize', 'unserialize', 's:999:"DO_NOT_LEAK_SECRET"'),
    ).rejects.not.toThrow(/DO_NOT_LEAK_SECRET/);
  });

  it('handles double-escaped JSON, formatting, key sorting, and secret-safe errors', async () => {
    const escaped = '"{\\"z\\":1,\\"name\\":\\"\\\\u79d8\\\\u94f6\\",\\"a\\":2}"';
    const detected = detectCodecs(escaped);
    expect(detected[0]?.plugin.id).toBe('json');
    expect(detected[0]?.match.badge).toBe('转义 JSON');

    const step1 = await runCodecTransform('json', 'unescape', escaped);
    expect(step1.canChain).toBe(true);

    const step2 = await runCodecTransform('json', 'unicodeToZh', step1.output);
    const step3 = await runCodecTransform('json', 'format', step2.output, {
      indent: '4',
      sortKeys: true,
    });
    expect(step3.output.indexOf('"a"')).toBeLessThan(step3.output.indexOf('"name"'));
    expect(step3.output.indexOf('"name"')).toBeLessThan(step3.output.indexOf('"z"'));
    expect(step3.output).toContain('"秘银"');
    expect(step3.output).toContain('\n    "a": 2');

    // Error must NEVER leak sensitive token text
    const bad = '{"token":"TOP_SECRET_VALUE_999"';
    await expect(runCodecTransform('json', 'format', bad)).rejects.toThrow(/Invalid JSON/);
    await expect(runCodecTransform('json', 'format', bad)).rejects.not.toThrow(
      /TOP_SECRET_VALUE_999/,
    );
  });

  it('supports multi-layer onion-peeling chain: Base64 -> PHP Serialize -> Nested JSON', async () => {
    const innerJson = '{"k":"秘银","n":42}';
    const php = phpSerializeValue({ payload: innerJson });
    const b64 = (await runCodecTransform('base64', 'encode', php)).output;

    // Layer 1: auto-detect Base64
    const l1Match = detectCodecs(b64)[0];
    expect(l1Match?.plugin.id).toBe('base64');
    const l1 = await runCodecTransform('base64', 'decode', b64);
    expect(l1.canChain).toBe(true);

    // Layer 2: sniff PHP Serialize
    const l2Match = sniffNextChain(l1.output, 'base64', 'decode');
    expect(l2Match?.plugin.id).toBe('php-serialize');
    const l2 = await runCodecTransform('php-serialize', 'unserialize', l1.output);
    expect(l2.canChain).toBe(true);

    // Layer 3: nested JSON string inside `payload`
    const nested = findNestedChainTarget(l2.output);
    expect(nested?.keyPath).toBe('payload');
    expect(nested?.detected.plugin.id).toBe('json');
    const l3 = await runCodecTransform('json', 'format', nested!.value);
    expect(JSON.parse(l3.output)).toEqual({ k: '秘银', n: 42 });
  });

  it('parses 10 / 13 / 16 / 19-digit Unix timestamps and converts dates back', async () => {
    const cases: [string, string][] = [
      ['1700000000', '10位秒'],
      ['1700000000123', '13位毫秒'],
      ['1700000000123456', '16位微秒'],
      ['1700000000123456789', '19位纳秒'],
    ];

    for (const [raw, badge] of cases) {
      const det = detectCodecs(raw)[0];
      expect(det?.plugin.id).toBe('timestamp');
      expect(det?.match.badge).toBe(badge);
      const res = await runCodecTransform('timestamp', 'toDateTime', raw);
      expect(res.meta?.some((m) => m.value.includes('2023-11-14T22:13:20'))).toBe(true);
    }

    const rev = await runCodecTransform('timestamp', 'toTimestamp', '2023-11-14T22:13:20Z');
    expect(rev.output).toContain('1700000000');
    expect(rev.output).toContain('1700000000000');
  });

  it('prioritizes JWT over Base64 and reports valid / expired badges', async () => {
    const b64u = (obj: object) =>
      btoa(JSON.stringify(obj)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');

    const expiredJwt = `${b64u({ alg: 'HS256', typ: 'JWT' })}.${b64u({ sub: 'u1', exp: 1600000000 })}.sig_part`;
    const expMatch = detectCodecs(expiredJwt)[0];
    expect(expMatch?.plugin.id).toBe('jwt');
    expect(expMatch?.match.badge).toBe('JWT · 已过期');

    const futureExp = Math.floor(Date.now() / 1000) + 3600 * 24;
    const validJwt = `${b64u({ alg: 'HS256', typ: 'JWT' })}.${b64u({ sub: 'u1', exp: futureExp })}.sig_part`;
    const validMatch = detectCodecs(validJwt)[0];
    expect(validMatch?.plugin.id).toBe('jwt');
    expect(validMatch?.match.badge).toBe('JWT · 有效');

    const decoded = await runCodecTransform('jwt', 'decode', validJwt);
    expect(decoded.meta?.some((m) => m.label === '状态' && m.value === '有效')).toBe(true);
  });

  it('handles IPv4 int, BINARY(16) UUID, SQL IN, ClickHouse literals, QueryString, XML, Bitmask, Bytes & Hash', async () => {
    const ipToInt = await runCodecTransform('ipv4-int', 'ipv4ToInt', '192.168.1.1');
    expect(ipToInt.output).toBe('3232235777');
    const intToIp = await runCodecTransform('ipv4-int', 'intToIpv4', '3232235777');
    expect(intToIp.output).toBe('192.168.1.1');

    const uuid = '550e8400-e29b-41d4-a716-446655440000';
    const hex = await runCodecTransform('hex-uuid', 'uuidToHex', uuid);
    expect(hex.output).toBe('0x550e8400e29b41d4a716446655440000');
    const uuidBack = await runCodecTransform('hex-uuid', 'hexToUuid', hex.output);
    expect(uuidBack.output).toBe(uuid);

    const sqlIn = await runCodecTransform('sql-in', 'stringIn', "a\nb\na\no'brien\n", {
      dedup: true,
    });
    expect(sqlIn.output).toBe("('a', 'b', 'o''brien')");

    const ch = await runCodecTransform(
      'clickhouse-literal',
      'format',
      "{'k1':'v1','k2':'v2'}",
    );
    expect(ch.output).toContain("'k1': 'v1'");
    expect(ch.output).toContain('\n');

    const qs = await runCodecTransform('querystring', 'toJson', 'a=1&b=hello%20world');
    expect(JSON.parse(qs.output)).toEqual({ a: '1', b: 'hello world' });

    const xml = await runCodecTransform('xml', 'format', '<root><a>1</a><b>2</b></root>');
    expect(xml.output).toContain('\n  <a>');

    const bm = await runCodecTransform('bitmask', 'expand', '5');
    expect(bm.output).toContain('bit  0');
    expect(bm.output).toContain('bit  2');

    const bytes = await runCodecTransform('bytes', 'convert', '1048576');
    expect(bytes.output).toContain('1.00 MiB');

    const hash = await runCodecTransform('hash', 'md5', 'hello', { uppercase: true });
    expect(hash.output).toBe('5D41402ABC4B2A76B9719D911017C592');
  });

  it('handles XSS payloads strictly as plain text without DOM execution', async () => {
    const xss = '<img src=x onerror=alert(1)><script>alert(1)</script>';
    const jsonRes = await runCodecTransform('json', 'format', JSON.stringify({ html: xss }));
    expect(JSON.parse(jsonRes.output).html).toBe(xss);

    const enc = await runCodecTransform('web-encoding', 'htmlEncode', xss);
    expect(enc.output).toContain('&lt;img');
    expect(enc.output).not.toContain('<script>');

    const dec = await runCodecTransform('web-encoding', 'htmlDecode', enc.output);
    expect(dec.output).toBe(xss);

    const b64 = await runCodecTransform('base64', 'encode', xss);
    const b64Back = await runCodecTransform('base64', 'decode', b64.output);
    expect(b64Back.output).toBe(xss);
  });

  it('compresses and decompresses Gzip/Zlib via bounded stream fallback', async () => {
    if (typeof CompressionStream === 'undefined' || typeof DecompressionStream === 'undefined') {
      return;
    }
    const sample = '{"hello":"秘银SQL"}';
    const gz = await runCodecTransform('compress', 'gzipCompress', sample, {
      outputEncoding: 'base64',
    });
    const det = detectCodecs(gz.output)[0];
    expect(det?.plugin.id).toBe('compress');
    expect(det?.match.badge).toBe('Gzip(Base64)');

    const back = await runCodecTransform('compress', 'gzipDecompress', gz.output);
    expect(back.output).toBe(sample);
    expect(back.canChain).toBe(true);
  });

  it('tracks large text threshold cleanly at 256 KB UTF-8 bytes', () => {
    expect(utf8ByteLength('a'.repeat(LARGE_TEXT_THRESHOLD_BYTES))).toBe(LARGE_TEXT_THRESHOLD_BYTES);
    expect(utf8ByteLength('秘'.repeat(90_000))).toBeGreaterThan(LARGE_TEXT_THRESHOLD_BYTES);
  });
});
