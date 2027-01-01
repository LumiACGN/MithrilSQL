<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import {
  Command,
  Database,
  FileCode2,
  FolderPlus,
  History,
  Plus,
  RefreshCw,
  Search,
  SunMoon,
  Table2,
  Unplug,
} from 'lucide-vue-next';
import type { QueryHistoryEntry } from '@/types/ipc';
import { ENGINE_META, formatConnectionEndpoint, getConnectionAccent } from '@/types/connection';
import { apiDisconnectAllConnections, apiListQueryHistory } from '@/api/tauri';
import { getAllCachedTables, schemaIndexVersion } from '@/composables/useSchemaIndex';
import { useConnectionsStore } from '@/stores/connections';
import { useScriptsStore } from '@/stores/scripts';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore } from '@/stores/ui';
import { useUpdaterStore } from '@/stores/updater';
import { useWorkspaceStore } from '@/stores/workspace';

interface PaletteItem {
  id: string;
  group: 'command' | 'connection' | 'table' | 'script' | 'history';
  groupLabel: string;
  label: string;
  sublabel?: string;
  hint: string;
  accent?: string;
  action: () => void;
}

interface ScoredItem {
  item: PaletteItem;
  score: number;
  matchIndices: number[];
}

const ui = useUiStore();
const connStore = useConnectionsStore();
const scriptsStore = useScriptsStore();
const transmuter = useTransmuterStore();
const updater = useUpdaterStore();
const workspace = useWorkspaceStore();

const inputRef = ref<HTMLInputElement | null>(null);
const query = ref('');
const activeIndex = ref(0);
const recentHistory = ref<QueryHistoryEntry[]>([]);

function fuzzyMatch(term: string, text: string): { score: number; indices: number[] } | null {
  if (!term) return { score: 0, indices: [] };
  const t = term.toLowerCase();
  const s = text.toLowerCase();

  // Fast substring bonus
  const subIdx = s.indexOf(t);
  if (subIdx >= 0) {
    const indices = Array.from({ length: t.length }, (_, i) => subIdx + i);
    const startBonus = subIdx === 0 ? 40 : subIdx > 0 && /[\s._/@-]/.test(s[subIdx - 1] ?? '') ? 24 : 10;
    return { score: 100 + startBonus - Math.min(subIdx, 30), indices };
  }

  // Subsequence fuzzy match
  const indices: number[] = [];
  let ti = 0;
  let score = 0;
  let prev = -2;
  for (let si = 0; si < s.length && ti < t.length; si++) {
    if (s[si] === t[ti]) {
      indices.push(si);
      score += si === prev + 1 ? 12 : 4;
      if (si === 0 || /[\s._/@-]/.test(s[si - 1] ?? '')) score += 8;
      prev = si;
      ti++;
    }
  }
  return ti === t.length ? { score, indices } : null;
}

function highlightSegments(text: string, indices: readonly number[]): { text: string; hit: boolean }[] {
  if (indices.length === 0) return [{ text, hit: false }];
  const hitSet = new Set(indices);
  const out: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const hit = hitSet.has(i);
    const last = out[out.length - 1];
    if (last && last.hit === hit) last.text += text[i];
    else out.push({ text: text[i] ?? '', hit });
  }
  return out;
}

