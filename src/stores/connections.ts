import { defineStore } from 'pinia';
import { ref } from 'vue';
import type {
  AppError,
  ConnectionConfig,
  DatabaseInfo,
  SaveConnectionRequest,
  SchemaCacheSnapshot,
  TableInfo,
} from '@/types/ipc';
import {
  apiDeleteConnection,
  apiGetSchemaCacheSnapshot,
  apiListConnections,
  apiListDatabases,
  apiListTables,
  apiRefreshSchemaCache,
  apiSaveConnection,
  isTauriRuntime,
} from '@/api/tauri';
import { clearSchemaIndex, updateSchemaIndex } from '@/composables/useSchemaIndex';
import { useUiStore } from './ui';
import { useWorkspaceStore } from './workspace';

function formatErr(err: unknown): string {
  if (typeof err === 'object' && err !== null) {
    const e = err as Partial<AppError>;
    if (e.message) {
      return e.detail ? `${e.message} (${e.detail})` : e.message;
    }
  }
  return String(err);
}

export const useConnectionsStore = defineStore('connections', () => {
  const connections = ref<ConnectionConfig[]>([]);
  const expandedConnIds = ref<Set<string>>(new Set());
  const expandedDbKeys = ref<Set<string>>(new Set());

  const databasesByConn = ref<Record<string, DatabaseInfo[]>>({});
  const tablesByDbKey = ref<Record<string, TableInfo[]>>({});
  const loadingKeys = ref<Set<string>>(new Set());
  const snapshotsLoaded = new Set<string>();

  function dbKey(connId: string, dbName: string): string {
    return `${connId}::${dbName}`;
  }

  function getById(id: string): ConnectionConfig | undefined {
    return connections.value.find((c) => c.id === id);
  }

  function setLoading(key: string, active: boolean) {
    const next = new Set(loadingKeys.value);
    if (active) next.add(key);
    else next.delete(key);
    loadingKeys.value = next;
  }

  async function loadAll() {
    connections.value = await apiListConnections();
    // In browser preview mode, auto-expand sample MySQL & ClickHouse instances
    if (!isTauriRuntime()) {
      const firstMysql = connections.value.find((c) => c.engine === 'mysql');
      const firstCh = connections.value.find((c) => c.engine === 'clickhouse');
      for (const conn of [firstMysql, firstCh]) {
        if (conn) {
          expandedConnIds.value.add(conn.id);
          await ensureDatabasesLoaded(conn.id);
          const defaultDb = conn.defaultDatabase ?? databasesByConn.value[conn.id]?.[0]?.name;
          if (defaultDb) {
            expandedDbKeys.value.add(dbKey(conn.id, defaultDb));
            await ensureTablesLoaded(conn.id, defaultDb);
          }
          void ensureSchemaSnapshot(conn.id);
        }
      }
      expandedConnIds.value = new Set(expandedConnIds.value);
      expandedDbKeys.value = new Set(expandedDbKeys.value);
    }
  }

  async function ensureDatabasesLoaded(connId: string, force = false): Promise<DatabaseInfo[]> {
    if (!force && databasesByConn.value[connId]) {
      return databasesByConn.value[connId]!;
    }
    setLoading(connId, true);
    try {
      const list = await apiListDatabases(connId, force);
      databasesByConn.value[connId] = list;
      return list;
    } catch (err) {
      useUiStore().addToast(`加载数据库列表失败: ${formatErr(err)}`, 'error', 3600);
      return databasesByConn.value[connId] ?? [];
    } finally {
      setLoading(connId, false);
    }
  }

  async function ensureTablesLoaded(
    connId: string,
    dbName: string,
    force = false,
  ): Promise<TableInfo[]> {
    const key = dbKey(connId, dbName);
    if (!force && tablesByDbKey.value[key]) {
      return tablesByDbKey.value[key]!;
    }
    setLoading(key, true);
    try {
      const list = await apiListTables(connId, dbName, force);
      tablesByDbKey.value[key] = list;
      return list;
    } catch (err) {
      useUiStore().addToast(`加载表列表失败 (${dbName}): ${formatErr(err)}`, 'error', 3600);
      return tablesByDbKey.value[key] ?? [];
    } finally {
      setLoading(key, false);
    }
  }

  async function ensureSchemaSnapshot(connId: string): Promise<SchemaCacheSnapshot | null> {
    if (snapshotsLoaded.has(connId)) return null;
    snapshotsLoaded.add(connId);
    try {
      const snapshot = await apiGetSchemaCacheSnapshot(connId);
      if (snapshot) {
        updateSchemaIndex(snapshot);
        return snapshot;
      }
      // No local SQLite cache yet -> trigger silent background refresh
      if (isTauriRuntime()) {
        void apiRefreshSchemaCache(connId).catch(() => {
          // Non-blocking background sync
        });
      }
      return null;
    } catch {
      return null;
    }
  }

  async function refreshSchemaCache(connId: string, database?: string | null) {
    const ui = useUiStore();
    setLoading(`cache::${connId}`, true);
    try {
      await apiRefreshSchemaCache(connId, database ?? null);
      const snapshot = await apiGetSchemaCacheSnapshot(connId);
      if (snapshot) updateSchemaIndex(snapshot);
      const tableCount = snapshot
        ? snapshot.databases.reduce((acc, d) => acc + d.tables.length, 0)
        : 0;
      ui.addToast(`补全缓存已更新 · ${tableCount} 张表`, 'success', 1800);
    } catch (err) {
      ui.addToast(`刷新 Schema 缓存失败: ${formatErr(err)}`, 'error', 3600);
    } finally {
      setLoading(`cache::${connId}`, false);
    }
  }

  async function refreshDatabases(connId: string) {
    expandedConnIds.value.add(connId);
    expandedConnIds.value = new Set(expandedConnIds.value);
    const list = await ensureDatabasesLoaded(connId, true);
    useUiStore().addToast(`已刷新 ${list.length} 个数据库`, 'success', 1500);
  }

  async function refreshTables(connId: string, dbName: string) {
    const key = dbKey(connId, dbName);
    expandedDbKeys.value.add(key);
    expandedDbKeys.value = new Set(expandedDbKeys.value);
    const list = await ensureTablesLoaded(connId, dbName, true);
    useUiStore().addToast(`已刷新 ${dbName} (${list.length} 张表)`, 'success', 1500);
  }

  async function toggleConnection(connId: string) {
    if (expandedConnIds.value.has(connId)) {
      expandedConnIds.value.delete(connId);
    } else {
      expandedConnIds.value.add(connId);
      await ensureDatabasesLoaded(connId);
      void ensureSchemaSnapshot(connId);
    }
    expandedConnIds.value = new Set(expandedConnIds.value);
  }

  async function toggleDatabase(connId: string, dbName: string) {
    const key = dbKey(connId, dbName);
    if (expandedDbKeys.value.has(key)) {
      expandedDbKeys.value.delete(key);
    } else {
      expandedDbKeys.value.add(key);
      await ensureTablesLoaded(connId, dbName);
    }
    expandedDbKeys.value = new Set(expandedDbKeys.value);
  }

  async function saveConnection(req: SaveConnectionRequest): Promise<ConnectionConfig> {
    const saved = await apiSaveConnection(req);
    const idx = connections.value.findIndex((c) => c.id === saved.id);
    if (idx >= 0) {
      connections.value[idx] = saved;
      // Clear stale cached metadata so edits re-fetch cleanly
      delete databasesByConn.value[saved.id];
      for (const k of Object.keys(tablesByDbKey.value)) {
        if (k.startsWith(`${saved.id}::`)) delete tablesByDbKey.value[k];
      }
      snapshotsLoaded.delete(saved.id);
    } else {
      connections.value.push(saved);
    }
    return saved;
  }

  async function deleteConnection(connectionId: string) {
    await apiDeleteConnection(connectionId);
    connections.value = connections.value.filter((c) => c.id !== connectionId);
    expandedConnIds.value.delete(connectionId);
    expandedConnIds.value = new Set(expandedConnIds.value);
    delete databasesByConn.value[connectionId];
    for (const k of Object.keys(tablesByDbKey.value)) {
      if (k.startsWith(`${connectionId}::`)) delete tablesByDbKey.value[k];
    }
    snapshotsLoaded.delete(connectionId);
    clearSchemaIndex(connectionId);
    useWorkspaceStore().clearConnectionSchemaCache(connectionId);
  }

  return {
    connections,
    expandedConnIds,
    expandedDbKeys,
    databasesByConn,
    tablesByDbKey,
    loadingKeys,
    dbKey,
    getById,
    loadAll,
    ensureDatabasesLoaded,
    ensureTablesLoaded,
    ensureSchemaSnapshot,
    refreshSchemaCache,
    refreshDatabases,
    refreshTables,
    toggleConnection,
    toggleDatabase,
    saveConnection,
    deleteConnection,
  };
});
