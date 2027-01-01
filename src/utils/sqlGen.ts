import { ENGINE_META } from '@/types/connection';
import type { EngineType } from '@/types/ipc';

export function escapeIdentForEngine(ident: string, engine: EngineType): string {
  if (ENGINE_META[engine].quoteStyle === 'doubleQuote') {
    return `"${ident.replace(/"/g, '""')}"`;
  }
  return `\`${ident.replace(/`/g, '``')}\``;
}

/**
 * Formats an explicit column SELECT list to replace `SELECT *` in daily SQL workflows.
 */
export function buildFullColumnSelectSql(
  engine: EngineType,
  database: string,
  table: string,
  columnNames: readonly string[],
  limit = 200,
): string {
  const esc = (id: string) => escapeIdentForEngine(id, engine);
  const fullTable = database.trim() ? `${esc(database)}.${esc(table)}` : esc(table);
  if (columnNames.length === 0) {
    return `SELECT *\nFROM ${fullTable}\nLIMIT ${limit};\n`;
  }
  if (columnNames.length <= 4) {
    return `SELECT ${columnNames.map(esc).join(', ')}\nFROM ${fullTable}\nLIMIT ${limit};\n`;
  }
  const cols = columnNames.map((name) => `  ${esc(name)}`).join(',\n');
  return `SELECT\n${cols}\nFROM ${fullTable}\nLIMIT ${limit};\n`;
}

export function formatCompressionRatio(
  compressedBytes: number | null,
  uncompressedBytes: number | null,
): string | null {
  if (!compressedBytes || !uncompressedBytes || compressedBytes <= 0 || uncompressedBytes <= 0) {
    return null;
  }
  const ratio = uncompressedBytes / compressedBytes;
  return `${ratio.toFixed(2)}x`;
}
