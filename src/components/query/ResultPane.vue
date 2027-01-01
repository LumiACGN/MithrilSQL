<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  Code2,
  Download,
  Filter,
  Loader2,
  Maximize2,
  Minimize2,
  RefreshCw,
  X,
} from 'lucide-vue-next';
import type { CellSelectionRange, LimitOption, PageSizeOption, SelectedCellRef } from '@/types/query';
import { computeSelectionStats } from '@/utils/gridSelection';
import { buildDisplayRowIndices } from '@/utils/gridSort';
import {
  downloadTextFile,
  formatResultAsCsv,
  formatResultAsInsertSql,
  formatResultAsJson,
} from '@/utils/export';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';
import VirtualDataGrid from './VirtualDataGrid.vue';
import CellInspector from './CellInspector.vue';
import ResultPaginationBar from './ResultPaginationBar.vue';

const ui = useUiStore();
const workspace = useWorkspaceStore();

const tab = computed(() => workspace.activeQueryTab);
const result = computed(() => workspace.activeResult);
const quickSchema = computed(() => workspace.activeQuickSchema);

const exportOpen = ref(false);
const exportMenuRef = ref<HTMLElement | null>(null);
const limitMenuOpen = ref(false);
const limitMenuRef = ref<HTMLElement | null>(null);
const selectionRange = ref<CellSelectionRange | null>(null);

// Reset selection range whenever result slice or active tab changes
watch([result, () => tab.value?.id], () => {
  selectionRange.value = null;
});

/**
 * Filter & sort over row indices only — the underlying frozen `QueryResult.rows`
 * matrix is NEVER cloned or wrapped in Vue reactivity!
 * In `tableBrowse` mode, sorting is server-side so we preserve backend order.
 */
const displayRowIndices = computed<readonly number[]>(() => {
  const res = result.value;
  const qTab = tab.value;
  if (!res || !qTab) return [];
  const localSortCol = qTab.mode === 'sql' ? qTab.sortCol : null;
  return buildDisplayRowIndices(res, qTab.gridFilter, localSortCol, qTab.sortDir);
});

const effectiveSortCol = computed<number | null>(() => {
  const qTab = tab.value;
  const res = result.value;
  if (!qTab || !res) return null;
  if (qTab.mode === 'tableBrowse') {
    const colName = qTab.browseState?.sortColumn;
    if (!colName) return null;
    const idx = res.columns.findIndex((c) => c.name === colName);
    return idx >= 0 ? idx : null;
  }
  return qTab.sortCol;
});

const effectiveSortDir = computed<'asc' | 'desc'>(() => {
  const qTab = tab.value;
  if (!qTab) return 'asc';
  if (qTab.mode === 'tableBrowse') {
    return qTab.browseState?.sortDir ?? 'asc';
  }
  return qTab.sortDir;
});

const selectionStats = computed(() => {
  const res = result.value;
  if (!res || !selectionRange.value) return null;
  return computeSelectionStats(res, displayRowIndices.value, selectionRange.value);
});

const inspectedCellData = computed(() => {
  const qTab = tab.value;
  const res = result.value;
  if (!qTab || !res || !qTab.inspectorOpen || !qTab.selectedCell) return null;
  const col = res.columns[qTab.selectedCell.colIdx];
  const realRowIdx = displayRowIndices.value[qTab.selectedCell.rowIdx];
  if (!col || realRowIdx === undefined) return null;
  const value = res.rows[realRowIdx]?.[qTab.selectedCell.colIdx] ?? null;
  return { column: col, value };
});

function onSort(colIdx: number) {
  const qTab = tab.value;
  const res = result.value;
  if (!qTab || !res) return;

  if (qTab.mode === 'tableBrowse' && qTab.browseState) {
    const col = res.columns[colIdx];
    if (!col) return;
    const bs = qTab.browseState;
    let nextCol: string | null = col.name;
    let nextDir: 'asc' | 'desc' | null = 'asc';
    if (bs.sortColumn === col.name) {
      if (bs.sortDir === 'asc') {
        nextDir = 'desc';
      } else {
        nextCol = null;
        nextDir = null;
      }
    }
    void workspace.browseTableData(qTab.id, {
      page: 1,
      sortColumn: nextCol,
      sortDir: nextDir,
    });
    return;
  }

  // Free SQL: 0ms local memory 3-state sort
  if (qTab.sortCol === colIdx) {
    if (qTab.sortDir === 'asc') qTab.sortDir = 'desc';
    else {
      qTab.sortCol = null;
      qTab.sortDir = 'asc';
    }
  } else {
    qTab.sortCol = colIdx;
    qTab.sortDir = 'asc';
  }
}

