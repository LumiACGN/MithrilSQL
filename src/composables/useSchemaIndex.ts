import { ref } from 'vue';
import type {
  CachedColumnSnapshot,
  CachedTableSnapshot,
  EngineType,
  SchemaCacheSnapshot,
} from '@/types/ipc';

export interface IndexedCompletionOption {
  readonly label: string;
  readonly type: 'namespace' | 'class' | 'property' | 'keyword';
  readonly detail: string;
  readonly info?: string;
  readonly boost: number;
}

export interface CachedTableRef {
  readonly connectionId: string;
  readonly database: string;
  readonly name: string;
  readonly comment: string | null;
}

interface ConnectionSchemaIndex {
  readonly updatedAt: number;
  readonly databases: readonly string[];
  readonly tablesByDb: ReadonlyMap<string, readonly CachedTableSnapshot[]>;
  readonly allTables: readonly (CachedTableSnapshot & { readonly database: string })[];
  readonly columnsByTableKey: ReadonlyMap<string, readonly CachedColumnSnapshot[]>;
  readonly allColumns: readonly {
    readonly name: string;
    readonly rawType: string;
    readonly comment: string | null;
    readonly table: string;
    readonly database: string;
  }[];
}

const indexByConnection = new Map<string, ConnectionSchemaIndex>();

/** Reactive revision counter so CommandPalette refreshes cached tables without deep proxies. */
export const schemaIndexVersion = ref(0);

const MYSQL_KEYWORDS = [
  'SELECT', 'FROM', 'WHERE', 'GROUP BY', 'ORDER BY', 'HAVING', 'LIMIT',
  'INNER JOIN', 'LEFT JOIN', 'RIGHT JOIN', 'DISTINCT', 'COUNT(*)',
  'SUM', 'AVG', 'MIN', 'MAX', 'COALESCE', 'IFNULL', 'DATE_FORMAT', 'CONCAT',
  'NOW()', 'SHOW TABLES', 'SHOW CREATE TABLE', 'DESCRIBE', 'EXPLAIN',
];

const CLICKHOUSE_KEYWORDS = [
  'SELECT', 'FROM', 'WHERE', 'PREWHERE', 'GROUP BY', 'ORDER BY', 'HAVING', 'LIMIT',
  'INNER JOIN', 'LEFT JOIN', 'ANY LEFT JOIN', 'GLOBAL IN', 'ARRAY JOIN',
  'count()', 'sum', 'avg', 'min', 'max', 'uniqExact', 'groupArray', 'groupUniqArray',
  'toYYYYMM', 'toDate', 'toDateTime', 'today()', 'now()', 'now64(3)',
  'multiIf', 'ifNull', 'coalesce', 'FORMAT JSONEachRow', 'SETTINGS', 'FINAL',
];

const DUCKDB_KEYWORDS = [
  'SELECT', 'FROM', 'WHERE', 'GROUP BY', 'ORDER BY', 'HAVING', 'LIMIT',
  'INNER JOIN', 'LEFT JOIN', 'RIGHT JOIN', 'QUALIFY', 'EXCLUDE', 'REPLACE',
  'SUMMARIZE', 'DESCRIBE', 'SHOW TABLES', 'INSTALL', 'LOAD', 'ATTACH', 'COPY',
  'read_parquet', 'read_csv_auto', 'read_json_auto', 'duckdb_tables()',
  'strftime', 'strptime', 'regexp_matches', 'list_agg', 'unnest', 'epoch_ms',
  'COALESCE', 'IFNULL', 'COUNT(*)', 'MEDIAN', 'QUANTILE_CONT',
];

/**
 * Stores a flattened, deeply frozen completion index per connection so
 * CodeMirror 6 autocomplete responds in 0ms without blocking on network I/O.
 */
