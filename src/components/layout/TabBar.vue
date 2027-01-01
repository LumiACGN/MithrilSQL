<script setup lang="ts">
import { Plus, Table2, TableProperties, X } from 'lucide-vue-next';
import { getConnectionAccent } from '@/types/connection';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const ui = useUiStore();
const workspace = useWorkspaceStore();
const connStore = useConnectionsStore();

function tabAccent(connId: string): string {
  const conn = connStore.getById(connId);
  if (!conn) return 'var(--accent)';
  return getConnectionAccent(conn.env, conn.color);
}

function tabTopBarBackground(connId: string): string {
  const conn = connStore.getById(connId);
  // Always keep stark crimson bar on PROD instances for maximum anti-mistake clarity
  if (conn?.env === 'prod') return 'var(--env-prod)';
  if (ui.theme === 'mithril' && ui.decorEnabled) return 'var(--prism-gradient)';
  return tabAccent(connId);
}
</script>

<template>
  <div
    v-if="workspace.tabs.length > 0"
    class="h-[34px] shrink-0 flex items-center border-b select-none overflow-x-auto"
    style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
  >
    <div class="flex items-center h-full min-w-0">
      <div
        v-for="tab in workspace.tabs"
        :key="tab.id"
        class="group relative h-full px-3 flex items-center gap-2 border-r cursor-pointer text-[12px] shrink-0 transition-colors"
        :class="
          tab.id === workspace.activeTabId
            ? 'text-[var(--text-primary)] font-medium'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
        "
        :style="{
          backgroundColor: tab.id === workspace.activeTabId ? 'var(--bg-app)' : 'transparent',
          borderColor: 'var(--border-subtle)',
          boxShadow: tab.id === workspace.activeTabId ? 'var(--surface-highlight)' : 'none',
        }"
        @click="workspace.selectTab(tab.id)"
        @auxclick.middle.prevent="workspace.closeTab(tab.id)"
      >
        <!-- Active Top Prism / Environment Accent Line -->
        <span
          v-if="tab.id === workspace.activeTabId"
          class="absolute top-0 left-0 right-0 h-[2px]"
          :style="{ background: tabTopBarBackground(tab.connectionId) }"
        ></span>

        <TableProperties
          v-if="tab.kind === 'schema'"
          class="w-3.5 h-3.5 shrink-0"
          :style="{ color: tabAccent(tab.connectionId) }"
          :stroke-width="1.9"
        />
        <Table2
          v-else-if="tab.kind === 'query' && tab.mode === 'tableBrowse'"
          class="w-3.5 h-3.5 shrink-0"
          :style="{ color: tabAccent(tab.connectionId) }"
          :stroke-width="1.9"
        />
        <span
          v-else
          class="w-[6px] h-[6px] rounded-full shrink-0"
          :style="{ backgroundColor: tabAccent(tab.connectionId) }"
        ></span>

        <span class="max-w-[175px] truncate">{{ tab.title }}</span>

        <!-- Dirty dot vs Close icon -->
        <button
          type="button"
          title="关闭标签页 (Ctrl+W)"
          class="w-4 h-4 flex items-center justify-center rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-opacity"
          :class="
            tab.id === workspace.activeTabId || (tab.kind === 'query' && tab.dirty)
              ? 'opacity-100'
              : 'opacity-0 group-hover:opacity-100'
          "
          @click.stop="workspace.closeTab(tab.id)"
        >
          <span
            v-if="tab.kind === 'query' && tab.dirty"
            class="w-[6px] h-[6px] rounded-full bg-[var(--accent)] group-hover:hidden"
          ></span>
          <X
            class="w-3 h-3"
            :class="tab.kind === 'query' && tab.dirty ? 'hidden group-hover:block' : ''"
            :stroke-width="2"
          />
        </button>
      </div>
    </div>

    <button
      type="button"
      title="新建 SQL 查询 (Ctrl+T)"
      class="h-full px-2.5 flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors shrink-0"
      @click="workspace.createQueryTab()"
    >
      <Plus class="w-3.5 h-3.5" :stroke-width="2" />
    </button>
  </div>
</template>
