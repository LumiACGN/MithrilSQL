import { describe, expect, it } from 'vitest';
import { parseReleaseNotes } from '../releaseNotes';

describe('parseReleaseNotes', () => {
  it('parses headings, bullets, and plain paragraphs cleanly', () => {
    const notes = [
      '## What changed',
      '- **Added** streaming export (`CSV BOM`)',
      '* Fixed [bug](https://example.com)',
      '',
      'Enjoy the lightweight update.',
    ].join('\n');

    expect(parseReleaseNotes(notes)).toEqual([
      { kind: 'heading', text: 'What changed' },
      { kind: 'bullet', text: 'Added streaming export (CSV BOM)' },
      { kind: 'bullet', text: 'Fixed bug' },
      { kind: 'paragraph', text: 'Enjoy the lightweight update.' },
    ]);
  });

  it('keeps HTML and XSS payloads as inert plain text', () => {
    const payload = '<img src=x onerror="alert(1)"><script>alert(2)</script>';
    const blocks = parseReleaseNotes(payload);
    expect(blocks).toEqual([{ kind: 'paragraph', text: payload }]);
  });

  it('returns empty array for null/blank input', () => {
    expect(parseReleaseNotes(null)).toEqual([]);
    expect(parseReleaseNotes('   \n  ')).toEqual([]);
  });
});
