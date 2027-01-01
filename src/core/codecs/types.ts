export type CodecCategory = 'structure' | 'time' | 'encoding' | 'sql';

export type PreviewLanguage = 'json' | 'sql' | 'xml' | 'text';

export interface DetectMatch {
  /** 0 ~ 100 confidence score for sorting and auto-selection. */
  readonly confidence: number;
  /** Compact feature badge (e.g. '13位毫秒', '已过期', 'Gzip(Base64)'). */
  readonly badge?: string;
  /** Default action ID executed when this codec is selected. */
  readonly defaultAction: string;
}

export interface CodecOptionDef {
  readonly key: string;
  readonly label: string;
  readonly type: 'toggle' | 'select';
  readonly defaultValue: boolean | string;
  readonly choices?: readonly { readonly label: string; readonly value: string }[];
}

export interface CodecAction {
  readonly id: string;
  readonly label: string;
  readonly options?: readonly CodecOptionDef[];
}

export interface TransformMeta {
  readonly label: string;
  readonly value: string;
}

export interface TransformResult {
  readonly output: string;
  readonly language?: PreviewLanguage;
  readonly meta?: readonly TransformMeta[];
  /** Hint to re-sniff output for onion-peeling chained decoding. */
  readonly canChain?: boolean;
}

export interface CodecPlugin {
  readonly id: string;
  readonly name: string;
  readonly category: CodecCategory;
  /** Tie-breaker weight when confidences match (e.g. JWT > Base64). */
  readonly priority: number;
  detect(input: string): DetectMatch | null;
  readonly actions: readonly CodecAction[];
  transform(
    input: string,
    actionId: string,
    options?: Record<string, unknown>,
  ): Promise<TransformResult> | TransformResult;
}

export interface DetectedCodec {
  readonly plugin: CodecPlugin;
  readonly match: DetectMatch;
}

export interface ChainStep {
  readonly id: number;
  readonly label: string;
  readonly codecId: string | null;
  readonly actionId: string | null;
  readonly text: string;
  readonly language: PreviewLanguage;
  readonly meta?: readonly TransformMeta[];
}

export const CODEC_CATEGORIES: readonly {
  readonly id: CodecCategory;
  readonly label: string;
}[] = [
  { id: 'structure', label: '结构' },
  { id: 'time', label: '时间/数值' },
  { id: 'encoding', label: '编解码' },
  { id: 'sql', label: 'SQL 助手' },
];
