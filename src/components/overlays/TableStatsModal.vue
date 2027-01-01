<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Code2, HardDrive, Loader2, TableProperties, X } from 'lucide-vue-next';
import { apiGetTableStats } from '@/api/tauri';
import { ENGINE_META } from '@/types/connection';
import type { TableStats } from '@/types/ipc';
import { formatBytes } from '@/utils/export';
import { formatCompressionRatio } from '@/utils/sqlGen';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const props = defineProps<{
  open: boolean;
  connectionId: string;
  database: string;
  table: string;
}>();

const emit = defineEmits<{
  close: [];
}>();

const ui = useUiStore();
const workspace = useWorkspaceStore();

const loading = ref(false);
const error = ref<string | null>(null);
const stats = ref<TableStats | null>(null);

const compressionLabel = computed(() => {
  if (!stats.value) return null;
  if (stats.value.compressionRatio) return `${stats.value.compressionRatio.toFixed(2)}x`;
  return formatCompressionRatio(stats.value.compressedBytes, stats.value.uncompressedBytes);
});

async function loadStats() {
  if (!props.open || !props.connectionId || !props.table) return;
  loading.value = true;
  error.value = null;
  stats.value = null;
  try {
    stats.value = await apiGetTableStats(props.connectionId, props.database, props.table);
  } catch (err) {
    error.value =
      err && typeof err === 'object' && 'message' in err
        ? String((err as { message: unknown }).message)
        : String(err);
  } finally {
    loading.value = false;
  }
}

watch(
  () => [props.open, props.connectionId, props.database, props.table] as const,
  () => {
    void loadStats();
  },
  { immediate: true },
);

function handleKeydown(e: KeyboardEvent) {
  if (props.open && e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    emit('close');
  }
}

function generateSelect() {
  emit('close');
  void workspace.openFullColumnSelect(props.connectionId, props.database, props.table);
}

function openSchema() {
  emit('close');
  workspace.openSchemaTab(props.connectionId, props.database, props.table);
}

