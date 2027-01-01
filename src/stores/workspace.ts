import { defineStore } from 'pinia';
import { computed, ref, shallowRef } from 'vue';
import type { AppError, QueryResult, ScriptNode, TableSchema } from '@/types/ipc';
import type { LimitOption, QueryMessage } from '@/types/query';
import { freezeQueryResult, formatBytes, formatCompactCount } from '@/types/query';
import type { QueryTab, SchemaTab, WorkspaceTab } from '@/types/tab';
import {
  apiCancelQuery,
  apiExecuteQuery,
  apiGetTableSchema,
  isTauriRuntime,
} from '@/api/tauri';
import { createMockQueryResult } from '@/api/mockData';
import { isDestructiveSql } from '@/utils/sqlStatement';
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
  const activeSchema = shallowRef<TableSchema | null>(null);
  const activeQuickSchema = shallowRef<TableSchema | null>(null);
  const schemaError = ref<string | null>(null);
  const schemaLoading = ref(false);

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
      activeSchema.value = null;
      if (tab.quickSchemaTable) {
        const key = `${tab.connectionId}::${tab.database}::${tab.quickSchemaTable}`;
        activeQuickSchema.value = schemaStore.get(key) ?? null;
      } else {
        activeQuickSchema.value = null;
      }
    } else {
      activeResult.value = null;
      const key = `${tab.connectionId}::${tab.database}::${tab.tableName}`;
      activeSchema.value = schemaStore.get(key) ?? null;
      activeQuickSchema.value = null;
    }
  }

  function selectTab(id: string) {
    if (activeTabId.value === id) return;
    activeTabId.value = id;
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
        title: 'pipeline_jobs.sql',
        connectionId: 'mysql-analytics',
        database: 'app_core',
        sql: mysqlSql,
        scriptPath: '/demo-scripts/pipelines/pipeline_jobs.sql',
        savedSql: mysqlSql,
        dirty: false,
        limit: 200,
        isRunning: false,
        runningQueryId: null,
        runningElapsedMs: 0,
        execTimeMs: mysqlResult.stats.elapsedMs,
        activeSubTab: 'grid',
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
        title: 'sales_gmv_agg.sql',
        connectionId: 'ch-analytics',
        database: 'analytics',
        sql: chSql,
        scriptPath: '/demo-scripts/clickhouse/sales_gmv_agg.sql',
        savedSql: chSql,
        dirty: false,
        limit: 200,
        isRunning: false,
        runningQueryId: null,
        runningElapsedMs: 0,
        execTimeMs: chResult.stats.elapsedMs,
        activeSubTab: 'grid',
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
      title: opts?.title ?? `查询 ${tabs.value.filter((t) => t.kind === 'query').length + 1}`,
      connectionId: baseConnId,
      database: db,
      sql,
      scriptPath: opts?.scriptPath ?? null,
      savedSql: opts?.scriptPath ? sql : null,
      dirty: false,
      limit: 200,
      isRunning: false,
      runningQueryId: null,
      runningElapsedMs: 0,
      execTimeMs: null,
      activeSubTab: 'grid',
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
    const conn = useConnectionsStore().getById(connectionId);
    const sql =
      conn?.engine === 'duckdb'
        ? `SELECT *\nFROM "${database.replace(/"/g, '""')}"."${table.replace(/"/g, '""')}"`
        : `SELECT *\nFROM \`${database}\`.\`${table}\``;
    const tab = createQueryTab({
      connectionId,
      database,
      title: table,
      sql,
      autoRun: true,
    });
    tab.quickSchemaTable = table;
    void loadQuickSchema(connectionId, database, table);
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

    // Release immutable result memory immediately
    resultStore.delete(id);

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
      void executeQuery(tabId, tab.sql);
    }
  }

  async function executeQuery(tabId: string, statementSql: string) {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (tab?.kind !== 'query') return;

    const uiStore = useUiStore();
    if (!tab.connectionId) {
      uiStore.addToast('请先选择或创建一个数据库连接', 'warn');
      uiStore.openNewConnectionModal();
      return;
    }

    const trimmed = statementSql.trim();
    if (!trimmed) {
      uiStore.addToast('没有可执行的 SQL 语句', 'warn');
      return;
    }

    const connStore = useConnectionsStore();
    const conn = connStore.getById(tab.connectionId);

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
          connectionId: tab.connectionId,
          database: tab.database || null,
          sql: trimmed,
          limit: tab.limit,
        });
        const frozen = freezeQueryResult(res);
        resultStore.set(tabId, frozen);
        tab.execTimeMs = frozen.stats.elapsedMs;
        tab.selectedCell = null;
        tab.inspectorOpen = false;
        tab.sortCol = null;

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
            statsParts.push(`(已应用安全 LIMIT ${frozen.stats.appliedLimit})`);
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

    if (conn && (conn.env === 'prod' || conn.readOnlyGuard) && isDestructiveSql(trimmed)) {
      uiStore.requestConfirm({
        title: `⚠️ 生产环境操作确认 (${conn.name})`,
        message: '检测到写操作 / DDL 语句，确认要在此受保护实例上执行吗？',
        detail: trimmed.slice(0, 260),
        confirmLabel: '确认执行',
        danger: true,
        onConfirm: () => {
          void runNow();
        },
      });
      return;
    }

    await runNow();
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
    activeSchema,
    activeQuickSchema,
    schemaError,
    schemaLoading,
    initWelcomeTabs,
    selectTab,
    createQueryTab,
    openQuickPreview,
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
    executeQuery,
    cancelActiveQuery,
    saveActiveScript,
    loadTableSchemaForTab,
    loadQuickSchema,
    clearConnectionSchemaCache,
  };
});
