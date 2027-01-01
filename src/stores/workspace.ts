import { defineStore } from 'pinia';
import { computed, ref, shallowRef, watch } from 'vue';
import type {
  AppError,
  ClearLocalDataResult,
  ExplainResult,
  QueryResult,
  ScriptNode,
  SortDirection,
  TableSchema,
  WorkspaceDraftTab,
} from '@/types/ipc';
import type { LimitOption, PageSizeOption, QueryMessage } from '@/types/query';
import { freezeQueryResult, formatBytes, formatCompactCount } from '@/types/query';
import type { QueryTab, SchemaTab, WorkspaceTab } from '@/types/tab';
import {
  apiBrowseTableData,
  apiCancelQuery,
  apiClearLocalHistoryAndDrafts,
  apiEstimateTableRows,
  apiExecuteQuery,
  apiExplainQuery,
  apiGetSchemaCacheSnapshot,
  apiGetTableSchema,
  apiLoadWorkspaceDrafts,
  apiSaveWorkspaceDrafts,
  isTauriRuntime,
} from '@/api/tauri';
import { createMockQueryResult } from '@/api/mockData';
import { buildFullColumnSelectSql } from '@/utils/sqlGen';
import { READ_ONLY_BLOCKED_MSG, analyzeSqlRisk, checkReadOnlySql } from '@/utils/sqlSafety';
import { useConnectionsStore } from './connections';
import { useScriptsStore } from './scripts';
import { useUiStore } from './ui';

/**
 * CRITICAL PERFORMANCE RED LINE:
 * QueryResult matrices live outside Vue's reactive proxy graph in a plain Map,
 * deeply frozen via `freezeQueryResult`, and exposed exclusively through `shallowRef`.
 * Closing a tab deletes its entry immediately for prompt GC.
 */
const MAX_CACHED_SCHEMAS = 30;
const resultStore = new Map<string, QueryResult>();
const explainStore = new Map<string, ExplainResult>();
const schemaStore = new Map<string, TableSchema>();
const runningTimers = new Map<string, number>();

function setBoundedSchema(key: string, schema: TableSchema) {
  if (schemaStore.has(key)) {
    schemaStore.delete(key);
  } else if (schemaStore.size >= MAX_CACHED_SCHEMAS) {
    const oldest = schemaStore.keys().next().value;
    if (oldest !== undefined) schemaStore.delete(oldest);
  }
  schemaStore.set(key, schema);
}

function nowTimeStr(): string {
  return new Date().toTimeString().slice(0, 8);
}

function makeMsg(level: QueryMessage['level'], text: string): QueryMessage {
  return {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    time: nowTimeStr(),
    level,
    text,
  };
}

function makeQueryId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `q-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
}

function formatErr(err: unknown): string {
  if (typeof err === 'object' && err !== null) {
    const e = err as Partial<AppError>;
    if (e.message) {
      return e.detail ? `${e.message} (${e.detail})` : e.message;
    }
  }
  return String(err);
}

export const useWorkspaceStore = defineStore('workspace', () => {
  const tabs = ref<WorkspaceTab[]>([]);
  const activeTabId = ref<string>('');

  // Shallow reactive references — zero deep Proxy overhead!
  const activeResult = shallowRef<QueryResult | null>(null);
  const activeExplain = shallowRef<ExplainResult | null>(null);
  const activeSchema = shallowRef<TableSchema | null>(null);
  const activeQuickSchema = shallowRef<TableSchema | null>(null);
  const schemaError = ref<string | null>(null);
  const schemaLoading = ref(false);
  let draftSaveTimer: number | undefined;
  let draftsHydrated = false;

  const activeTab = computed<WorkspaceTab | null>(
    () => tabs.value.find((t) => t.id === activeTabId.value) ?? tabs.value[0] ?? null,
  );

  const activeQueryTab = computed<QueryTab | null>(() => {
    const t = activeTab.value;
    return t?.kind === 'query' ? t : null;
  });

  const activeSchemaTab = computed<SchemaTab | null>(() => {
    const t = activeTab.value;
    return t?.kind === 'schema' ? t : null;
  });

  function syncActiveShallowRefs() {
    schemaError.value = null;
    const tab = activeTab.value;
    if (!tab) {
      activeResult.value = null;
      activeSchema.value = null;
      activeQuickSchema.value = null;
      return;
    }
    if (tab.kind === 'query') {
      activeResult.value = resultStore.get(tab.id) ?? null;
      activeExplain.value = explainStore.get(tab.id) ?? null;
      activeSchema.value = null;
      if (tab.quickSchemaTable) {
        const key = `${tab.connectionId}::${tab.database}::${tab.quickSchemaTable}`;
        activeQuickSchema.value = schemaStore.get(key) ?? null;
      } else {
        activeQuickSchema.value = null;
      }
    } else {
      activeResult.value = null;
      activeExplain.value = null;
      const key = `${tab.connectionId}::${tab.database}::${tab.tableName}`;
      activeSchema.value = schemaStore.get(key) ?? null;
      activeQuickSchema.value = null;
    }
  }

  function selectTab(id: string) {
    if (activeTabId.value === id) return;
    activeTabId.value = id;
    useUiStore().columnJumpOpen = false;
    syncActiveShallowRefs();
    const tab = activeTab.value;
    if (tab?.kind === 'schema') {
      void loadTableSchemaForTab(tab);
    }
  }

  function initWelcomeTabs() {
    if (tabs.value.length > 0) return;

    // In Tauri desktop runtime, avoid fake mock results.
    // Open a clean starter tab only if the user already has a saved connection.
    if (isTauriRuntime()) {
      const connStore = useConnectionsStore();
      const first = connStore.connections[0];
      if (first) {
        createQueryTab({
          connectionId: first.id,
          database: first.defaultDatabase ?? undefined,
          title: `查询 1`,
          sql: `-- ${first.name}\n-- 按 Ctrl+Enter 执行光标所在语句块，Esc 中止执行\nSELECT 1 AS status;\n`,
        });
      }
      return;
    }

    const mysqlTabId = 'tab-welcome-mysql';
    const mysqlSql = `-- 光标置于任意语句块内按 Ctrl+Enter 智能执行当前段