onMounted(() => document.addEventListener('keydown', handleKeydown));
onBeforeUnmount(() => document.removeEventListener('keydown', handleKeydown));
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="emit('close')"
    >
      <div
        class="relative w-full max-w-[490px] rounded-xl border overflow-hidden select-none"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
      >
        <div class="h-[2px] w-full" style="background: var(--prism-gradient);"></div>

        <!-- Header -->
        <div
          class="px-5 py-3.5 border-b flex items-center justify-between gap-2"
          style="border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-2 min-w-0">
            <HardDrive class="w-4 h-4 shrink-0" style="color: var(--accent);" />
            <div class="min-w-0">
              <div class="text-[13px] font-semibold text-[var(--text-primary)] font-mono-code truncate">
                {{ database }}.{{ table }}
              </div>
              <div class="text-[10.5px] text-[var(--text-muted)]">
                表体积与行数快查
                <template v-if="stats"> · {{ stats.elapsedMs }} ms</template>
              </div>
            </div>
          </div>
          <button
            type="button"
            class="p-1 rounded-md text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            @click="emit('close')"
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        <!-- Body -->
        <div class="px-5 py-4 text-[12px] select-text">
          <div v-if="loading" class="py-8 flex items-center justify-center gap-2 text-[var(--text-muted)]">
            <Loader2 class="w-4 h-4 animate-spin" style="color: var(--accent);" />
            <span>正在查询表统计信息...</span>
          </div>

          <div
            v-else-if="error"
            class="rounded-lg border px-3 py-2.5 text-[11.5px] break-all"
            style="color: var(--env-prod); background-color: var(--env-prod-soft); border-color: var(--env-prod);"
          >
            {{ error }}
          </div>

          <template v-else-if="stats">
            <div class="flex flex-wrap items-center gap-2 mb-3">
              <span
                class="text-[10px] font-mono-code font-semibold px-1.5 py-[1px] rounded border"
                :style="{
                  color: ENGINE_META[stats.engine].colorVar,
                  backgroundColor: ENGINE_META[stats.engine].softVar,
                  borderColor: 'var(--border-subtle)',
                }"
              >
                {{ ENGINE_META[stats.engine].label }}
              </span>
              <span
                v-if="stats.tableEngine"
                class="text-[11px] font-mono-code px-2 py-[1px] rounded border text-[var(--text-primary)]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              >
                {{ stats.tableEngine }}
              </span>
              <span
                v-if="stats.charsetOrCollation"
                class="text-[10.5px] font-mono-code text-[var(--text-muted)]"
              >
                {{ stats.charsetOrCollation }}
              </span>
            </div>

            <!-- Columnar Compression Metrics (e.g. ClickHouse) -->
            <div v-if="stats.compressedBytes !== null || stats.activeParts !== null" class="grid grid-cols-2 gap-2.5">
              <div class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">精确行数 / 预估</div>
                <div class="mt-0.5 text-[16px] font-mono-code font-semibold text-[var(--text-primary)]">
                  {{ (stats.exactRows ?? stats.approxRows ?? 0).toLocaleString() }}
                </div>
              </div>
              <div class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">活跃 Parts 数</div>
                <div class="mt-0.5 text-[16px] font-mono-code font-semibold text-[var(--text-primary)]">
                  {{ stats.activeParts !== null ? stats.activeParts.toLocaleString() : '—' }}
                </div>
              </div>
              <div class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">磁盘压缩体积</div>
                <div class="mt-0.5 text-[16px] font-mono-code font-semibold" style="color: var(--accent);">
                  {{ stats.compressedBytes !== null ? formatBytes(stats.compressedBytes) : '—' }}
                </div>
              </div>
              <div class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">原始未压缩 / 压缩比</div>
                <div class="mt-0.5 text-[15px] font-mono-code font-semibold text-[var(--text-primary)] flex items-baseline gap-1.5">
                  <span>{{ stats.uncompressedBytes !== null ? formatBytes(stats.uncompressedBytes) : '—' }}</span>
                  <span v-if="compressionLabel" class="text-[11px]" style="color: var(--badge-str-fg);">
                    {{ compressionLabel }}
                  </span>
                </div>
              </div>
            </div>

            <!-- MySQL / DuckDB Metrics -->
            <div v-else class="grid grid-cols-2 gap-2.5">
              <div class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">预估行数</div>
                <div class="mt-0.5 text-[16px] font-mono-code font-semibold text-[var(--text-primary)]">
                  {{ stats.approxRows !== null ? stats.approxRows.toLocaleString() : '—' }}
                </div>
              </div>
              <div class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">总存储体积</div>
                <div class="mt-0.5 text-[16px] font-mono-code font-semibold" style="color: var(--accent);">
                  {{ stats.totalBytes !== null ? formatBytes(stats.totalBytes) : '—' }}
                </div>
              </div>
              <div v-if="stats.dataBytes !== null" class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">数据大小 (Data)</div>
                <div class="mt-0.5 text-[15px] font-mono-code font-semibold text-[var(--text-primary)]">
                  {{ formatBytes(stats.dataBytes) }}
                </div>
              </div>
              <div v-if="stats.indexBytes !== null" class="rounded-lg border p-3" style="background-color: var(--bg-elevated); border-color: var(--border-subtle);">
                <div class="text-[10.5px] text-[var(--text-muted)]">索引大小 (Index)</div>
                <div class="mt-0.5 text-[15px] font-mono-code font-semibold text-[var(--text-primary)]">
                  {{ formatBytes(stats.indexBytes) }}
                </div>
              </div>
            </div>

            <!-- Keys & Comment -->
            <div
              v-if="stats.partitionBy || stats.orderBy || stats.comment"
              class="mt-3 rounded-lg border p-3 space-y-1.5 text-[11px]"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <div v-if="stats.partitionBy" class="font-mono-code flex gap-2">
                <span class="text-[var(--text-muted)] shrink-0">PARTITION BY</span>
                <span style="color: var(--badge-json-fg);">{{ stats.partitionBy }}</span>
              </div>
              <div v-if="stats.orderBy" class="font-mono-code flex gap-2">
                <span class="text-[var(--text-muted)] shrink-0">ORDER BY</span>
                <span style="color: var(--badge-num-fg);">{{ stats.orderBy }}</span>
              </div>
              <div v-if="stats.comment" class="flex gap-2">
                <span class="text-[var(--text-muted)] shrink-0">注释</span>
                <span class="text-[var(--text-secondary)]">{{ stats.comment }}</span>
              </div>
            </div>
          </template>
        </div>

        <!-- Footer -->
        <div
          class="px-5 py-3 border-t flex items-center justify-between gap-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-2">
            <button
              type="button"
              class="h-[27px] px-2.5 rounded-md border text-[11.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              @click="generateSelect"
            >
              <Code2 class="w-3.5 h-3.5" />
              <span>生成全列名 SELECT</span>
            </button>
            <button
              type="button"
              class="h-[27px] px-2.5 rounded-md border text-[11.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              @click="openSchema"
            >
              <TableProperties class="w-3.5 h-3.5" />
              <span>表结构 / DDL</span>
            </button>
          </div>
          <button
            type="button"
            class="h-[27px] px-3 rounded-md border text-[11.5px] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            @click="emit('close')"
          >
            {{ ui.decorEnabled && ui.theme !== 'dark' ? '✦ 关闭' : '关闭' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