function onSelectCell(cell: SelectedCellRef, openInspector: boolean) {
  const qTab = tab.value;
  if (!qTab) return;
  qTab.selectedCell = cell;
  if (openInspector) qTab.inspectorOpen = true;
}

function rerunWithNewLimit(newLimit: LimitOption) {
  limitMenuOpen.value = false;
  if (!tab.value) return;
  void workspace.rerunSnapshotWithLimit(tab.value.id, newLimit);
}

function onChangePage(page: number) {
  if (!tab.value) return;
  void workspace.browseTableData(tab.value.id, { page });
}

function onChangePageSize(pageSize: PageSizeOption) {
  if (!tab.value) return;
  void workspace.browseTableData(tab.value.id, { page: 1, pageSize });
}

function handleExport(format: 'csv' | 'json' | 'sql') {
  exportOpen.value = false;
  const res = result.value;
  const qTab = tab.value;
  if (!res || !qTab) return;
  const baseName = qTab.title.replace(/\.sql$/i, '').replace(/[^\w.-]/g, '_') || 'result';
  if (format === 'csv') {
    downloadTextFile(`${baseName}.csv`, formatResultAsCsv(res, displayRowIndices.value), 'text/csv;charset=utf-8');
  } else if (format === 'json') {
    downloadTextFile(`${baseName}.json`, formatResultAsJson(res, displayRowIndices.value), 'application/json;charset=utf-8');
  } else {
    downloadTextFile(`${baseName}.sql`, formatResultAsInsertSql(res, displayRowIndices.value, qTab.quickSchemaTable ?? 'target_table'));
  }
  ui.addToast(`已导出 ${displayRowIndices.value.length} 行为 ${format.toUpperCase()}`, 'success', 1800);
}

function handleOutside(e: MouseEvent) {
  if (exportOpen.value && exportMenuRef.value && !exportMenuRef.value.contains(e.target as Node)) {
    exportOpen.value = false;
  }
  if (limitMenuOpen.value && limitMenuRef.value && !limitMenuRef.value.contains(e.target as Node)) {
    limitMenuOpen.value = false;
  }
}

onMounted(() => document.addEventListener('mousedown', handleOutside));
onBeforeUnmount(() => document.removeEventListener('mousedown', handleOutside));
</script>

