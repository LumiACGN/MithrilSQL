<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  ChevronRight,
  Code2,
  Copy,
  Database,
  Eye,
  FileCode2,
  HardDrive,
  Loader2,
  Lock,
  Play,
  Plus,
  RefreshCw,
  Settings2,
  Sparkles,
  Table2,
  TableProperties,
  Unplug,
} from 'lucide-vue-next';
import { apiDisconnectConnection, apiGetSchemaCacheSnapshot, apiGetTableSchema } from '@/api/tauri';
import { copyToClipboard } from '@/utils/export';
import { ENGINE_META, ENV_META, formatConnectionEndpoint, getConnectionAccent } from '@/types/connection';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';
import TableStatsModal from '@/components/overlays/TableStatsModal.vue';

const props = defineProps<{ filter: string }>();

const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();
const ui = useUiStore();

const normalizedFilter = computed(() => props.filter.trim().toLowerCase());

function matchesConn(connId: string, connName: string): boolean {
  const q = normalizedFilter.value;
  if (!q) return true;
  if (connName.toLowerCase().includes(q)) return true;
  const dbs = connStore.databasesByConn[connId] ?? [];
  return dbs.some(
    (db) =>
      db.name.toLowerCase().includes(q) ||
      (connStore.tablesByDbKey[connStore.dbKey(connId, db.name)] ?? []).some((tb) =>
        tb.name.toLowerCase().includes(q),
      ),
  );
}

const filteredConnections = computed(() =>
  connStore.connections.filter((c) => matchesConn(c.id, c.name)),
);

function getVisibleDatabases(connId: string) {
  const q = normalizedFilter.value;
  const dbs = connStore.databasesByConn[connId] ?? [];
  if (!q) return dbs;
  const conn = connStore.getById(connId);
  if (conn?.name.toLowerCase().includes(q)) return dbs;
  return dbs.filter((db) => {
    if (db.name.toLowerCase().includes(q)) return true;
    const tbs = connStore.tablesByDbKey[connStore.dbKey(connId, db.name)] ?? [];
    return tbs.some((tb) => tb.name.toLowerCase().includes(q));
  });
}

async function disconnectConn(connId: string, name: string) {
  try {
    await apiDisconnectConnection(connId);
    ui.addToast(`已断开 ${name} 连接池并释放内存`, 'info', 1800);
  } catch (err) {
    ui.addToast(`断开失败: ${String(err)}`, 'error', 2800);
  }
}

function getVisibleTables(connId: string, dbName: string) {
  const q = normalizedFilter.value;
  const tbs = connStore.tablesByDbKey[connStore.dbKey(connId, dbName)] ?? [];
  if (!q) return tbs;
  const conn = connStore.getById(connId);
  if (conn?.name.toLowerCase().includes(q) || dbName.toLowerCase().includes(q)) return tbs;
  return tbs.filter((tb) => tb.name.toLowerCase().includes(q));
}

// ---------------------------------------------------------------------------
// Table Right-Click Context Menu & Volume Quick-View
// ---------------------------------------------------------------------------
const ctxMenu = ref<{
  open: boolean;
  x: number;
  y: number;
  connId: string;
  dbName: string;
  tableName: string;
}>({ open: false, x: 0, y: 0, connId: '', dbName: '', tableName: '' });

const statsModal = ref<{
  open: boolean;
  connId: string;
  dbName: string;
  tableName: string;
}>({ open: false, connId: '', dbName: '', tableName: '' });

function openTableContextMenu(e: MouseEvent, connId: string, dbName: string, tableName: string) {
  e.preventDefault();
  e.stopPropagation();
  const maxX = Math.max(8, window.innerWidth - 220);
  const maxY = Math.max(8, window.innerHeight - 280);
  ctxMenu.value = {
    open: true,
    x: Math.min(e.clientX, maxX),
    y: Math.min(e.clientY, maxY),
    connId,
    dbName,
    tableName,
  };
}

function closeContextMenu() {
  if (ctxMenu.value.open) ctxMenu.value.open = false;
}

function ctxGenerateSelect() {
  const { connId, dbName, tableName } = ctxMenu.value;
  closeContextMenu();
  void workspace.openFullColumnSelect(connId, dbName, tableName);
}

function ctxPreviewData() {
  const { connId, dbName, tableName } = ctxMenu.value;
  closeContextMenu();
  workspace.openQuickPreview(connId, dbName, tableName);
}

function ctxOpenSchema() {
  const { connId, dbName, tableName } = ctxMenu.value;
  closeContextMenu();
  workspace.openSchemaTab(connId, dbName, tableName);
}

