import { invoke } from '@tauri-apps/api/core';
import type {
  AppError,
  BrowseTableRequest,
  ClearLocalDataResult,
  ConnectionConfig,
  ConnectionTestResult,
  DatabaseInfo,
  DistributionMode,
  EstimateTableRowsRequest,
  ExecuteQueryRequest,
  ExplainQueryRequest,
  ExplainResult,
  ExportQueryRequest,
  ExportSummary,
  QueryHistoryEntry,
  QueryResult,
  SaveConnectionRequest,
  SchemaCacheSnapshot,
  ScriptBinding,
  ScriptNode,
  ScriptRoot,
  TableBrowseResult,
  TableInfo,
  TableRowCountResult,
  TableSchema,
  TableStats,
  WorkspaceDraftSnapshot,
  WriteTextExportRequest,
} from '@/types/ipc';
import { READ_ONLY_BLOCKED_MSG, checkReadOnlySql } from '@/utils/sqlSafety';
import {
  MOCK_CONNECTIONS,
  MOCK_DATABASES,
  MOCK_SCRIPT_CONTENTS,
  MOCK_SCRIPT_TREE,
  MOCK_TABLES,
  createMockQueryResult,
  createMockSchemaSnapshot,
  getMockSchema,
} from './mockData';

/** Detect whether we are running inside a Tauri v2 WebView shell. */
export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

// Browser-only mock state (used solely when `!isTauriRuntime()`)
const mockConnections: ConnectionConfig[] = MOCK_CONNECTIONS.map((c) => ({ ...c }));
const mockScriptRoots: ScriptRoot[] = [
  { id: 'mock-root', name: 'demo-scripts', path: '/demo-scripts' },
];
const mockScriptTree: ScriptNode[] = JSON.parse(JSON.stringify(MOCK_SCRIPT_TREE)) as ScriptNode[];
const mockScriptFiles: Record<string, string> = { ...MOCK_SCRIPT_CONTENTS };
const mockHistory: QueryHistoryEntry[] = [];
const pendingMockCancels = new Map<string, () => void>();

/**
 * Inside Tauri runtime, always talk directly to Rust IPC and surface real errors.
 * Outside Tauri (browser `pnpm dev` preview), route to interactive in-memory mocks.
 */
async function callLive<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  browserMock: () => Promise<T> | T,
): Promise<T> {
  if (!isTauriRuntime()) {
    return browserMock();
  }
  return invoke<T>(cmd, args);
}

// ---------------------------------------------------------------------------
// Connections
// ---------------------------------------------------------------------------

export async function apiListConnections(): Promise<ConnectionConfig[]> {
  return callLive('list_connections', undefined, () =>
    mockConnections.map((c) => ({ ...c })),
  );
}

export async function apiSaveConnection(req: SaveConnectionRequest): Promise<ConnectionConfig> {
  return callLive('save_connection', { req }, () => {
    const existingIdx = req.id ? mockConnections.findIndex((c) => c.id === req.id) : -1;
    const saved: ConnectionConfig = {
      id: existingIdx >= 0 ? mockConnections[existingIdx]!.id : `conn-${Date.now()}`,
      name: req.name,
      engine: req.engine,
      env: req.env,
      color: req.color,
      host: req.host,
      port: req.port,
      username: req.username,
      defaultDatabase: req.defaultDatabase,
      useTls: req.useTls,
      hasPassword: Boolean(req.password) || (existingIdx >= 0 ? mockConnections[existingIdx]!.hasPassword : false),
      ssh: req.ssh,
      readOnlyGuard: req.readOnlyGuard,
      sortOrder: req.sortOrder ?? mockConnections.length + 1,
    };
    if (existingIdx >= 0) {
      mockConnections[existingIdx] = saved;
    } else {
      mockConnections.push(saved);
    }
    return { ...saved };
  });
}

