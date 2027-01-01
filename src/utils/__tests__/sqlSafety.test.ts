import { describe, expect, it } from 'vitest';
import { READ_ONLY_BLOCKED_MSG, analyzeSqlRisk, checkReadOnlySql } from '../sqlSafety';

describe('sqlSafety — read-only guard', () => {
  it('allows SELECT / CTE WITH ... SELECT / SHOW / DESC / EXPLAIN / USE', () => {
    expect(checkReadOnlySql('SELECT * FROM users').allowed).toBe(true);
    expect(checkReadOnlySql("SELECT 'DROP TABLE users' AS txt").allowed).toBe(true);
    expect(checkReadOnlySql('WITH cte AS (SELECT * FROM users) SELECT * FROM cte').allowed).toBe(true);
    expect(checkReadOnlySql('/* multi\nline */ -- comment\nSHOW TABLES').allowed).toBe(true);
    expect(checkReadOnlySql('DESCRIBE orders').allowed).toBe(true);
    expect(checkReadOnlySql('EXPLAIN SELECT 1').allowed).toBe(true);
    expect(checkReadOnlySql('USE app_core').allowed).toBe(true);
    expect(checkReadOnlySql("PRAGMA table_info('users')").allowed).toBe(true);
    expect(checkReadOnlySql('PRAGMA database_size').allowed).toBe(true);
    expect(checkReadOnlySql('SUMMARIZE SELECT * FROM events').allowed).toBe(true);
  });

  it('blocks multi-line commented DELETE, writes, CTE DML, and multi-statement smuggling', () => {
    const blocked = [
      '/* multi\nline comment */\nDELETE FROM users WHERE id = 1',
      "UPDATE users SET name = 'x' WHERE id = 1",
      'DROP TABLE users',
      'TRUNCATE TABLE users',
      'WITH cte AS (SELECT 1) DELETE FROM users',
      'SELECT 1; DROP TABLE users',
      'PRAGMA threads = 4',
      "PRAGMA memory_limit='2GB'",
      'INSTALL httpfs',
      'LOAD httpfs',
      "EXPORT DATABASE '/tmp/out'",
    ];
    for (const sql of blocked) {
      const res = checkReadOnlySql(sql);
      expect(res.allowed).toBe(false);
      expect(res.reason).toBe(READ_ONLY_BLOCKED_MSG);
    }
  });
});

describe('sqlSafety — dangerous SQL risk scanner', () => {
  it('never false-positives on DROP / TRUNCATE / DELETE inside string literals or comments', () => {
    expect(analyzeSqlRisk("SELECT 'DROP TABLE users; TRUNCATE logs' AS note", 'prod')).toBeNull();
    expect(analyzeSqlRisk('-- DELETE FROM users\n/* TRUNCATE TABLE a */\nSELECT 1', 'prod')).toBeNull();
    expect(analyzeSqlRisk('WITH cte AS (SELECT * FROM users) SELECT * FROM cte', 'prod')).toBeNull();
  });

  it('distinguishes normal WHERE UPDATE from missing WHERE or tautology WHERE', () => {
    expect(analyzeSqlRisk("UPDATE users SET a = 1 WHERE id = 10", 'dev')).toBeNull();
    const prodOk = analyzeSqlRisk("UPDATE users SET a = 1 WHERE id = 10", 'prod')!;
    expect(prodOk.level).toBe('medium');
    expect(prodOk.requireTypedConfirm).toBe(false);
    expect(prodOk.targetTable).toBe('users');

    const devNoWhere = analyzeSqlRisk('UPDATE users SET a = 1', 'dev')!;
    expect(devNoWhere.level).toBe('high');
    expect(devNoWhere.requireTypedConfirm).toBe(false);

    const prodNoWhere = analyzeSqlRisk('/* note\nline */\nDELETE FROM orders', 'prod')!;
    expect(prodNoWhere.level).toBe('critical');
    expect(prodNoWhere.requireTypedConfirm).toBe(true);
    expect(prodNoWhere.targetTable).toBe('orders');

    for (const badWhere of [
      'DELETE FROM orders WHERE 1=1',
      'DELETE FROM orders WHERE 1',
      'UPDATE orders SET status = 0 WHERE TRUE',
      'DELETE FROM orders WHERE id = 1 OR 1=1',
      'DELETE FROM orders WHERE (1 = 1)',
    ]) {
      const r = analyzeSqlRisk(badWhere, 'prod')!;
      expect(r.level).toBe('critical');
      expect(r.requireTypedConfirm).toBe(true);
    }
  });

  it('escalates DROP and TRUNCATE to critical on PROD with typed confirm required', () => {
    const devDrop = analyzeSqlRisk('DROP TABLE tmp_logs', 'dev')!;
    expect(devDrop.level).toBe('high');
    expect(devDrop.requireTypedConfirm).toBe(false);
    expect(devDrop.targetTable).toBe('tmp_logs');

    const prodDrop = analyzeSqlRisk('DROP TABLE IF EXISTS app_core.orders', 'prod')!;
    expect(prodDrop.level).toBe('critical');
    expect(prodDrop.requireTypedConfirm).toBe(true);
    expect(prodDrop.targetTable).toBe('orders');

    const prodTrunc = analyzeSqlRisk('TRUNCATE TABLE events', 'prod')!;
    expect(prodTrunc.level).toBe('critical');
    expect(prodTrunc.requireTypedConfirm).toBe(true);
    expect(prodTrunc.targetTable).toBe('events');
  });

  it('treats ALTER on PROD as medium risk confirmation', () => {
    const prodAlter = analyzeSqlRisk('ALTER TABLE orders ADD COLUMN note VARCHAR(64)', 'prod')!;
    expect(prodAlter.level).toBe('medium');
    expect(prodAlter.requireTypedConfirm).toBe(false);
    expect(prodAlter.targetTable).toBe('orders');
    expect(analyzeSqlRisk('ALTER TABLE orders ADD COLUMN note VARCHAR(64)', 'dev')).toBeNull();
  });

  it('flags DuckDB COPY ... TO and EXPORT DATABASE operations', () => {
    const copyDev = analyzeSqlRisk("COPY (SELECT * FROM events) TO '/tmp/out.parquet'", 'dev')!;
    expect(copyDev.level).toBe('high');
    const copyProd = analyzeSqlRisk("COPY events TO '/tmp/out.csv'", 'prod')!;
    expect(copyProd.level).toBe('critical');
    const expDev = analyzeSqlRisk("EXPORT DATABASE '/tmp/backup'", 'dev')!;
    expect(expDev.level).toBe('high');
    expect(analyzeSqlRisk("COPY events FROM '/tmp/in.csv'", 'dev')).toBeNull();
  });
});
