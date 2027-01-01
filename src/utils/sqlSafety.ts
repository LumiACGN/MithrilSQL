import type { EnvTag } from '@/types/ipc';

export const READ_ONLY_BLOCKED_MSG =
  '当前连接已开启只读保护，如需执行请在连接设置中临时关闭';

export type SqlRiskLevel = 'critical' | 'high' | 'medium';

export interface SqlRiskAssessment {
  readonly level: SqlRiskLevel;
  readonly title: string;
  readonly reasons: readonly string[];
  readonly targetTable: string | null;
  readonly requireTypedConfirm: boolean;
}

type TokKind = 'word' | 'number' | 'string' | 'ident' | 'op' | 'paren';

interface SqlTok {
  readonly kind: TokKind;
  readonly value: string; // raw unquoted value for ident/string, uppercase for word
  readonly raw: string;
  readonly depth: number;
}

const READ_ONLY_LEADS = new Set([
  'SELECT',
  'WITH',
  'SHOW',
  'DESCRIBE',
  'DESC',
  'EXPLAIN',
  'USE',
  'PRAGMA',
  'SUMMARIZE',
  'FROM',
  'VALUES',
  'TABLE',
]);

const WRITE_OR_DDL_KEYWORDS = new Set([
  'INSERT',
  'UPDATE',
  'DELETE',
  'REPLACE',
  'MERGE',
  'CREATE',
  'DROP',
  'ALTER',
  'TRUNCATE',
  'RENAME',
  'COPY',
  'ATTACH',
  'DETACH',
  'INSTALL',
  'LOAD',
  'EXPORT',
  'GRANT',
  'REVOKE',
]);

const WHERE_TERMINATORS = new Set([
  'ORDER',
  'LIMIT',
  'GROUP',
  'HAVING',
  'RETURNING',
  'INTO',
  'UNION',
  'INTERSECT',
  'EXCEPT',
  'SETTINGS',
  'FORMAT',
]);

/**
 * Single-pass SQL lexer that skips `--`, `#`, and `/* ... *\/` comments and
 * splits top-level statements on `;` outside quotes.
 */
function tokenizeStatements(sql: string): SqlTok[][] {
  const statements: SqlTok[][] = [];
  let current: SqlTok[] = [];
  const len = sql.length;
  let i = 0;
  let depth = 0;

  while (i < len) {
    const ch = sql[i] ?? '';
    const next = sql[i + 1] ?? '';

    if (/\s/.test(ch)) {
      i++;
      continue;
    }

    // Line comments
    if (ch === '-' && next === '-') {
      i += 2;
      while (i < len && sql[i] !== '\n') i++;
      continue;
    }
    if (ch === '#') {
      i++;
      while (i < len && sql[i] !== '\n') i++;
      continue;
    }
    // Block comments
    if (ch === '/' && next === '*') {
      i += 2;
      while (i + 1 < len && !(sql[i] === '*' && sql[i + 1] === '/')) i++;
      i += 2;
      continue;
    }

    // Single-quoted string
    if (ch === "'") {
      const start = i;
      i++;
      let val = '';
      while (i < len) {
        const c = sql[i]!;
        if (c === '\\' && i + 1 < len) {
          val += sql[i + 1];
          i += 2;
          continue;
        }
        if (c === "'" && sql[i + 1] === "'") {
          val += "'";
          i += 2;
          continue;
        }
        if (c === "'") {
          i++;
          break;
        }
        val += c;
        i++;
      }
      current.push({ kind: 'string', value: val, raw: sql.slice(start, i), depth });
      continue;
    }

    // Double-quoted identifier / string
    if (ch === '"') {
      const start = i;
      i++;
      let val = '';
      while (i < len) {
        const c = sql[i]!;
        if (c === '\\' && i + 1 < len) {
          val += sql[i + 1];
          i += 2;
          continue;
        }
        if (c === '"' && sql[i + 1] === '"') {
          val += '"';
          i += 2;
          continue;
        }
        if (c === '"') {
          i++;
          break;
        }
        val += c;
        i++;
      }
      current.push({ kind: 'ident', value: val, raw: sql.slice(start, i), depth });
      continue;
    }

    // Backtick identifier
    if (ch === '`') {
      const start = i;
      i++;
      let val = '';
      while (i < len) {
        const c = sql[i]!;
        if (c === '`' && sql[i + 1] === '`') {
          val += '`';
          i += 2;
          continue;
        }
        if (c === '`') {
          i++;
          break;
        }
        val += c;
        i++;
      }
      current.push({ kind: 'ident', value: val, raw: sql.slice(start, i), depth });
      continue;
    }

    if (ch === ';') {
      if (current.length > 0) {
        statements.push(current);
        current = [];
      }
      depth = 0;
      i++;
      continue;
    }

    if (ch === '(') {
      current.push({ kind: 'paren', value: '(', raw: '(', depth });
      depth++;
      i++;
      continue;
    }
    if (ch === ')') {
      depth = Math.max(0, depth - 1);
      current.push({ kind: 'paren', value: ')', raw: ')', depth });
      i++;
      continue;
    }

    if (/[0-9]/.test(ch)) {
      const start = i;
      i++;
      while (i < len && /[0-9.]/.test(sql[i]!)) i++;
      const raw = sql.slice(start, i);
      current.push({ kind: 'number', value: raw, raw, depth });
      continue;
    }

    if (/[A-Za-z_]/.test(ch)) {
      const start = i;
      i++;
      while (i < len && /[A-Za-z0-9_]/.test(sql[i]!)) i++;
      const raw = sql.slice(start, i);
      current.push({ kind: 'word', value: raw.toUpperCase(), raw, depth });
      continue;
    }

    // Operators / punctuation (., =, <, >, !, etc.)
    const two = ch + next;
    if (two === '!=' || two === '<>' || two === '<=' || two === '>=') {
      current.push({ kind: 'op', value: two, raw: two, depth });
      i += 2;
      continue;
    }
    current.push({ kind: 'op', value: ch, raw: ch, depth });
    i++;
  }

  if (current.length > 0) {
    statements.push(current);
  }
  return statements;
}

