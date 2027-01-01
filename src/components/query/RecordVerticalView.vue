<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import {
  ArrowLeft,
  ArrowUpRight,
  ChevronDown,
  ChevronUp,
  Copy,
  Filter,
  Sparkles,
  X,
} from 'lucide-vue-next';
import type { ColumnMeta, QueryResult } from '@/types/ipc';
import type { DetectedCodec, TransformResult } from '@/core/codecs/types';
import { runCodecTransform } from '@/core/codecs/engine';
import { detectCodecs } from '@/core/codecs/registry';
import { filterRecordFields } from '@/utils/gridColumns';
import { copyToClipboard } from '@/utils/export';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore } from '@/stores/ui';
import CodePreviewPane from './CodePreviewPane.vue';

const props = defineProps<{
  result: QueryResult;
  rowIndices: readonly number[];
  rowIdx: number;
  commentMap?: ReadonlyMap<string, string>;
}>();

const emit = defineEmits<{
  'update:rowIdx': [idx: number];
  backToGrid: [];
}>();

const ui = useUiStore();
const transmuter = useTransmuterStore();

const filterText = ref('');
const nonNullOnly = ref(false);

// Ephemeral in-memory decoded previews (wiped on row change / result change / unmount)
const decodedMap = ref<Record<number, TransformResult | { error: string }>>({});
const expandedCols = ref<Set<number>>(new Set());
const decodingCols = ref<Set<number>>(new Set());

function clearDecodedCache() {
  decodedMap.value = {};
  expandedCols.value = new Set();
  decodingCols.value = new Set();
}

const clampedRowIdx = computed(() => {
  if (props.rowIndices.length === 0) return 0;
  return Math.min(Math.max(0, props.rowIdx), props.rowIndices.length - 1);
});

const currentRow = computed<readonly (string | null)[]>(() => {
  const realIdx = props.rowIndices[clampedRowIdx.value];
  if (realIdx === undefined) return [];
  return props.result.rows[realIdx] ?? [];
});

watch([() => props.result, clampedRowIdx], () => {
  clearDecodedCache();
});

const fields = computed(() =>
  filterRecordFields(
    props.result.columns,
    currentRow.value,
    filterText.value,
    nonNullOnly.value,
    props.commentMap,
  ),
);

const topCodecByCol = computed<Map<number, DetectedCodec>>(() => {
  const map = new Map<number, DetectedCodec>();
  const row = currentRow.value;
  for (let i = 0; i < props.result.columns.length; i++) {
    const val = row[i];
    if (!val || val.length < 2) continue;
    const matches = detectCodecs(val);
    const best = matches[0];
    if (best && best.match.confidence >= 75) {
      map.set(i, best);
    }
  }
  return map;
});

function typeBadgeStyle(col: ColumnMeta): Record<string, string> {
  switch (col.logicalType) {
    case 'json':
      return { color: 'var(--badge-json-fg)', backgroundColor: 'var(--badge-json-bg)' };
    case 'array':
    case 'tuple':
      return { color: 'var(--badge-arr-fg)', backgroundColor: 'var(--badge-arr-bg)' };
    case 'integer':
    case 'unsigned':
    case 'decimal':
    case 'float':
      return { color: 'var(--badge-num-fg)', backgroundColor: 'var(--badge-num-bg)' };
    case 'datetime':
      return { color: 'var(--badge-dt-fg)', backgroundColor: 'var(--badge-dt-bg)' };
    case 'boolean':
      return { color: 'var(--badge-bool-fg)', backgroundColor: 'var(--badge-bool-bg)' };
    default:
      return { color: 'var(--badge-str-fg)', backgroundColor: 'var(--badge-str-bg)' };
  }
}

function canToggleDecode(colIdx: number, val: string | null): boolean {
  if (val === null || val === '') return false;
  return topCodecByCol.value.has(colIdx) || val.length > 80 || val.includes('\n');
}

