<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { listen } from '@tauri-apps/api/event';
import {
  AlertTriangle,
  Download,
  FileSpreadsheet,
  HardDriveDownload,
  Loader2,
  Square,
  X,
} from 'lucide-vue-next';
import {
  apiCancelQuery,
  apiExportQueryToFile,
  apiWriteTextExportFile,
  isTauriRuntime,
} from '@/api/tauri';
import type {
  ExportFormat,
  ExportProgressEvent,
  ExportSource,
  NullMode,
  QueryResult,
} from '@/types/ipc';
import type { QueryTab } from '@/types/tab';
import {
  downloadTextFile,
  formatBytes,
  formatResultAsCsv,
  formatResultAsInsertSql,
  formatResultAsJson,
  formatResultAsJsonl,
  formatResultAsTsv,
} from '@/utils/export';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';

const props = defineProps<{
  open: boolean;
  tab: QueryTab;
  result: QueryResult;
  displayRowIndices: readonly number[];
}>();

const emit = defineEmits<{
  close: [];
}>();

const ui = useUiStore();
const connStore = useConnectionsStore();

type ExportMode = 'current' | 'stream';

const FORMAT_META: readonly {
  id: ExportFormat;
  label: string;
  ext: string;
  mime: string;
  hint: string;
}[] = [
  { id: 'csv', label: 'CSV', ext: 'csv', mime: 'text/csv;charset=utf-8', hint: 'Excel 兼容' },
  { id: 'tsv', label: 'TSV', ext: 'tsv', mime: 'text/tab-separated-values;charset=utf-8', hint: '制表符分隔' },
  { id: 'jsonl', label: 'JSONL', ext: 'jsonl', mime: 'application/x-ndjson;charset=utf-8', hint: '流式逐行' },
  { id: 'json', label: 'JSON', ext: 'json', mime: 'application/json;charset=utf-8', hint: '标准数组' },
  { id: 'sqlInsert', label: 'SQL INSERT', ext: 'sql', mime: 'text/plain;charset=utf-8', hint: '批量脚本' },
];

const canStream = computed(
  () => props.tab.mode === 'tableBrowse' || Boolean(props.tab.lastExecutedSnapshot),
);

const shouldRecommendStream = computed(
  () => canStream.value && (props.result.stats.truncated || props.tab.mode === 'tableBrowse'),
);

const mode = ref<ExportMode>('current');
const format = ref<ExportFormat>('csv');
const includeBom = ref(true);
const includeHeader = ref(true);
const nullMode = ref<NullMode>('empty');
const jsonPreserveBigNumbers = ref(true);
const sqlTableName = ref('target_table');
const sqlBatchSize = ref(500);

const isExporting = ref(false);
const isCancelling = ref(false);
const activeExportId = ref<string | null>(null);
const progressRows = ref(0);
const progressBytes = ref(0);
const progressElapsedMs = ref(0);
const errorMessage = ref<string | null>(null);

let unlistenProgress: (() => void) | null = null;

const selectedFormatMeta = computed(
  () => FORMAT_META.find((f) => f.id === format.value) ?? FORMAT_META[0]!,
);

const defaultFileName = computed(() => {
  const base =
    props.tab.mode === 'tableBrowse' && props.tab.browseState
      ? props.tab.browseState.table
      : props.tab.title.replace(/\.sql$/i, '');
  const clean = base.replace(/[^\w.\-\u4e00-\u9fa5]/g, '_') || 'export';
  return `${clean}.${selectedFormatMeta.value.ext}`;
});

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) return;
    errorMessage.value = null;
    progressRows.value = 0;
    progressBytes.value = 0;
    progressElapsedMs.value = 0;
    isCancelling.value = false;
    mode.value = shouldRecommendStream.value ? 'stream' : 'current';
    if (props.tab.mode === 'tableBrowse' && props.tab.browseState) {
      sqlTableName.value = `${props.tab.browseState.database}.${props.tab.browseState.table}`;
    } else if (props.tab.quickSchemaTable) {
      sqlTableName.value = props.tab.quickSchemaTable;
    } else {
      sqlTableName.value = 'target_table';
    }
  },
  { immediate: true },
);