function ctxOpenStats() {
  const { connId, dbName, tableName } = ctxMenu.value;
  closeContextMenu();
  statsModal.value = { open: true, connId, dbName, tableName };
}

async function ctxCopyTableName() {
  const { tableName } = ctxMenu.value;
  closeContextMenu();
  const ok = await copyToClipboard(tableName);
  if (ok) ui.addToast(`已复制表名 ${tableName}`, 'success', 1400);
}

async function ctxCopyAllColumns() {
  const { connId, dbName, tableName } = ctxMenu.value;
  closeContextMenu();
  try {
    let cols: string[] = [];
    const snap = await apiGetSchemaCacheSnapshot(connId);
    const tb = snap?.databases.find((d) => d.name === dbName)?.tables.find((t) => t.name === tableName);
    if (tb?.columns.length) {
      cols = tb.columns.map((c) => c.name);
    } else {
      const schema = await apiGetTableSchema(connId, dbName, tableName);
      cols = schema.columns.map((c) => c.name);
    }
    const ok = await copyToClipboard(cols.join(', '));
    if (ok) ui.addToast(`已复制 ${cols.length} 个列名`, 'success', 1500);
  } catch (err) {
    ui.addToast(`获取列名失败：${String(err)}`, 'error', 2600);
  }
}

async function ctxCopyDdl() {
  const { connId, dbName, tableName } = ctxMenu.value;
  closeContextMenu();
  try {
    const schema = await apiGetTableSchema(connId, dbName, tableName);
    const ok = await copyToClipboard(schema.ddl);
    if (ok) ui.addToast(`已复制 ${tableName} 的建表 DDL`, 'success', 1600);
  } catch (err) {
    ui.addToast(`获取 DDL 失败：${String(err)}`, 'error', 2600);
  }
}

function handleDocEscape(e: KeyboardEvent) {
  if (e.key === 'Escape' && ctxMenu.value.open) {
    e.preventDefault();
    e.stopPropagation();
    closeContextMenu();
  }
}

onMounted(() => {
  window.addEventListener('mousedown', closeContextMenu);
  window.addEventListener('scroll', closeContextMenu, true);
  document.addEventListener('keydown', handleDocEscape);
});
onBeforeUnmount(() => {
  window.removeEventListener('mousedown', closeContextMenu);
  window.removeEventListener('scroll', closeContextMenu, true);
  document.removeEventListener('keydown', handleDocEscape);
});
</script>

