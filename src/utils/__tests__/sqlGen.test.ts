import { describe, expect, it } from 'vitest';
import { buildFullColumnSelectSql, formatCompressionRatio } from '../sqlGen';

describe('sqlGen utilities', () => {
  it('builds formatted full-column SELECT statements per engine dialect', () => {
    const mysqlSql = buildFullColumnSelectSql('mysql', 'app', 'users', ['id', 'name'], 200);
    expect(mysqlSql).toBe('SELECT `id`, `name`\nFROM `app`.`users`\nLIMIT 200;\n');

    const chSql = buildFullColumnSelectSql(
      'clickhouse',
      'analytics',
      'events',
      ['event_date', 'user_id', 'event_type', 'cost', 'payload'],
      100,
    );
    expect(chSql).toBe(
      'SELECT\n  `event_date`,\n  `user_id`,\n  `event_type`,\n  `cost`,\n  `payload`\nFROM `analytics`.`events`\nLIMIT 100;\n',
    );

    const duckSql = buildFullColumnSelectSql('duckdb', 'main', 't"1', ['a"b', 'c'], 50);
    expect(duckSql).toBe('SELECT "a""b", "c"\nFROM "main"."t""1"\nLIMIT 50;\n');
  });

  it('formats ClickHouse compression ratios safely', () => {
    expect(formatCompressionRatio(1024, 5120)).toBe('5.00x');
    expect(formatCompressionRatio(0, 1000)).toBeNull();
    expect(formatCompressionRatio(null, 1000)).toBeNull();
  });
});