function hasSelectSideEffect(depth0: SqlTok[]): boolean {
  for (let i = 0; i + 1 < depth0.length; i++) {
    const a = depth0[i]!.value;
    const b = depth0[i + 1]!.value;
    if (depth0[i]!.kind !== 'word' || depth0[i + 1]!.kind !== 'word') continue;
    if (a === 'INTO' && (b === 'OUTFILE' || b === 'DUMPFILE')) return true;
    if (a === 'FOR' && b === 'UPDATE') return true;
    if (a === 'LOCK' && b === 'IN') return true;
  }
  return false;
}

/**
 * Instant frontend mirror of Rust's `check_read_only_sql` guard.
 */
export function checkReadOnlySql(sql: string): { allowed: boolean; reason?: string } {
  const statements = tokenizeStatements(sql);
  for (const toks of statements) {
    const depth0 = toks.filter((t) => t.depth === 0);
    const first = depth0[0];
    if (!first) continue;
    if (first.kind !== 'word' || !READ_ONLY_LEADS.has(first.value)) {
      return { allowed: false, reason: READ_ONLY_BLOCKED_MSG };
    }
    if (first.value === 'WITH') {
      const hasWrite = depth0.some((t) => t.kind === 'word' && WRITE_OR_DDL_KEYWORDS.has(t.value));
      if (hasWrite || hasSelectSideEffect(depth0)) {
        return { allowed: false, reason: READ_ONLY_BLOCKED_MSG };
      }
    } else if (first.value === 'SELECT') {
      if (hasSelectSideEffect(depth0)) {
        return { allowed: false, reason: READ_ONLY_BLOCKED_MSG };
      }
    } else if (first.value === 'PRAGMA') {
      const hasAssignment = depth0.some((t) => t.kind === 'op' && t.value === '=');
      const hasWrite = depth0
        .slice(1)
        .some((t) => t.kind === 'word' && WRITE_OR_DDL_KEYWORDS.has(t.value));
      if (hasAssignment || hasWrite) {
        return { allowed: false, reason: READ_ONLY_BLOCKED_MSG };
      }
    } else if (first.value === 'EXPLAIN') {
      if (depth0[1]?.kind === 'word' && depth0[1]?.value === 'ANALYZE') {
        const hasWrite = depth0
          .slice(1)
          .some((t) => t.kind === 'word' && WRITE_OR_DDL_KEYWORDS.has(t.value));
        if (hasWrite) return { allowed: false, reason: READ_ONLY_BLOCKED_MSG };
      }
    }
  }
  return { allowed: true };
}