export async function apiDeleteConnection(connectionId: string): Promise<void> {
  return callLive('delete_connection', { connectionId }, () => {
    const idx = mockConnections.findIndex((c) => c.id === connectionId);
    if (idx >= 0) mockConnections.splice(idx, 1);
  });
}

export async function apiTestConnection(req: SaveConnectionRequest): Promise<ConnectionTestResult> {
  return callLive('test_connection', { req }, async () => {
    await new Promise((r) => setTimeout(r, 260));
    const version =
      req.engine === 'clickhouse'
        ? 'ClickHouse 24.3.2 (HTTP 8123)'
        : req.engine === 'duckdb'
          ? 'DuckDB 1.2 (Embedded)'
          : 'MySQL 8.0.36';
    const target = req.engine === 'duckdb' ? req.host || ':memory:' : `${req.host}:${req.port}`;
    return {
      ok: true,
      latencyMs: 14 + Math.floor(Math.random() * 24),
      serverVersion: version,
      message: `Mock 连通性验证成功 · ${target}`,
    };
  });
}

export async function apiDisconnectConnection(connectionId: string): Promise<void> {
  return callLive('disconnect_connection', { connectionId }, () => undefined);
}

export async function apiDisconnectAllConnections(): Promise<void> {
  return callLive('disconnect_all_connections', undefined, () => undefined);
}

export async function apiResetSshHostKey(host: string, port: number): Promise<void> {
  return callLive('reset_ssh_host_key', { host, port }, () => undefined);
}

// ---------------------------------------------------------------------------
// Metadata & Schema Cache (0ms SQLite snapshot + background refresh)
// ---------------------------------------------------------------------------

export async function apiListDatabases(
  connectionId: string,
  forceRefresh = false,
): Promise<DatabaseInfo[]> {
  return callLive('list_databases', { connectionId, forceRefresh }, () => {
    return MOCK_DATABASES[connectionId] ?? [{ name: 'default', charset: null, tableCount: 0 }];
  });
}

export async function apiListTables(
  connectionId: string,
  database: string,
  forceRefresh = false,
): Promise<TableInfo[]> {
  return callLive('list_tables', { connectionId, database, forceRefresh }, () => {
    return MOCK_TABLES[`${connectionId}::${database}`] ?? [];
  });
}

export async function apiGetTableSchema(
  connectionId: string,
  database: string,
  table: string,
): Promise<TableSchema> {
  return callLive('get_table_schema', { connectionId, database, table }, () =>
    getMockSchema(database, table),
  );
}

export async function apiGetSchemaCacheSnapshot(
  connectionId: string,
): Promise<SchemaCacheSnapshot | null> {
  return callLive('get_schema_cache_snapshot', { connectionId }, () =>
    createMockSchemaSnapshot(connectionId),
  );
}

export async function apiRefreshSchemaCache(
  connectionId: string,
  database?: string | null,
): Promise<void> {
  return callLive('refresh_schema_cache', { connectionId, database: database ?? null }, () => undefined);
}

// ---------------------------------------------------------------------------
// Query Execution & Cancellation
// ---------------------------------------------------------------------------

export async function apiExecuteQuery(req: ExecuteQueryRequest): Promise<QueryResult> {
  return callLive('execute_query', { req }, () => {
    const conn = mockConnections.find((c) => c.id === req.connectionId);
    if (conn?.readOnlyGuard && !checkReadOnlySql(req.sql).allowed) {
      const err: AppError = {
        code: 'readOnlyBlocked',
        message: READ_ONLY_BLOCKED_MSG,
        detail: null,
      };
      return Promise.reject(err);
    }

    const isSlow = /--\s*slow/i.test(req.sql);
    const delayMs = isSlow ? 6000 : 180 + Math.floor(Math.random() * 140);

    return new Promise<QueryResult>((resolve, reject) => {
      const timer = setTimeout(() => {
        pendingMockCancels.delete(req.queryId);
        const res = createMockQueryResult(req.connectionId, req.queryId, req.limit, req.sql);
        mockHistory.unshift({
          id: req.queryId,
          connectionId: req.connectionId,
          database: req.database,
          sql: req.sql,
          elapsedMs: res.stats.elapsedMs,
          rowCount: res.stats.rowCount,
          status: 'ok',
          errorMessage: null,
          executedAt: Date.now(),
        });
        resolve(res);
      }, delayMs);

      pendingMockCancels.set(req.queryId, () => {
        clearTimeout(timer);
        pendingMockCancels.delete(req.queryId);
        mockHistory.unshift({
          id: req.queryId,
          connectionId: req.connectionId,
          database: req.database,
          sql: req.sql,
          elapsedMs: 0,
          rowCount: null,
          status: 'cancelled',
          errorMessage: '查询已中止 (KILL QUERY)',
          executedAt: Date.now(),
        });
        const err: AppError = {
          code: 'cancelled',
          message: '查询已中止 (KILL QUERY)',
          detail: null,
        };
        reject(err);
      });
    });
  });
}

