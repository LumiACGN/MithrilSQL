export interface ReleaseNoteBlock {
  readonly kind: 'heading' | 'bullet' | 'paragraph';
  readonly text: string;
}

function stripInlineMarkdown(text: string): string {
  return text
    .replace(/\*\*(.+?)\*\*/g, '$1')
    .replace(/__(.+?)__/g, '$1')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .trim();
}

/**
 * Pure-text Release Notes parser — keeps any HTML / script markup as inert text.
 * Never feed remote release notes into `v-html`.
 */
export function parseReleaseNotes(raw: string | null | undefined): ReleaseNoteBlock[] {
  if (!raw) return [];
  const blocks: ReleaseNoteBlock[] = [];
  for (const rawLine of raw.split(/\r?\n/)) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;
    if (/^#{1,6}\s+/.test(trimmed)) {
      const text = stripInlineMarkdown(trimmed.replace(/^#{1,6}\s+/, ''));
      if (text) blocks.push({ kind: 'heading', text });
      continue;
    }
    if (/^[-*+]\s+/.test(trimmed)) {
      const text = stripInlineMarkdown(trimmed.replace(/^[-*+]\s+/, ''));
      if (text) blocks.push({ kind: 'bullet', text });
      continue;
    }
    const text = stripInlineMarkdown(trimmed);
    if (text) blocks.push({ kind: 'paragraph', text });
  }
  return blocks;
}