const allItems = computed<PaletteItem[]>(() => {
  // Touch schema version so cached tables update reactively without deep proxies
  void schemaIndexVersion.value;

  const items: PaletteItem[] = [
    {
      id: 'cmd-new-tab',
      group: 'command',
      groupLabel: '命令',
      label: '新建 SQL 查询标签页',
      hint: 'Ctrl+T',
      action: () => workspace.createQueryTab(),
    },
    {
      id: 'cmd-history',
      group: 'command',
      groupLabel: '命令',
      label: '查看 SQL 执行历史',
      hint: 'Ctrl+H',
      action: () => {
        ui.historyModalOpen = true;
      },
    },
    {
      id: 'cmd-check-update',
      group: 'command',
      groupLabel: '命令',
      label: '检查应用更新 (Check for Updates)',
      hint: updater.hasUnseenUpdate ? `v${updater.availableVersion}` : 'Update',
      action: () => {
        void updater.checkForUpdates({ silent: false });
      },
    },
    {
      id: 'cmd-clear-drafts',
      group: 'command',
      groupLabel: '命令',
      label: '清空本地历史与 SQL 草稿',
      hint: 'Privacy',
      action: () => {
        ui.requestConfirm({
          title: '清空本地历史与草稿',
          message: '将清空 AppData 中的所有 SQL 执行历史与自动保存的草稿 Tab。已保存的连接配置与系统密钥链密码会完整保留。',
          confirmLabel: '确认清空',
          danger: true,
          onConfirm: () => {
            void workspace.clearLocalHistoryAndDrafts();
          },
        });
      },
    },
    {
      id: 'cmd-transmuter',
      group: 'command',
      groupLabel: '命令',
      label: '打开文本转换工作台 (Mithril Transmuter)',
      hint: 'Ctrl+Shift+T',
      action: () => {
        transmuter.openTransmuter();
      },
    },
    {
      id: 'cmd-refresh-cache',
      group: 'command',
      groupLabel: '命令',
      label: '刷新当前连接 Schema 补全缓存',
      hint: 'Cache',
      action: () => {
        const cid = workspace.activeQueryTab?.connectionId ?? connStore.connections[0]?.id;
        if (cid) void connStore.refreshSchemaCache(cid);
        else ui.addToast('请先添加一个数据库连接', 'warn');
      },
    },
    {
      id: 'cmd-mount-scripts',
      group: 'command',
      groupLabel: '命令',
      label: '挂载本地 .sql 脚本目录',
      hint: 'Git',
      action: () => {
        ui.sidebarMode = 'scripts';
        void scriptsStore.mountFolder();
      },
    },
    {
      id: 'cmd-theme-mithril',
      group: 'command',
      groupLabel: '主题',
      label: '切换主题：✦ Mithril 秘银星穹',
      hint: ui.theme === 'mithril' ? '当前' : 'Theme',
      action: () => ui.applyTheme('mithril'),
    },
    {
      id: 'cmd-theme-dark',
      group: 'command',
      groupLabel: '主题',
      label: '切换主题：Dark 夜影极简',
      hint: ui.theme === 'dark' ? '当前' : 'Theme',
      action: () => ui.applyTheme('dark'),
    },
    {
      id: 'cmd-theme-light',
      group: 'command',
      groupLabel: '主题',
      label: '切换主题：Light 蔚蓝铂银',
      hint: ui.theme === 'light' ? '当前' : 'Theme',
      action: () => ui.applyTheme('light'),
    },
    {
      id: 'cmd-decor-toggle',
      group: 'command',
      groupLabel: '主题',
      label: ui.decorEnabled ? '开启「办公极简模式」（隐藏装饰）' : '恢复「秘银精致装饰」',
      hint: ui.decorEnabled ? 'Minimal' : 'Rich',
      action: () => ui.toggleDecor(),
    },
    {
      id: 'cmd-sidebar',
      group: 'command',
      groupLabel: '命令',
      label: ui.sidebarCollapsed ? '展开左侧边栏' : '折叠左侧边栏',
      hint: 'Ctrl+B',
      action: () => ui.toggleSidebar(),
    },
    {
      id: 'cmd-disconnect-all',
      group: 'command',
      groupLabel: '内存',
      label: '断开全部连接池与 SSH 隧道释放内存',
      hint: 'GC',
      action: () => {
        void apiDisconnectAllConnections()
          .then(() => ui.addToast('已断开全部连接池与 SSH 隧道', 'success', 1800))
          .catch((err) => ui.addToast(`断开失败: ${String(err)}`, 'error', 2800));
      },
    },
    {
      id: 'cmd-new-conn',
      group: 'command',
      groupLabel: '命令',
      label: '新建数据库连接',
      hint: 'Connection',
      action: () => ui.openNewConnectionModal(),
    },
  ];

  for (const conn of connStore.connections) {
    items.push({
      id: `conn-${conn.id}`,
      group: 'connection',
      groupLabel: '连接',
      label: conn.name,
      sublabel: formatConnectionEndpoint(conn),
      hint: ENGINE_META[conn.engine].short,
      accent: getConnectionAccent(conn.env, conn.color),
      action: () => {
        const qTab = workspace.activeQueryTab;
        if (qTab) {
          workspace.updateTabConnection(qTab.id, conn.id);
          ui.addToast(`当前 Tab 已切换至 ${conn.name}`, 'info', 1600);
        } else {
          workspace.createQueryTab({ connectionId: conn.id });
        }
      },
    });
  }

  // Merge tables from both SQLite schema cache index & currently expanded tree
  const seenTables = new Set<string>();
  for (const tb of getAllCachedTables()) {
    const key = `${tb.connectionId}::${tb.database}::${tb.name}`;
    if (seenTables.has(key)) continue;
    seenTables.add(key);
    const conn = connStore.getById(tb.connectionId);
    items.push({
      id: `tb-${key}`,
      group: 'table',
      groupLabel: '表结构',
      label: tb.name,
      sublabel: `${conn?.name ?? tb.connectionId} / ${tb.database}`,
      hint: 'DDL',
      accent: conn ? getConnectionAccent(conn.env, conn.color) : undefined,
      action: () => workspace.openSchemaTab(tb.connectionId, tb.database, tb.name),
    });
  }

  for (const [key, tables] of Object.entries(connStore.tablesByDbKey)) {
    const [connId, dbName] = key.split('::');
    if (!connId || !dbName) continue;
    const conn = connStore.getById(connId);
    for (const tb of tables) {
      const fullKey = `${connId}::${dbName}::${tb.name}`;
      if (seenTables.has(fullKey)) continue;
      seenTables.add(fullKey);
      items.push({
        id: `tb-${fullKey}`,
        group: 'table',
        groupLabel: '表结构',
        label: tb.name,
        sublabel: `${conn?.name ?? connId} / ${dbName}`,
        hint: 'DDL',
        accent: conn ? getConnectionAccent(conn.env, conn.color) : undefined,
        action: () => workspace.openSchemaTab(connId, dbName, tb.name),
      });
    }
  }

  for (const file of scriptsStore.flattenFiles()) {
    items.push({
      id: `script-${file.path}`,
      group: 'script',
      groupLabel: '脚本',
      label: file.name,
      sublabel: file.path,
      hint: '.sql',
      action: () => void workspace.openScriptTab(file),
    });
  }

  for (const h of recentHistory.value) {
    const singleLine = h.sql.replace(/\s+/g, ' ').trim().slice(0, 96);
    const conn = connStore.getById(h.connectionId);
    items.push({
      id: `hist-${h.id}`,
      group: 'history',
      groupLabel: '历史',
      label: singleLine || h.sql,
      sublabel: `${conn?.name ?? h.connectionId}${h.database ? ` / ${h.database}` : ''} · ${h.elapsedMs}ms`,
      hint: h.status === 'ok' ? 'OK' : h.status.toUpperCase(),
      accent: conn ? getConnectionAccent(conn.env, conn.color) : undefined,
      action: () =>
        workspace.createQueryTab({
          connectionId: h.connectionId,
          database: h.database ?? undefined,
          title: '历史查询',
          sql: h.sql,
        }),
    });
  }

  return items;
});