export async function apiBrowseTableData(req: BrowseTableRequest): Promise<TableBrowseResult> {
  return callLive('browse_table_data', { req }, () => {
    const delayMs = 110 + Math.floor(Math.random() * 90);
    return new Promise<TableBrowseResult>((resolve, reject) => {
      const timer = setTimeout(() => {
        pendingMockCancels.delete(req.queryId);
        const orderClause = req.sortColumn
          ? ` ORDER BY \`${req.sortColumn}\` ${(req.sortDir ?? 'asc').toUpperCase()}`
          : '';
        const offset = Math.max(0, req.page - 1) * req.pageSize;
        const sql = `SELECT * FROM \`${req.database}\`.\`${req.table}\`${orderClause} LIMIT ${req.pageSize + 1} OFFSET ${offset}`;
        const raw = createMockQueryResult(req.connectionId, req.queryId, req.pageSize, sql);
        const hasNextPage = raw.rows.length >= req.pageSize && req.page < 3;
        resolve({
          result: {
            ...raw,
            stats: {
              ...raw.stats,
              appliedLimit: null,
              truncated: false,
            },
          },
          page: req.page,
          pageSize: req.pageSize,
          hasNextPage,
          sortColumn: req.sortColumn,
          sortDir: req.sortDir,
        });
      }, delayMs);

      pendingMockCancels.set(req.queryId, () => {
        clearTimeout(timer);
        pendingMockCancels.delete(req.queryId);
        const err: AppError = {
          code: 'cancelled',
          message: '查询已中止 (KILL QUERY)',
          detail: null,
        };
        reject(err);
      });
    });
  });
}

export async function apiEstimateTableRows(
  req: EstimateTableRowsRequest,
): Promise<TableRowCountResult> {
  return callLive('estimate_table_rows', { req }, async () => {
    await new Promise((r) => setTimeout(r, req.exact ? 220 : 60));
    return {
      count: req.exact ? '14820' : '14800',
      exact: req.exact,
      elapsedMs: req.exact ? 218 : 12,
    };
  });
}

export async function apiCancelQuery(queryId: string): Promise<boolean> {
  if (isTauriRuntime()) {
    return invoke<boolean>('cancel_query', { queryId });
  }
  const cancelLocal = pendingMockCancels.get(queryId);
  if (cancelLocal) {
    cancelLocal();
    return true;
  }
  return false;
}

// ---------------------------------------------------------------------------
// Local .sql Script Filesystem
// ---------------------------------------------------------------------------

export async function apiListScriptRoots(): Promise<ScriptRoot[]> {
  return callLive('list_script_roots', undefined, () => [...mockScriptRoots]);
}

export async function apiAddScriptRoot(path: string, name?: string | null): Promise<ScriptRoot> {
  return callLive('add_script_root', { path, name: name ?? null }, () => {
    const clean = path.replace(/\\/g, '/').replace(/\/+$/, '');
    const root: ScriptRoot = {
      id: `root-${Date.now()}`,
      name: name?.trim() || clean.split('/').pop() || clean,
      path: clean,
    };
    mockScriptRoots.push(root);
    return root;
  });
}