-- 提示：注释中加入 "-- slow" 可测试执行中按 Esc 立即中止
SELECT
  trace_id,
  tenant_id,
  job_type,
  job_name,
  source_table,
  weight_ratio,
  fields,
  tags,
  extra_config,
  updated_at
FROM app_core.pipeline_jobs
WHERE enabled = 1
ORDER BY tenant_id ASC;

-- 第二段 SQL：按类型汇总
SELECT job_type, COUNT(*) AS cnt
FROM app_core.pipeline_jobs
WHERE enabled = 1
GROUP BY job_type;`;

    const mysqlResult = freezeQueryResult(
      createMockQueryResult('mysql-analytics', 'init-my', 200, mysqlSql),
    );
    resultStore.set(mysqlTabId, mysqlResult);

    const chTabId = 'tab-welcome-ch';
    const chSql = `-- ClickHouse HTTP 8123 · 流式读取并完整保留 Array / Tuple / UInt64 精度
SELECT
  brand_name,
  toYYYYMM(event_date) AS ym,
  sku_id,
  sum(gmv_amount) AS total_gmv,
  count() AS order_cnt,
  avg(unit_price) AS avg_price,
  groupUniqArray(3)(channel_tags) AS channel_tags,
  any(top_shop) AS top_shop,
  max(updated_at) AS last_sync
