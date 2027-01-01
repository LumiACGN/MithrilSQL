import { describe, expect, it } from 'vitest';
import type { QueryResult } from '@/types/ipc';
import { buildDisplayRowIndices, compareCellValues, compareDecimalStrings } from '../gridSort';
import {
  computeSelectionStats,
  formatSelectionAsJson,
  formatSelectionAsMarkdown,
  formatSelectionAsSqlIn,
  formatSelectionAsTsv,
} from '../gridSelection';

function makeSampleResult(): QueryResult {
  return {
    queryId: 'q1',
    kind: 'rows',
    columns: [
      { name: 'id', rawType: 'BIGINT', logicalType: 'integer', nullable: false },
      { name: 'amt', rawType: 'DECIMAL(38,10)', logicalType: 'decimal', nullable: true },
      { name: 'tag', rawType: 'VARCHAR(32)', logicalType: 'string', nullable: true },
    ],
    rows: [
      ['100', '10.0000000002', 'beta'],
      ['20', '10.0000000001', null],
      ['9007199254740993', null, ''],
      ['9007199254740992', '-5.50', "o'reilly"],
      ['2', '10.0000000002', 'alpha'],
    ],
    stats: {
      elapsedMs: 1,
      rowCount: 5,
      affectedRows: null,
      bytesRead: null,
      rowsRead: null,
      appliedLimit: null,
      truncated: false,
    },
    executedSql: 'SELECT * FROM t',
  };
}

describe('gridSort', () => {
  it('sorts 64-bit BIGINT values via BigInt without string/number loss', () => {
    const res = makeSampleResult();
    const asc = buildDisplayRowIndices(res, '', 0, 'asc');
    expect(asc.map((i) => res.rows[i]![0])).toEqual([
      '2',
      '20',
      '100',
      '9007199254740992',
      '9007199254740993',
    ]);

    const desc = buildDisplayRowIndices(res, '', 0, 'desc');
    expect(desc.map((i) => res.rows[i]![0])).toEqual([
      '9007199254740993',
      '9007199254740992',
      '100',
      '20',
      '2',
    ]);
  });

  it('sorts arbitrary-precision DECIMAL strings accurately and pins NULL last', () => {
    expect(compareDecimalStrings('10.0000000001', '10.0000000002')).toBe(-1);
    expect(compareDecimalStrings('12345678901234567890.01', '12345678901234567890.009')).toBe(1);
    expect(compareDecimalStrings('-2.5', '1.1')).toBe(-1);

    const res = makeSampleResult();
    const asc = buildDisplayRowIndices(res, '', 1, 'asc');
    expect(asc.map((i) => res.rows[i]![1])).toEqual([
      '-5.50',
      '10.0000000001',
      '10.0000000002',
      '10.0000000002',
      null,
    ]);

    const desc = buildDisplayRowIndices(res, '', 1, 'desc');
    expect(desc.map((i) => res.rows[i]![1])).toEqual([
      '10.0000000002',
      '10.0000000002',
      '10.0000000001',
      '-5.50',
      null,
    ]);
  });

  it('keeps NULL at bottom and distinct from empty string in string columns', () => {
    const res = makeSampleResult();
    const asc = buildDisplayRowIndices(res, '', 2, 'asc');
    expect(asc.map((i) => res.rows[i]![2])).toEqual(['', 'alpha', 'beta', "o'reilly", null]);

    const desc = buildDisplayRowIndices(res, '', 2, 'desc');
    expect(desc.map((i) => res.rows[i]![2])).toEqual(["o'reilly", 'beta', 'alpha', '', null]);

    expect(compareCellValues(null, '', res.columns[2], 'asc')).toBe(1);
    expect(compareCellValues(null, '', res.columns[2], 'desc')).toBe(1);
  });
});

describe('gridSelection', () => {
  it('computes live numeric and text aggregation stats accurately', () => {
    const res = makeSampleResult();
    const indices = [0, 1, 2, 3, 4];

    const numStats = computeSelectionStats(res, indices, {
      anchorRow: 0,
      anchorCol: 1,
      focusRow: 4,
      focusCol: 1,
    })!;
    expect(numStats.isNumericMode).toBe(true);
    expect(numStats.nonNullCount).toBe(4);
    expect(numStats.minText).toBe('-5.5');
    expect(numStats.maxText).toBe('10');

    const textStats = computeSelectionStats(res, indices, {
      anchorRow: 0,
      anchorCol: 2,
      focusRow: 4,
      focusCol: 2,
    })!;
    expect(textStats.isNumericMode).toBe(false);
    expect(textStats.cellCount).toBe(5);
    expect(textStats.nonNullCount).toBe(4);
    expect(textStats.distinctCount).toBe(4);
  });

  it('formats TSV, SQL IN, JSON, and Markdown cleanly in memory', () => {
    const res = makeSampleResult();
    const indices = [0, 1, 3];

    expect(
      formatSelectionAsTsv(res, indices, { anchorRow: 0, anchorCol: 0, focusRow: 1, focusCol: 2 }),
    ).toBe('100\t10.0000000002\tbeta\n20\t10.0000000001\t');

    expect(
      formatSelectionAsSqlIn(res, indices, { anchorRow: 0, anchorCol: 0, focusRow: 2, focusCol: 0 }),
    ).toBe('(100, 20, 9007199254740992)');

    expect(
      formatSelectionAsSqlIn(res, indices, { anchorRow: 0, anchorCol: 2, focusRow: 2, focusCol: 2 }),
    ).toBe("('beta', 'o''reilly')");

    const json = JSON.parse(
      formatSelectionAsJson(res, indices, { anchorRow: 0, anchorCol: 0, focusRow: 0, focusCol: 2 }),
    );
    expect(json).toEqual({ id: '100', amt: '10.0000000002', tag: 'beta' });

    const md = formatSelectionAsMarkdown(res, indices, {
      anchorRow: 0,
      anchorCol: 0,
      focusRow: 1,
      focusCol: 2,
    });
    expect(md).toContain('| id | amt | tag |');
    expect(md).toContain('| 20 | 10.0000000001 | *NULL* |');
  });
});