async function toggleInlineDecode(colIdx: number, val: string | null) {
  if (val === null) return;
  const nextExpanded = new Set(expandedCols.value);
  if (nextExpanded.has(colIdx)) {
    nextExpanded.delete(colIdx);
    expandedCols.value = nextExpanded;
    return;
  }

  nextExpanded.add(colIdx);
  expandedCols.value = nextExpanded;

  if (decodedMap.value[colIdx]) return;

  const detected = topCodecByCol.value.get(colIdx);
  if (!detected) {
    decodedMap.value = {
      ...decodedMap.value,
      [colIdx]: { output: val, language: 'text' },
    };
    return;
  }

  const nextLoading = new Set(decodingCols.value);
  nextLoading.add(colIdx);
  decodingCols.value = nextLoading;

  try {
    const res = await runCodecTransform(detected.plugin.id, detected.match.defaultAction, val);
    if (!expandedCols.value.has(colIdx)) return;
    decodedMap.value = { ...decodedMap.value, [colIdx]: res };
  } catch (err) {
    decodedMap.value = {
      ...decodedMap.value,
      [colIdx]: { error: err instanceof Error ? err.message : String(err) },
    };
  } finally {
    const done = new Set(decodingCols.value);
    done.delete(colIdx);
    decodingCols.value = done;
  }
}

function getDecodedError(colIdx: number): string | null {
  const entry = decodedMap.value[colIdx];
  return entry && 'error' in entry ? entry.error : null;
}

function getDecodedResult(colIdx: number): TransformResult | null {
  const entry = decodedMap.value[colIdx];
  return entry && !('error' in entry) ? entry : null;
}

function sendToTransmuter(colIdx: number, val: string) {
  const top = topCodecByCol.value.get(colIdx);
  transmuter.openTransmuter(val, top?.plugin.id ?? null);
}

async function copyFieldValue(val: string | null) {
  await copyToClipboard(val === null ? 'NULL' : val);
  ui.addToast('已复制字段值', 'success', 1400);
}

function goPrevRow() {
  if (clampedRowIdx.value > 0) emit('update:rowIdx', clampedRowIdx.value - 1);
}

function goNextRow() {
  if (clampedRowIdx.value + 1 < props.rowIndices.length) {
    emit('update:rowIdx', clampedRowIdx.value + 1);
  }
}

function onGlobalKeyDown(e: KeyboardEvent) {
  if (e.altKey && e.key === 'ArrowUp') {
    e.preventDefault();
    goPrevRow();
  } else if (e.altKey && e.key === 'ArrowDown') {
    e.preventDefault();
    goNextRow();
  }
}

onMounted(() => window.addEventListener('keydown', onGlobalKeyDown));
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeyDown);
  clearDecodedCache();
});
</script>

