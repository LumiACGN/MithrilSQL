<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { SchemaCacheSnapshot } from '@/types/ipc';
import { apiGetProcessMemoryMb, isTauriRuntime } from '@/api/tauri';
import { updateSchemaIndex } from '@/composables/useSchemaIndex';
import { useShortcuts } from '@/composables/useShortcuts';
import { useSplitter } from '@/composables/useSplitter';
import { useTheme } from '@/composables/useTheme';
import { useConnectionsStore } from '@/stores/connections';
import { useScriptsStore } from '@/stores/scripts';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore } from '@/stores/ui';
import { useUpdaterStore } from '@/stores/updater';
import { useWorkspaceStore } from '@/stores/workspace';
import TitleBar from '@/components/layout/TitleBar.vue';
import Sidebar from '@/components/layout/Sidebar.vue';
import TabBar from '@/components/layout/TabBar.vue';
import StatusBar from '@/components/layout/StatusBar.vue';
import EmptyWorkspace from '@/components/layout/EmptyWorkspace.vue';
import QueryToolbar from '@/components/query/QueryToolbar.vue';
import SqlEditor from '@/components/query/SqlEditor.vue';
import ResultPane from '@/components/query/ResultPane.vue';
import TableSchemaView from '@/components/schema/TableSchemaView.vue';
import CommandPalette from '@/components/overlays/CommandPalette.vue';
import HistoryModal from '@/components/overlays/HistoryModal.vue';
import ConnectionModal from '@/components/overlays/ConnectionModal.vue';
import TransmuterModal from '@/components/overlays/TransmuterModal.vue';
import UpdateModal from '@/components/overlays/UpdateModal.vue';
import ConfirmDialog from '@/components/overlays/ConfirmDialog.vue';
import ToastContainer from '@/components/overlays/ToastContainer.vue';

const ui = useUiStore();
const connStore = useConnectionsStore();
const scriptsStore = useScriptsStore();
const transmuter = useTransmuterStore();
const updater = useUpdaterStore();
const workspace = useWorkspaceStore();

useTheme();
useShortcuts();

const sqlEditorRef = ref<InstanceType<typeof SqlEditor> | null>(null);
const workspaceAreaRef = ref<HTMLElement | null>(null);

const activeQueryTab = computed(() => workspace.activeQueryTab);
const activeConn = computed(() =>
  activeQueryTab.value ? connStore.getById(activeQueryTab.value.connectionId) : undefined,
);

const anyOverlayOpen = computed(
  () =>
    ui.commandPaletteOpen ||
    ui.historyModalOpen ||
    ui.connectionModalOpen ||
    ui.confirmDialog.open ||
    transmuter.open ||
    updater.modalOpen,
);

watch(anyOverlayOpen, async (open, prev) => {
  if (prev && !open) {
    await nextTick();
    if (
      activeQueryTab.value &&
      activeQueryTab.value.mode === 'sql' &&
      !activeQueryTab.value.resultMaximized
    ) {
      sqlEditorRef.value?.focus();
    }
  }
});

const sidebarSplit = useSplitter({
  axis: 'x',
  min: 190,
  max: 440,
  onResize: (w) => {
    ui.sidebarWidth = w;
  },
});

const editorSplit = useSplitter({
  axis: 'y',
  min: 110,
  max: 620,
  onResize: (h) => {
    const maxH = (workspaceAreaRef.value?.clientHeight ?? 760) - 160;
    ui.editorHeightPx = Math.min(Math.max(110, h), Math.max(140, maxH));
  },
});

function formatActiveSql() {
  const tab = activeQueryTab.value;
  if (!tab) return;
  const formatted = tab.sql
    .replace(
      /\b(select|from|where|and|or|order by|group by|having|limit|as|join|left join|right join|inner join|on|asc|desc|union all|distinct)\b/gi,
      (m) => m.toUpperCase(),
    )
    .trim();
  workspace.updateTabSql(tab.id, formatted);
  ui.addToast('SQL 关键字已格式化', 'success', 1400);
}

let ramTimer: number | undefined;
let unlistenSchema: UnlistenFn | undefined;
let disposed = false;

function handleBeforeUnload() {
  void workspace.flushWorkspaceDrafts();
}

onMounted(async () => {
  await connStore.loadAll();
  await scriptsStore.loadTree();
  await workspace.restoreDraftsOrWelcome();
  window.addEventListener('beforeunload', handleBeforeUnload);
  updater.initBackgroundCheck();

  if (isTauriRuntime() && !disposed) {
    const unlisten = await listen<SchemaCacheSnapshot>('schema:updated', (event) => {
      updateSchemaIndex(event.payload);
    });
    if (disposed) {
      unlisten();
    } else {
      unlistenSchema = unlisten;
    }
  }

  if (disposed) return;
  const refreshRam = async () => {
    try {
      ui.processRamMb = await apiGetProcessMemoryMb();
    } catch {
      // ignore
    }
  };
  void refreshRam();
  ramTimer = window.setInterval(refreshRam, 5000);
});