export async function apiRemoveScriptRoot(rootId: string): Promise<void> {
  return callLive('remove_script_root', { rootId }, () => {
    const idx = mockScriptRoots.findIndex((r) => r.id === rootId);
    if (idx >= 0) mockScriptRoots.splice(idx, 1);
  });
}

export async function apiListScriptTree(): Promise<ScriptNode[]> {
  return callLive('list_script_tree', undefined, () => [
    {
      name: 'demo-scripts',
      path: '/demo-scripts',
      kind: 'directory',
      binding: null,
      children: mockScriptTree,
    },
  ]);
}

export async function apiReadScriptFile(path: string): Promise<string> {
  return callLive('read_script_file', { path }, () => mockScriptFiles[path] ?? '');
}

export async function apiWriteScriptFile(path: string, content: string): Promise<void> {
  return callLive('write_script_file', { path, content }, () => {
    mockScriptFiles[path] = content;
  });
}

function findNodeMut(nodes: ScriptNode[], targetPath: string): ScriptNode | null {
  for (const n of nodes) {
    if (n.path === targetPath) return n;
    if (n.kind === 'directory') {
      const hit = findNodeMut(n.children as ScriptNode[], targetPath);
      if (hit) return hit;
    }
  }
  return null;
}

export async function apiCreateScriptEntry(
  parentDir: string,
  name: string,
  isDir: boolean,
): Promise<ScriptNode> {
  return callLive('create_script_entry', { parentDir, name, isDir }, () => {
    const cleanName = !isDir && !name.toLowerCase().endsWith('.sql') ? `${name}.sql` : name;
    const node: ScriptNode = {
      name: cleanName,
      path: `${parentDir.replace(/\/+$/, '')}/${cleanName}`,
      kind: isDir ? 'directory' : 'file',
      binding: null,
      children: [],
    };
    const parent =
      parentDir === '/demo-scripts' ? null : findNodeMut(mockScriptTree, parentDir);
    if (parent) {
      (parent.children as ScriptNode[]).push(node);
    } else {
      mockScriptTree.push(node);
    }
    if (!isDir) mockScriptFiles[node.path] = '';
    return node;
  });
}

export async function apiRenameScriptEntry(oldPath: string, newName: string): Promise<string> {
  return callLive('rename_script_entry', { oldPath, newName }, () => {
    const node = findNodeMut(mockScriptTree, oldPath);
    const parent = oldPath.slice(0, oldPath.lastIndexOf('/'));
    const cleanName =
      node?.kind === 'file' && !newName.toLowerCase().endsWith('.sql')
        ? `${newName}.sql`
        : newName;
    const newPath = `${parent}/${cleanName}`;
    if (node) {
      (node as { name: string; path: string }).name = cleanName;
      (node as { name: string; path: string }).path = newPath;
    }
    if (oldPath in mockScriptFiles) {
      mockScriptFiles[newPath] = mockScriptFiles[oldPath] ?? '';
      delete mockScriptFiles[oldPath];
    }
    return newPath;
  });
}

export async function apiDeleteScriptEntry(path: string): Promise<void> {
  return callLive('delete_script_entry', { path }, () => {
    const removeFrom = (nodes: ScriptNode[]): boolean => {
      const idx = nodes.findIndex((n) => n.path === path);
      if (idx >= 0) {
        nodes.splice(idx, 1);
        return true;
      }
      return nodes.some((n) => n.kind === 'directory' && removeFrom(n.children as ScriptNode[]));
    };
    removeFrom(mockScriptTree);
    delete mockScriptFiles[path];
  });
}

export async function apiBindScriptConnection(
  path: string,
  connectionId: string,
  database: string | null,
): Promise<ScriptBinding> {
  return callLive('bind_script_connection', { path, connectionId, database }, () => {
    const binding: ScriptBinding = { path, connectionId, database };
    const node = findNodeMut(mockScriptTree, path);
    if (node) {
      (node as { binding: ScriptBinding | null }).binding = binding;
    }
    return binding;
  });
}

