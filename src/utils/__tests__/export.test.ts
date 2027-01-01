import { describe, expect, it } from 'vitest';
import type { QueryResult } from '@/types/ipc';
import {
  formatBytes,
  formatResultAsCsv,
  formatResultAsInsertSql,
  formatResultAsJson,
  formatResultAsJsonl,
  formatResultAsTsv,
} from '../export';

const SAMPLE: QueryResult = {
  queryId: 'q1',
  kind: 'rows',
  executedSql: 'SELECT * FROM demo',
  stats: {
    elapsedMs: 12,
    rowCount: 3,
    affectedRows: null,
    bytesRead: null,
    rowsRead: null,
    appliedLimit: null,
    truncated: false,
  },
  columns: [
    { name: 'id', rawType: 'bigint', logicalType: 'integer', nullable: false },
    { name: 'name', rawType: 'varchar', logicalType: 'string', nullable: true },
    { name: 'amount', rawType: 'decimal(18,2)', logicalType: 'decimal', nullable: true },
    { name: 'active', rawType: 'tinyint(1)', logicalType: 'boolean', nullable: false },
  ],
  rows: [
    ['9007199254740993', '你好, "世界"\n第二行', '12345.67', '1'],
    ['42', null, null, '0'],
    ['7', "O'Brien\t\\x", '0.99', 'true'],
  ],
};

describe('export formatters', () => {
  it('formats CSV with default UTF-8 BOM, RFC 4180 escaping, and NULL modes', () => {
    const csv = formatResultAsCsv(SAMPLE, [0, 1]);
    expect(csv.startsWith('\uFEFF')).toBe(true);
    expect(csv.slice(1)).toBe(
      'id,name,amount,active\r\n9007199254740993,"你好, ""世界""\n第二行",12345.67,1\r\n42,,,0\r\n',
    );

    const literalNull = formatResultAsCsv(SAMPLE, [1], {
      includeBom: false,
      includeHeader: false,
      nullMode: 'literalNull',
    });
    expect(literalNull).toBe('42,NULL,NULL,0\r\n');
  });

  it('formats TSV with escaped tabs and newlines', () => {
    const tsv = formatResultAsTsv(SAMPLE, [2]);
    expect(tsv).toBe('id\tname\tamount\tactive\n7\tO\'Brien\\t\\x\t0.99\ttrue\n');
  });

  it('preserves 64-bit integer and decimal precision in JSONL & JSON', () => {
    const jsonl = formatResultAsJsonl(SAMPLE, [0, 1]);
    const lines = jsonl.trim().split('\n');
    expect(lines).toHaveLength(2);
    expect(lines[0]).toBe(
      '{"id":"9007199254740993","name":"你好, \\"世界\\"\\n第二行","amount":"12345.67","active":true}',
    );
    expect(lines[1]).toBe('{"id":42,"name":null,"amount":null,"active":false}');

    const rawJson = formatResultAsJson(SAMPLE, [0], { preserveBigNumbers: false });
    expect(rawJson).toContain('"id":9007199254740993');
    expect(rawJson).toContain('"amount":12345.67');
  });

  it('batches SQL INSERT statements with proper escaping and NULL handling', () => {
    const sql = formatResultAsInsertSql(SAMPLE, [0, 1, 2], {
      tableName: 'app.user`s',
      batchSize: 2,
    });
    expect(sql).toBe(
      "INSERT INTO `app`.`user``s` (`id`, `name`, `amount`, `active`) VALUES\n  (9007199254740993, '你好, \"世界\"\\n第二行', 12345.67, TRUE),\n  (42, NULL, NULL, FALSE);\nINSERT INTO `app`.`user``s` (`id`, `name`, `amount`, `active`) VALUES\n  (7, 'O''Brien\t\\\\x', 0.99, TRUE);\n",
    );

    const duckSql = formatResultAsInsertSql(SAMPLE, [2], {
      tableName: 'app.user"s',
      batchSize: 10,
      engine: 'duckdb',
    });
    expect(duckSql).toBe(
      'INSERT INTO "app"."user""s" ("id", "name", "amount", "active") VALUES\n  (7, \'O\'\'Brien\t\\x\', 0.99, TRUE);\n',
    );
  });

  it('formats byte sizes readably', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(2048)).toBe('2.0 KB');
    expect(formatBytes(5 * 1024 * 1024)).toBe('5.00 MB');
  });
});