function cleanupListener() {
  if (unlistenProgress) {
    try {
      unlistenProgress();
    } catch {
      // ignore
    }
    unlistenProgress = null;
  }
}

function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  return `${(ms / 1000).toFixed(1)} s`;
}

function buildCurrentContent(): string {
  const indices = props.displayRowIndices;
  switch (format.value) {
    case 'csv':
      return formatResultAsCsv(props.result, indices, {
        includeBom: includeBom.value,
        includeHeader: includeHeader.value,
        nullMode: nullMode.value,
      });
    case 'tsv':
      return formatResultAsTsv(props.result, indices, {
        includeHeader: includeHeader.value,
        nullMode: nullMode.value,
      });
    case 'jsonl':
      return formatResultAsJsonl(props.result, indices, {
        preserveBigNumbers: jsonPreserveBigNumbers.value,
      });
    case 'json':
      return formatResultAsJson(props.result, indices, {
        preserveBigNumbers: jsonPreserveBigNumbers.value,
      });
    case 'sqlInsert': {
      const engine = connStore.getById(props.tab.connectionId)?.engine ?? 'mysql';
      return formatResultAsInsertSql(props.result, indices, {
        tableName: sqlTableName.value,
        batchSize: sqlBatchSize.value,
        engine,
      });
    }
  }
}

function buildStreamSource(): ExportSource | null {
  if (props.tab.mode === 'tableBrowse' && props.tab.browseState) {
    const b = props.tab.browseState;
    return {
      kind: 'tableBrowse',
      database: b.database,
      table: b.table,
      sortColumn: b.sortColumn,
      sortDir: b.sortDir,
    };
  }
  const snap = props.tab.lastExecutedSnapshot;
  if (!snap) return null;
  return {
    kind: 'sql',
    database: snap.database || null,
    sql: snap.sql,
  };
}

async function promptSavePath(): Promise<string | null> {
  if (!isTauriRuntime()) return defaultFileName.value;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const ext = selectedFormatMeta.value.ext;
  const picked = await save({
    title: mode.value === 'stream' ? '选择流式导出目标文件' : '选择导出保存位置',
    defaultPath: defaultFileName.value,
    filters: [{ name: `${selectedFormatMeta.value.label} (*.${ext})`, extensions: [ext] }],
  });
  return typeof picked === 'string' && picked.trim().length > 0 ? picked : null;
}

