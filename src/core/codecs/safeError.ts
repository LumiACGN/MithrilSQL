/**
 * Privacy-safe error formatters: NEVER echo raw input snippets into Error messages.
 */
export function offsetToLineCol(input: string, offset: number): { line: number; col: number } {
  const safe = Math.max(0, Math.min(offset, input.length));
  let line = 1;
  let col = 1;
  for (let i = 0; i < safe; i++) {
    if (input.charCodeAt(i) === 10) {
      line++;
      col = 1;
    } else {
      col++;
    }
  }
  return { line, col };
}

export function formatSafeJsonError(err: unknown, input: string): string {
  const msg = err instanceof Error ? err.message : String(err);

  // Firefox / SpiderMonkey style: "line X column Y"
  const lcMatch = /line\s+(\d+)\s+column\s+(\d+)/i.exec(msg);
  if (lcMatch) {
    return `Invalid JSON at line ${lcMatch[1]}, col ${lcMatch[2]}`;
  }

  // V8 / Chromium style: "at position N"
  const posMatch = /position\s+(\d+)/i.exec(msg);
  if (posMatch) {
    const pos = Number(posMatch[1]);
    if (Number.isFinite(pos)) {
      const { line, col } = offsetToLineCol(input, pos);
      return `Invalid JSON at line ${line}, col ${col}`;
    }
  }

  return 'Invalid JSON syntax';
}

export function safeCodecError(message: string): Error {
  return new Error(message);
}