onBeforeUnmount(() => {
  disposed = true;
  updater.cleanup();
  window.removeEventListener('beforeunload', handleBeforeUnload);
  void workspace.flushWorkspaceDrafts();
  if (ramTimer !== undefined) window.clearInterval(ramTimer);
  unlistenSchema?.();
  unlistenSchema = undefined;
});
</script>

<template>
  <div class="h-screen w-screen flex flex-col overflow-hidden bg-[var(--bg-app)] text-[var(--text-primary)]">
    <!-- 1. Frameless TitleBar (34px) -->
    <TitleBar />

    <!-- 2. Main Area -->
    <div class="flex-1 flex min-h-0 overflow-hidden">
      <!-- Left Sidebar + Resizer -->
      <template v-if="!ui.sidebarCollapsed">
        <Sidebar />
        <div
          class="splitter-x"
          :class="{ 'is-dragging': sidebarSplit.isDragging.value }"
          @pointerdown="sidebarSplit.startDrag($event, ui.sidebarWidth)"
        ></div>
      </template>

      <!-- Workspace -->
      <main class="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden bg-[var(--bg-app)]">
        <TabBar />

        <!-- Query Tab Workspace -->
        <template v-if="activeQueryTab">
          <QueryToolbar
            @run="
              activeQueryTab.mode === 'tableBrowse'
                ? workspace.refreshResult(activeQueryTab.id)
                : activeQueryTab.resultMaximized
                  ? workspace.refreshResult(activeQueryTab.id)
                  : sqlEditorRef?.triggerRun()
            "
            @explain="
              activeQueryTab.resultMaximized
                ? workspace.explainQuery(activeQueryTab.id)
                : sqlEditorRef?.triggerExplain()
            "
            @format="formatActiveSql"
          />

          <div
            ref="workspaceAreaRef"
            class="flex-1 flex flex-col min-h-0 overflow-hidden relative"
          >
            <!-- Static 1.5px prism hairline while executing (zero heavy animation) -->
            <div
              v-if="activeQueryTab.isRunning"
              class="h-[1.5px] w-full shrink-0"
              style="background: var(--prism-gradient);"
            ></div>

            <!-- CodeMirror 6 Editor Pane (hidden in tableBrowse or resultMaximized modes) -->
            <template v-if="activeQueryTab.mode !== 'tableBrowse' && !activeQueryTab.resultMaximized">
              <div
                class="shrink-0 min-h-[110px] overflow-hidden relative"
                :style="{ height: `${ui.editorHeightPx}px` }"
              >
                <SqlEditor
                  ref="sqlEditorRef"
                  :tab-id="activeQueryTab.id"
                  :model-value="activeQueryTab.sql"
                  :connection-id="activeQueryTab.connectionId"
                  :database="activeQueryTab.database"
                  :engine="activeConn?.engine ?? 'mysql'"
                  :theme="ui.theme"
                  @update:model-value="workspace.updateTabSql(activeQueryTab.id, $event)"
                  @execute="workspace.executeQuery(activeQueryTab.id, $event)"
                  @explain="workspace.explainQuery(activeQueryTab.id, $event)"
                  @cursor-change="
                    (pos) => {
                      if (activeQueryTab) {
                        activeQueryTab.cursorLine = pos.line;
                        activeQueryTab.cursorCol = pos.col;
                      }
                    }
                  "
                />
              </div>

              <!-- Vertical Splitter -->
              <div
                class="splitter-y"
                :class="{ 'is-dragging': editorSplit.isDragging.value }"
                @pointerdown="editorSplit.startDrag($event, ui.editorHeightPx)"
              ></div>
            </template>

            <!-- Bottom Result Pane (Bidirectional Virtual Grid + Cell Inspector) -->
            <ResultPane />
          </div>
        </template>

        <!-- Schema / DDL Tab Workspace -->
        <TableSchemaView v-else-if="workspace.activeSchemaTab" />

        <!-- Empty State (SVG Mithril Magic Circle & 3-Layer Crystal Core) -->
        <EmptyWorkspace v-else />
      </main>
    </div>

    <!-- 3. Ultra-slim Status Bar (24px) -->
    <StatusBar />

    <!-- 4. Global Overlays -->
    <CommandPalette />
    <HistoryModal @insert-sql="(sql) => sqlEditorRef?.insertText(sql)" />
    <TransmuterModal />
    <ConnectionModal />
    <UpdateModal />
    <ConfirmDialog />
    <ToastContainer />
  </div>
</template>