function readTableNameAfter(toks: SqlTok[], startIdx: number): string | null {
  let i = startIdx;
  while (i < toks.length) {
    const t = toks[i]!;
    if (t.kind === 'word' && (t.value === 'IF' || t.value === 'NOT' || t.value === 'EXISTS' || t.value === 'TABLE' || t.value === 'VIEW' || t.value === 'DATABASE' || t.value === 'SCHEMA' || t.value === 'LOW_PRIORITY' || t.value === 'IGNORE' || t.value === 'QUICK')) {
      i++;
      continue;
    }
    break;
  }
  const first = toks[i];
  if (!first || (first.kind !== 'word' && first.kind !== 'ident')) return null;
  // Support `db.table`
  if (toks[i + 1]?.kind === 'op' && toks[i + 1]?.value === '.' && toks[i + 2]) {
    const tb = toks[i + 2]!;
    if (tb.kind === 'word' || tb.kind === 'ident') {
      return tb.kind === 'ident' ? tb.value : tb.raw;
    }
  }
  return first.kind === 'ident' ? first.value : first.raw;
}

function stripOuterParens(tokens: SqlTok[]): SqlTok[] {
  let slice = tokens;
  while (
    slice.length >= 2 &&
    slice[0]!.kind === 'paren' &&
    slice[0]!.value === '(' &&
    slice[slice.length - 1]!.kind === 'paren' &&
    slice[slice.length - 1]!.value === ')'
  ) {
    const baseDepth = slice[0]!.depth;
    let balanced = true;
    for (let i = 1; i < slice.length - 1; i++) {
      if (slice[i]!.depth === baseDepth && slice[i]!.kind === 'paren' && slice[i]!.value === ')') {
        balanced = false;
        break;
      }
    }
    if (!balanced) break;
    slice = slice.slice(1, -1);
  }
  return slice;
}

function isSimpleTautology(rawExpr: SqlTok[]): boolean {
  const expr = stripOuterParens(rawExpr);
  if (expr.length === 0) return false;
  if (expr.length === 1) {
    const t = expr[0]!;
    if (t.kind === 'word' && t.value === 'TRUE') return true;
    if (t.kind === 'number' && Number(t.value) !== 0 && !Number.isNaN(Number(t.value))) return true;
    return false;
  }
  if (expr.length === 3 && expr[1]!.kind === 'op' && expr[1]!.value === '=') {
    const left = expr[0]!;
    const right = expr[2]!;
    if (left.kind === 'number' && right.kind === 'number' && left.value === right.value) return true;
    if (left.kind === 'string' && right.kind === 'string' && left.value === right.value) return true;
    if (left.kind === 'word' && right.kind === 'word' && left.value === right.value) return true;
    if (left.kind === 'ident' && right.kind === 'ident' && left.value === right.value) return true;
  }
  return false;
}

function isTautologyWhere(whereTokens: SqlTok[]): boolean {
  if (isSimpleTautology(whereTokens)) return true;

  // Split by top-level OR inside the WHERE clause (relative depth)
  const minDepth = whereTokens.reduce((m, t) => Math.min(m, t.depth), Number.POSITIVE_INFINITY);
  const orGroups: SqlTok[][] = [];
  let buf: SqlTok[] = [];
  for (const t of whereTokens) {
    if (t.depth === minDepth && t.kind === 'word' && t.value === 'OR') {
      if (buf.length > 0) orGroups.push(buf);
      buf = [];
    } else {
      buf.push(t);
    }
  }
  if (buf.length > 0) orGroups.push(buf);

  if (orGroups.length > 1) {
    return orGroups.some((grp) => isSimpleTautology(grp));
  }
  return false;
}

/**
 * Classifies SQL risk before execution on non-read-only connections.
 * Returns `null` for safe read queries or routine non-PROD DML with WHERE clauses.
 */