export function updateSchemaIndex(snapshot: SchemaCacheSnapshot): void {
  const databases: string[] = [];
  const tablesByDb = new Map<string, readonly CachedTableSnapshot[]>();
  const allTables: (CachedTableSnapshot & { readonly database: string })[] = [];
  const columnsByTableKey = new Map<string, readonly CachedColumnSnapshot[]>();
  const allColumns: {
    readonly name: string;
    readonly rawType: string;
    readonly comment: string | null;
    readonly table: string;
    readonly database: string;
  }[] = [];

  for (const db of snapshot.databases) {
    databases.push(db.name);
    const frozenTables = db.tables.map((tb) => {
      const frozenCols = Object.freeze(tb.columns.map((c) => Object.freeze({ ...c })));
      const frozenTb: CachedTableSnapshot = Object.freeze({
        name: tb.name,
        comment: tb.comment,
        columns: frozenCols,
      });

      const dbLower = db.name.toLowerCase();
      const tbLower = tb.name.toLowerCase();
      columnsByTableKey.set(`${dbLower}.${tbLower}`, frozenCols);
      if (!columnsByTableKey.has(tbLower)) {
        columnsByTableKey.set(tbLower, frozenCols);
      }

      allTables.push(Object.freeze({ ...frozenTb, database: db.name }));
      for (const col of frozenCols) {
        allColumns.push(
          Object.freeze({
            name: col.name,
            rawType: col.rawType,
            comment: col.comment,
            table: tb.name,
            database: db.name,
          }),
        );
      }
      return frozenTb;
    });
    tablesByDb.set(db.name.toLowerCase(), Object.freeze(frozenTables));
  }

  indexByConnection.set(
    snapshot.connectionId,
    Object.freeze({
      updatedAt: snapshot.updatedAt,
      databases: Object.freeze(databases),
      tablesByDb,
      allTables: Object.freeze(allTables),
      columnsByTableKey,
      allColumns: Object.freeze(allColumns),
    }),
  );
  schemaIndexVersion.value++;
}

export function clearSchemaIndex(connectionId: string): void {
  if (indexByConnection.delete(connectionId)) {
    schemaIndexVersion.value++;
  }
}

export function getAllCachedTables(): CachedTableRef[] {
  const out: CachedTableRef[] = [];
  for (const [connectionId, idx] of indexByConnection.entries()) {
    for (const tb of idx.allTables) {
      out.push({
        connectionId,
        database: tb.database,
        name: tb.name,
        comment: tb.comment,
      });
    }
  }
  return out;
}

interface TableRef {
  db?: string;
  table: string;
}

const RESERVED_ALIAS_WORDS = new Set([
  'where', 'on', 'join', 'inner', 'left', 'right', 'outer', 'cross', 'full',
  'group', 'order', 'having', 'limit', 'union', 'set', 'values', 'select',
  'from', 'prewhere', 'final', 'settings', 'format', 'using', 'as',
]);

