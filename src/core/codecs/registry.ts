import { jsonCodec } from './structure/json';
import { phpSerializeCodec } from './structure/phpSerialize';
import { delimitedListCodec } from './structure/delimitedList';
import { clickhouseLiteralCodec } from './structure/clickhouseLiteral';
import { queryStringCodec, xmlCodec } from './structure/queryAndXml';
import { timestampCodec } from './time/timestamp';
import { ipv4IntCodec } from './time/ipv4Int';
import { bitmaskCodec, bytesCodec } from './time/bitAndBytes';
import { jwtCodec } from './encoding/jwt';
import { compressCodec } from './encoding/compress';
import { base64Codec } from './encoding/base64';
import { webEncodingCodec } from './encoding/webText';
import { hexUuidCodec } from './encoding/hexAndUuid';
import { sqlInListCodec } from './sql/sqlInList';
import { hashDigestCodec } from './sql/hashDigest';
import type { CodecCategory, CodecPlugin, DetectedCodec } from './types';

/**
 * Declarative Codec Registry.
 * Adding a new format = create 1 plugin file + register it in this array.
 */
export const CODEC_PLUGINS: readonly CodecPlugin[] = [
  // Structure & Serialization
  jsonCodec,
  phpSerializeCodec,
  clickhouseLiteralCodec,
  queryStringCodec,
  xmlCodec,
  delimitedListCodec,
  // Time & Numeric
  timestampCodec,
  ipv4IntCodec,
  bitmaskCodec,
  bytesCodec,
  // Encoding & Compression
  jwtCodec,
  compressCodec,
  webEncodingCodec,
  hexUuidCodec,
  base64Codec,
  // SQL Efficiency
  sqlInListCodec,
  hashDigestCodec,
];

const pluginMap = new Map<string, CodecPlugin>(CODEC_PLUGINS.map((p) => [p.id, p]));

export function getCodecById(id: string): CodecPlugin | undefined {
  return pluginMap.get(id);
}

export function getCodecsByCategory(category: CodecCategory): CodecPlugin[] {
  return CODEC_PLUGINS.filter((p) => p.category === category);
}

export function detectCodecs(input: string): DetectedCodec[] {
  if (!input || !input.trim()) return [];
  const matches: DetectedCodec[] = [];
  for (const plugin of CODEC_PLUGINS) {
    try {
      const match = plugin.detect(input);
      if (match) {
        matches.push({ plugin, match });
      }
    } catch {
      // A single plugin's sniff error must never break detection for others
    }
  }
  matches.sort((a, b) => {
    if (b.match.confidence !== a.match.confidence) {
      return b.match.confidence - a.match.confidence;
    }
    return b.plugin.priority - a.plugin.priority;
  });
  return matches;
}

export function getDefaultOptions(codecId: string, actionId: string): Record<string, unknown> {
  const plugin = getCodecById(codecId);
  const action = plugin?.actions.find((a) => a.id === actionId);
  const out: Record<string, unknown> = {};
  if (action?.options) {
    for (const opt of action.options) {
      out[opt.key] = opt.defaultValue;
    }
  }
  return out;
}
