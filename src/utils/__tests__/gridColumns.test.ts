import { describe, expect, it } from 'vitest';
import type { ColumnMeta } from '@/types/ipc';
import {
  computeFrozenOffsets,
  filterColumnsForJump,
  filterRecordFields,
  partitionColumns,
} from '../gridColumns';

const SAMPLE_COLS: ColumnMeta[] = [
  { name: 'id', rawType: 'BIGINT', logicalType: 'integer', nullable: false },
  { name: 'tenant_id', rawType: 'INT', logicalType: 'integer', nullable: false },
  { name: 'payload_json', rawType: 'JSON', logicalType: 'json', nullable: true },
  { name: 'updated_at', rawType: 'DATETIME', logicalType: 'datetime', nullable: true },
  { name: 'remark', rawType: 'VARCHAR(128)', logicalType: 'string', nullable: true },
];

describe('gridColumns', () => {
  it('partitions frozen and unfrozen columns safely with dedupe and bounds checks', () => {
    const part = partitionColumns(5, [2, 0, 2, -1, 99]);
    expect(part.frozen).toEqual([2, 0]);
    expect(part.unfrozen).toEqual([1, 3, 4]);
  });

  it('computes exact sticky offsets including row index column width', () => {
    const layout = computeFrozenOffsets([2, 0], [100, 120, 240, 180, 160], 48);
    expect(layout.offsets).toEqual([48, 288]);
    expect(layout.totalWidth).toBe(388);
  });

  it('ranks column quick jump matches by prefix, substring, and cached comment', () => {
    const comments = new Map<string, string>([
      ['payload_json', '业务扩展配置'],
      ['remark', '备注说明'],
    ]);
    expect(filterColumnsForJump(SAMPLE_COLS, '', comments).map((x) => x.colIdx)).toEqual([
      0, 1, 2, 3, 4,
    ]);

    const byName = filterColumnsForJump(SAMPLE_COLS, 'pay', comments);
    expect(byName[0]?.name).toBe('payload_json');

    const byComment = filterColumnsForJump(SAMPLE_COLS, '扩展配置', comments);
    expect(byComment.length).toBe(1);
    expect(byComment[0]?.name).toBe('payload_json');

    const byFuzzy = filterColumnsForJump(SAMPLE_COLS, 'tntd', comments);
    expect(byFuzzy[0]?.name).toBe('tenant_id');
  });

  it('filters vertical record fields by nonNullOnly and keyword on name/value', () => {
    const row = ['42', '7', null, '2027-01-01 10:00:00', ''];
    const nonNull = filterRecordFields(SAMPLE_COLS, row, '', true);
    expect(nonNull.map((f) => f.column.name)).toEqual(['id', 'tenant_id', 'updated_at']);

    const keepEmpty = filterRecordFields(SAMPLE_COLS, row, '', false);
    expect(keepEmpty.find((f) => f.column.name === 'payload_json')?.value).toBeNull();
    expect(keepEmpty.find((f) => f.column.name === 'remark')?.value).toBe('');

    const byVal = filterRecordFields(SAMPLE_COLS, row, '2027-01-01', false);
    expect(byVal.map((f) => f.column.name)).toEqual(['updated_at']);
  });
});