export function analyzeSqlRisk(sql: string, env: EnvTag): SqlRiskAssessment | null {
  const statements = tokenizeStatements(sql);
  const isProd = env === 'prod';

  const criticalReasons: string[] = [];
  const highReasons: string[] = [];
  const mediumReasons: string[] = [];
  let targetTable: string | null = null;

  for (const toks of statements) {
    const depth0 = toks.filter((t) => t.depth === 0);
    const first = depth0[0];
    if (!first || first.kind !== 'word') continue;

    // Identify primary write/DDL action (supports `WITH ... DELETE/UPDATE/INSERT`)
    let actionWord: string | null = null;
    let actionIdx = -1;
    if (first.value === 'WITH') {
      for (let i = 1; i < toks.length; i++) {
        if (toks[i]!.depth === 0 && toks[i]!.kind === 'word' && WRITE_OR_DDL_KEYWORDS.has(toks[i]!.value)) {
          actionWord = toks[i]!.value;
          actionIdx = i;
          break;
        }
      }
    } else if (WRITE_OR_DDL_KEYWORDS.has(first.value)) {
      actionWord = first.value;
      actionIdx = 0;
    }

    if (!actionWord) continue;

    if (actionWord === 'DROP') {
      const tb = readTableNameAfter(toks, actionIdx + 1);
      if (tb && !targetTable) targetTable = tb;
      const msg = tb ? `包含高危 DROP 操作（目标：${tb}）` : '包含高危 DROP 操作（可能删除库/表）';
      if (isProd) criticalReasons.push(msg);
      else highReasons.push(msg);
      continue;
    }

    if (actionWord === 'TRUNCATE') {
      const tb = readTableNameAfter(toks, actionIdx + 1);
      if (tb && !targetTable) targetTable = tb;
      const msg = tb ? `包含高危 TRUNCATE 清表操作（目标：${tb}）` : '包含高危 TRUNCATE 清表操作';
      if (isProd) criticalReasons.push(msg);
      else highReasons.push(msg);
      continue;
    }

    if (actionWord === 'DELETE' || actionWord === 'UPDATE') {
      let tb: string | null = null;
      if (actionWord === 'DELETE') {
        const fromIdx = toks.findIndex((t, idx) => idx > actionIdx && t.depth === 0 && t.kind === 'word' && t.value === 'FROM');
        tb = fromIdx >= 0 ? readTableNameAfter(toks, fromIdx + 1) : null;
      } else {
        tb = readTableNameAfter(toks, actionIdx + 1);
      }
      if (tb && !targetTable) targetTable = tb;

      const whereIdx = toks.findIndex(
        (t, idx) => idx > actionIdx && t.depth === 0 && t.kind === 'word' && t.value === 'WHERE',
      );
      if (whereIdx < 0) {
        const msg = `${actionWord} 语句缺少 WHERE 条件，将影响全表数据`;
        if (isProd) criticalReasons.push(msg);
        else highReasons.push(msg);
      } else {
        let endIdx = toks.length;
        for (let i = whereIdx + 1; i < toks.length; i++) {
          if (toks[i]!.depth === 0 && toks[i]!.kind === 'word' && WHERE_TERMINATORS.has(toks[i]!.value)) {
            endIdx = i;
            break;
          }
        }
        const whereSlice = toks.slice(whereIdx + 1, endIdx);
        if (isTautologyWhere(whereSlice)) {
          const msg = `${actionWord} 的 WHERE 条件包含恒真表达式，可能误改/误删全表`;
          if (isProd) criticalReasons.push(msg);
          else highReasons.push(msg);
        } else if (isProd) {
          mediumReasons.push(`生产环境执行 ${actionWord} 数据修改操作`);
        }
      }
      continue;
    }

    if (actionWord === 'EXPORT') {
      const msg = '包含 EXPORT DATABASE 磁盘导出操作';
      if (isProd) criticalReasons.push(msg);
      else highReasons.push(msg);
      continue;
    }

    if (actionWord === 'COPY') {
      const hasTo = toks.some(
        (t, idx) => idx > actionIdx && t.depth === 0 && t.kind === 'word' && t.value === 'TO',
      );
      if (hasTo) {
        const msg = '包含 COPY ... TO 本地文件写入操作';
        if (isProd) criticalReasons.push(msg);
        else highReasons.push(msg);
      }
      continue;
    }

    if (isProd && (actionWord === 'ALTER' || actionWord === 'INSERT' || actionWord === 'REPLACE' || actionWord === 'RENAME' || actionWord === 'CREATE')) {
      if (actionWord === 'ALTER' && !targetTable) {
        targetTable = readTableNameAfter(toks, actionIdx + 1);
      }
      mediumReasons.push(`生产环境执行 ${actionWord} 变更操作`);
    }
  }

  if (criticalReasons.length > 0) {
    return {
      level: 'critical',
      title: '极高危生产操作拦截',
      reasons: criticalReasons,
      targetTable,
      requireTypedConfirm: true,
    };
  }
  if (highReasons.length > 0) {
    return {
      level: 'high',
      title: '高危 SQL 操作确认',
      reasons: highReasons,
      targetTable,
      requireTypedConfirm: false,
    };
  }
  if (mediumReasons.length > 0) {
    return {
      level: 'medium',
      title: '生产环境写入确认',
      reasons: mediumReasons,
      targetTable,
      requireTypedConfirm: false,
    };
  }
  return null;
}