function extractReferencedTables(sql: string): {
  refs: TableRef[];
  aliases: Map<string, TableRef>;
} {
  const cleaned = sql
    .replace(/--[^\n]*/g, ' ')
    .replace(/#[^\n]*/g, ' ')
    .replace(/\/\*[\s\S]*?\*\//g, ' ');

  const refs: TableRef[] = [];
  const aliases = new Map<string, TableRef>();

  const re =
    /\b(?:FROM|JOIN|UPDATE|INTO|DESCRIBE|TABLE)\s+`?([\w$]+)`?(?:\.`?([\w$]+)`?)?(?:\s+(?:AS\s+)?`?([\w$]+)`?)?/gi;
  let match: RegExpExecArray | null;
  while ((match = re.exec(cleaned)) !== null) {
    const part1 = match[1];
    const part2 = match[2];
    const aliasRaw = match[3];
    if (!part1) continue;

    const ref: TableRef = part2 ? { db: part1, table: part2 } : { table: part1 };
    refs.push(ref);
    aliases.set(ref.table.toLowerCase(), ref);
    if (aliasRaw && !RESERVED_ALIAS_WORDS.has(aliasRaw.toLowerCase())) {
      aliases.set(aliasRaw.toLowerCase(), ref);
    }
  }
  return { refs, aliases };
}

function getKeywordOptions(engine: EngineType): IndexedCompletionOption[] {
  const list =
    engine === 'clickhouse'
      ? CLICKHOUSE_KEYWORDS
      : engine === 'duckdb'
        ? DUCKDB_KEYWORDS
        : MYSQL_KEYWORDS;
  const detail = engine === 'clickhouse' ? 'CH' : engine === 'duckdb' ? 'DK' : 'SQL';
  return list.map((kw) => ({
    label: kw,
    type: 'keyword',
    detail,
    boost: 2,
  }));
}

export function querySchemaCompletions(opts: {
  connectionId: string;
  activeDatabase: string;
  engine: EngineType;
  statementSql: string;
  beforeCursor: string;
  dotTarget: string | null;
}): IndexedCompletionOption[] {
  const idx = indexByConnection.get(opts.connectionId);
  if (!idx) {
    return getKeywordOptions(opts.engine);
  }

  const activeDbLower = opts.activeDatabase.toLowerCase();
  const { refs, aliases } = extractReferencedTables(opts.statementSql);

  // Case 1: Qualified completion after `something.` (database, table, or alias)
  if (opts.dotTarget) {
    const target = opts.dotTarget.replace(/[`"]/g, '').toLowerCase();

    // 1a. Alias or table name -> columns
    const aliasRef = aliases.get(target);
    if (aliasRef) {
      const key = aliasRef.db
        ? `${aliasRef.db.toLowerCase()}.${aliasRef.table.toLowerCase()}`
        : `${activeDbLower}.${aliasRef.table.toLowerCase()}`;
      const cols =
        idx.columnsByTableKey.get(key) ??
        idx.columnsByTableKey.get(aliasRef.table.toLowerCase());
      if (cols) {
        return cols.map((c) => ({
          label: c.name,
          type: 'property',
          detail: c.rawType,
          info: c.comment ?? undefined,
          boost: 25,
        }));
      }
    }

    // 1b. Direct table name -> columns
    const directCols =
      idx.columnsByTableKey.get(`${activeDbLower}.${target}`) ??
      idx.columnsByTableKey.get(target);
    if (directCols) {
      return directCols.map((c) => ({
        label: c.name,
        type: 'property',
        detail: c.rawType,
        info: c.comment ?? undefined,
        boost: 24,
      }));
    }

    // 1c. Database name -> tables
    const dbTables = idx.tablesByDb.get(target);
    if (dbTables) {
      return dbTables.map((tb) => ({
        label: tb.name,
        type: 'class',
        detail: opts.dotTarget!,
        info: tb.comment ?? undefined,
        boost: 22,
      }));
    }

    return [];
  }

  // Case 2: Immediately after FROM / JOIN / INTO / UPDATE -> prioritize tables
  const afterTableClause = /\b(?:FROM|JOIN|INTO|UPDATE|TABLE|DESCRIBE)\s+[\w$`]*$/i.test(
    opts.beforeCursor,
  );
  if (afterTableClause) {
    const options: IndexedCompletionOption[] = [];
    for (const db of idx.databases) {
      options.push({
        label: db,
        type: 'namespace',
        detail: 'DATABASE',
        boost: db.toLowerCase() === activeDbLower ? 15 : 8,
      });
    }
    for (const tb of idx.allTables) {
      const inActiveDb = tb.database.toLowerCase() === activeDbLower;
      options.push({
        label: tb.name,
        type: 'class',
        detail: tb.database,
        info: tb.comment ?? undefined,
        boost: inActiveDb ? 22 : 10,
      });
    }
    return options;
  }

  // Case 3: General SQL context -> prioritize columns from tables in current statement
  const options: IndexedCompletionOption[] = [];
  const seen = new Set<string>();

  for (const ref of refs) {
    const key = ref.db
      ? `${ref.db.toLowerCase()}.${ref.table.toLowerCase()}`
      : `${activeDbLower}.${ref.table.toLowerCase()}`;
    const cols =
      idx.columnsByTableKey.get(key) ?? idx.columnsByTableKey.get(ref.table.toLowerCase());
    if (!cols) continue;
    for (const col of cols) {
      const dedup = `col:${col.name}`;
      if (seen.has(dedup)) continue;
      seen.add(dedup);
      options.push({
        label: col.name,
        type: 'property',
        detail: `${ref.table} · ${col.rawType}`,
        info: col.comment ?? undefined,
        boost: 22,
      });
    }
  }

  for (const tb of idx.allTables) {
    const inActiveDb = tb.database.toLowerCase() === activeDbLower;
    options.push({
      label: tb.name,
      type: 'class',
      detail: tb.database,
      info: tb.comment ?? undefined,
      boost: inActiveDb ? 13 : 9,
    });
  }

  for (const db of idx.databases) {
    options.push({
      label: db,
      type: 'namespace',
      detail: 'DATABASE',
      boost: 7,
    });
  }

  // Cap broad background column list to keep popup instantaneous even on huge schemas
  let broadCount = 0;
  for (const col of idx.allColumns) {
    if (broadCount >= 600) break;
    const dedup = `col:${col.name}`;
    if (seen.has(dedup)) continue;
    seen.add(dedup);
    broadCount++;
    options.push({
      label: col.name,
      type: 'property',
      detail: col.rawType,
      info: col.comment ?? undefined,
      boost: col.database.toLowerCase() === activeDbLower ? 6 : 4,
    });
  }

  options.push(...getKeywordOptions(opts.engine));
  return options;
}