async function startExport() {
  if (isExporting.value) return;
  errorMessage.value = null;

  let outputPath: string | null;
  try {
    outputPath = await promptSavePath();
  } catch (err) {
    errorMessage.value = `打开保存对话框失败：${String(err)}`;
    return;
  }
  if (!outputPath) return;

  if (mode.value === 'current') {
    isExporting.value = true;
    try {
      const content = buildCurrentContent();
      if (isTauriRuntime()) {
        // UTF-8 BOM is already prepended inside formatResultAsCsv when enabled.
        await apiWriteTextExportFile({
          outputPath,
          content,
          includeBom: false,
        });
      } else {
        downloadTextFile(defaultFileName.value, content, selectedFormatMeta.value.mime);
      }
      ui.addToast(
        `已导出 ${props.displayRowIndices.length.toLocaleString()} 行 (${selectedFormatMeta.value.label})`,
        'success',
        2200,
      );
      emit('close');
    } catch (err) {
      errorMessage.value = extractErrMsg(err);
    } finally {
      isExporting.value = false;
    }
    return;
  }

  // Mode 2: Full streaming export directly in Rust -> disk (zero frontend row memory)
  const source = buildStreamSource();
  if (!source) {
    errorMessage.value = '暂无可流式导出的查询快照，请先执行一次查询。';
    return;
  }
  const connectionId =
    props.tab.mode === 'tableBrowse'
      ? props.tab.connectionId
      : (props.tab.lastExecutedSnapshot?.connectionId ?? props.tab.connectionId);

  const exportId = `exp-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  activeExportId.value = exportId;
  isExporting.value = true;
  isCancelling.value = false;
  progressRows.value = 0;
  progressBytes.value = 0;
  progressElapsedMs.value = 0;

  try {
    if (isTauriRuntime()) {
      unlistenProgress = await listen<ExportProgressEvent>('export:progress', (ev) => {
        if (ev.payload.exportId !== exportId) return;
        progressRows.value = ev.payload.rowsWritten;
        progressBytes.value = ev.payload.bytesWritten;
        progressElapsedMs.value = ev.payload.elapsedMs;
      });
    }

    const summary = await apiExportQueryToFile({
      exportId,
      connectionId,
      source,
      outputPath,
      options: {
        format: format.value,
        includeBom: includeBom.value,
        includeHeader: includeHeader.value,
        nullMode: nullMode.value,
        jsonPreserveBigNumbers: jsonPreserveBigNumbers.value,
        sqlTableName: sqlTableName.value.trim() || null,
        sqlBatchSize: sqlBatchSize.value,
      },
    });

    ui.addToast(
      `流式导出完成：${summary.rowsWritten.toLocaleString()} 行 · ${formatBytes(summary.bytesWritten)} · ${formatDuration(summary.elapsedMs)}`,
      'success',
      3000,
    );
    emit('close');
  } catch (err) {
    const code = (err as { code?: string } | null)?.code;
    if (code === 'cancelled') {
      ui.addToast('已取消流式导出，未完成的残文件已自动清理', 'info', 2600);
      errorMessage.value = null;
      emit('close');
    } else {
      errorMessage.value = extractErrMsg(err);
    }
  } finally {
    cleanupListener();
    isExporting.value = false;
    isCancelling.value = false;
    activeExportId.value = null;
  }
}

async function cancelStreaming() {
  if (!activeExportId.value || isCancelling.value) return;
  isCancelling.value = true;
  try {
    await apiCancelQuery(activeExportId.value);
  } catch {
    // Backend handles cancellation idempotently
  }
}

function extractErrMsg(err: unknown): string {
  if (err && typeof err === 'object' && 'message' in err) {
    const msg = String((err as { message: unknown }).message);
    const detail = 'detail' in err && (err as { detail?: unknown }).detail;
    return detail ? `${msg} (${String(detail)})` : msg;
  }
  return String(err);
}

function handleClose() {
  if (isExporting.value) return;
  emit('close');
}

function handleKeydown(e: KeyboardEvent) {
  if (!props.open) return;
  if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    if (!isExporting.value) emit('close');
  }
}

onMounted(() => document.addEventListener('keydown', handleKeydown));
onBeforeUnmount(() => {
  document.removeEventListener('keydown', handleKeydown);
  cleanupListener();
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="handleClose"
    >
      <div
        class="relative w-full max-w-[540px] rounded-xl border overflow-hidden select-none"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
      >
        <!-- Top gradient hairline -->
        <div
          class="h-[2px] w-full"
          style="background: var(--prism-gradient);"
        ></div>

        <!-- Subtle L-shaped HUD corner brackets in decorated mode -->
        <template v-if="ui.decorEnabled && ui.theme === 'mithril'">
          <span class="pointer-events-none absolute top-2 left-2 w-2.5 h-2.5 border-t border-l border-[var(--accent)] opacity-45"></span>
          <span class="pointer-events-none absolute top-2 right-2 w-2.5 h-2.5 border-t border-r border-[var(--accent)] opacity-45"></span>
          <span class="pointer-events-none absolute bottom-2 left-2 w-2.5 h-2.5 border-b border-l border-[var(--accent)] opacity-45"></span>
          <span class="pointer-events-none absolute bottom-2 right-2 w-2.5 h-2.5 border-b border-r border-[var(--accent)] opacity-45"></span>
        </template>

        <!-- Header -->
        <div
          class="px-5 py-3.5 border-b flex items-center justify-between"
          style="border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-2.5 min-w-0">
            <Download class="w-4 h-4 shrink-0" style="color: var(--accent);" />
            <div class="min-w-0">
              <div class="text-[13.5px] font-semibold text-[var(--text-primary)] flex items-center gap-1.5">
                <span v-if="ui.decorEnabled && ui.theme !== 'dark'" style="color: var(--accent);" class="text-[11px]">✦</span>
                <span>导出结果数据</span>
              </div>
              <div class="text-[10.5px] font-mono-code text-[var(--text-muted)] truncate">
                <template v-if="ui.decorEnabled && ui.theme !== 'dark'">
                  STREAM.EXPORTER // ZERO_FRONTEND_BUFFER
                </template>
                <template v-else>
                  纯本地写入用户指定路径 · 不保留临时文件
                </template>
              </div>
            </div>
          </div>

          <button
            type="button"
            :disabled="isExporting"
            class="p-1 rounded-md text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-40"
            @click="handleClose"
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        <!-- Body -->
        <div class="px-5 py-4 space-y-4 text-[12px]">
          <!-- Mode Selector -->
          <div class="grid grid-cols-2 gap-2.5">
            <button
              type="button"
              :disabled="isExporting"
              class="text-left p-3 rounded-lg border transition-colors"
              :style="
                mode === 'current'
                  ? {
                      backgroundColor: 'var(--accent-soft)',
                      borderColor: 'var(--accent)',
                    }
                  : {
                      backgroundColor: 'var(--bg-elevated)',
                      borderColor: 'var(--border-subtle)',
                    }
              "
              @click="mode = 'current'"
            >
              <div class="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                <FileSpreadsheet class="w-3.5 h-3.5 shrink-0" :style="{ color: mode === 'current' ? 'var(--accent)' : 'var(--text-muted)' }" />
                <span>当前结果集</span>
              </div>
              <div class="mt-1 text-[10.5px] text-[var(--text-muted)] leading-snug">
                即时导出当前已加载的 {{ displayRowIndices.length.toLocaleString() }} 行（保留过滤与排序）
              </div>
            </button>

            <button
              type="button"
              :disabled="isExporting || !canStream"
              class="text-left p-3 rounded-lg border transition-colors disabled:opacity-45"
              :style="
                mode === 'stream'
                  ? {
                      backgroundColor: 'var(--accent-soft)',
                      borderColor: 'var(--accent)',
                    }
                  : {
                      backgroundColor: 'var(--bg-elevated)',
                      borderColor: 'var(--border-subtle)',
                    }
              "
              @click="mode = 'stream'"
            >
              <div class="flex items-center justify-between gap-1 font-medium text-[var(--text-primary)]">
                <span class="flex items-center gap-1.5">
                  <HardDriveDownload class="w-3.5 h-3.5 shrink-0" :style="{ color: mode === 'stream' ? 'var(--accent)' : 'var(--text-muted)' }" />
                  <span>全量流式直出</span>
                </span>
                <span
                  v-if="shouldRecommendStream"
                  class="text-[9.5px] font-mono-code px-1.5 py-[1px] rounded"
                  style="color: var(--env-bi); background-color: var(--env-bi-soft);"
                >
                  推荐
                </span>
              </div>
              <div class="mt-1 text-[10.5px] text-[var(--text-muted)] leading-snug">
                Rust 逐行直写磁盘，大表恒定低内存，可随时取消
              </div>
            </button>
          </div>

          <!-- Format Pills -->
          <div>
            <div class="text-[11px] font-medium text-[var(--text-secondary)] mb-1.5">
              导出格式
            </div>
            <div class="grid grid-cols-5 gap-1.5">
              <button
                v-for="item in FORMAT_META"
                :key="item.id"
                type="button"
                :disabled="isExporting"
                class="py-2 px-1.5 rounded-md border text-center transition-colors"
                :style="
                  format === item.id
                    ? {
                        backgroundColor: 'var(--accent-soft)',
                        borderColor: 'var(--accent)',
                        color: 'var(--accent)',
                      }
                    : {
                        backgroundColor: 'var(--bg-elevated)',
                        borderColor: 'var(--border-subtle)',
                        color: 'var(--text-secondary)',
                      }
                "
                @click="format = item.id"
              >
                <div class="text-[11.5px] font-semibold font-mono-code leading-tight">{{ item.label }}</div>
                <div class="text-[9.5px] opacity-75 mt-0.5 leading-tight">{{ item.hint }}</div>
              </button>
            </div>
          </div>

          <!-- Dynamic Format Options -->
          <div
            class="rounded-lg border p-3 space-y-2.5"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          >
            <template v-if="format === 'csv'">
              <label class="flex items-center gap-2 cursor-pointer text-[var(--text-primary)]">
                <input v-model="includeBom" type="checkbox" :disabled="isExporting" class="accent-[var(--accent)]" />
                <span>添加 UTF-8 BOM（适配 Windows Excel 中文不乱码）</span>
              </label>
              <label class="flex items-center gap-2 cursor-pointer text-[var(--text-secondary)]">
                <input v-model="includeHeader" type="checkbox" :disabled="isExporting" class="accent-[var(--accent)]" />
                <span>包含列名表头</span>
              </label>
              <div class="flex items-center justify-between pt-0.5">
                <span class="text-[var(--text-secondary)]">NULL 值导出为</span>
                <div class="inline-flex rounded-md border overflow-hidden" style="border-color: var(--border-subtle);">
                  <button
                    type="button"
                    :disabled="isExporting"
                    class="px-2.5 py-1 text-[11px]"
                    :style="nullMode === 'empty' ? { backgroundColor: 'var(--accent-soft)', color: 'var(--accent)' } : { color: 'var(--text-muted)' }"
                    @click="nullMode = 'empty'"
                  >
                    空白
                  </button>
                  <button
                    type="button"
                    :disabled="isExporting"
                    class="px-2.5 py-1 text-[11px] border-l"
                    :style="{
                      borderColor: 'var(--border-subtle)',
                      ...(nullMode === 'literalNull' ? { backgroundColor: 'var(--accent-soft)', color: 'var(--accent)' } : { color: 'var(--text-muted)' }),
                    }"
                    @click="nullMode = 'literalNull'"
                  >
                    NULL
                  </button>
                </div>
              </div>
            </template>

            <template v-else-if="format === 'tsv'">
              <label class="flex items-center gap-2 cursor-pointer text-[var(--text-secondary)]">
                <input v-model="includeHeader" type="checkbox" :disabled="isExporting" class="accent-[var(--accent)]" />
                <span>包含列名表头</span>
              </label>
              <div class="flex items-center justify-between pt-0.5">
                <span class="text-[var(--text-secondary)]">NULL 值导出为</span>
                <div class="inline-flex rounded-md border overflow-hidden" style="border-color: var(--border-subtle);">
                  <button
                    type="button"
                    :disabled="isExporting"
                    class="px-2.5 py-1 text-[11px]"
                    :style="nullMode === 'empty' ? { backgroundColor: 'var(--accent-soft)', color: 'var(--accent)' } : { color: 'var(--text-muted)' }"
                    @click="nullMode = 'empty'"
                  >
                    空白
                  </button>
                  <button
                    type="button"
                    :disabled="isExporting"
                    class="px-2.5 py-1 text-[11px] border-l"
                    :style="{
                      borderColor: 'var(--border-subtle)',
                      ...(nullMode === 'literalNull' ? { backgroundColor: 'var(--accent-soft)', color: 'var(--accent)' } : { color: 'var(--text-muted)' }),
                    }"
                    @click="nullMode = 'literalNull'"
                  >
                    NULL
                  </button>
                </div>
              </div>
            </template>

            <template v-else-if="format === 'jsonl' || format === 'json'">
              <label class="flex items-center gap-2 cursor-pointer text-[var(--text-primary)]">
                <input v-model="jsonPreserveBigNumbers" type="checkbox" :disabled="isExporting" class="accent-[var(--accent)]" />
                <span>保留 64 位整数与 DECIMAL 精度（以字符串输出）</span>
              </label>
              <div class="text-[10.5px] text-[var(--text-muted)]">
                {{ format === 'jsonl' ? '每行一个独立 JSON 对象，适合大数据脚本与流式消费。' : '标准 JSON 数组，流式写入不占用额外内存。' }}
              </div>
            </template>

            <template v-else>
              <div class="flex items-center gap-3">
                <label class="text-[var(--text-secondary)] shrink-0">目标表名</label>
                <input
                  v-model="sqlTableName"
                  type="text"
                  :disabled="isExporting"
                  placeholder="database.table_name"
                  class="flex-1 h-[26px] px-2 rounded-md border font-mono-code text-[11.5px] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                />
              </div>
              <div class="flex items-center justify-between">
                <span class="text-[var(--text-secondary)]">每批 INSERT 行数</span>
                <div class="inline-flex rounded-md border overflow-hidden" style="border-color: var(--border-subtle);">
                  <button
                    v-for="size in [100, 500, 1000]"
                    :key="size"
                    type="button"
                    :disabled="isExporting"
                    class="px-2.5 py-1 text-[11px] font-mono-code"
                    :class="{ 'border-l': size !== 100 }"
                    :style="{
                      borderColor: 'var(--border-subtle)',
                      ...(sqlBatchSize === size ? { backgroundColor: 'var(--accent-soft)', color: 'var(--accent)' } : { color: 'var(--text-muted)' }),
                    }"
                    @click="sqlBatchSize = size"
                  >
                    {{ size }}
                  </button>
                </div>
              </div>
            </template>
          </div>

          <!-- Streaming Live Progress -->
          <div
            v-if="isExporting && mode === 'stream'"
            class="rounded-lg border p-3 flex items-center justify-between gap-3"
            style="background-color: var(--accent-soft); border-color: var(--border-strong);"
          >
            <div class="flex items-center gap-2.5 min-w-0">
              <Loader2 class="w-4 h-4 animate-spin shrink-0" style="color: var(--accent);" />
              <div class="min-w-0">
                <div class="text-[12px] font-medium text-[var(--text-primary)]">
                  正在流式写入磁盘…
                </div>
                <div class="text-[10.5px] font-mono-code text-[var(--text-secondary)]">
                  {{ progressRows.toLocaleString() }} 行 · {{ formatBytes(progressBytes) }} · {{ formatDuration(progressElapsedMs) }}
                </div>
              </div>
            </div>
            <button
              type="button"
              :disabled="isCancelling"
              class="h-[26px] px-2.5 rounded-md border text-[11.5px] flex items-center gap-1 shrink-0 hover:opacity-90 disabled:opacity-50"
              style="color: var(--env-prod); background-color: var(--env-prod-soft); border-color: var(--env-prod);"
              @click="cancelStreaming"
            >
              <Square class="w-2.5 h-2.5 fill-current" />
              <span>{{ isCancelling ? '中止中…' : '取消导出' }}</span>
            </button>
          </div>

          <!-- Error Banner -->
          <div
            v-if="errorMessage"
            class="rounded-lg border px-3 py-2 text-[11.5px] flex items-start gap-2 select-text"
            style="color: var(--env-prod); background-color: var(--env-prod-soft); border-color: var(--env-prod);"
          >
            <AlertTriangle class="w-3.5 h-3.5 shrink-0 mt-0.5" />
            <span class="break-all">{{ errorMessage }}</span>
          </div>
        </div>

        <!-- Footer -->
        <div
          class="px-5 py-3 border-t flex items-center justify-between gap-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        >
          <span class="text-[10.5px] font-mono-code text-[var(--text-muted)] truncate">
            {{ defaultFileName }}
          </span>
          <div class="flex items-center gap-2 shrink-0">
            <button
              type="button"
              :disabled="isExporting"
              class="h-[29px] px-3 rounded-md border text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] disabled:opacity-40"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              @click="handleClose"
            >
              取消
            </button>
            <button
              type="button"
              :disabled="isExporting"
              class="btn-primary hud-chamfer h-[29px] px-3.5 text-[12px] font-semibold flex items-center gap-1.5 disabled:opacity-50"
              @click="startExport"
            >
              <Loader2 v-if="isExporting" class="w-3.5 h-3.5 animate-spin" />
              <Download v-else class="w-3.5 h-3.5" />
              <span>{{ mode === 'stream' ? '选择路径并开始流式导出' : '选择路径并导出' }}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
