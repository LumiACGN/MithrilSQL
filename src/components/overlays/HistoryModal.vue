<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import {
  Copy,
  CornerDownLeft,
  ExternalLink,
  History,
  Search,
  Trash2,
  X,
} from 'lucide-vue-next';
import type { QueryHistoryEntry } from '@/types/ipc';
import { getConnectionAccent } from '@/types/connection';
import { apiClearQueryHistory, apiListQueryHistory } from '@/api/tauri';
import { copyToClipboard } from '@/utils/export';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const emit = defineEmits<{
  insertSql: [sql: string];
}>();

const ui = useUiStore();
const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();

const searchRef = ref<HTMLInputElement | null>(null);
const filterText = ref('');
const scopeCurrent = ref(false);
const loading = ref(false);
const entries = ref<QueryHistoryEntry[]>([]);

const filtered = computed(() => {
  const q = filterText.value.trim().toLowerCase();
  if (!q) return entries.value;
  return entries.value.filter(
    (e) =>
      e.sql.toLowerCase().includes(q) ||
      (e.database?.toLowerCase().includes(q) ?? false) ||
      (e.errorMessage?.toLowerCase().includes(q) ?? false),
  );
});

async function loadHistory() {
  loading.value = true;
  try {
    const connId = scopeCurrent.value ? workspace.activeQueryTab?.connectionId : undefined;
    entries.value = await apiListQueryHistory(connId, 200);
  } catch (err) {
    ui.addToast(`读取历史记录失败: ${String(err)}`, 'error', 3000);
  } finally {
    loading.value = false;
  }
}

watch(
  () => ui.historyModalOpen,
  async (open) => {
    if (!open) return;
    filterText.value = '';
    await loadHistory();
    await nextTick();
    searchRef.value?.focus();
  },
);

watch(scopeCurrent, () => {
  if (ui.historyModalOpen) void loadHistory();
});

