import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime } from '@/api/tauri';
import type { PreviewLanguage, TransformMeta, TransformResult } from './types';

export const LARGE_TEXT_THRESHOLD_BYTES = 256 * 1024;
export const MAX_DECOMPRESS_BYTES = 10 * 1024 * 1024;

const encoder = new TextEncoder();

export function utf8ByteLength(text: string): number {
  return encoder.encode(text).length;
}

interface RustCodecResponse {
  output: string;
  language?: PreviewLanguage | null;
  meta?: TransformMeta[];
  canChain?: boolean;
}

export async function invokeRustCodec(
  codecId: string,
  action: string,
  payload: string,
  options?: Record<string, unknown>,
): Promise<TransformResult> {
  if (!isTauriRuntime()) {
    throw new Error('当前非桌面端环境，无法调用 Rust 后端编解码引擎');
  }
  const res = await invoke<RustCodecResponse>('codec_transform', {
    codecId,
    action,
    payload,
    options: options ?? null,
  });
  return {
    output: res.output,
    language: res.language ?? 'text',
    meta: res.meta ?? [],
    canChain: Boolean(res.canChain),
  };
}
