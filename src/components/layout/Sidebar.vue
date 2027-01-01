<script setup lang="ts">
import { computed, ref } from 'vue';
import { FolderPlus, Plus, Search, X } from 'lucide-vue-next';
import { useConnectionsStore } from '@/stores/connections';
import { useScriptsStore } from '@/stores/scripts';
import { useUiStore } from '@/stores/ui';
import ConnectionTree from './ConnectionTree.vue';
import ScriptTree from './ScriptTree.vue';

const ui = useUiStore();
const connStore = useConnectionsStore();
const scriptsStore = useScriptsStore();
const filterText = ref('');

const mysqlCount = computed(
  () => connStore.connections.filter((c) => c.engine === 'mysql').length,
);
const chCount = computed(
  () => connStore.connections.filter((c) => c.engine === 'clickhouse').length,
);
const duckCount = computed(
  () => connStore.connections.filter((c) => c.engine === 'duckdb').length,
);

function onPrimaryAction() {
  if (ui.sidebarMode === 'connections') {
    ui.openNewConnectionModal();
  } else {
    void scriptsStore.mountFolder();
  }
}
</script>

<template>
  <aside
    class="shrink-0 flex flex-col select-none min-h-0"
    :style="{
      width: `${ui.sidebarWidth}px`,
      backgroundColor: 'var(--bg-sidebar)',
    }"
  >
    <!-- Segmented Switcher + Add Action -->
    <div class="p-2 pb-1.5 flex items-center gap-1.5 shrink-0">
      <div
        class="flex-1 grid grid-cols-2 p-[2px] rounded-md border text-[11.5px] font-medium"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
      >
        <button
          type="button"
          class="py-[3px] rounded-[4px] transition-all"
          :class="
            ui.sidebarMode === 'connections'
              ? 'text-[var(--text-primary)] shadow-xs'
              : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
          "
          :style="ui.sidebarMode === 'connections' ? { backgroundColor: 'var(--bg-surface)' } : {}"
          @click="ui.sidebarMode = 'connections'"
        >
          连接
        </button>
        <button
          type="button"
          class="py-[3px] rounded-[4px] transition-all"
          :class="
            ui.sidebarMode === 'scripts'
              ? 'text-[var(--text-primary)] shadow-xs'
              : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
          "
          :style="ui.sidebarMode === 'scripts' ? { backgroundColor: 'var(--bg-surface)' } : {}"
          @click="ui.sidebarMode = 'scripts'"
        >
          脚本
        </button>
      </div>

      <button
        type="button"
        :title="ui.sidebarMode === 'connections' ? '新建数据库连接' : '挂载本地脚本目录'"
        class="w-[26px] h-[26px] shrink-0 flex items-center justify-center rounded-md border transition-colors text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="onPrimaryAction"
      >
        <Plus v-if="ui.sidebarMode === 'connections'" class="w-3.5 h-3.5" :stroke-width="2" />
        <FolderPlus v-else class="w-3.5 h-3.5" :stroke-width="1.8" />
      </button>
    </div>

    <!-- Instant Filter Input -->
    <div class="px-2 pb-2 shrink-0">
      <div class="relative">
        <Search
          class="w-3.5 h-3.5 absolute left-2 top-1/2 -translate-y-1/2 text-[var(--text-muted)] pointer-events-none"
          :stroke-width="2"
        />
        <input
          v-model="filterText"
          type="text"
          :placeholder="ui.sidebarMode === 'connections' ? '过滤实例、库或表...' : '过滤 .sql 脚本...'"
          class="w-full h-[26px] pl-7 pr-6 rounded-md border text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)] transition-colors"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        />
        <button
          v-if="filterText"
          type="button"
          class="absolute right-1.5 top-1/2 -translate-y-1/2 p-0.5 rounded hover:bg-[var(--bg-hover)] text-[var(--text-muted)]"
          @click="filterText = ''"
        >
          <X class="w-3 h-3" />
        </button>
      </div>
    </div>

    <!-- Scrollable Tree Area -->
    <div class="flex-1 overflow-y-auto px-1.5 pb-3 min-h-0">
      <ConnectionTree v-if="ui.sidebarMode === 'connections'" :filter="filterText" />
      <ScriptTree v-else :filter="filterText" />
    </div>

    <!-- Sleek Engine Readiness Footer (eliminates empty vertical void) -->
    <div
      class="h-[30px] shrink-0 px-2.5 border-t flex items-center justify-between text-[10.5px] font-mono-code text-[var(--text-muted)]"
      style="border-color: var(--border-subtle); background-color: var(--bg-sidebar);"
    >
      <div class="flex items-center gap-2.5">
        <span class="inline-flex items-center gap-1" title="MySQL 已配置实例数">
          <span class="w-[5px] h-[5px] rounded-full" style="background-color: var(--engine-mysql);"></span>
          <span>MY {{ mysqlCount }}</span>
        </span>
        <span class="inline-flex items-center gap-1" title="ClickHouse 已配置实例数">
          <span class="w-[5px] h-[5px] rounded-full" style="background-color: var(--engine-clickhouse);"></span>
          <span>CH {{ chCount }}</span>
        </span>
        <span class="inline-flex items-center gap-1" title="DuckDB 已配置实例数">
          <span class="w-[5px] h-[5px] rounded-full" style="background-color: var(--engine-duckdb);"></span>
          <span>DK {{ duckCount }}</span>
        </span>
      </div>

      <span class="text-[10px] opacity-80">
        {{ ui.sidebarMode === 'scripts' ? `${scriptsStore.roots.length} 文件夹` : 'SSH · SQLite' }}
      </span>
    </div>
  </aside>
</template>