function formatTime(ts: number): string {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function statusDotColor(status: string): string {
  if (status === 'ok') return '#10b981';
  if (status === 'cancelled') return '#f59e0b';
  return '#f43f5e';
}

function connInfo(connId: string) {
  const c = connStore.getById(connId);
  return {
    name: c?.name ?? connId,
    color: c ? getConnectionAccent(c.env, c.color) : 'var(--text-muted)',
  };
}

function openInNewTab(entry: QueryHistoryEntry) {
  ui.historyModalOpen = false;
  workspace.createQueryTab({
    connectionId: entry.connectionId,
    database: entry.database ?? undefined,
    title: '历史查询',
    sql: entry.sql,
  });
}

function insertIntoCurrent(entry: QueryHistoryEntry) {
  ui.historyModalOpen = false;
  if (workspace.activeQueryTab) {
    emit('insertSql', entry.sql);
  } else {
    workspace.createQueryTab({
      connectionId: entry.connectionId,
      database: entry.database ?? undefined,
      title: '历史查询',
      sql: entry.sql,
    });
  }
}

async function copySql(sql: string) {
  await copyToClipboard(sql);
  ui.addToast('SQL 已复制', 'success', 1400);
}

function confirmClear() {
  const onlyCurrent = scopeCurrent.value && Boolean(workspace.activeQueryTab?.connectionId);
  ui.requestConfirm({
    title: '清空 SQL 执行历史',
    message: onlyCurrent ? '确认清空当前连接的执行历史吗？' : '确认清空全部连接的 SQL 执行历史吗？',
    confirmLabel: '确认清空',
    danger: true,
    onConfirm: async () => {
      try {
        await apiClearQueryHistory(onlyCurrent ? workspace.activeQueryTab?.connectionId : undefined);
        entries.value = [];
        ui.addToast('执行历史已清空', 'info', 1600);
      } catch (err) {
        ui.addToast(`清空失败: ${String(err)}`, 'error', 3000);
      }
    },
  });
}
</script>

<template>
  <Transition name="fade">
    <div
      v-if="ui.historyModalOpen"
      class="fixed inset-0 z-50 flex items-start justify-center pt-[9vh] px-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="ui.historyModalOpen = false"
    >
      <div
        class="relative w-full max-w-[740px] max-h-[76vh] rounded-xl border overflow-hidden flex flex-col"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-modal);"
      >
        <span
          v-if="ui.theme === 'mithril' && ui.decorEnabled"
          class="absolute top-0 left-0 right-0 h-[1.5px] pointer-events-none"
          style="background: var(--prism-gradient);"
        ></span>

        <!-- Header -->
        <div
          class="h-[46px] px-4 border-b flex items-center justify-between gap-3 shrink-0"
          style="border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-2 font-semibold text-[13.5px] text-[var(--text-primary)]">
            <History class="w-4 h-4" style="color: var(--accent);" />
            <span>SQL 执行历史</span>
            <span
              class="text-[10px] font-mono-code px-1.5 py-[0.5px] rounded-full text-[var(--text-muted)]"
              style="background-color: var(--bg-elevated);"
            >
              {{ filtered.length }}
            </span>
          </div>

          <div class="flex items-center gap-2">
            <div
              class="flex p-[2px] rounded-md border text-[11px]"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <button
                type="button"
                class="px-2 py-[2px] rounded-[4px] transition-colors"
                :class="!scopeCurrent ? 'text-[var(--text-primary)] font-medium' : 'text-[var(--text-muted)]'"
                :style="!scopeCurrent ? { backgroundColor: 'var(--bg-surface)' } : {}"
                @click="scopeCurrent = false"
              >
                全部连接
              </button>
              <button
                type="button"
                :disabled="!workspace.activeQueryTab?.connectionId"
                class="px-2 py-[2px] rounded-[4px] transition-colors disabled:opacity-40"
                :class="scopeCurrent ? 'text-[var(--text-primary)] font-medium' : 'text-[var(--text-muted)]'"
                :style="scopeCurrent ? { backgroundColor: 'var(--bg-surface)' } : {}"
                @click="scopeCurrent = true"
              >
                当前连接
              </button>
            </div>

            <button
              type="button"
              :disabled="entries.length === 0"
              title="清空历史记录"
              class="p-1.5 rounded-md hover:bg-[var(--env-prod-soft)] text-[var(--text-muted)] hover:text-[var(--env-prod)] disabled:opacity-35"
              @click="confirmClear"
            >
              <Trash2 class="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              class="p-1 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
              @click="ui.historyModalOpen = false"
            >
              <X class="w-4 h-4" />
            </button>
          </div>
        </div>

        <!-- Search Input -->
        <div class="px-4 py-2.5 border-b shrink-0" style="border-color: var(--border-subtle);">
          <div class="relative">
            <Search class="w-3.5 h-3.5 absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)]" />
            <input
              ref="searchRef"
              v-model="filterText"
              type="text"
              placeholder="检索 SQL 语句、库名或错误信息..."
              class="w-full h-[30px] pl-8 pr-3 rounded-md border text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            />
          </div>
        </div>

        <!-- List -->
        <div class="flex-1 overflow-y-auto p-2 space-y-1.5 min-h-0">
          <div v-if="loading" class="py-12 text-center text-[12px] text-[var(--text-muted)]">
            正在读取历史记录...
          </div>
          <div
            v-else-if="filtered.length === 0"
            class="py-12 text-center text-[12px] text-[var(--text-muted)]"
          >
            暂无匹配的 SQL 执行历史
          </div>

          <div
            v-for="item in filtered"
            :key="item.id"
            class="group p-2.5 rounded-lg border transition-colors hover:border-[var(--border-strong)]"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
          >
            <div class="flex items-center justify-between gap-2 mb-1.5 text-[11px]">
              <div class="flex items-center gap-2 min-w-0 font-mono-code">
                <span
                  class="w-[6px] h-[6px] rounded-full shrink-0"
                  :style="{ backgroundColor: statusDotColor(item.status) }"
                ></span>
                <span
                  class="truncate font-medium"
                  :style="{ color: connInfo(item.connectionId).color }"
                >
                  {{ connInfo(item.connectionId).name }}
                </span>
                <span v-if="item.database" class="text-[var(--text-muted)] truncate">
                  / {{ item.database }}
                </span>
                <span class="text-[var(--text-muted)] shrink-0">{{ item.elapsedMs }} ms</span>
                <span v-if="item.rowCount !== null" class="text-[var(--text-muted)] shrink-0">
                  · {{ item.rowCount }} rows
                </span>
              </div>

              <div class="flex items-center gap-1 shrink-0">
                <span class="text-[10.5px] font-mono-code text-[var(--text-muted)] mr-1 group-hover:hidden">
                  {{ formatTime(item.executedAt) }}
                </span>
                <div class="hidden group-hover:flex items-center gap-1">
                  <button
                    type="button"
                    title="插入当前编辑器"
                    class="h-[22px] px-1.5 rounded border text-[10.5px] flex items-center gap-1 text-[var(--text-primary)] hover:border-[var(--accent)]"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    @click="insertIntoCurrent(item)"
                  >
                    <CornerDownLeft class="w-3 h-3" />
                    插入
                  </button>
                  <button
                    type="button"
                    title="在新标签页打开"
                    class="h-[22px] px-1.5 rounded border text-[10.5px] flex items-center gap-1 text-[var(--text-primary)] hover:border-[var(--accent)]"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    @click="openInNewTab(item)"
                  >
                    <ExternalLink class="w-3 h-3" />
                    新 Tab
                  </button>
                  <button
                    type="button"
                    title="复制 SQL"
                    class="p-1 rounded border text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    @click="copySql(item.sql)"
                  >
                    <Copy class="w-3 h-3" />
                  </button>
                </div>
              </div>
            </div>

            <pre
              class="font-mono-code text-[11.5px] text-[var(--text-primary)] whitespace-pre-wrap break-all line-clamp-3 select-text leading-relaxed"
            >{{ item.sql }}</pre>
            <div
              v-if="item.errorMessage && item.status !== 'ok'"
              class="mt-1 text-[11px] font-mono-code truncate"
              :style="{ color: statusDotColor(item.status) }"
            >
              {{ item.errorMessage }}
            </div>
          </div>
        </div>
      </div>
    </div>
  </Transition>
</template>