const filteredItems = computed<ScoredItem[]>(() => {
  const raw = query.value.trim();
  let groupFilter: PaletteItem['group'] | null = null;
  let term = raw;

  if (raw.startsWith('>')) {
    groupFilter = 'command';
    term = raw.slice(1).trim();
  } else if (raw.startsWith('#')) {
    groupFilter = 'connection';
    term = raw.slice(1).trim();
  } else if (raw.startsWith('@')) {
    groupFilter = 'table';
    term = raw.slice(1).trim();
  } else if (raw.startsWith('/')) {
    groupFilter = 'script';
    term = raw.slice(1).trim();
  } else if (raw.startsWith('!')) {
    groupFilter = 'history';
    term = raw.slice(1).trim();
  }

  const scored: ScoredItem[] = [];
  for (const item of allItems.value) {
    if (groupFilter && item.group !== groupFilter) continue;
    if (!term) {
      // Keep unfiltered list tidy by hiding broad history entries unless `!` prefix is used
      if (item.group === 'history' && !groupFilter) continue;
      scored.push({ item, score: 0, matchIndices: [] });
      continue;
    }
    const labelHit = fuzzyMatch(term, item.label);
    if (labelHit) {
      scored.push({ item, score: labelHit.score + 20, matchIndices: labelHit.indices });
      continue;
    }
    const subHit = item.sublabel ? fuzzyMatch(term, item.sublabel) : null;
    if (subHit) {
      scored.push({ item, score: subHit.score, matchIndices: [] });
    }
  }

  if (term) {
    scored.sort((a, b) => b.score - a.score);
  }
  return scored.slice(0, 60);
});

watch(
  () => ui.commandPaletteOpen,
  async (open) => {
    if (open) {
      query.value = '';
      activeIndex.value = 0;
      void apiListQueryHistory(undefined, 20)
        .then((list) => {
          recentHistory.value = list;
        })
        .catch(() => {
          recentHistory.value = [];
        });
      await nextTick();
      inputRef.value?.focus();
    }
  },
);

watch(query, () => {
  activeIndex.value = 0;
});

function close() {
  ui.commandPaletteOpen = false;
}

function executeItem(entry: ScoredItem | undefined) {
  if (!entry) return;
  close();
  entry.item.action();
}

function onKeyDown(e: KeyboardEvent) {
  const len = filteredItems.value.length;
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    if (len > 0) activeIndex.value = (activeIndex.value + 1) % len;
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    if (len > 0) activeIndex.value = (activeIndex.value - 1 + len) % len;
  } else if (e.key === 'Enter') {
    e.preventDefault();
    executeItem(filteredItems.value[activeIndex.value]);
  }
}
</script>

