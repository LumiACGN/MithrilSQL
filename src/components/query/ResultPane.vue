<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { AlertTriangle, CheckCircle2, ChevronDown, Download, Filter, X } from 'lucide-vue-next';
import { isNumericLogicalType, type SelectedCellRef } from '@/types/query';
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

const ui = useUiStore();
const workspace = useWorkspaceStore();

const tab = computed(() => workspace.activeQueryTab);
const result = computed(() => workspace.activeResult);
const quickSchema = computed(() => workspace.activeQuickSchema);

const exportOpen = ref(false);
const exportMenuRef = ref<HTMLElement | null>(null);

/**
 * Filter & sort over row indices only — the underlying frozen `QueryResult.rows`
 * matrix is NEVER cloned or wrapped in Vue reactivity!
 */
const displayRowIndices = computed<number[]>(() => {
  const res = result.value;
  const qTab = tab.value;
  if (!res || !qTab) return [];

  const filter = qTab.gridFilter.trim().toLowerCase();
  const indices: number[] = [];

  for (let r = 0; r < res.rows.length; r++) {
    if (!filter) {
      indices.push(r);
      continue;
    }
    const row = res.rows[r];
    if (!row) continue;
    let hit = false;
    for (let c = 0; c < row.length; c++) {
      const cell = row[c];
      if (cell !== null && cell !== undefined && cell.toLowerCase().includes(filter)) {
        hit = true;
        break;
      }
    }
    if (hit) indices.push(r);
  }

  const sortColIdx = qTab.sortCol;
  if (sortColIdx !== null) {
    const colMeta = res.columns[sortColIdx];
    const dir = qTab.sortDir === 'asc' ? 1 : -1;
    const isNum = colMeta ? isNumericLogicalType(colMeta.logicalType) : false;

    indices.sort((aIdx, bIdx) => {
      const va = res.rows[aIdx]?.[sortColIdx] ?? null;
      const vb = res.rows[bIdx]?.[sortColIdx] ?? null;
      if (va === null && vb === null) return 0;
      if (va === null) return 1;
      if (vb === null) return -1;

      if (isNum) {
        // BigInt-safe comparison for 64-bit integers; fallback to Number for decimals/floats
        if (/^-?\d+$/.test(va) && /^-?\d+$/.test(vb)) {
          const ba = BigInt(va);
          const bb = BigInt(vb);
          return ba < bb ? -dir : ba > bb ? dir : 0;
        }
        const na = Number(va);
        const nb = Number(vb);
        if (!Number.isNaN(na) && !Number.isNaN(nb)) {
          return (na - nb) * dir;
        }
      }
      return va.localeCompare(vb) * dir;
    });
  }

  return indices;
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
  if (!qTab) return;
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

        <!-- Truncation Warning Pill -->
        <button
          v-if="result?.stats.truncated && result.stats.appliedLimit !== null"
          type="button"
          class="hidden xl:inline-flex items-center gap-1 ml-2 h-[22px] px-2 rounded-full text-[10.5px] font-medium transition-colors shrink-0 hover:opacity-90"
          style="color: var(--env-bi); background-color: var(--env-bi-soft);"
          title="点击切换至 LIMIT 1000 并重新运行"
          @click="workspace.setTabLimit(tab.id, 1000, true)"
        >
          <AlertTriangle class="w-3 h-3" />
          已保护截断至 {{ result.stats.appliedLimit }} 行 · 切至 1000
        </button>
      </div>

      <!-- Inline Filter + Export -->
      <div class="flex items-center gap-1.5 shrink-0">
        <div class="relative">
          <Filter class="w-3 h-3 absolute left-2 top-1/2 -translate-y-1/2 text-[var(--text-muted)] pointer-events-none" />
          <input
            v-model="tab.gridFilter"
            type="text"
            placeholder="过滤当前结果..."
            class="h-[23px] w-[140px] md:w-[200px] pl-6 pr-5 rounded-md border text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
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

        <VirtualDataGrid
          v-else-if="result"
          :result="result"
          :row-indices="displayRowIndices"
          :sort-col="tab.sortCol"
          :sort-dir="tab.sortDir"
          :selected-cell="tab.selectedCell"
          @sort="onSort"
          @select-cell="onSelectCell"
        />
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
                <span>{{ ui.decorEnabled && ui.theme !== 'dark' ? 'Ready to Cast · 等待执行 SQL' : '就绪 · 等待执行 SQL' }}</span>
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
