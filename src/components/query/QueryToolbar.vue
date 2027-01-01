<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  AlertTriangle,
  AlignLeft,
  Check,
  ChevronDown,
  Database,
  History,
  Loader2,
  Lock,
  Play,
  Route,
  Save,
  Search,
  Square,
} from 'lucide-vue-next';
import { ENGINE_META, ENV_META, formatConnectionEndpoint, getConnectionAccent } from '@/types/connection';
import { LIMIT_OPTIONS, type LimitOption } from '@/types/query';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const emit = defineEmits<{
  run: [];
  explain: [];
  format: [];
}>();

const ui = useUiStore();
const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();

const tab = computed(() => workspace.activeQueryTab);
const activeConn = computed(() =>
  tab.value ? connStore.getById(tab.value.connectionId) : undefined,
);
const databases = computed(() =>
  tab.value ? (connStore.databasesByConn[tab.value.connectionId] ?? []) : [],
);

const openMenu = ref<'conn' | 'db' | 'limit' | null>(null);
const connSearch = ref('');
const rootRef = ref<HTMLElement | null>(null);

const filteredConnections = computed(() => {
  const q = connSearch.value.trim().toLowerCase();
  if (!q) return connStore.connections;
  return connStore.connections.filter(
    (c) =>
      c.name.toLowerCase().includes(q) ||
      c.host.toLowerCase().includes(q) ||
      c.engine.includes(q),
  );
});

const currentLimitLabel = computed(() => {
  const limit = tab.value?.limit ?? 200;
  return LIMIT_OPTIONS.find((o) => o.value === limit)?.label ?? 'LIMIT 200';
});

function toggleMenu(menu: 'conn' | 'db' | 'limit') {
  if (openMenu.value === menu) {
    openMenu.value = null;
  } else {
    openMenu.value = menu;
    connSearch.value = '';
  }
}

function selectConnection(connId: string) {
  if (!tab.value) return;
  workspace.updateTabConnection(tab.value.id, connId);
  openMenu.value = null;
}

function selectDatabase(dbName: string) {
  if (!tab.value) return;
  workspace.updateTabDatabase(tab.value.id, dbName);
  openMenu.value = null;
}

function selectLimit(val: LimitOption) {
  if (!tab.value) return;
  workspace.setTabLimit(tab.value.id, val, false);
  openMenu.value = null;
  ui.addToast(`安全行数限制已设为 ${val === null ? '无限制' : `LIMIT ${val}`}`, 'info', 1400);
}

function onPrimaryButtonClick() {
  if (!tab.value) return;
  if (tab.value.isRunning) {
    void workspace.cancelActiveQuery();
  } else {
    emit('run');
  }
}

function handleOutsideClick(e: MouseEvent) {
  if (!openMenu.value) return;
  if (rootRef.value && !rootRef.value.contains(e.target as Node)) {
    openMenu.value = null;
  }
}

onMounted(() => document.addEventListener('mousedown', handleOutsideClick));
onBeforeUnmount(() => document.removeEventListener('mousedown', handleOutsideClick));
</script>