<template>
  <Transition name="fade">
    <div
      v-if="ui.commandPaletteOpen"
      class="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] px-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="close"
    >
      <div
        class="relative w-full max-w-[580px] rounded-xl border overflow-hidden flex flex-col"
        style="background-color: var(--bg-elevated); border-color: var(--border-strong); box-shadow: var(--shadow-modal);"
      >
        <span
          v-if="ui.theme === 'mithril' && ui.decorEnabled"
          class="absolute top-0 left-0 right-0 h-[1.5px] pointer-events-none"
          style="background: var(--prism-gradient);"
        ></span>

        <!-- Input -->
        <div
          class="h-[46px] px-3.5 border-b flex items-center gap-2.5 shrink-0"
          style="border-color: var(--border-subtle);"
        >
          <Search class="w-4 h-4 text-[var(--text-muted)] shrink-0" />
          <input
            ref="inputRef"
            v-model="query"
            type="text"
            placeholder="模糊搜索，或前缀 > 命令 · # 连接 · @ 表 · / 脚本 · ! 历史"
            class="flex-1 bg-transparent text-[13.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
            @keydown="onKeyDown"
          />
          <kbd
            class="text-[10px] font-mono-code px-1.5 py-0.5 rounded border text-[var(--text-muted)]"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >
            ESC
          </kbd>
        </div>

        <!-- Results -->
        <div class="max-h-[340px] overflow-y-auto p-1.5 space-y-0.5">
          <div
            v-if="filteredItems.length === 0"
            class="py-10 text-center text-[12px] text-[var(--text-muted)]"
          >
            未找到匹配结果
          </div>

          <button
            v-for="(entry, idx) in filteredItems"
            :key="entry.item.id"
            type="button"
            class="w-full px-2.5 py-2 rounded-lg flex items-center gap-2.5 text-left transition-colors"
            :style="idx === activeIndex ? { backgroundColor: 'var(--accent-soft)' } : {}"
            @mouseenter="activeIndex = idx"
            @click="executeItem(entry)"
          >
            <div class="w-5 h-5 rounded flex items-center justify-center shrink-0 text-[var(--text-muted)]">
              <SunMoon v-if="entry.item.id.startsWith('cmd-theme-')" class="w-3.5 h-3.5" />
              <Plus v-else-if="entry.item.id === 'cmd-new-tab'" class="w-3.5 h-3.5" />
              <History v-else-if="entry.item.id === 'cmd-history' || entry.item.group === 'history'" class="w-3.5 h-3.5" :style="{ color: entry.item.accent }" />
              <RefreshCw v-else-if="entry.item.id === 'cmd-refresh-cache'" class="w-3.5 h-3.5" />
              <FolderPlus v-else-if="entry.item.id === 'cmd-mount-scripts'" class="w-3.5 h-3.5" />
              <Unplug v-else-if="entry.item.id === 'cmd-disconnect-all'" class="w-3.5 h-3.5" />
              <Command v-else-if="entry.item.group === 'command'" class="w-3.5 h-3.5" />
              <Database
                v-else-if="entry.item.group === 'connection'"
                class="w-3.5 h-3.5"
                :style="{ color: entry.item.accent }"
              />
              <Table2
                v-else-if="entry.item.group === 'table'"
                class="w-3.5 h-3.5"
                :style="{ color: entry.item.accent }"
              />
              <FileCode2 v-else class="w-3.5 h-3.5" style="color: var(--accent);" />
            </div>

            <div class="flex-1 min-w-0">
              <div class="flex items-center gap-2">
                <span class="text-[12.5px] font-medium text-[var(--text-primary)] truncate">
                  <template v-for="(seg, si) in highlightSegments(entry.item.label, entry.matchIndices)" :key="si">
                    <span v-if="seg.hit" style="color: var(--accent);">{{ seg.text }}</span>
                    <template v-else>{{ seg.text }}</template>
                  </template>
                </span>
                <span
                  class="text-[9.5px] px-1 rounded text-[var(--text-muted)] shrink-0"
                  style="background-color: var(--bg-surface);"
                >
                  {{ entry.item.groupLabel }}
                </span>
              </div>
              <div
                v-if="entry.item.sublabel"
                class="text-[11px] font-mono-code text-[var(--text-muted)] truncate"
              >
                {{ entry.item.sublabel }}
              </div>
            </div>

            <span class="text-[10.5px] font-mono-code text-[var(--text-muted)] shrink-0">
              {{ entry.item.hint }}
            </span>
          </button>
        </div>

        <!-- Footer Hints -->
        <div
          class="h-[28px] px-3.5 border-t flex items-center justify-between text-[10.5px] text-[var(--text-muted)]"
          style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-3 font-mono-code">
            <span>↑↓ 移动</span>
            <span>Enter 执行</span>
            <span>&gt; # @ / ! 分类</span>
          </div>
          <span>MithrilSQL</span>
        </div>
      </div>
    </div>
  </Transition>
</template>