// ---------------------------------------------------------------------------
// History & System
// ---------------------------------------------------------------------------

export async function apiListQueryHistory(
  connectionId?: string,
  limit = 100,
): Promise<QueryHistoryEntry[]> {
  return callLive('list_query_history', { connectionId: connectionId ?? null, limit }, () => {
    const filtered = connectionId
      ? mockHistory.filter((h) => h.connectionId === connectionId)
      : mockHistory;
    return filtered.slice(0, limit);
  });
}

export async function apiClearQueryHistory(connectionId?: string): Promise<void> {
  return callLive('clear_query_history', { connectionId: connectionId ?? null }, () => {
    if (!connectionId) {
      mockHistory.length = 0;
      return;
    }
    for (let i = mockHistory.length - 1; i >= 0; i--) {
      if (mockHistory[i]?.connectionId === connectionId) {
        mockHistory.splice(i, 1);
      }
    }
  });
}

export async function apiGetProcessMemoryMb(): Promise<number> {
  return callLive('get_process_memory_mb', undefined, () => 62.4);
}

// ---------------------------------------------------------------------------
// Streaming Large-Table Export
// ---------------------------------------------------------------------------

export async function apiExportQueryToFile(req: ExportQueryRequest): Promise<ExportSummary> {
  return callLive('export_query_to_file', { req }, async () => {
    await new Promise((r) => setTimeout(r, 120));
    return {
      exportId: req.exportId,
      rowsWritten: 0,
      bytesWritten: 0,
      elapsedMs: 120,
      outputPath: req.outputPath,
    };
  });
}

export async function apiWriteTextExportFile(req: WriteTextExportRequest): Promise<number> {
  return callLive('write_text_export_file', { req }, () => req.content.length);
}

// ---------------------------------------------------------------------------
// EXPLAIN, Table Stats & Workspace SQL Draft Auto-Restore
// ---------------------------------------------------------------------------

export async function apiExplainQuery(req: ExplainQueryRequest): Promise<ExplainResult> {
  return callLive('explain_query', { req }, () => {
    const conn = mockConnections.find((c) => c.id === req.connectionId);
    const engine = conn?.engine ?? 'mysql';
    if (engine === 'clickhouse') {
      const planText = [
        `Expression (Projection)`,
        `  ReadFromMergeTree (${req.database ?? 'analytics'}.dwd_sales_daily_ch)`,
        `    Indexes:`,
        `      PrimaryKey`,
        `        Granules: 8/120`,
      ].join('\n');
      return {
        queryId: req.queryId,
        engine: 'clickhouse',
        elapsedMs: 14,
        format: 'clickhouse_plan',
        warnings: [],
        positives: [
          { level: 'positive', label: 'PrimaryKey 剪枝命中 (8/120)', detail: '成功过滤无效数据颗粒' },
        ],
        mysqlSteps: [],
        clickhouseEstimate: {
          parts: 6,
          marks: 8,
          rows: 65536,
          tables: [`${req.database ?? 'analytics'}.dwd_sales_daily_ch`],
        },
        planText,
        rawText: `-- EXPLAIN ESTIMATE\nparts: 6, marks: 8, rows: 65536\n\n-- EXPLAIN PLAN indexes=1\n${planText}`,
        executedSql: `EXPLAIN PLAN indexes=1 ${req.sql}`,
      };
    }
    return {
      queryId: req.queryId,
      engine,
      elapsedMs: 9,
      format: 'mysql_json',
      warnings: [{ level: 'danger', label: 'Using filesort · pipeline_jobs', detail: '触发排序' }],
      positives: [{ level: 'positive', label: 'ref 命中索引 · pipeline_jobs', detail: 'idx_enabled' }],
      mysqlSteps: [
        {
          id: '1',
          selectType: 'SIMPLE',
          table: 'pipeline_jobs',
          accessType: 'ref',
          possibleKeys: 'idx_enabled',
          key: 'idx_enabled',
          keyLen: '1',
          rows: 42,
          filtered: 100,
          extra: 'Using filesort; Using where',
          cost: '12.4',
        },
      ],
      clickhouseEstimate: null,
      planText: null,
      rawText: JSON.stringify({ query_block: { select_id: 1, table: { table_name: 'pipeline_jobs', access_type: 'ref', key: 'idx_enabled' } } }, null, 2),
      executedSql: `EXPLAIN FORMAT=JSON ${req.sql}`,
    };
  });
}