<template>
  <div class="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden bg-[var(--bg-app)]">
    <!-- Vertical View Toolbar -->
    <div
      class="h-[34px] shrink-0 px-3 border-b flex items-center justify-between gap-2 select-none"
      style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
    >
      <div class="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          class="h-[22px] px-2 rounded border flex items-center gap-1 text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="emit('backToGrid')"
        >
          <ArrowLeft class="w-3 h-3" />
          <span>返回表格</span>
        </button>

        <div class="w-[1px] h-3.5 mx-0.5" style="background-color: var(--border-subtle);"></div>

        <button
          type="button"
          title="上一行 (Alt+↑)"
          :disabled="clampedRowIdx <= 0"
          class="h-[22px] w-[22px] rounded border flex items-center justify-center hover:bg-[var(--bg-hover)] disabled:opacity-35"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="goPrevRow"
        >
          <ChevronUp class="w-3.5 h-3.5" />
        </button>
        <span class="px-1.5 font-mono-code text-[11.5px] text-[var(--text-primary)] tabular-nums">
          第 {{ rowIndices.length > 0 ? clampedRowIdx + 1 : 0 }} / {{ rowIndices.length }} 行
        </span>
        <button
          type="button"
          title="下一行 (Alt+↓)"
          :disabled="clampedRowIdx + 1 >= rowIndices.length"
          class="h-[22px] w-[22px] rounded border flex items-center justify-center hover:bg-[var(--bg-hover)] disabled:opacity-35"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="goNextRow"
        >
          <ChevronDown class="w-3.5 h-3.5" />
        </button>
      </div>

      <div class="flex items-center gap-2 min-w-0">
        <div class="relative">
          <Filter class="w-3 h-3 absolute left-2 top-1/2 -translate-y-1/2 text-[var(--text-muted)] pointer-events-none" />
          <input
            v-model="filterText"
            type="text"
            placeholder="按字段名或值过滤..."
            class="h-[22px] w-[140px] sm:w-[200px] pl-6 pr-5 rounded border text-[11px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          />
          <button
            v-if="filterText"
            type="button"
            class="absolute right-1 top-1/2 -translate-y-1/2 p-0.5 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click="filterText = ''"
          >
            <X class="w-3 h-3" />
          </button>
        </div>

        <button
          type="button"
          class="h-[22px] px-2 rounded border text-[11px] flex items-center gap-1 transition-colors shrink-0"
          :style="
            nonNullOnly
              ? { backgroundColor: 'var(--accent-soft)', borderColor: 'var(--accent)', color: 'var(--accent)' }
              : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)' }
          "
          @click="nonNullOnly = !nonNullOnly"
        >
          <span>仅看非空</span>
        </button>

        <span class="hidden md:inline text-[10.5px] font-mono-code text-[var(--text-muted)] shrink-0 tabular-nums">
          {{ fields.length }} / {{ result.columns.length }} 字段
        </span>
      </div>
    </div>

    <!-- 3-Column Vertical Record Table -->
    <div class="flex-1 overflow-auto min-h-0">
      <div
        v-if="rowIndices.length === 0"
        class="py-16 text-center text-[12px] text-[var(--text-muted)]"
      >
        当前没有可透视的数据行
      </div>
      <div
        v-else-if="fields.length === 0"
        class="py-16 text-center text-[12px] text-[var(--text-muted)]"
      >
        当前筛选条件下没有匹配的字段
      </div>
      <table v-else class="w-full border-collapse text-[12px]">
        <thead
          class="sticky top-0 z-10 border-b text-[10.5px] uppercase tracking-wider text-[var(--text-muted)] select-none"
          style="background-color: var(--grid-header-bg); border-color: var(--border-subtle);"
        >
          <tr>
            <th class="py-1.5 px-3 text-left font-medium w-[220px] min-w-[160px]">字段名</th>
            <th class="py-1.5 px-2.5 text-left font-medium w-[130px] min-w-[96px]">类型</th>
            <th class="py-1.5 px-3 text-left font-medium">字段值</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="field in fields"
            :key="field.colIdx"
            class="group border-b align-top transition-colors hover:bg-[var(--bg-hover)]"
            style="border-color: var(--border-subtle);"
          >
            <!-- Field Name -->
            <td class="py-2 px-3 border-r" style="border-color: var(--grid-col-divider);">
              <div class="font-mono-code font-medium text-[var(--text-primary)] break-all">
                {{ field.column.name }}
              </div>
              <div
                v-if="field.comment"
                class="text-[10.5px] text-[var(--text-muted)] mt-0.5 leading-snug"
              >
                {{ field.comment }}
              </div>
            </td>

            <!-- Field Type Badge -->
            <td class="py-2 px-2.5 border-r" style="border-color: var(--grid-col-divider);">
              <span
                class="inline-block text-[10px] font-mono-code px-1.5 py-[1px] rounded font-medium max-w-full truncate"
                :style="typeBadgeStyle(field.column)"
                :title="field.column.rawType"
              >
                {{ field.column.rawType }}
              </span>
            </td>

            <!-- Field Value + Actions + Inline Codec Preview -->
            <td class="py-2 px-3 select-text">
              <div class="flex items-start justify-between gap-2">
                <div class="min-w-0 flex-1 font-mono-code">
                  <span
                    v-if="field.value === null"
                    class="text-[10.5px] italic px-1.5 py-[0.5px] rounded select-none"
                    style="background-color: var(--grid-null-bg); color: var(--grid-null-fg);"
                  >
                    NULL
                  </span>
                  <span
                    v-else-if="field.value === ''"
                    class="text-[11px] italic text-[var(--text-muted)] select-none"
                  >
                    "" (空字符串)
                  </span>
                  <span
                    v-else
                    class="whitespace-pre-wrap break-all leading-relaxed"
                    :style="
                      field.column.logicalType === 'json'
                        ? { color: 'var(--badge-json-fg)' }
                        : field.column.logicalType === 'array' || field.column.logicalType === 'tuple'
                          ? { color: 'var(--badge-arr-fg)' }
                          : { color: 'var(--text-primary)' }
                    "
                  >{{ field.value }}</span>
                </div>

                <!-- Action Pills -->
                <div class="flex items-center gap-1 shrink-0 opacity-75 group-hover:opacity-100 transition-opacity">
                  <button
                    v-if="canToggleDecode(field.colIdx, field.value)"
                    type="button"
                    class="h-[20px] px-1.5 rounded border text-[10px] flex items-center gap-1"
                    :style="
                      expandedCols.has(field.colIdx)
                        ? { color: 'var(--accent)', backgroundColor: 'var(--accent-soft)', borderColor: 'var(--accent)' }
                        : { color: 'var(--text-secondary)', backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }
                    "
                    @click="toggleInlineDecode(field.colIdx, field.value)"
                  >
                    <Sparkles class="w-2.5 h-2.5" />
                    <span>
                      {{
                        expandedCols.has(field.colIdx)
                          ? '收起'
                          : topCodecByCol.get(field.colIdx)
                            ? `解码 ${topCodecByCol.get(field.colIdx)!.plugin.name}`
                            : '展开'
                      }}
                    </span>
                  </button>
                  <button
                    type="button"
                    title="复制值"
                    class="h-[20px] w-[20px] rounded border flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    @click="copyFieldValue(field.value)"
                  >
                    <Copy class="w-2.5 h-2.5" />
                  </button>
                  <button
                    v-if="field.value !== null"
                    type="button"
                    title="送入秘银转换工作台 (Ctrl+Shift+T)"
                    class="h-[20px] px-1.5 rounded border text-[10px] flex items-center gap-0.5 text-[var(--text-secondary)] hover:text-[var(--accent)] hover:border-[var(--accent)]"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    @click="sendToTransmuter(field.colIdx, field.value!)"
                  >
                    <span>转换台</span>
                    <ArrowUpRight class="w-2.5 h-2.5" />
                  </button>
                </div>
              </div>

              <!-- Inline Ephemeral Transmuter Preview -->
              <div
                v-if="expandedCols.has(field.colIdx)"
                class="mt-2 rounded-lg border overflow-hidden"
                style="border-color: var(--border-strong); background-color: var(--editor-bg);"
              >
                <div
                  v-if="decodingCols.has(field.colIdx)"
                  class="px-3 py-2 text-[11px] text-[var(--text-muted)]"
                >
                  正在解码...
                </div>
                <div
                  v-else-if="getDecodedError(field.colIdx)"
                  class="px-3 py-2 text-[11px]"
                  style="color: var(--env-prod);"
                >
                  {{ getDecodedError(field.colIdx) }}
                </div>
                <template v-else-if="getDecodedResult(field.colIdx)">
                  <div
                    v-if="getDecodedResult(field.colIdx)?.meta?.length"
                    class="px-2.5 py-1.5 border-b flex flex-wrap gap-2 text-[10.5px] font-mono-code"
                    style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
                  >
                    <span
                      v-for="m in getDecodedResult(field.colIdx)!.meta"
                      :key="m.label"
                      class="px-1.5 py-[1px] rounded border"
                      style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    >
                      <span class="text-[var(--text-muted)]">{{ m.label }} </span>
                      <span class="text-[var(--text-primary)]">{{ m.value }}</span>
                    </span>
                  </div>
                  <div class="h-[170px] overflow-hidden">
                    <CodePreviewPane
                      :model-value="getDecodedResult(field.colIdx)!.output"
                      :language="getDecodedResult(field.colIdx)!.language ?? 'text'"
                    />
                  </div>
                </template>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
