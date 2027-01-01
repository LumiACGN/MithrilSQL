import { detectCodecs, getCodecById, getDefaultOptions } from './registry';
import type { DetectedCodec, TransformResult } from './types';

export const AUTO_DETECT_THRESHOLD = 80;

export async function runCodecTransform(
  codecId: string,
  actionId: string,
  input: string,
  options?: Record<string, unknown>,
): Promise<TransformResult> {
  const plugin = getCodecById(codecId);
  if (!plugin) {
    throw new Error(`未注册的转换器: ${codecId}`);
  }
  const mergedOpts = { ...getDefaultOptions(codecId, actionId), ...(options ?? {}) };
  return await plugin.transform(input, actionId, mergedOpts);
}

/**
 * Sniffs whether a transformed output can be peeled one layer deeper
 * (e.g. Base64 -> PHP Serialize -> Escaped JSON -> Formatted JSON).
 */
export function sniffNextChain(
  output: string,
  currentCodecId?: string | null,
  currentActionId?: string | null,
): DetectedCodec | null {
  const candidates = detectCodecs(output);
  for (const cand of candidates) {
    if (cand.match.confidence < AUTO_DETECT_THRESHOLD) continue;
    // Skip echoing the exact same codec+action unless it actually peels deeper (e.g. double-escaped JSON)
    if (
      cand.plugin.id === currentCodecId &&
      cand.match.defaultAction === currentActionId &&
      !(currentCodecId === 'json' && currentActionId === 'unescape')
    ) {
      continue;
    }
    return cand;
  }
  return null;
}

/**
 * Extracts a candidate string value nested inside a JSON object/array when
 * the top-level JSON itself has no further codec to peel.
 */
export function findNestedChainTarget(
  jsonText: string,
): { keyPath: string; value: string; detected: DetectedCodec } | null {
  const trimmed = jsonText.trim();
  if (!(trimmed.startsWith('{') || trimmed.startsWith('['))) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch {
    return null;
  }

  const queue: { path: string; val: unknown }[] = [{ path: '', val: parsed }];
  let visited = 0;

  while (queue.length > 0 && visited < 64) {
    const item = queue.shift()!;
    visited++;
    if (typeof item.val === 'string' && item.val.length >= 4) {
      const top = detectCodecs(item.val)[0];
      if (top && top.match.confidence >= 88) {
        return { keyPath: item.path || 'value', value: item.val, detected: top };
      }
    } else if (item.val && typeof item.val === 'object') {
      for (const [k, v] of Object.entries(item.val as Record<string, unknown>)) {
        queue.push({ path: item.path ? `${item.path}.${k}` : k, val: v });
      }
    }
  }
  return null;
}