export async function apiGetTableStats(
  connectionId: string,
  database: string,
  table: string,
): Promise<TableStats> {
  return callLive('get_table_stats', { connectionId, database, table }, () => {
    const conn = mockConnections.find((c) => c.id === connectionId);
    const engine = conn?.engine ?? 'mysql';
    if (engine === 'clickhouse') {
      return {
        engine: 'clickhouse',
        database,
        table,
        tableEngine: 'MergeTree',
        approxRows: 12500000,
        exactRows: 12500000,
        dataBytes: 312 * 1024 * 1024,
        indexBytes: null,
        totalBytes: 312 * 1024 * 1024,
        compressedBytes: 312 * 1024 * 1024,
        uncompressedBytes: 1840 * 1024 * 1024,
        compressionRatio: 5.9,
        activeParts: 24,
        charsetOrCollation: null,
        partitionBy: 'toYYYYMM(event_date)',
        orderBy: '(event_date, brand_name, sku_id)',
        comment: '分析日表（示例数据）',
        elapsedMs: 11,
      };
    }
    return {
      engine,
      database,
      table,
      tableEngine: 'InnoDB',
      approxRows: 18420,
      exactRows: null,
      dataBytes: 4 * 1024 * 1024,
      indexBytes: 1536 * 1024,
      totalBytes: 5632 * 1024,
      compressedBytes: null,
      uncompressedBytes: null,
      compressionRatio: null,
      activeParts: null,
      charsetOrCollation: 'utf8mb4_unicode_ci',
      partitionBy: null,
      orderBy: null,
      comment: '业务配置表（示例数据）',
      elapsedMs: 8,
    };
  });
}

export async function apiLoadWorkspaceDrafts(): Promise<WorkspaceDraftSnapshot> {
  return callLive('load_workspace_drafts', undefined, () => ({ tabs: [], updatedAt: 0 }));
}

export async function apiSaveWorkspaceDrafts(snapshot: WorkspaceDraftSnapshot): Promise<void> {
  return callLive('save_workspace_drafts', { snapshot }, () => undefined);
}

export async function apiClearLocalHistoryAndDrafts(): Promise<ClearLocalDataResult> {
  return callLive('clear_local_history_and_drafts', undefined, () => {
    const h = mockHistory.length;
    mockHistory.length = 0;
    return { clearedHistory: h, clearedDrafts: 0 };
  });
}

export async function apiGetDistributionMode(): Promise<DistributionMode> {
  return callLive('get_distribution_mode', undefined, () => 'portable');
}

export async function apiOpenReleaseUrl(url: string): Promise<void> {
  return callLive('open_release_url', { url }, () => {
    window.open(url, '_blank', 'noopener,noreferrer');
  });
}

export async function apiGetIgnoredUpdateVersion(): Promise<string | null> {
  return callLive('get_ignored_update_version', undefined, () => null);
}

export async function apiSetIgnoredUpdateVersion(version: string | null): Promise<void> {
  return callLive('set_ignored_update_version', { version }, () => undefined);
}

export async function apiCanPortableSelfUpdate(): Promise<boolean> {
  return callLive('can_portable_self_update', undefined, () => false);
}

export async function apiInstallPortableUpdate(targetVersion: string): Promise<void> {
  return callLive('install_portable_update', { targetVersion }, () => undefined);
}