FROM analytics.dwd_sales_daily_ch
WHERE event_date >= today() - 30
GROUP BY brand_name, ym, sku_id
ORDER BY total_gmv DESC;`;

    const chResult = freezeQueryResult(
      createMockQueryResult('ch-analytics', 'init-ch', 200, chSql),
    );
    resultStore.set(chTabId, chResult);

    const schemaTabId = 'tab-welcome-schema';

    tabs.value = [
      {
        id: mysqlTabId,
        kind: 'query',
        mode: 'sql',
        title: 'pipeline_jobs.sql',
        connectionId: 'mysql-analytics',
        database: 'app_core',
        sql: mysqlSql,
        scriptPath: '/demo-scripts/pipelines/pipeline_jobs.sql',
        savedSql: mysqlSql,
        dirty: false,
        limit: 200,
        lastExecutedSnapshot: Object.freeze({
          sql: mysqlSql,
          connectionId: 'mysql-analytics',
          database: 'app_core',
          limit: 200,
        }),
        browseState: null,
        resultMaximized: false,
        isRunning: false,
        runningQueryId: null,
        runningElapsedMs: 0,
        execTimeMs: mysqlResult.stats.elapsedMs,
        activeSubTab: 'grid',
        resultViewMode: 'grid',
        recordRowIdx: 0,
        frozenCols: [],
        gridFilter: '',
        sortCol: null,
        sortDir: 'asc',
        selectedCell: null,
        inspectorOpen: false,
        cursorLine: 4,
        cursorCol: 3,
        quickSchemaTable: 'pipeline_jobs',
        messages: [
          makeMsg('info', 'Connected to MySQL · Staging via SSH Tunnel (127.0.0.1:64002)'),
          makeMsg(
            'success',
            `Returned ${mysqlResult.stats.rowCount} rows (18 cols) in ${mysqlResult.stats.elapsedMs} ms · BIGINT/DECIMAL preserved as string`,
          ),
        ],
      },
      {
        id: chTabId,
        kind: 'query',
        mode: 'sql',
        title: 'sales_gmv_agg.sql',
        connectionId: 'ch-analytics',
        database: 'analytics',
        sql: chSql,
        scriptPath: '/demo-scripts/clickhouse/sales_gmv_agg.sql',
        savedSql: chSql,
        dirty: false,
        limit: 200,
        lastExecutedSnapshot: Object.freeze({
          sql: chSql,
          connectionId: 'ch-analytics',
          database: 'analytics',
          limit: 200,
        }),
        browseState: null,
        resultMaximized: false,
        isRunning: false,
        runningQueryId: null,
        runningElapsedMs: 0,
        execTimeMs: chResult.stats.elapsedMs,
        activeSubTab: 'grid',
        resultViewMode: 'grid',
        recordRowIdx: 0,
        frozenCols: [],
        gridFilter: '',
        sortCol: null,
        sortDir: 'asc',
        selectedCell: null,
        inspectorOpen: false,
        cursorLine: 3,
        cursorCol: 3,
        quickSchemaTable: 'dwd_sales_daily_ch',
        messages: [
          makeMsg('info', 'Connected to ClickHouse · Analytics (HTTP 8123 / JSONCompactEachRowWithNamesAndTypes)'),
          makeMsg(
            'success',
            `Read 1.24M rows (48.2 MB) · Returned ${chResult.stats.rowCount} rows in ${chResult.stats.elapsedMs} ms`,
          ),
        ],
      },
      {
        id: schemaTabId,
        kind: 'schema',
        title: 'dwd_sales_daily_ch',
        connectionId: 'ch-analytics',
        database: 'analytics',
        tableName: 'dwd_sales_daily_ch',
        activeSubTab: 'columns',
      },
    ];

    activeTabId.value = mysqlTabId;
    syncActiveShallowRefs();

    void loadQuickSchema('mysql-analytics', 'app_core', 'pipeline_jobs');
    void loadQuickSchema('ch-analytics', 'analytics', 'dwd_sales_daily_ch');
  }

  async function loadQuickSchema(connectionId: string, database: string, table: string) {
    const key = `${connectionId}::${database}::${table}`;
    try {
      let schema = schemaStore.get(key);
      if (!schema) {
        schema = Object.freeze(await apiGetTableSchema(connectionId, database, table));
        setBoundedSchema(key, schema);
      }
      const tab = activeQueryTab.value;
      if (tab && tab.connectionId === connectionId && tab.quickSchemaTable === table) {
        activeQuickSchema.value = schema;
      }
    } catch {
      // Non-blocking best-effort quick schema load
    }
  }

  async function loadTableSchemaForTab(tab: SchemaTab, force = false) {
    const key = `${tab.connectionId}::${tab.database}::${tab.tableName}`;
    schemaError.value = null;
    if (!force) {
      const cached = schemaStore.get(key);
      if (cached) {
        if (activeTabId.value === tab.id) activeSchema.value = cached;
        return;
      }
    }
    schemaLoading.value = true;
    try {
      const fetched = Object.freeze(
        await apiGetTableSchema(tab.connectionId, tab.database, tab.tableName),
      );
      setBoundedSchema(key, fetched);
      if (activeTabId.value === tab.id) {
        activeSchema.value = fetched;
      }
    } catch (err) {
      if (activeTabId.value === tab.id) {
        activeSchema.value = null;
        schemaError.value = formatErr(err);
      }
      useUiStore().addToast(`加载表结构失败: ${formatErr(err)}`, 'error', 3600);
    } finally {
      schemaLoading.value = false;
    }
  }

  function createQueryTab(opts?: {
    connectionId?: string;
    database?: string;
    title?: string;
    sql?: string;
    scriptPath?: string | null;
    autoRun?: boolean;
  }): QueryTab {
    const connStore = useConnectionsStore();
    const baseConnId =
      opts?.connectionId ??
      activeTab.value?.connectionId ??
      connStore.connections[0]?.id ??
      '';
    const conn = baseConnId ? connStore.getById(baseConnId) : undefined;
    const db =
      opts?.database ??
      conn?.defaultDatabase ??
      (baseConnId ? connStore.databasesByConn[baseConnId]?.[0]?.name : undefined) ??
      (conn?.engine === 'duckdb' ? 'main' : '');

    const id = `tab-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    const sql = opts?.sql ?? `-- ${conn?.name ?? '未绑定连接'}\nSELECT 1 AS status;\n`;
    const tab: QueryTab = {
      id,
      kind: 'query',
      mode: 'sql',
      title: opts?.title ?? `查询 ${tabs.value.filter((t) => t.kind === 'query').length + 1}`,
      connectionId: baseConnId,
      database: db,
      sql,
      scriptPath: opts?.scriptPath ?? null,
      savedSql: opts?.scriptPath ? sql : null,
      dirty: false,
      limit: 200,
      lastExecutedSnapshot: null,
      browseState: null,
      resultMaximized: false,
      isRunning: false,
      runningQueryId: null,
      runningElapsedMs: 0,
      execTimeMs: null,
      activeSubTab: 'grid',
      resultViewMode: 'grid',
      recordRowIdx: 0,
      frozenCols: [],
      gridFilter: '',
      sortCol: null,
      sortDir: 'asc',
      selectedCell: null,
      inspectorOpen: false,
      cursorLine: 1,
      cursorCol: 1,
      quickSchemaTable: null,
      messages: [makeMsg('info', `Ready · ${conn?.name ?? '请选择连接'}${db ? ` / ${db}` : ''}`)],
    };

    tabs.value.push(tab);
    activeTabId.value = id;
    syncActiveShallowRefs();

    if (baseConnId) {
      void connStore.ensureDatabasesLoaded(baseConnId);
      void connStore.ensureSchemaSnapshot(baseConnId);
    }

    if (opts?.autoRun) {
      void executeQuery(tab.id, tab.sql);
    }
    return tab;
  }

  function openQuickPreview(connectionId: string, database: string, table: string) {
    const existing = tabs.value.find(
      (t): t is QueryTab =>
        t.kind === 'query' &&
        t.mode === 'tableBrowse' &&
        t.connectionId === connectionId &&
        t.browseState?.database === database &&
        t.browseState?.table === table,
    );
    if (existing) {
      selectTab(existing.id);
      return;
    }

    const conn = useConnectionsStore().getById(connectionId);
    const initialSql =
      conn?.engine === 'duckdb'
        ? `SELECT *\nFROM "${database.replace(/"/g, '""')}"."${table.replace(/"/g, '""')}"`
        : `SELECT *\nFROM \`${database}\`.\`${table}\``;
    const tab = createQueryTab({
      connectionId,
      database,
      title: table,
      sql: initialSql,
      autoRun: false,
    });
    tab.mode = 'tableBrowse';
    tab.browseState = {
      database,
      table,
      page: 1,
      pageSize: 200,
      hasNextPage: false,
      sortColumn: null,
      sortDir: null,
      rowCountText: null,
      rowCountExact: false,
      countingRows: false,
    };
    tab.quickSchemaTable = table;
    void loadQuickSchema(connectionId, database, table);
    void browseTableData(tab.id);
  }

  function openSchemaTab(connectionId: string, database: string, tableName: string) {
    const existing = tabs.value.find(
      (t) =>
        t.kind === 'schema' &&
        t.connectionId === connectionId &&
        t.database === database &&
        t.tableName === tableName,
    );
    if (existing) {
      selectTab(existing.id);
      return;
    }
    const id = `schema-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`;
    const tab: SchemaTab = {
      id,
      kind: 'schema',
      title: tableName,
      connectionId,
      database,
      tableName,
      activeSubTab: 'columns',
    };
    tabs.value.push(tab);
    activeTabId.value = id;
    syncActiveShallowRefs();
    void loadTableSchemaForTab(tab);
  }

  async function openScriptTab(node: ScriptNode) {
    if (node.kind !== 'file') return;
    const existing = tabs.value.find((t) => t.kind === 'query' && t.scriptPath === node.path);
    if (existing) {
      selectTab(existing.id);
      return;
    }
    const scriptsStore = useScriptsStore();
    const content = await scriptsStore.readScript(node.path);
    createQueryTab({
      connectionId: node.binding?.connectionId,
      database: node.binding?.database ?? undefined,
      title: node.name,
      sql: content,
      scriptPath: node.path,
    });
  }

  function closeTab(id: string) {
    const idx = tabs.value.findIndex((t) => t.id === id);
    if (idx < 0) return;

    const closing = tabs.value[idx]!;
    if (closing.kind === 'query' && closing.isRunning && closing.runningQueryId) {
      void apiCancelQuery(closing.runningQueryId);
      clearRunningTimer(id);
    }

    // Release immutable result & explain memory immediately
    resultStore.delete(id);
    explainStore.delete(id);

    tabs.value.splice(idx, 1);
    if (tabs.value.length === 0) {
      activeTabId.value = '';
      syncActiveShallowRefs();
      return;
    }
    if (activeTabId.value === id) {
      const next = tabs.value[Math.max(0, idx - 1)]!;
      activeTabId.value = next.id;
      syncActiveShallowRefs();
    }
  }

  function closeActiveTab() {
    if (activeTabId.value) {
      closeTab(activeTabId.value);
    }
  }

  function clearRunningTimer(tabId: string) {
    const timer = runningTimers.get(tabId);
    if (timer !== undefined) {
      window.clearInterval(timer);
      runningTimers.delete(tabId);
    }
  }

  function updateTabSql(tabId: string, sql: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    tab.sql = sql;
    tab.dirty = tab.savedSql !== null ? sql !== tab.savedSql : false;
  }

  function updateTabConnection(tabId: string, connectionId: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    const connStore = useConnectionsStore();
    const conn = connStore.getById(connectionId);
    tab.connectionId = connectionId;
    tab.database = conn?.defaultDatabase ?? connStore.databasesByConn[connectionId]?.[0]?.name ?? '';
    void connStore.ensureDatabasesLoaded(connectionId);
    void connStore.ensureSchemaSnapshot(connectionId);
    if (tab.scriptPath) {
      void useScriptsStore().bindConnection(tab.scriptPath, connectionId, tab.database || null);
    }
  }

  function updateTabDatabase(tabId: string, database: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    tab.database = database;
    if (tab.scriptPath) {
      void useScriptsStore().bindConnection(tab.scriptPath, tab.connectionId, database || null);
    }
  }

  function syncRenamedScript(oldPath: string, newPath: string) {
    const normOld = oldPath.replace(/\/+$/, '');
    const prefix = `${normOld}/`;
    for (const tab of tabs.value) {
      if (tab.kind !== 'query' || !tab.scriptPath) continue;
      if (tab.scriptPath === normOld) {
        tab.scriptPath = newPath;
        tab.title = newPath.split('/').pop() ?? tab.title;
      } else if (tab.scriptPath.startsWith(prefix)) {
        tab.scriptPath = `${newPath.replace(/\/+$/, '')}/${tab.scriptPath.slice(prefix.length)}`;
      }
    }
  }

  function detachDeletedScript(path: string) {
    const norm = path.replace(/\/+$/, '');
    const prefix = `${norm}/`;
    for (const tab of tabs.value) {
      if (tab.kind !== 'query' || !tab.scriptPath) continue;
      if (tab.scriptPath === norm || tab.scriptPath.startsWith(prefix)) {
        tab.scriptPath = null;
        tab.savedSql = null;
        tab.dirty = true;
      }
    }
  }

  function setTabLimit(tabId: string, limit: LimitOption, rerun = false) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    tab.limit = limit;
    if (rerun) {
      void rerunSnapshotWithLimit(tabId, limit);
    }
  }

  async function rerunSnapshotWithLimit(tabId: string, newLimit: LimitOption) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    tab.limit = newLimit;
    if (tab.lastExecutedSnapshot) {
      const snap = tab.lastExecutedSnapshot;
      await executeQuery(tabId, snap.sql, {
        connectionId: snap.connectionId,
        database: snap.database,
        limit: newLimit,
        fromSnapshot: true,
      });
      return;
    }
    if (tab.sql.trim()) {
      await executeQuery(tabId, tab.sql, { limit: newLimit });
    }
  }

  async function refreshResult(tabId: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;

    if (tab.isRunning) {
      await cancelActiveQuery();
      return;
    }

    if (tab.mode === 'tableBrowse' && tab.browseState) {
      await browseTableData(tabId);
      return;
    }

    if (tab.lastExecutedSnapshot) {
      const snap = tab.lastExecutedSnapshot;
      await executeQuery(tabId, snap.sql, {
        connectionId: snap.connectionId,
        database: snap.database,
        limit: snap.limit,
        fromSnapshot: true,
      });
      return;
    }

    useUiStore().addToast('尚无已执行的结果快照', 'info', 1600);
  }

  async function browseTableData(
    tabId: string,
    patch?: {
      page?: number;
      pageSize?: PageSizeOption;
      sortColumn?: string | null;
      sortDir?: SortDirection | null;
    },
  ) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query' || !tab.browseState) return;
    if (tab.isRunning) return;

    const uiStore = useUiStore();
    const bs = tab.browseState;
    const nextPage = Math.max(1, patch?.page ?? bs.page);
    const nextPageSize = patch?.pageSize ?? bs.pageSize;
    const nextSortCol = patch && 'sortColumn' in patch ? (patch.sortColumn ?? null) : bs.sortColumn;
    const nextSortDir =
      patch && 'sortDir' in patch
        ? (patch.sortDir ?? null)
        : nextSortCol
          ? (bs.sortDir ?? 'asc')
          : null;

    const queryId = makeQueryId();
    const startedAt = performance.now();
    tab.isRunning = true;
    tab.runningQueryId = queryId;
    tab.runningElapsedMs = 0;

    const timer = window.setInterval(() => {
      tab.runningElapsedMs = Math.round(performance.now() - startedAt);
    }, 60);
    runningTimers.set(tabId, timer);

    try {
      const res = await apiBrowseTableData({
        queryId,
        connectionId: tab.connectionId,
        database: bs.database,
        table: bs.table,
        page: nextPage,
        pageSize: nextPageSize,
        sortColumn: nextSortCol,
        sortDir: nextSortDir,
      });
      const frozen = freezeQueryResult(res.result);
      const prevRes = resultStore.get(tabId);
      const schemaChanged =
        !prevRes ||
        prevRes.columns.length !== frozen.columns.length ||
        prevRes.columns.some((c, i) => c.name !== frozen.columns[i]?.name);
      resultStore.set(tabId, frozen);
      bs.page = res.page;
      bs.pageSize = (res.pageSize === 100 || res.pageSize === 500 ? res.pageSize : 200);
      bs.hasNextPage = res.hasNextPage;
      bs.sortColumn = res.sortColumn;
      bs.sortDir = res.sortDir;
      tab.sql = frozen.executedSql;
      tab.execTimeMs = frozen.stats.elapsedMs;
      tab.selectedCell = null;
      tab.inspectorOpen = false;
      tab.sortCol = null;
      tab.recordRowIdx = 0;
      if (schemaChanged) {
        tab.frozenCols = [];
      }
      tab.lastExecutedSnapshot = Object.freeze({
        sql: frozen.executedSql,
        connectionId: tab.connectionId,
        database: bs.database,
        limit: null,
      });

      const sortNote = bs.sortColumn ? ` · ORDER BY ${bs.sortColumn} ${(bs.sortDir ?? 'asc').toUpperCase()}` : '';
      tab.messages.unshift(
        makeMsg(
          'success',
          `[浏览] ${bs.database}.${bs.table} 第 ${bs.page} 页${sortNote} · ${frozen.stats.rowCount} 行 (${frozen.stats.elapsedMs} ms)`,
        ),
      );
      if (tab.messages.length > 80) tab.messages.length = 80;

      if (activeTabId.value === tabId) {
        activeResult.value = frozen;
      }
      tab.activeSubTab = 'grid';
    } catch (err) {
      const appErr = err as AppError;
      if (appErr?.code === 'cancelled') {
        tab.messages.unshift(makeMsg('warn', '分页查询已中止 · 已发送 KILL QUERY'));
        uiStore.addToast('查询已中止 (Esc)', 'warn', 1800);
      } else {
        const msg = formatErr(err);
        tab.messages.unshift(makeMsg('error', `浏览表数据失败: ${msg}`));
        tab.activeSubTab = 'messages';
        uiStore.addToast(`浏览失败: ${msg}`, 'error', 4200);
      }
    } finally {
      clearRunningTimer(tabId);
      tab.isRunning = false;
      tab.runningQueryId = null;
      tab.runningElapsedMs = 0;
    }
  }

  async function estimateBrowseRows(tabId: string, exact: boolean) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query' || !tab.browseState) return;
    const bs = tab.browseState;
    if (bs.countingRows) return;
    bs.countingRows = true;
    const uiStore = useUiStore();
    try {
      const res = await apiEstimateTableRows({
        connectionId: tab.connectionId,
        database: bs.database,
        table: bs.table,
        exact,
      });
      bs.rowCountText = res.count;
      bs.rowCountExact = res.exact;
    } catch (err) {
      uiStore.addToast(`统计行数失败: ${formatErr(err)}`, 'error', 3200);
    } finally {
      bs.countingRows = false;
    }
  }

  function convertBrowseTabToSql(tabId: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    const existingRes = resultStore.get(tabId);
    tab.mode = 'sql';
    tab.browseState = null;
    tab.resultMaximized = false;
    if (existingRes && tab.sql.trim()) {
      tab.lastExecutedSnapshot = Object.freeze({
        sql: tab.sql.trim(),
        connectionId: tab.connectionId,
        database: tab.database,
        limit: tab.limit,
      });
    }
    useUiStore().addToast('已转为自由 SQL 编辑模式', 'info', 1500);
  }

  function toggleResultMaximized(tabId: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    tab.resultMaximized = !tab.resultMaximized;
  }

  async function executeQuery(
    tabId: string,
    statementSql: string,
    override?: {
      connectionId?: string;
      database?: string;
      limit?: LimitOption;
      fromSnapshot?: boolean;
    },
  ) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;

    const targetConnId = override?.connectionId ?? tab.connectionId;
    const targetDb = override?.database ?? tab.database;
    const targetLimit = override && 'limit' in override ? (override.limit ?? null) : tab.limit;

    const uiStore = useUiStore();
    if (!targetConnId) {
      uiStore.addToast('请先选择或创建一个数据库连接', 'warn');
      uiStore.openNewConnectionModal();
      return;
    }

    const trimmed = statementSql.trim();
    if (!trimmed) {
      uiStore.addToast('没有可执行的 SQL 语句', 'warn');
      return;
    }

    // Running explicit SQL switches a tableBrowse tab back into free SQL mode
    if (!override?.fromSnapshot && tab.mode === 'tableBrowse') {
      tab.mode = 'sql';
      tab.browseState = null;
    }

    const connStore = useConnectionsStore();
    const conn = connStore.getById(targetConnId);

    const runNow = async () => {
      if (tab.isRunning) return;
      const queryId = makeQueryId();
      const startedAt = performance.now();
      tab.isRunning = true;
      tab.runningQueryId = queryId;
      tab.runningElapsedMs = 0;

      const timer = window.setInterval(() => {
        tab.runningElapsedMs = Math.round(performance.now() - startedAt);
      }, 60);
      runningTimers.set(tabId, timer);

      try {
        const res = await apiExecuteQuery({
          queryId,
          connectionId: targetConnId,
          database: targetDb || null,
          sql: trimmed,
          limit: targetLimit,
        });
        const frozen = freezeQueryResult(res);
        const prevRes = resultStore.get(tabId);
        const schemaChanged =
          !prevRes ||
          prevRes.columns.length !== frozen.columns.length ||
          prevRes.columns.some((c, i) => c.name !== frozen.columns[i]?.name);
        resultStore.set(tabId, frozen);
        tab.lastExecutedSnapshot = Object.freeze({
          sql: trimmed,
          connectionId: targetConnId,
          database: targetDb,
          limit: targetLimit,
        });
        tab.execTimeMs = frozen.stats.elapsedMs;
        tab.selectedCell = null;
        tab.inspectorOpen = false;
        tab.sortCol = null;
        tab.recordRowIdx = 0;
        if (schemaChanged) {
          tab.frozenCols = [];
        }

        const statsParts: string[] = [];
        if (frozen.kind === 'affected') {
          statsParts.push(
            `Query OK · ${frozen.stats.affectedRows ?? 0} rows affected in ${frozen.stats.elapsedMs} ms`,
          );
        } else {
          if (frozen.stats.rowsRead !== null) {
            statsParts.push(`Read ${formatCompactCount(frozen.stats.rowsRead)} rows`);
          }
          if (frozen.stats.bytesRead !== null) {
            statsParts.push(formatBytes(frozen.stats.bytesRead));
          }
          statsParts.push(`Returned ${frozen.stats.rowCount} rows in ${frozen.stats.elapsedMs} ms`);
          if (frozen.stats.truncated && frozen.stats.appliedLimit !== null) {
            statsParts.push(`(已安全截断至 ${frozen.stats.appliedLimit} 行)`);
          } else if (frozen.stats.truncated) {
            statsParts.push('(已触发安全内存熔断截断)');
          }
        }
        tab.messages.unshift(makeMsg('success', statsParts.join(' · ')));
        if (tab.messages.length > 80) tab.messages.length = 80;

        if (activeTabId.value === tabId) {
          activeResult.value = frozen;
        }
        tab.activeSubTab = 'grid';
        uiStore.addToast(
          frozen.kind === 'affected'
            ? `执行成功 · 影响 ${frozen.stats.affectedRows ?? 0} 行 (${frozen.stats.elapsedMs} ms)`
            : `查询完成 · ${frozen.stats.rowCount} 行 (${frozen.stats.elapsedMs} ms)`,
          'success',
          1900,
        );
      } catch (err) {
        const appErr = err as AppError;
        if (appErr?.code === 'cancelled') {
          tab.messages.unshift(makeMsg('warn', '查询已中止 · 已发送 KILL QUERY 释放服务端负载'));
          uiStore.addToast('查询已中止 (Esc)', 'warn', 1800);
        } else if (appErr?.code === 'readOnlyBlocked') {
          const msg = appErr.message || READ_ONLY_BLOCKED_MSG;
          tab.messages.unshift(makeMsg('warn', `已拦截：${msg}`));
          uiStore.addToast(msg, 'warn', 3600);
        } else {
          const msg = formatErr(err);
          tab.messages.unshift(makeMsg('error', `执行失败: ${msg}`));
          tab.activeSubTab = 'messages';
          uiStore.addToast(`执行失败: ${msg}`, 'error', 4200);
        }
      } finally {
        clearRunningTimer(tabId);
        tab.isRunning = false;
        tab.runningQueryId = null;
        tab.runningElapsedMs = 0;
      }
    };

    // 1. Read-Only connection guard (instant frontend check; Rust enforces authoritatively)
    if (conn?.readOnlyGuard) {
      const check = checkReadOnlySql(trimmed);
      if (!check.allowed) {
        const msg = check.reason ?? READ_ONLY_BLOCKED_MSG;
        tab.messages.unshift(makeMsg('warn', `只读保护已拦截：${msg}`));
        uiStore.addToast(msg, 'warn', 3600);
        return;
      }
    }

    // 2. Smart risk confirmation shield for non-read-only connections
    if (conn && !conn.readOnlyGuard) {
      const risk = analyzeSqlRisk(trimmed, conn.env);
      if (risk) {
        const expectedTargets = Array.from(
          new Set(
            [risk.targetTable, targetDb]
              .map((s) => (s ?? '').trim())
              .filter((s) => s.length > 0),
          ),
        );
        uiStore.requestConfirm({
          title: risk.title,
          message: risk.reasons.join('；'),
          detail: trimmed,
          confirmLabel: risk.requireTypedConfirm ? '确认强行执行' : '确认执行',
          danger: risk.level !== 'medium',
          riskMeta: {
            level: risk.level,
            connectionName: conn.name,
            engine: conn.engine,
            env: conn.env,
            database: targetDb,
            reasons: risk.reasons,
            requireTypedConfirm: risk.requireTypedConfirm,
            expectedTargets,
          },
          onConfirm: () => {
            void runNow();
          },
        });
        return;
      }
    }

    await runNow();
  }

  async function explainQuery(tabId: string, sqlOverride?: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;
    if (tab.isRunning) return;
    const rawSql = (sqlOverride ?? tab.sql).trim();
    if (!rawSql) {
      useUiStore().addToast('请先输入需要分析的 SELECT / WITH 语句', 'info', 2000);
      return;
    }

    const queryId = makeQueryId();
    tab.isRunning = true;
    tab.runningQueryId = queryId;
    tab.runningElapsedMs = 0;
    tab.activeSubTab = 'explain';

    clearRunningTimer(tabId);
    const started = performance.now();
    runningTimers.set(
      tabId,
      window.setInterval(() => {
        tab.runningElapsedMs = Math.floor(performance.now() - started);
      }, 80),
    );

    try {
      const plan = await apiExplainQuery({
        queryId,
        connectionId: tab.connectionId,
        database: tab.database || null,
        sql: rawSql,
      });
      const frozen = Object.freeze(plan);
      explainStore.set(tabId, frozen);
      if (activeTabId.value === tabId) {
        activeExplain.value = frozen;
      }
      tab.messages.unshift(
        makeMsg(
          'success',
          `EXPLAIN 执行计划完成 · ${plan.elapsedMs} ms · 风险项 ${plan.warnings.length} · 命中优化 ${plan.positives.length}`,
        ),
      );
    } catch (err) {
      const code = (err as Partial<AppError> | null)?.code;
      const msg = formatErr(err);
      if (code === 'cancelled') {
        tab.messages.unshift(makeMsg('warn', 'EXPLAIN 分析已中止'));
      } else {
        tab.messages.unshift(makeMsg('error', `EXPLAIN 失败：${msg}`));
        useUiStore().addToast(msg, 'error', 3600);
      }
    } finally {
      clearRunningTimer(tabId);
      tab.isRunning = false;
      tab.runningQueryId = null;
    }
  }

  async function openFullColumnSelect(connectionId: string, database: string, table: string) {
    const connStore = useConnectionsStore();
    const uiStore = useUiStore();
    const engine = connStore.getById(connectionId)?.engine ?? 'mysql';
    let columnNames: string[] = [];

    // 1. Prefer in-memory schemaStore cache
    const cacheKey = `${connectionId}::${database}::${table}`;
    const cachedFull = schemaStore.get(cacheKey);
    if (cachedFull?.columns.length) {
      columnNames = cachedFull.columns.map((c) => c.name);
    }

    // 2. Next try local SQLite schema cache snapshot (0ms disk read, zero network)
    if (columnNames.length === 0) {
      try {
        const snap = await apiGetSchemaCacheSnapshot(connectionId);
        const dbSnap = snap?.databases.find((d) => d.name === database);
        const tbSnap = dbSnap?.tables.find((t) => t.name === table);
        if (tbSnap?.columns.length) {
          columnNames = tbSnap.columns.map((c) => c.name);
        }
      } catch {
        // ignore and fallback to live schema
      }
    }

    // 3. Fallback to live table schema fetch
    if (columnNames.length === 0) {
      try {
        const liveSchema = await apiGetTableSchema(connectionId, database, table);
        setBoundedSchema(cacheKey, liveSchema);
        columnNames = liveSchema.columns.map((c) => c.name);
      } catch (err) {
        uiStore.addToast(`读取表字段失败：${formatErr(err)}`, 'error', 3000);
      }
    }

    const sql = buildFullColumnSelectSql(engine, database, table, columnNames, 200);
    createQueryTab({
      connectionId,
      database,
      title: `SELECT ${table}`,
      sql,
    });
    const newTab = activeQueryTab.value;
    if (newTab) {
      newTab.quickSchemaTable = table;
      void loadQuickSchema(connectionId, database, table);
    }
    if (columnNames.length > 0) {
      uiStore.addToast(`已生成 ${columnNames.length} 个显式字段 SELECT`, 'success', 1800);
    }
  }

  function buildDraftSnapshot(): { tabs: WorkspaceDraftTab[]; updatedAt: number } {
    // STRICT PRIVACY: Only SQL tab metadata & editor draft text — NEVER results, explain, or passwords.
    const sqlTabs = tabs.value.filter(
      (t): t is QueryTab => t.kind === 'query' && t.mode === 'sql',
    );
    return {
      tabs: sqlTabs.map((t) => ({
        id: t.id,
        title: t.title,
        connectionId: t.connectionId,
        database: t.database,
        sql: t.sql,
        limit: t.limit,
        scriptPath: t.scriptPath,
        isActive: t.id === activeTabId.value,
      })),
      updatedAt: Date.now(),
    };
  }

  async function flushWorkspaceDrafts() {
    if (draftSaveTimer !== undefined) {
      window.clearTimeout(draftSaveTimer);
      draftSaveTimer = undefined;
    }
    if (!draftsHydrated || !isTauriRuntime()) return;
    try {
      await apiSaveWorkspaceDrafts(buildDraftSnapshot());
    } catch {
      // Best-effort silent persistence in AppData SQLite
    }
  }

  function scheduleDraftSave() {
    if (!draftsHydrated || !isTauriRuntime()) return;
    if (draftSaveTimer !== undefined) {
      window.clearTimeout(draftSaveTimer);
    }
    draftSaveTimer = window.setTimeout(() => {
      draftSaveTimer = undefined;
      void apiSaveWorkspaceDrafts(buildDraftSnapshot()).catch(() => undefined);
    }, 1500);
  }

  // Watch ONLY SQL tab metadata & draft text (never resultStore / activeResult)
  watch(
    () =>
      tabs.value
        .filter((t): t is QueryTab => t.kind === 'query' && t.mode === 'sql')
        .map((t) => `${t.id}\0${t.title}\0${t.connectionId}\0${t.database}\0${t.limit ?? 'none'}\0${t.scriptPath ?? ''}\0${t.id === activeTabId.value}\0${t.sql}`)
        .join('\x01'),
    () => {
      scheduleDraftSave();
    },
  );

  async function restoreDraftsOrWelcome() {
    if (tabs.value.length > 0) {
      draftsHydrated = true;
      return;
    }

    if (isTauriRuntime()) {
      try {
        const snap = await apiLoadWorkspaceDrafts();
        const connStore = useConnectionsStore();
        const fallbackConnId = connStore.connections[0]?.id ?? '';
        if (snap.tabs.length > 0 && fallbackConnId) {
          const restored: QueryTab[] = [];
          let targetActiveId = '';
          for (const d of snap.tabs) {
            const connExists = connStore.connections.some((c) => c.id === d.connectionId);
            const connId = connExists ? d.connectionId : fallbackConnId;
            const db = connExists
              ? d.database
              : (connStore.getById(connId)?.defaultDatabase ?? d.database);
            const validLimit: LimitOption =
              d.limit === 200 || d.limit === 500 || d.limit === 1000 || d.limit === null
                ? d.limit
                : 200;
            restored.push({
              id: d.id,
              kind: 'query',
              mode: 'sql',
              title: d.title,
              connectionId: connId,
              database: db,
              sql: d.sql,
              scriptPath: d.scriptPath,
              savedSql: d.scriptPath ? null : d.sql,
              dirty: false,
              limit: validLimit,
              lastExecutedSnapshot: null,
              browseState: null,
              resultMaximized: false,
              isRunning: false,
              runningQueryId: null,
              runningElapsedMs: 0,
              execTimeMs: null,
              activeSubTab: 'grid',
              resultViewMode: 'grid',
              recordRowIdx: 0,
              frozenCols: [],
              gridFilter: '',
              sortCol: null,
              sortDir: 'asc',
              selectedCell: null,
              inspectorOpen: false,
              cursorLine: 1,
              cursorCol: 1,
              quickSchemaTable: null,
              messages: [makeMsg('info', '已从 AppData 自动恢复上次 SQL 草稿')],
            });
            if (d.isActive) targetActiveId = d.id;
          }
          tabs.value = restored;
          activeTabId.value = targetActiveId || restored[0]!.id;
          syncActiveShallowRefs();
          draftsHydrated = true;
          return;
        }
      } catch {
        // Fallback cleanly to welcome tab
      }
    }

    initWelcomeTabs();
    draftsHydrated = true;
  }

  async function clearLocalHistoryAndDrafts(): Promise<ClearLocalDataResult> {
    if (draftSaveTimer !== undefined) {
      window.clearTimeout(draftSaveTimer);
      draftSaveTimer = undefined;
    }
    const res = await apiClearLocalHistoryAndDrafts();
    useUiStore().addToast(
      `已清空 ${res.clearedHistory} 条历史与 ${res.clearedDrafts} 个 SQL 草稿（连接配置与密钥已保留）`,
      'success',
      2800,
    );
    return res;
  }

  async function cancelActiveQuery(): Promise<boolean> {
    const tab = activeQueryTab.value;
    if (!tab || !tab.isRunning || !tab.runningQueryId) return false;
    await apiCancelQuery(tab.runningQueryId);
    return true;
  }

  async function saveActiveScript() {
    const tab = activeQueryTab.value;
    const uiStore = useUiStore();
    if (!tab) return;
    if (!tab.scriptPath) {
      uiStore.addToast('当前 Tab 未绑定本地 .sql 文件（Phase 3 支持另存为）', 'info');
      return;
    }
    const scriptsStore = useScriptsStore();
    await scriptsStore.saveScript(tab.scriptPath, tab.sql);
    tab.savedSql = tab.sql;
    tab.dirty = false;
    uiStore.addToast(`已保存 ${tab.title}`, 'success', 1600);
  }

  function clearConnectionSchemaCache(connectionId: string) {
    const prefix = `${connectionId}::`;
    for (const key of Array.from(schemaStore.keys())) {
      if (key.startsWith(prefix)) schemaStore.delete(key);
    }
    const tab = activeTab.value;
    if (tab?.connectionId === connectionId) {
      syncActiveShallowRefs();
    }
  }

  return {
    tabs,
    activeTabId,
    activeTab,
    activeQueryTab,
    activeSchemaTab,
    activeResult,
    activeExplain,
    activeSchema,
    activeQuickSchema,
    schemaError,
    schemaLoading,
    initWelcomeTabs,
    restoreDraftsOrWelcome,
    flushWorkspaceDrafts,
    clearLocalHistoryAndDrafts,
    selectTab,
    createQueryTab,
    openQuickPreview,
    openFullColumnSelect,
    openSchemaTab,
    openScriptTab,
    closeTab,
    closeActiveTab,
    updateTabSql,
    updateTabConnection,
    updateTabDatabase,
    syncRenamedScript,
    detachDeletedScript,
    setTabLimit,
    rerunSnapshotWithLimit,
    refreshResult,
    browseTableData,
    estimateBrowseRows,
    convertBrowseTabToSql,
    toggleResultMaximized,
    executeQuery,
    explainQuery,
    cancelActiveQuery,
    saveActiveScript,
    loadTableSchemaForTab,
    loadQuickSchema,
    clearConnectionSchemaCache,
  };
});