<template>
  <div
    v-if="tab"
    ref="rootRef"
    class="relative h-[38px] shrink-0 px-2.5 border-b flex items-center justify-between gap-2 select-none"
    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
  >
    <!-- Ultra-thin environment color hairline -->
    <span
      v-if="activeConn"
      class="absolute left-0 right-0 top-0 h-[1.5px] opacity-65 pointer-events-none"
      :style="{ backgroundColor: getConnectionAccent(activeConn.env, activeConn.color) }"
    ></span>

    <!-- Left Controls -->
    <div class="flex items-center gap-1.5 min-w-0">
      <!-- In-place Run / Stop Button (Cold-Forged Mithril Primary CTA) -->
      <button
        type="button"
        class="hud-chamfer h-[26px] px-3 text-[12px] flex items-center gap-1.5 shrink-0"
        :class="
          tab.isRunning
            ? 'font-medium text-white transition-colors duration-150'
            : 'btn-primary font-semibold'
        "
        :style="
          tab.isRunning
            ? { backgroundColor: 'var(--env-prod)', boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.22)' }
            : {}
        "
        @click="onPrimaryButtonClick"
      >
        <template v-if="tab.isRunning">
          <Loader2 class="w-3 h-3 animate-spin" />
          <Square class="w-2.5 h-2.5 fill-current" />
          <span>停止</span>
          <span class="font-mono-code text-[10.5px] opacity-90">
            {{ (tab.runningElapsedMs / 1000).toFixed(1) }}s · Esc
          </span>
        </template>
        <template v-else>
          <span v-if="ui.decorEnabled && ui.theme === 'mithril'" class="text-[9.5px] leading-none opacity-95">✦</span>
          <Play v-else class="w-3 h-3 fill-current" />
          <span>运行</span>
          <span class="hidden md:inline font-mono-code text-[10px] opacity-85">Ctrl+Enter</span>
        </template>
      </button>

      <!-- Compact EXPLAIN Trigger -->
      <button
        v-if="tab.mode === 'sql'"
        type="button"
        :disabled="tab.isRunning"
        title="分析当前语句执行计划 (Ctrl+Shift+E)"
        class="h-[26px] px-2 rounded-md border flex items-center gap-1 text-[11.5px] font-medium transition-colors hover:border-[var(--accent)] hover:text-[var(--accent)] text-[var(--text-secondary)] shrink-0 disabled:opacity-45"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="emit('explain')"
      >
        <Route class="w-3 h-3 shrink-0" :stroke-width="1.9" />
        <span class="font-mono-code text-[10.5px]">EXPLAIN</span>
      </button>

      <div class="w-[1px] h-4 mx-0.5 shrink-0" style="background-color: var(--border-subtle);"></div>

      <!-- Custom Searchable Connection Popover -->
      <div class="relative">
        <button
          type="button"
          class="h-[26px] px-2 rounded-md border flex items-center gap-1.5 text-[12px] font-medium transition-colors hover:border-[var(--border-strong)] max-w-[230px]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle); color: var(--text-primary);"
          @click="toggleMenu('conn')"
        >
          <span
            v-if="activeConn"
            class="text-[9.5px] font-mono-code font-semibold px-1 rounded shrink-0"
            :style="{
              color: ENGINE_META[activeConn.engine].colorVar,
              backgroundColor: ENGINE_META[activeConn.engine].softVar,
            }"
          >
            {{ ENGINE_META[activeConn.engine].short }}
          </span>
          <span class="truncate">{{ activeConn?.name ?? '选择连接' }}</span>
          <span
            v-if="activeConn?.readOnlyGuard"
            class="inline-flex items-center gap-0.5 text-[9px] font-mono-code font-semibold px-1 py-[0.5px] rounded shrink-0 border"
            style="color: var(--env-bi); background-color: var(--env-bi-soft); border-color: var(--border-subtle);"
            title="已开启只读保护"
          >
            <Lock class="w-2.5 h-2.5" />
            RO
          </span>
          <ChevronDown class="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0" />
        </button>

        <div
          v-if="openMenu === 'conn'"
          class="absolute left-0 top-[30px] z-40 w-[290px] rounded-lg p-1.5 border"
          style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
        >
          <div class="relative mb-1.5">
            <Search class="w-3.5 h-3.5 absolute left-2 top-1/2 -translate-y-1/2 text-[var(--text-muted)]" />
            <input
              v-model="connSearch"
              type="text"
              placeholder="搜索连接实例..."
              class="w-full h-[26px] pl-7 pr-2 rounded-md border text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              autofocus
            />
          </div>
          <div class="max-h-[240px] overflow-y-auto space-y-0.5">
            <button
              v-for="conn in filteredConnections"
              :key="conn.id"
              type="button"
              class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left transition-colors hover:bg-[var(--bg-hover)]"
              :style="
                conn.id === tab.connectionId ? { backgroundColor: 'var(--accent-soft)' } : {}
              "
              @click="selectConnection(conn.id)"
            >
              <span
                class="w-[6px] h-[6px] rounded-full shrink-0"
                :style="{ backgroundColor: getConnectionAccent(conn.env, conn.color) }"
              ></span>
              <div class="flex-1 min-w-0">
                <div class="flex items-center gap-1.5">
                  <span class="text-[12px] font-medium text-[var(--text-primary)] truncate">
                    {{ conn.name }}
                  </span>
                  <span
                    class="text-[9px] font-mono-code font-semibold px-1 rounded shrink-0"
                    :style="{
                      color: ENV_META[conn.env].colorVar,
                      backgroundColor: ENV_META[conn.env].softVar,
                    }"
                  >
                    {{ ENV_META[conn.env].label }}
                  </span>
                  <span
                    v-if="conn.readOnlyGuard"
                    class="inline-flex items-center gap-0.5 text-[8.5px] font-mono-code font-semibold px-1 rounded shrink-0"
                    style="color: var(--env-bi); background-color: var(--env-bi-soft);"
                  >
                    RO
                  </span>
                </div>
                <div class="text-[10.5px] font-mono-code text-[var(--text-muted)] truncate">
                  {{ formatConnectionEndpoint(conn) }} · {{ conn.engine }}
                </div>
              </div>
              <Check
                v-if="conn.id === tab.connectionId"
                class="w-3.5 h-3.5 text-[var(--accent)] shrink-0"
              />
            </button>
          </div>
        </div>
      </div>

      <!-- Custom Database Popover -->
      <div class="relative">
        <button
          type="button"
          class="h-[26px] px-2 rounded-md border flex items-center gap-1.5 text-[12px] font-mono-code transition-colors hover:border-[var(--border-strong)] max-w-[160px]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle); color: var(--text-secondary);"
          @click="toggleMenu('db')"
        >
          <Database class="w-3 h-3 text-[var(--text-muted)] shrink-0" />
          <span class="truncate">{{ tab.database }}</span>
          <ChevronDown class="w-3 h-3 text-[var(--text-muted)] shrink-0" />
        </button>

        <div
          v-if="openMenu === 'db'"
          class="absolute left-0 top-[30px] z-40 w-[200px] rounded-lg p-1 border max-h-[240px] overflow-y-auto"
          style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
        >
          <button
            v-for="db in databases"
            :key="db.name"
            type="button"
            class="w-full px-2 py-1.5 rounded-md flex items-center justify-between text-[12px] font-mono-code hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
            :style="db.name === tab.database ? { backgroundColor: 'var(--accent-soft)' } : {}"
            @click="selectDatabase(db.name)"
          >
            <span class="truncate">{{ db.name }}</span>
            <Check
              v-if="db.name === tab.database"
              class="w-3.5 h-3.5 text-[var(--accent)] shrink-0"
            />
          </button>
        </div>
      </div>

      <!-- Read-Only / PROD Safety Pill -->
      <span
        v-if="activeConn?.readOnlyGuard"
        class="hidden lg:inline-flex items-center gap-1 h-[22px] px-2 rounded text-[10.5px] font-medium shrink-0 border"
        style="color: var(--env-bi); background-color: var(--env-bi-soft); border-color: var(--border-subtle);"
        title="仅放行 SELECT / WITH / SHOW / DESC / EXPLAIN / USE"
      >
        <Lock class="w-3 h-3" />
        只读保护 (RO)
      </span>
      <span
        v-else-if="activeConn?.env === 'prod'"
        class="hidden lg:inline-flex items-center gap-1 h-[22px] px-2 rounded text-[10.5px] font-medium shrink-0"
        style="color: var(--env-prod); background-color: var(--env-prod-soft);"
      >
        <AlertTriangle class="w-3 h-3" />
        生产实例 · 写操作二次确认
      </span>
    </div>

    <!-- Right Controls -->
    <div class="flex items-center gap-1 shrink-0">
      <button
        v-if="tab.scriptPath"
        type="button"
        title="保存脚本 (Ctrl+S)"
        class="h-[26px] px-2 rounded-md flex items-center gap-1 text-[11.5px] transition-colors hover:bg-[var(--bg-hover)]"
        :class="tab.dirty ? 'text-[var(--accent)] font-medium' : 'text-[var(--text-secondary)]'"
        @click="workspace.saveActiveScript()"
      >
        <Save class="w-3.5 h-3.5" :stroke-width="1.8" />
        <span class="hidden md:inline">{{ tab.dirty ? '保存*' : '保存' }}</span>
      </button>

      <button
        type="button"
        title="SQL 执行历史 (Ctrl+H)"
        class="h-[26px] px-2 rounded-md flex items-center gap-1 text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors"
        @click="ui.historyModalOpen = true"
      >
        <History class="w-3.5 h-3.5" :stroke-width="1.8" />
        <span class="hidden lg:inline">历史</span>
      </button>

      <button
        type="button"
        title="格式化 SQL 关键字"
        class="h-[26px] px-2 rounded-md flex items-center gap-1 text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors"
        @click="emit('format')"
      >
        <AlignLeft class="w-3.5 h-3.5" :stroke-width="1.8" />
        <span class="hidden md:inline">格式化</span>
      </button>

      <!-- Safe LIMIT Popover -->
      <div class="relative">
        <button
          type="button"
          title="默认安全行数限制（防爆内存）"
          class="h-[26px] px-2 rounded-md border text-[11px] font-mono-code flex items-center gap-1 transition-colors hover:border-[var(--border-strong)]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle); color: var(--text-secondary);"
          @click="toggleMenu('limit')"
        >
          <span>{{ currentLimitLabel }}</span>
          <ChevronDown class="w-3 h-3 text-[var(--text-muted)]" />
        </button>

        <div
          v-if="openMenu === 'limit'"
          class="absolute right-0 top-[30px] z-40 w-[132px] rounded-lg p-1 border"
          style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
        >
          <button
            v-for="opt in LIMIT_OPTIONS"
            :key="String(opt.value)"
            type="button"
            class="w-full px-2 py-1.5 rounded-md flex items-center justify-between text-[11.5px] font-mono-code hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
            :style="tab.limit === opt.value ? { backgroundColor: 'var(--accent-soft)' } : {}"
            @click="selectLimit(opt.value)"
          >
            <span>{{ opt.label }}</span>
            <Check
              v-if="tab.limit === opt.value"
              class="w-3 h-3 text-[var(--accent)]"
            />
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