<template>
  <div v-if="tab" class="flex-1 flex flex-col min-h-0 overflow-hidden">
    <!-- Result Sub-Header -->
    <div
      class="h-[34px] shrink-0 px-3 border-b flex items-center justify-between gap-2 select-none"
      style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
    >
      <div class="flex items-center gap-1 h-full text-[12px] min-w-0">
        <button
          type="button"
          class="h-full px-2.5 border-b-[1.5px] flex items-center gap-1.5 transition-colors shrink-0"
          :class="
            tab.activeSubTab === 'grid'
              ? 'border-[var(--accent)] text-[var(--text-primary)] font-medium'
              : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
          "
          @click="tab.activeSubTab = 'grid'"
        >
          <span>结果集</span>
          <span
            v-if="result"
            class="text-[10px] px-1.5 py-[0.5px] rounded-full font-mono-code text-[var(--text-secondary)]"
            style="background-color: var(--bg-elevated);"
          >
            {{ displayRowIndices.length }}<template v-if="tab.gridFilter.trim()">/{{ result.rows.length }}</template>
          </span>
        </button>

        <button
          type="button"
          class="h-full px-2.5 border-b-[1.5px] flex items-center gap-1.5 transition-colors shrink-0"
          :class="
            tab.activeSubTab === 'messages'
              ? 'border-[var(--accent)] text-[var(--text-primary)] font-medium'
              : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
          "
          @click="tab.activeSubTab = 'messages'"
        >
          <span>执行信息</span>
        </button>

        <button
          type="button"
          class="h-full px-2.5 border-b-[1.5px] flex items-center gap-1.5 transition-colors shrink-0"
          :class="
            tab.activeSubTab === 'quickSchema'
              ? 'border-[var(--accent)] text-[var(--text-primary)] font-medium'
              : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
          "
          @click="tab.activeSubTab = 'quickSchema'"
        >
          <span>表结构快览</span>
        </button>

        <!-- Snapshot Refresh Button (never touches unfinished editor drafts) -->
        <button
          type="button"
          :disabled="!tab.isRunning && !tab.lastExecutedSnapshot && tab.mode !== 'tableBrowse'"
          class="ml-1 h-[22px] w-[22px] rounded-md border flex items-center justify-center transition-colors shrink-0 hover:bg-[var(--bg-hover)] hover:border-[var(--border-strong)] disabled:opacity-35"
          :style="
            tab.isRunning
              ? { borderColor: 'var(--env-prod)', color: 'var(--env-prod)', backgroundColor: 'var(--env-prod-soft)' }
              : { borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)', backgroundColor: 'var(--bg-elevated)' }
          "
          :title="
            tab.isRunning
              ? '点击中止当前查询 (KILL QUERY)'
              : tab.mode === 'tableBrowse'
                ? '刷新当前页数据'
                : '重新执行上次快照（不影响上方编辑草稿）'
          "
          @click="workspace.refreshResult(tab.id)"
        >
          <Loader2 v-if="tab.isRunning" class="w-3 h-3 animate-spin" />
          <RefreshCw v-else class="w-3 h-3" :stroke-width="2" />
        </button>

        <!-- Table Browse Badge & Convert to Free SQL -->
        <template v-if="tab.mode === 'tableBrowse' && tab.browseState">
          <span
            class="hidden md:inline-flex items-center ml-1 h-[20px] px-2 rounded-full text-[10px] font-mono-code shrink-0 border"
            style="background-color: var(--accent-soft); border-color: var(--border-subtle); color: var(--accent);"
          >
            {{ tab.browseState.database }}.{{ tab.browseState.table }}
          </span>
          <button
            type="button"
            class="h-[22px] px-2 rounded-md border flex items-center gap-1 text-[10.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] shrink-0"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            title="切换为自由 SQL 编辑模式"
            @click="workspace.convertBrowseTabToSql(tab.id)"
          >
            <Code2 class="w-3 h-3" />
            <span class="hidden sm:inline">转为 SQL</span>
          </button>
        </template>

        <!-- Truncation Warning Pill with Limit Switcher Popover (Free SQL Mode) -->
        <div
          v-else-if="result?.stats.truncated"
          ref="limitMenuRef"
          class="relative ml-1.5 shrink-0"
        >
          <button
            type="button"
            class="inline-flex items-center gap-1 h-[22px] px-2 rounded-full text-[10.5px] font-medium transition-opacity hover:opacity-90 border"
            style="color: var(--env-bi); background-color: var(--env-bi-soft); border-color: var(--border-subtle);"
            title="点击切换更高行数限制并重跑当前快照"
            @click="limitMenuOpen = !limitMenuOpen"
          >
            <AlertTriangle class="w-3 h-3 shrink-0" />
            <span>{{ result.stats.rowCount }}+ 行 · 已安全截断</span>
            <ChevronDown class="w-2.5 h-2.5 opacity-80" />
          </button>
          <div
            v-if="limitMenuOpen"
            class="absolute left-0 top-[26px] z-40 w-[164px] rounded-lg p-1 border text-[11.5px]"
            style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
          >
            <button
              type="button"
              class="w-full text-left px-2.5 py-1.5 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
              @click="rerunWithNewLimit(1000)"
            >
              切换 LIMIT 1000 并重跑
            </button>
            <button
              type="button"
              class="w-full text-left px-2.5 py-1.5 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
              @click="rerunWithNewLimit(null)"
            >
              切换无限制并重跑
            </button>
          </div>
        </div>

        <!-- Local Sort Disclaimer on Truncated Free-SQL Result -->
        <span
          v-if="tab.mode === 'sql' && tab.sortCol !== null && result?.stats.truncated"
          class="hidden xl:inline text-[10.5px] text-[var(--text-muted)] ml-1.5 truncate"
        >
          本地排序（仅当前已加载的 {{ result.rows.length }} 行）
        </span>
      </div>

      <!-- Inline Filter + Export + Maximize/Restore -->
      <div class="flex items-center gap-1.5 shrink-0">
        <div class="relative">
          <Filter class="w-3 h-3 absolute left-2 top-1/2 -translate-y-1/2 text-[var(--text-muted)] pointer-events-none" />
          <input
            v-model="tab.gridFilter"
            type="text"
            placeholder="过滤当前结果..."
            class="h-[23px] w-[124px] md:w-[190px] pl-6 pr-5 rounded-md border text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          />
          <button
            v-if="tab.gridFilter"
            type="button"
            class="absolute right-1 top-1/2 -translate-y-1/2 p-0.5 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click="tab.gridFilter = ''"
          >
            <X class="w-3 h-3" />
          </button>
        </div>

        <div ref="exportMenuRef" class="relative">
          <button
            type="button"
            :disabled="!result"
            class="h-[23px] px-2 rounded-md border text-[11.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] disabled:opacity-40"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            @click="exportOpen = !exportOpen"
          >
            <Download class="w-3 h-3" />
            <span class="hidden sm:inline">导出</span>
            <ChevronDown class="w-3 h-3 text-[var(--text-muted)]" />
          </button>
          <div
            v-if="exportOpen"
            class="absolute right-0 top-[27px] z-40 w-[148px] rounded-lg p-1 border text-[12px]"
            style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
          >
            <button
              type="button"
              class="w-full text-left px-2.5 py-1.5 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
              @click="handleExport('csv')"
            >
              导出为 CSV
            </button>
            <button
              type="button"
              class="w-full text-left px-2.5 py-1.5 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
              @click="handleExport('json')"
            >
              导出为 JSON
            </button>
            <button
              type="button"
              class="w-full text-left px-2.5 py-1.5 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
              @click="handleExport('sql')"
            >
              导出 INSERT SQL
            </button>
          </div>
        </div>

        <!-- Maximize / Restore Result Area (hidden when already permanently hidden in tableBrowse) -->
        <button
          v-if="tab.mode === 'sql'"
          type="button"
          class="h-[23px] w-[23px] rounded-md border flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          :title="tab.resultMaximized ? '还原 SQL 编辑器分屏' : '最大化结果集区域'"
          @click="workspace.toggleResultMaximized(tab.id)"
        >
          <Minimize2 v-if="tab.resultMaximized" class="w-3 h-3" />
          <Maximize2 v-else class="w-3 h-3" />
        </button>
      </div>
    </div>

    <!-- Body Area -->
    <div class="flex-1 flex min-h-0 overflow-hidden">
      <!-- Data Grid or Affected Rows Feedback -->
      <template v-if="tab.activeSubTab === 'grid'">
        <div
          v-if="result && result.kind === 'affected'"
          class="flex-1 flex flex-col items-center justify-center p-6 gap-2.5 text-center"
          style="background-color: var(--bg-app);"
        >
          <CheckCircle2 class="w-6 h-6 text-[#10b981]" :stroke-width="1.8" />
          <div class="text-[13.5px] font-medium text-[var(--text-primary)]">
            语句执行成功 · 影响 {{ result.stats.affectedRows ?? 0 }} 行
          </div>
          <div class="text-[11.5px] font-mono-code text-[var(--text-muted)]">
            耗时 {{ result.stats.elapsedMs }} ms
          </div>
          <pre
            class="mt-2 max-w-[640px] w-full p-3 rounded-lg border font-mono-code text-[11.5px] text-left text-[var(--text-secondary)] overflow-x-auto select-text"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >{{ result.executedSql }}</pre>
        </div>

        <div
          v-else-if="result"
          class="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden"
        >
          <VirtualDataGrid
            :result="result"
            :row-indices="displayRowIndices"
            :sort-col="effectiveSortCol"
            :sort-dir="effectiveSortDir"
            :selected-cell="tab.selectedCell"
            :selection-range="selectionRange"
            @sort="onSort"
            @select-cell="onSelectCell"
            @update:selection-range="selectionRange = $event"
          />

          <ResultPaginationBar
            v-if="tab.mode === 'tableBrowse' || selectionStats !== null"
            :browse-state="tab.mode === 'tableBrowse' ? tab.browseState : null"
            :is-running="tab.isRunning"
            :selection-stats="selectionStats"
            @change-page="onChangePage"
            @change-page-size="onChangePageSize"
            @estimate-rows="workspace.estimateBrowseRows(tab.id, $event)"
          />
        </div>

        <div
          v-else
          class="flex-1 flex flex-col items-center justify-center p-4"
          style="background-color: var(--bg-app);"
        >
          <div
            class="w-full max-w-[460px] rounded-xl border px-5 py-4 space-y-3"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >
            <div class="flex items-center justify-between gap-2 text-[12px] font-medium text-[var(--text-primary)]">
              <span class="flex items-center gap-1.5">
                <span
                  v-if="ui.decorEnabled && ui.theme !== 'dark'"
                  style="color: var(--accent);"
                >✦</span>
                <span>
                  {{
                    tab.mode === 'tableBrowse' && tab.isRunning
                      ? '正在加载分页数据...'
                      : ui.decorEnabled && ui.theme !== 'dark'
                        ? 'Ready to Cast · 等待执行 SQL'
                        : '就绪 · 等待执行 SQL'
                  }}
                </span>
              </span>
              <span class="text-[10px] font-mono-code text-[var(--text-muted)]">SQL</span>
            </div>

            <div class="space-y-1.5 text-[11.5px] font-mono-code text-[var(--text-secondary)]">
              <div class="flex items-center gap-2.5">
                <kbd
                  class="w-[82px] text-center px-1.5 py-[1.5px] rounded border text-[10px] shrink-0"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle); color: var(--text-primary);"
                >Ctrl+Enter</kbd>
                <span class="font-sans text-[var(--text-muted)]">执行光标所在语句块（有选区仅执行选区）</span>
              </div>
              <div class="flex items-center gap-2.5">
                <kbd
                  class="w-[82px] text-center px-1.5 py-[1.5px] rounded border text-[10px] shrink-0"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle); color: var(--text-primary);"
                >Ctrl+Space</kbd>
                <span class="font-sans text-[var(--text-muted)]">呼出 0ms 本地 Schema 缓存补全</span>
              </div>
              <div class="flex items-center gap-2.5">
                <kbd
                  class="w-[82px] text-center px-1.5 py-[1.5px] rounded border text-[10px] shrink-0"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle); color: var(--text-primary);"
                >Esc</kbd>
                <span class="font-sans text-[var(--text-muted)]">运行中立即中止流并发送 KILL QUERY</span>
              </div>
            </div>
          </div>
        </div>

        <CellInspector
          v-if="inspectedCellData"
          :column="inspectedCellData.column"
          :value="inspectedCellData.value"
          @close="tab.inspectorOpen = false"
        />
      </template>

      <!-- Execution Messages -->
      <div
        v-else-if="tab.activeSubTab === 'messages'"
        class="flex-1 overflow-y-auto p-3.5 font-mono-code text-[12px] space-y-1.5 select-text"
        style="background-color: var(--bg-app);"
      >
        <div
          v-for="msg in tab.messages"
          :key="msg.id"
          class="flex items-start gap-2.5 leading-relaxed"
        >
          <span class="text-[var(--text-muted)] shrink-0">[{{ msg.time }}]</span>
          <span
            :style="{
              color:
                msg.level === 'success'
                  ? 'var(--badge-str-fg)'
                  : msg.level === 'warn'
                    ? 'var(--badge-arr-fg)'
                    : msg.level === 'error'
                      ? 'var(--env-prod)'
                      : 'var(--text-secondary)',
            }"
          >
            {{ msg.text }}
          </span>
        </div>
      </div>

      <!-- Quick Schema Snapshot -->
      <div
        v-else
        class="flex-1 overflow-y-auto p-3.5"
        style="background-color: var(--bg-app);"
      >
        <template v-if="quickSchema">
          <div class="mb-2.5 flex items-center justify-between text-[12px]">
            <span class="text-[var(--text-secondary)]">
              关联表：
              <span class="font-mono-code text-[var(--text-primary)] font-medium">
                {{ quickSchema.database }}.{{ quickSchema.table }}
              </span>
            </span>
            <button
              type="button"
              class="text-[11.5px] text-[var(--accent)] hover:underline"
              @click="workspace.openSchemaTab(tab.connectionId, quickSchema.database, quickSchema.table)"
            >
              打开完整结构与 DDL →
            </button>
          </div>
          <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-2">
            <div
              v-for="col in quickSchema.columns"
              :key="col.name"
              class="px-2.5 py-2 rounded-md border flex items-center justify-between gap-2 text-[11.5px]"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              :title="col.comment ?? ''"
            >
              <span class="font-mono-code text-[var(--text-primary)] font-medium truncate">
                {{ col.name }}
              </span>
              <span class="font-mono-code text-[10.5px] text-[var(--sql-type)] shrink-0">
                {{ col.rawType }}
              </span>
            </div>
          </div>
        </template>
        <div v-else class="py-10 text-center text-[12px] text-[var(--text-muted)]">
          暂无关联表结构（从左侧表名点击预览或查看结构后自动关联）
        </div>
      </div>
    </div>
  </div>
</template>