<template>
  <div class="space-y-1 text-[12px]">
    <!-- Empty state when no connections configured yet -->
    <div
      v-if="connStore.connections.length === 0"
      class="py-10 px-3 flex flex-col items-center justify-center text-center gap-2.5"
    >
      <Database class="w-5 h-5 text-[var(--text-muted)] opacity-70" :stroke-width="1.6" />
      <div class="text-[12px] text-[var(--text-secondary)]">暂无数据库连接</div>
      <div class="text-[11px] text-[var(--text-muted)] leading-relaxed">
        支持 MySQL / ClickHouse / DuckDB
      </div>
      <button
        type="button"
        class="btn-primary hud-chamfer mt-1 h-[27px] px-3.5 text-[11.5px] font-semibold flex items-center gap-1"
        @click="ui.openNewConnectionModal()"
      >
        <Plus class="w-3.5 h-3.5" />
        新建连接
      </button>
    </div>

    <div
      v-else-if="filteredConnections.length === 0"
      class="py-8 text-center text-[11.5px] text-[var(--text-muted)]"
    >
      无匹配的连接或表
    </div>

    <div
      v-for="conn in filteredConnections"
      :key="conn.id"
      class="relative rounded-md overflow-hidden"
    >
      <!-- Subtle 3px left environment bar for instant visual isolation -->
      <span
        class="absolute left-0 top-1 bottom-1 w-[2.5px] rounded-full opacity-85 pointer-events-none"
        :style="{ backgroundColor: getConnectionAccent(conn.env, conn.color) }"
      ></span>

      <!-- Connection Row -->
      <div
        class="group flex items-center gap-1.5 pl-2 pr-1 py-[5px] rounded-md cursor-pointer transition-colors hover:bg-[var(--bg-hover)]"
        @click="connStore.toggleConnection(conn.id)"
      >
        <Loader2
          v-if="connStore.loadingKeys.has(conn.id)"
          class="w-3 h-3 shrink-0 text-[var(--accent)] animate-spin"
        />
        <ChevronRight
          v-else
          class="w-3 h-3 shrink-0 text-[var(--text-muted)] transition-transform duration-150"
          :class="{ 'rotate-90': connStore.expandedConnIds.has(conn.id) || normalizedFilter }"
          :stroke-width="2"
        />

        <!-- Engine Badge -->
        <span
          class="text-[9.5px] font-mono-code font-semibold px-[4px] py-[0.5px] rounded shrink-0 border"
          :style="{
            color: ENGINE_META[conn.engine].colorVar,
            backgroundColor: ENGINE_META[conn.engine].softVar,
            borderColor: 'var(--border-subtle)',
          }"
        >
          {{ ENGINE_META[conn.engine].short }}
        </span>

        <span
          class="truncate font-medium text-[var(--text-primary)] flex-1"
          :title="`${conn.name} (${formatConnectionEndpoint(conn)})`"
        >
          {{ conn.name }}
        </span>

        <Lock
          v-if="conn.ssh?.enabled"
          class="w-3 h-3 text-[var(--text-muted)] shrink-0"
          title="SSH 隧道"
        />

        <span
          v-if="conn.readOnlyGuard"
          class="inline-flex items-center gap-0.5 text-[9px] font-mono-code font-semibold px-1 py-[0.5px] rounded shrink-0 border group-hover:hidden"
          style="color: var(--env-bi); background-color: var(--env-bi-soft); border-color: var(--border-subtle);"
          title="已开启只读保护 (Read-Only)"
        >
          <Lock class="w-2.5 h-2.5" />
          RO
        </span>

        <span
          class="text-[9px] font-mono-code font-semibold px-1 py-[0.5px] rounded shrink-0 group-hover:hidden"
          :style="{
            color: ENV_META[conn.env].colorVar,
            backgroundColor: ENV_META[conn.env].softVar,
          }"
        >
          {{ ENV_META[conn.env].label }}
        </span>

        <div class="hidden group-hover:flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            title="刷新 Schema 补全缓存 (SQLite)"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--accent)]"
            @click.stop="connStore.refreshSchemaCache(conn.id)"
          >
            <Sparkles
              class="w-3 h-3"
              :class="{ 'animate-spin': connStore.loadingKeys.has(`cache::${conn.id}`) }"
              :stroke-width="2"
            />
          </button>
          <button
            type="button"
            title="刷新库列表"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click.stop="connStore.refreshDatabases(conn.id)"
          >
            <RefreshCw class="w-3 h-3" :stroke-width="2" />
          </button>
          <button
            type="button"
            title="断开连接池与 SSH 隧道释放内存"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--env-bi)]"
            @click.stop="disconnectConn(conn.id, conn.name)"
          >
            <Unplug class="w-3 h-3" :stroke-width="2" />
          </button>
          <button
            type="button"
            title="编辑连接"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click.stop="ui.openEditConnectionModal(conn)"
          >
            <Settings2 class="w-3 h-3" :stroke-width="2" />
          </button>
        </div>
      </div>

      <!-- Databases -->
      <div
        v-if="connStore.expandedConnIds.has(conn.id) || normalizedFilter"
        class="pl-3.5 mt-0.5 space-y-0.5"
      >
        <div
          v-for="db in getVisibleDatabases(conn.id)"
          :key="db.name"
        >
          <div
            class="group/db flex items-center gap-1.5 px-1.5 py-[4px] rounded cursor-pointer text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors"
            @click="connStore.toggleDatabase(conn.id, db.name)"
          >
            <Loader2
              v-if="connStore.loadingKeys.has(connStore.dbKey(conn.id, db.name))"
              class="w-3 h-3 shrink-0 text-[var(--accent)] animate-spin"
            />
            <ChevronRight
              v-else
              class="w-3 h-3 shrink-0 text-[var(--text-muted)] transition-transform duration-150"
              :class="{
                'rotate-90':
                  connStore.expandedDbKeys.has(connStore.dbKey(conn.id, db.name)) ||
                  normalizedFilter,
              }"
              :stroke-width="2"
            />
            <Database class="w-3.5 h-3.5 shrink-0 text-[var(--text-muted)]" :stroke-width="1.75" />
            <span class="truncate font-mono-code text-[11.5px] flex-1">{{ db.name }}</span>
            <span
              v-if="db.tableCount !== null"
              class="text-[10px] font-mono-code text-[var(--text-muted)] group-hover/db:hidden"
            >
              {{ db.tableCount }}
            </span>
            <button
              type="button"
              title="刷新表列表"
              class="hidden group-hover/db:flex p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)] shrink-0"
              @click.stop="connStore.refreshTables(conn.id, db.name)"
            >
              <RefreshCw class="w-2.5 h-2.5" :stroke-width="2" />
            </button>
          </div>

          <!-- Tables -->
          <div
            v-if="
              connStore.expandedDbKeys.has(connStore.dbKey(conn.id, db.name)) || normalizedFilter
            "
            class="pl-4 mt-0.5 space-y-[1px]"
          >
            <div
              v-for="tb in getVisibleTables(conn.id, db.name)"
              :key="tb.name"
              class="group/tb flex items-center justify-between gap-1 px-1.5 py-[3.5px] rounded cursor-pointer text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors"
              @click="workspace.openSchemaTab(conn.id, db.name, tb.name)"
              @dblclick="workspace.openQuickPreview(conn.id, db.name, tb.name)"
              @contextmenu="openTableContextMenu($event, conn.id, db.name, tb.name)"
            >
              <div class="flex items-center gap-1.5 min-w-0 flex-1">
                <Eye
                  v-if="tb.tableType === 'VIEW'"
                  class="w-3.5 h-3.5 shrink-0 text-[#a78bfa]"
                  :stroke-width="1.75"
                />
                <Table2
                  v-else
                  class="w-3.5 h-3.5 shrink-0 text-[var(--text-muted)]"
                  :stroke-width="1.75"
                />
                <span
                  class="truncate font-mono-code text-[11.5px]"
                  :title="`${tb.name}${tb.comment ? ` — ${tb.comment}` : ''}`"
                >
                  {{ tb.name }}
                </span>
              </div>

              <!-- Hover Quick Actions -->
              <div class="hidden group-hover/tb:flex items-center gap-0.5 shrink-0">
                <button
                  type="button"
                  title="快速预览 (SELECT * LIMIT 200)"
                  class="p-[3px] rounded hover:bg-[#10b981]/20 text-[#10b981]"
                  @click.stop="workspace.openQuickPreview(conn.id, db.name, tb.name)"
                >
                  <Play class="w-2.5 h-2.5 fill-current" />
                </button>
                <button
                  type="button"
                  title="查看表结构与 DDL"
                  class="p-[3px] rounded hover:bg-[var(--accent-soft)] text-[var(--accent)]"
                  @click.stop="workspace.openSchemaTab(conn.id, db.name, tb.name)"
                >
                  <TableProperties class="w-3 h-3" :stroke-width="1.9" />
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Table Context Menu (Zero backdrop-filter) -->
    <Teleport to="body">
      <div
        v-if="ctxMenu.open"
        class="fixed z-50 w-[212px] rounded-lg border p-1 text-[11.5px] select-none"
        :style="{
          left: `${ctxMenu.x}px`,
          top: `${ctxMenu.y}px`,
          backgroundColor: 'var(--bg-surface)',
          borderColor: 'var(--border-strong)',
          boxShadow: 'var(--shadow-popover)',
        }"
        @mousedown.stop
      >
        <div
          class="px-2 py-1 text-[10px] font-mono-code text-[var(--text-muted)] truncate border-b mb-1"
          style="border-color: var(--border-subtle);"
        >
          {{ ctxMenu.dbName }}.{{ ctxMenu.tableName }}
        </div>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxGenerateSelect"
        >
          <Code2 class="w-3.5 h-3.5 shrink-0" style="color: var(--accent);" />
          <span>生成全列名 SELECT</span>
        </button>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxPreviewData"
        >
          <Play class="w-3.5 h-3.5 shrink-0 text-[#10b981]" />
          <span>快速预览数据</span>
        </button>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxOpenStats"
        >
          <HardDrive class="w-3.5 h-3.5 shrink-0" style="color: var(--env-bi);" />
          <span>表体积与行数快查</span>
        </button>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxOpenSchema"
        >
          <TableProperties class="w-3.5 h-3.5 shrink-0 text-[var(--text-secondary)]" />
          <span>查看表结构与 DDL</span>
        </button>
        <div class="my-1 h-[1px]" style="background-color: var(--border-subtle);"></div>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxCopyTableName"
        >
          <Copy class="w-3.5 h-3.5 shrink-0" />
          <span>复制表名</span>
        </button>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxCopyAllColumns"
        >
          <Copy class="w-3.5 h-3.5 shrink-0" />
          <span>复制全部列名（逗号分隔）</span>
        </button>
        <button
          type="button"
          class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          @click="ctxCopyDdl"
        >
          <FileCode2 class="w-3.5 h-3.5 shrink-0" />
          <span>复制建表 DDL</span>
        </button>
      </div>
    </Teleport>

    <TableStatsModal
      :open="statsModal.open"
      :connection-id="statsModal.connId"
      :database="statsModal.dbName"
      :table="statsModal.tableName"
      @close="statsModal.open = false"
    />
  </div>
</template>
