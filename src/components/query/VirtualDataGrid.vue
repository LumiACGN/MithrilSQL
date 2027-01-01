<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useVirtualizer } from '@tanstack/vue-virtual';
import {
  ArrowDown,
  ArrowUp,
  Braces,
  Copy,
  FileJson,
  Filter,
  ListFilter,
  MoveHorizontal,
  Pin,
  PinOff,
  Table2,
} from 'lucide-vue-next';
import type { ColumnMeta, QueryResult } from '@/types/ipc';
import {
  isNumericLogicalType,
  type CellSelectionRange,
  type SelectedCellRef,
} from '@/types/query';
import { computeFrozenOffsets, partitionColumns } from '@/utils/gridColumns';
import {
  formatSelectionAsJson,
  formatSelectionAsMarkdown,
  formatSelectionAsSqlIn,
  formatSelectionAsTsv,
  isCellInRange,
  normalizeRange,
} from '@/utils/gridSelection';
import { copyToClipboard } from '@/utils/export';
import { useUiStore } from '@/stores/ui';

const ROW_HEIGHT = 27;
const HEADER_HEIGHT = 31;
const INDEX_COL_WIDTH = 48;

const props = defineProps<{
  result: QueryResult;
  rowIndices: readonly number[];
  sortCol: number | null;
  sortDir: 'asc' | 'desc';
  selectedCell: SelectedCellRef | null;
  selectionRange: CellSelectionRange | null;
  frozenCols: readonly number[];
}>();

const emit = defineEmits<{
  sort: [colIdx: number];
  selectCell: [cell: SelectedCellRef, openInspector: boolean];
  'update:selectionRange': [range: CellSelectionRange | null];
  toggleFreezeCol: [colIdx: number];
  clearFrozenCols: [];
  openRecordView: [displayRowIdx: number];
}>();

const ui = useUiStore();
const gridRootRef = ref<HTMLElement | null>(null);
const scrollContainerRef = ref<HTMLElement | null>(null);
const columnWidths = ref<number[]>([]);

// Short CSS highlight flash after column quick jump (~650ms, no infinite animation)
const highlightedColIdx = ref<number | null>(null);
let highlightTimer: number | undefined;

// Pointer drag state kept non-reactive for 60fps drag performance
let isDraggingRange = false;
let dragAnchorRow = 0;
let dragAnchorCol = 0;

// Cell context menu state
const ctxMenu = ref<{
  open: boolean;
  x: number;
  y: number;
  displayRowIdx: number;
  colIdx: number;
}>({ open: false, x: 0, y: 0, displayRowIdx: 0, colIdx: 0 });

// Header context menu state (Freeze / Unfreeze / Clear all)
const headerCtxMenu = ref<{
  open: boolean;
  x: number;
  y: number;
  colIdx: number;
}>({ open: false, x: 0, y: 0, colIdx: 0 });

const normalizedSelection = computed(() =>
  props.selectionRange ? normalizeRange(props.selectionRange) : null,
);

const colPartition = computed(() =>
  partitionColumns(props.result.columns.length, props.frozenCols),
);

const frozenSet = computed(() => new Set(colPartition.value.frozen));

const frozenLayout = computed(() =>
  computeFrozenOffsets(colPartition.value.frozen, columnWidths.value, INDEX_COL_WIDTH),
);

function estimateInitialWidth(col: ColumnMeta, colIdx: number, result: QueryResult): number {
  const sampleCount = Math.min(result.rows.length, 40);
  let maxChars = col.name.length + Math.min(col.rawType.length, 10) + 6;
  for (let i = 0; i < sampleCount; i++) {
    const val = result.rows[i]?.[colIdx];
    if (val !== null && val !== undefined) {
      maxChars = Math.max(maxChars, val.length);
    }
  }
  const px = Math.round(maxChars * 7.6 + 28);
  if (col.logicalType === 'json' || col.logicalType === 'array' || col.logicalType === 'tuple') {
    return Math.min(280, Math.max(150, px));
  }
  return Math.min(240, Math.max(96, px));
}

watch(
  () => props.result,
  (res) => {
    columnWidths.value = res.columns.map((c, idx) => estimateInitialWidth(c, idx, res));
  },
  { immediate: true },
);

const rowVirtualizer = useVirtualizer(
  computed(() => ({
    count: props.rowIndices.length,
    getScrollElement: () => scrollContainerRef.value,
    estimateSize: () => ROW_HEIGHT,
    overscan: 14,
  })),
);

// Horizontal virtualizer covers ONLY unfrozen columns; frozen columns stay sticky & never unmount.
const colVirtualizer = useVirtualizer(
  computed(() => ({
    horizontal: true,
    count: colPartition.value.unfrozen.length,
    getScrollElement: () => scrollContainerRef.value,
    estimateSize: (vIdx: number) => {
      const colIdx = colPartition.value.unfrozen[vIdx];
      return colIdx !== undefined ? (columnWidths.value[colIdx] ?? 140) : 140;
    },
    overscan: 4,
    paddingStart: frozenLayout.value.totalWidth,
  })),
);

watch(
  [columnWidths, () => props.frozenCols],
  () => {
    colVirtualizer.value.measure();
  },
  { deep: true },
);

const virtualRows = computed(() => rowVirtualizer.value.getVirtualItems());
const virtualUnfrozenCols = computed(() => colVirtualizer.value.getVirtualItems());

const unfrozenTotalWidth = computed(() =>
  colPartition.value.unfrozen.reduce((acc, idx) => acc + (columnWidths.value[idx] ?? 140), 0),
);

const totalHeight = computed(() => rowVirtualizer.value.getTotalSize());
const totalWidth = computed(() =>
  Math.max(
    colVirtualizer.value.getTotalSize(),
    frozenLayout.value.totalWidth + unfrozenTotalWidth.value,
  ),
);

const frozenBoundaryStyle = computed(() => ({
  borderRight:
    ui.decorEnabled && ui.theme !== 'dark'
      ? '1px solid var(--accent)'
      : '1px solid var(--border-strong)',
  boxShadow: 'var(--grid-frozen-shadow)',
}));

function getCellValue(displayRowIdx: number, colIdx: number): string | null {
  const realRowIdx = props.rowIndices[displayRowIdx];
  if (realRowIdx === undefined) return null;
  return props.result.rows[realRowIdx]?.[colIdx] ?? null;
}

function getOpaqueRowBg(displayRowIdx: number): string {
  if (props.selectedCell?.rowIdx === displayRowIdx) {
    return ui.theme === 'light'
      ? '#e2f2fc'
      : ui.theme === 'dark'
        ? '#1d2736'
        : '#112138';
  }
  if (displayRowIdx % 2 === 1) {
    return ui.theme === 'light'
      ? '#f7fafd'
      : ui.theme === 'dark'
        ? '#111317'
        : '#0a101d';
  }
  return 'var(--bg-app)';
}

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

function shortRawType(rawType: string): string {
  const lower = rawType.toLowerCase();
  if (lower.startsWith('lowcardinality(')) return 'LC';
  if (lower.startsWith('nullable(')) {
    return shortRawType(rawType.slice(9, -1));
  }
  if (lower.startsWith('array(') || lower.endsWith('[]')) return 'Array';
  if (lower.startsWith('tuple(') || lower.startsWith('struct(')) return 'Struct';
  if (lower.startsWith('decimal')) return 'Decimal';
  if (lower.startsWith('varchar')) return 'varchar';
  if (lower.startsWith('datetime64')) return 'DT64';
  if (lower.startsWith('datetime') || lower.startsWith('timestamp')) return 'DT';
  if (lower.startsWith('bigint')) return 'BIGINT';
  if (lower.startsWith('tinyint')) return 'tiny';
  return rawType.length > 9 ? rawType.slice(0, 8) : rawType;
}

function cellBorderShadow(
  displayRowIdx: number,
  colIdx: number,
  isLastFrozen: boolean,
): string {
  const shadows: string[] = [];
  if (isLastFrozen) {
    shadows.push('var(--grid-frozen-shadow)');
  }
  const norm = normalizedSelection.value;
  const isActive =
    props.selectedCell?.rowIdx === displayRowIdx && props.selectedCell?.colIdx === colIdx;
  if (!norm) {
    if (isActive) shadows.push('inset 0 0 0 1.5px var(--grid-cell-ring)');
  } else if (norm.cellCount === 1) {
    if (isActive || isCellInRange(displayRowIdx, colIdx, norm)) {
      shadows.push('inset 0 0 0 1.5px var(--grid-cell-ring)');
    }
  } else if (isCellInRange(displayRowIdx, colIdx, norm)) {
    if (displayRowIdx === norm.minRow) shadows.push('inset 0 1px 0 var(--grid-cell-ring)');
    if (displayRowIdx === norm.maxRow) shadows.push('inset 0 -1px 0 var(--grid-cell-ring)');
    if (colIdx === norm.minCol) shadows.push('inset 1px 0 0 var(--grid-cell-ring)');
    if (colIdx === norm.maxCol) shadows.push('inset -1px 0 0 var(--grid-cell-ring)');
  }
  return shadows.length > 0 ? shadows.join(', ') : 'none';
}

function headerStyleExtra(colIdx: number, isLastFrozen: boolean): Record<string, string> {
  const style: Record<string, string> = {};
  if (highlightedColIdx.value === colIdx) {
    style.backgroundColor = 'var(--accent-soft)';
    style.boxShadow = 'inset 0 -2px 0 var(--accent), inset 0 0 0 1px var(--accent)';
  } else if (props.sortCol === colIdx) {
    style.boxShadow = 'inset 0 -1.5px 0 var(--accent)';
  }
  if (isLastFrozen) {
    style.borderRight =
      ui.decorEnabled && ui.theme !== 'dark'
        ? '1px solid var(--accent)'
        : '1px solid var(--border-strong)';
    style.boxShadow = style.boxShadow
      ? `${style.boxShadow}, var(--grid-frozen-shadow)`
      : 'var(--grid-frozen-shadow)';
  }
  return style;
}

function startColumnResize(e: PointerEvent, colIdx: number) {
  e.preventDefault();
  e.stopPropagation();
  const startX = e.clientX;
  const startWidth = columnWidths.value[colIdx] ?? 140;

  const onMove = (ev: PointerEvent) => {
    const next = Math.min(540, Math.max(64, Math.round(startWidth + (ev.clientX - startX))));
    columnWidths.value[colIdx] = next;
    colVirtualizer.value.measure();
  };

  const onUp = () => {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  };

  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

/**
 * O(1) auto-fit: samples ONLY currently visible viewport rows (up to 50).
 */
function autoFitColumn(colIdx: number) {
  const col = props.result.columns[colIdx];
  if (!col) return;
  let maxChars = col.name.length + Math.min(col.rawType.length, 8) + 6;
  const visible = virtualRows.value;
  const count = Math.min(visible.length, 50);
  for (let i = 0; i < count; i++) {
    const vr = visible[i];
    if (!vr) continue;
    const val = getCellValue(vr.index, colIdx);
    if (val) maxChars = Math.max(maxChars, val.length);
  }
  columnWidths.value[colIdx] = Math.min(480, Math.max(76, Math.round(maxChars * 7.6 + 28)));
  colVirtualizer.value.measure();
}

function selectWholeColumn(colIdx: number) {
  if (props.rowIndices.length > 0) {
    emit('update:selectionRange', {
      anchorRow: 0,
      anchorCol: colIdx,
      focusRow: props.rowIndices.length - 1,
      focusCol: colIdx,
    });
  }
}

function handleHeaderClick(e: MouseEvent, colIdx: number) {
  selectWholeColumn(colIdx);
  if (e.altKey) return;
  emit('sort', colIdx);
}

function openHeaderContextMenu(e: MouseEvent, colIdx: number) {
  e.preventDefault();
  e.stopPropagation();
  ctxMenu.value.open = false;
  headerCtxMenu.value = {
    open: true,
    x: Math.min(e.clientX, window.innerWidth - 208),
    y: Math.min(e.clientY, window.innerHeight - 190),
    colIdx,
  };
}

function handleCellPointerDown(e: PointerEvent, displayRowIdx: number, colIdx: number) {
  if (e.button !== 0) return;
  gridRootRef.value?.focus({ preventScroll: true });

  if (e.shiftKey && props.selectionRange) {
    emit('update:selectionRange', {
      anchorRow: props.selectionRange.anchorRow,
      anchorCol: props.selectionRange.anchorCol,
      focusRow: displayRowIdx,
      focusCol: colIdx,
    });
    return;
  }

  isDraggingRange = true;
  dragAnchorRow = displayRowIdx;
  dragAnchorCol = colIdx;
  emit('update:selectionRange', {
    anchorRow: displayRowIdx,
    anchorCol: colIdx,
    focusRow: displayRowIdx,
    focusCol: colIdx,
  });
}

function handleCellPointerEnter(displayRowIdx: number, colIdx: number) {
  if (!isDraggingRange) return;
  const prev = props.selectionRange;
  if (prev && prev.focusRow === displayRowIdx && prev.focusCol === colIdx) return;
  emit('update:selectionRange', {
    anchorRow: dragAnchorRow,
    anchorCol: dragAnchorCol,
    focusRow: displayRowIdx,
    focusCol: colIdx,
  });
}

function handleCellClick(e: MouseEvent, displayRowIdx: number, colIdx: number) {
  if (e.shiftKey) return;
  const norm = normalizedSelection.value;
  if (norm && norm.cellCount > 1) {
    emit('selectCell', { rowIdx: displayRowIdx, colIdx }, false);
    return;
  }
  const col = props.result.columns[colIdx];
  const val = getCellValue(displayRowIdx, colIdx);
  const shouldAutoInspect =
    col?.logicalType === 'json' ||
    col?.logicalType === 'array' ||
    col?.logicalType === 'tuple' ||
    (val !== null && (val.length > 36 || val.includes('\n')));
  emit('selectCell', { rowIdx: displayRowIdx, colIdx }, shouldAutoInspect);
}

function stopDrag() {
  isDraggingRange = false;
}

function getActiveRange(fallbackRow?: number, fallbackCol?: number): CellSelectionRange | null {
  if (props.selectionRange) return props.selectionRange;
  if (fallbackRow !== undefined && fallbackCol !== undefined) {
    return {
      anchorRow: fallbackRow,
      anchorCol: fallbackCol,
      focusRow: fallbackRow,
      focusCol: fallbackCol,
    };
  }
  if (props.selectedCell) {
    return {
      anchorRow: props.selectedCell.rowIdx,
      anchorCol: props.selectedCell.colIdx,
      focusRow: props.selectedCell.rowIdx,
      focusCol: props.selectedCell.colIdx,
    };
  }
  return null;
}

function openContextMenu(e: MouseEvent, displayRowIdx: number, colIdx: number) {
  e.preventDefault();
  headerCtxMenu.value.open = false;
  const norm = normalizedSelection.value;
  if (!isCellInRange(displayRowIdx, colIdx, norm)) {
    emit('selectCell', { rowIdx: displayRowIdx, colIdx }, false);
    emit('update:selectionRange', {
      anchorRow: displayRowIdx,
      anchorCol: colIdx,
      focusRow: displayRowIdx,
      focusCol: colIdx,
    });
  }
  ctxMenu.value = {
    open: true,
    x: Math.min(e.clientX, window.innerWidth - 224),
    y: Math.min(e.clientY, window.innerHeight - 210),
    displayRowIdx,
    colIdx,
  };
}

function closeContextMenus() {
  if (ctxMenu.value.open) ctxMenu.value.open = false;
  if (headerCtxMenu.value.open) headerCtxMenu.value.open = false;
}

async function copyRange(format: 'tsv' | 'in' | 'json' | 'md') {
  const range = getActiveRange(ctxMenu.value.displayRowIdx, ctxMenu.value.colIdx);
  if (!range) return;
  const norm = normalizeRange(range);
  let text = '';
  let toast = '';
  if (format === 'tsv') {
    text = formatSelectionAsTsv(props.result, props.rowIndices, range);
    toast = norm.cellCount === 1 ? '已复制单元格值' : `已复制 ${norm.cellCount} 格为 TSV`;
  } else if (format === 'in') {
    text = formatSelectionAsSqlIn(props.result, props.rowIndices, range);
    toast = '已复制去重 SQL IN (...)';
  } else if (format === 'json') {
    text = formatSelectionAsJson(props.result, props.rowIndices, range);
    toast = '已复制选区为 JSON';
  } else {
    text = formatSelectionAsMarkdown(props.result, props.rowIndices, range);
    toast = '已复制选区为 Markdown 表格';
  }
  await copyToClipboard(text);
  ui.addToast(toast, 'success', 1500);
  closeContextMenus();
}

function inspectCtxCell() {
  emit(
    'selectCell',
    { rowIdx: ctxMenu.value.displayRowIdx, colIdx: ctxMenu.value.colIdx },
    true,
  );
  closeContextMenus();
}

function handleKeyDown(e: KeyboardEvent) {
  const mod = e.ctrlKey || e.metaKey;
  if (mod && e.key.toLowerCase() === 'c') {
    const activeSel = window.getSelection();
    if (activeSel && activeSel.toString().length > 0) return;
    if (!props.selectionRange && !props.selectedCell) return;
    e.preventDefault();
    void copyRange('tsv');
  }
}

function jumpToColumn(colIdx: number) {
  if (colIdx < 0 || colIdx >= props.result.columns.length) return;
  const scroller = scrollContainerRef.value;
  if (scroller && !frozenSet.value.has(colIdx)) {
    const unfrozen = colPartition.value.unfrozen;
    const posInUnfrozen = unfrozen.indexOf(colIdx);
    if (posInUnfrozen >= 0) {
      let leftOffset = 0;
      for (let i = 0; i < posInUnfrozen; i++) {
        leftOffset += columnWidths.value[unfrozen[i]!] ?? 140;
      }
      scroller.scrollTo({ left: Math.max(0, leftOffset - 12), behavior: 'smooth' });
    }
  }

  if (highlightTimer !== undefined) window.clearTimeout(highlightTimer);
  highlightedColIdx.value = colIdx;
  highlightTimer = window.setTimeout(() => {
    highlightedColIdx.value = null;
    highlightTimer = undefined;
  }, 650);
}

defineExpose({ jumpToColumn });

function handleDocEscape(e: KeyboardEvent) {
  if (e.key === 'Escape' && (ctxMenu.value.open || headerCtxMenu.value.open)) {
    e.preventDefault();
    e.stopPropagation();
    closeContextMenus();
  }
}

onMounted(() => {
  document.addEventListener('click', closeContextMenus);
  document.addEventListener('keydown', handleDocEscape);
  window.addEventListener('pointerup', stopDrag);
});
onBeforeUnmount(() => {
  document.removeEventListener('click', closeContextMenus);
  document.removeEventListener('keydown', handleDocEscape);
  window.removeEventListener('pointerup', stopDrag);
  if (highlightTimer !== undefined) {
    window.clearTimeout(highlightTimer);
    highlightTimer = undefined;
  }
});
</script>

<template>
  <div
    ref="gridRootRef"
    tabindex="0"
    class="relative flex-1 min-w-0 min-h-0 overflow-hidden bg-[var(--bg-app)] focus:outline-none"
    @keydown="handleKeyDown"
  >
    <div
      ref="scrollContainerRef"
      class="w-full h-full overflow-auto font-mono-code text-[12px]"
    >
      <div
        class="relative"
        :style="{
          width: `${totalWidth}px`,
          height: `${HEADER_HEIGHT + totalHeight}px`,
        }"
      >
        <!-- Sticky Header Row -->
        <div
          class="sticky top-0 z-20 flex"
          :style="{
            height: `${HEADER_HEIGHT}px`,
            width: `${totalWidth}px`,
            backgroundColor: 'var(--grid-header-bg)',
            borderBottom: '1px solid var(--border-subtle)',
          }"
        >
          <!-- Corner # Index Header -->
          <div
            class="sticky left-0 z-40 shrink-0 flex items-center justify-end pr-2 text-[10.5px] font-semibold text-[var(--text-muted)] select-none"
            :style="{
              width: `${INDEX_COL_WIDTH}px`,
              backgroundColor: 'var(--grid-idx-bg)',
              borderRight: '1px solid var(--grid-col-divider)',
            }"
          >
            #
          </div>

          <!-- Pinned Frozen Headers (never unmounted by horizontal virtualizer) -->
          <div
            v-for="(colIdx, k) in colPartition.frozen"
            :key="`fh-${colIdx}`"
            class="sticky z-30 shrink-0 flex items-center px-2.5 gap-1 cursor-pointer select-none transition-colors duration-200 hover:bg-[var(--bg-hover)] group"
            :style="{
              left: `${frozenLayout.offsets[k]}px`,
              width: `${columnWidths[colIdx] ?? 140}px`,
              backgroundColor: 'var(--grid-header-bg)',
              borderRight: '1px solid var(--grid-col-divider)',
              ...headerStyleExtra(colIdx, k === colPartition.frozen.length - 1),
            }"
            :title="`${result.columns[colIdx]?.name} : ${result.columns[colIdx]?.rawType}（已冻结，右键更多操作）`"
            @click="handleHeaderClick($event, colIdx)"
            @contextmenu="openHeaderContextMenu($event, colIdx)"
          >
            <span
              class="truncate font-medium"
              :class="sortCol === colIdx || highlightedColIdx === colIdx ? 'text-[var(--accent)]' : 'text-[var(--text-primary)]'"
            >
              {{ result.columns[colIdx]?.name }}
            </span>
            <ArrowUp
              v-if="sortCol === colIdx && sortDir === 'asc'"
              class="w-3 h-3 text-[var(--accent)] shrink-0"
            />
            <ArrowDown
              v-else-if="sortCol === colIdx && sortDir === 'desc'"
              class="w-3 h-3 text-[var(--accent)] shrink-0"
            />
            <button
              type="button"
              title="取消冻结此列"
              class="p-0.5 rounded hover:bg-[var(--bg-active)] shrink-0"
              style="color: var(--accent);"
              @click.stop="emit('toggleFreezeCol', colIdx)"
            >
              <Pin class="w-2.5 h-2.5 fill-current" />
            </button>
            <span
              v-if="result.columns[colIdx]"
              class="ml-auto text-[9.5px] px-1 py-[0.5px] rounded shrink-0 leading-tight font-medium"
              :style="typeBadgeStyle(result.columns[colIdx]!)"
            >
              {{ shortRawType(result.columns[colIdx]!.rawType) }}
            </span>

            <div
              class="absolute right-[-2px] top-0 bottom-0 w-[5px] cursor-col-resize z-10 hover:bg-[var(--accent)]/60"
              title="拖拽调整列宽，双击按当前可见行自适应"
              @pointerdown="startColumnResize($event, colIdx)"
              @dblclick.stop="autoFitColumn(colIdx)"
              @click.stop
            ></div>
          </div>

          <!-- Virtualized Unfrozen Headers -->
          <div
            v-for="vCol in virtualUnfrozenCols"
            :key="`uh-${colPartition.unfrozen[vCol.index]}`"
            class="absolute top-0 bottom-0 flex items-center px-2.5 gap-1 cursor-pointer select-none transition-colors duration-200 hover:bg-[var(--bg-hover)] group"
            :style="{
              left: `${vCol.start}px`,
              width: `${vCol.size}px`,
              borderRight: '1px solid var(--grid-col-divider)',
              ...headerStyleExtra(colPartition.unfrozen[vCol.index]!, false),
            }"
            :title="`${result.columns[colPartition.unfrozen[vCol.index]!]?.name} : ${result.columns[colPartition.unfrozen[vCol.index]!]?.rawType}（点击排序，Alt+点击选整列，右键冻结）`"
            @click="handleHeaderClick($event, colPartition.unfrozen[vCol.index]!)"
            @contextmenu="openHeaderContextMenu($event, colPartition.unfrozen[vCol.index]!)"
          >
            <span
              class="truncate font-medium"
              :class="
                sortCol === colPartition.unfrozen[vCol.index] ||
                highlightedColIdx === colPartition.unfrozen[vCol.index]
                  ? 'text-[var(--accent)]'
                  : 'text-[var(--text-primary)]'
              "
            >
              {{ result.columns[colPartition.unfrozen[vCol.index]!]?.name }}
            </span>
            <ArrowUp
              v-if="sortCol === colPartition.unfrozen[vCol.index] && sortDir === 'asc'"
              class="w-3 h-3 text-[var(--accent)] shrink-0"
            />
            <ArrowDown
              v-else-if="sortCol === colPartition.unfrozen[vCol.index] && sortDir === 'desc'"
              class="w-3 h-3 text-[var(--accent)] shrink-0"
            />
            <button
              type="button"
              title="冻结此列到左侧"
              class="hidden group-hover:flex p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--accent)] shrink-0"
              @click.stop="emit('toggleFreezeCol', colPartition.unfrozen[vCol.index]!)"
            >
              <Pin class="w-2.5 h-2.5" />
            </button>
            <span
              v-if="result.columns[colPartition.unfrozen[vCol.index]!]"
              class="ml-auto text-[9.5px] px-1 py-[0.5px] rounded shrink-0 leading-tight font-medium"
              :style="typeBadgeStyle(result.columns[colPartition.unfrozen[vCol.index]!]!)"
            >
              {{ shortRawType(result.columns[colPartition.unfrozen[vCol.index]!]!.rawType) }}
            </span>

            <div
              class="absolute right-[-2px] top-0 bottom-0 w-[5px] cursor-col-resize z-10 hover:bg-[var(--accent)]/60"
              title="拖拽调整列宽，双击按当前可见行自适应"
              @pointerdown="startColumnResize($event, colPartition.unfrozen[vCol.index]!)"
              @dblclick.stop="autoFitColumn(colPartition.unfrozen[vCol.index]!)"
              @click.stop
            ></div>
          </div>
        </div>

        <!-- Empty Filtered State -->
        <div
          v-if="rowIndices.length === 0"
          class="sticky left-0 w-full py-12 flex flex-col items-center justify-center gap-1.5 text-[var(--text-muted)] text-[12px] font-sans"
        >
          <Filter class="w-4 h-4 opacity-60" />
          <span>当前没有匹配的数据行</span>
        </div>

        <!-- Virtualized Rows -->
        <div
          v-for="vRow in virtualRows"
          :key="vRow.index"
          class="absolute left-0 flex group/row hover:bg-[var(--grid-row-hover)]"
          :style="{
            top: `${HEADER_HEIGHT + vRow.start}px`,
            height: `${vRow.size}px`,
            width: `${totalWidth}px`,
            backgroundColor:
              selectedCell?.rowIdx === vRow.index
                ? 'var(--grid-row-selected)'
                : vRow.index % 2 === 1
                  ? 'var(--grid-row-alt)'
                  : 'transparent',
            borderBottom: '1px solid var(--border-subtle)',
          }"
        >
          <!-- Sticky Row Index Cell (Double-click opens Vertical Record View) -->
          <div
            class="sticky left-0 z-20 shrink-0 flex items-center justify-end pr-2 text-[11px] select-none tabular-nums cursor-pointer"
            title="双击进入单行竖向透视视图"
            :style="{
              width: `${INDEX_COL_WIDTH}px`,
              backgroundColor: 'var(--grid-idx-bg)',
              borderRight: '1px solid var(--grid-col-divider)',
              boxShadow:
                selectedCell?.rowIdx === vRow.index
                  ? 'inset 2px 0 0 var(--accent)'
                  : 'none',
              color:
                selectedCell?.rowIdx === vRow.index
                  ? 'var(--accent)'
                  : 'var(--text-muted)',
              fontWeight: selectedCell?.rowIdx === vRow.index ? 600 : 400,
            }"
            @dblclick="emit('openRecordView', vRow.index)"
          >
            {{ vRow.index + 1 }}
          </div>

          <!-- Pinned Frozen Cells (opaque background so scrolling cells never bleed through) -->
          <div
            v-for="(colIdx, k) in colPartition.frozen"
            :key="`fc-${colIdx}`"
            class="sticky z-10 shrink-0 flex items-center px-2.5 overflow-hidden whitespace-nowrap text-ellipsis cursor-cell select-none"
            :class="[
              result.columns[colIdx] &&
              isNumericLogicalType(result.columns[colIdx]!.logicalType)
                ? 'justify-end tabular-nums'
                : 'justify-start',
            ]"
            :style="{
              left: `${frozenLayout.offsets[k]}px`,
              width: `${columnWidths[colIdx] ?? 140}px`,
              borderRight:
                k === colPartition.frozen.length - 1
                  ? frozenBoundaryStyle.borderRight
                  : '1px solid var(--grid-col-divider)',
              boxShadow: cellBorderShadow(
                vRow.index,
                colIdx,
                k === colPartition.frozen.length - 1,
              ),
              backgroundColor: isCellInRange(vRow.index, colIdx, normalizedSelection)
                ? 'var(--bg-selected)'
                : getOpaqueRowBg(vRow.index),
            }"
            @pointerdown="handleCellPointerDown($event, vRow.index, colIdx)"
            @pointerenter="handleCellPointerEnter(vRow.index, colIdx)"
            @click="handleCellClick($event, vRow.index, colIdx)"
            @dblclick="emit('selectCell', { rowIdx: vRow.index, colIdx }, true)"
            @contextmenu="openContextMenu($event, vRow.index, colIdx)"
          >
            <span
              v-if="getCellValue(vRow.index, colIdx) === null"
              class="text-[10px] italic px-1.5 py-[0.5px] rounded select-none"
              style="background-color: var(--grid-null-bg); color: var(--grid-null-fg);"
            >
              NULL
            </span>
            <span
              v-else-if="getCellValue(vRow.index, colIdx) === ''"
              class="text-[10.5px] text-[var(--text-muted)] italic select-none opacity-75"
            >
              ""
            </span>
            <span
              v-else
              class="truncate"
              :style="
                result.columns[colIdx]?.logicalType === 'json'
                  ? { color: 'var(--badge-json-fg)' }
                  : result.columns[colIdx]?.logicalType === 'array' ||
                      result.columns[colIdx]?.logicalType === 'tuple'
                    ? { color: 'var(--badge-arr-fg)' }
                    : { color: 'var(--text-primary)' }
              "
            >
              {{ getCellValue(vRow.index, colIdx) }}
            </span>
          </div>

          <!-- Virtualized Unfrozen Cells -->
          <div
            v-for="vCol in virtualUnfrozenCols"
            :key="`uc-${colPartition.unfrozen[vCol.index]}`"
            class="absolute top-0 bottom-0 flex items-center px-2.5 overflow-hidden whitespace-nowrap text-ellipsis cursor-cell select-none"
            :class="[
              result.columns[colPartition.unfrozen[vCol.index]!] &&
              isNumericLogicalType(result.columns[colPartition.unfrozen[vCol.index]!]!.logicalType)
                ? 'justify-end tabular-nums'
                : 'justify-start',
            ]"
            :style="{
              left: `${vCol.start}px`,
              width: `${vCol.size}px`,
              borderRight: '1px solid var(--grid-col-divider)',
              boxShadow: cellBorderShadow(vRow.index, colPartition.unfrozen[vCol.index]!, false),
              backgroundColor: isCellInRange(
                vRow.index,
                colPartition.unfrozen[vCol.index]!,
                normalizedSelection,
              )
                ? 'var(--bg-selected)'
                : 'transparent',
            }"
            @pointerdown="handleCellPointerDown($event, vRow.index, colPartition.unfrozen[vCol.index]!)"
            @pointerenter="handleCellPointerEnter(vRow.index, colPartition.unfrozen[vCol.index]!)"
            @click="handleCellClick($event, vRow.index, colPartition.unfrozen[vCol.index]!)"
            @dblclick="emit('selectCell', { rowIdx: vRow.index, colIdx: colPartition.unfrozen[vCol.index]! }, true)"
            @contextmenu="openContextMenu($event, vRow.index, colPartition.unfrozen[vCol.index]!)"
          >
            <span
              v-if="getCellValue(vRow.index, colPartition.unfrozen[vCol.index]!) === null"
              class="text-[10px] italic px-1.5 py-[0.5px] rounded select-none"
              style="background-color: var(--grid-null-bg); color: var(--grid-null-fg);"
            >
              NULL
            </span>
            <span
              v-else-if="getCellValue(vRow.index, colPartition.unfrozen[vCol.index]!) === ''"
              class="text-[10.5px] text-[var(--text-muted)] italic select-none opacity-75"
            >
              ""
            </span>
            <span
              v-else
              class="truncate"
              :style="
                result.columns[colPartition.unfrozen[vCol.index]!]?.logicalType === 'json'
                  ? { color: 'var(--badge-json-fg)' }
                  : result.columns[colPartition.unfrozen[vCol.index]!]?.logicalType === 'array' ||
                      result.columns[colPartition.unfrozen[vCol.index]!]?.logicalType === 'tuple'
                    ? { color: 'var(--badge-arr-fg)' }
                    : { color: 'var(--text-primary)' }
              "
            >
              {{ getCellValue(vRow.index, colPartition.unfrozen[vCol.index]!) }}
            </span>
          </div>
        </div>
      </div>
    </div>

    <!-- Header Context Menu (Freeze / Unfreeze / Clear all) -->
    <div
      v-if="headerCtxMenu.open"
      class="fixed z-50 w-[196px] rounded-lg p-1 border text-[12px]"
      :style="{
        left: `${headerCtxMenu.x}px`,
        top: `${headerCtxMenu.y}px`,
        backgroundColor: 'var(--bg-surface)',
        borderColor: 'var(--border-strong)',
        boxShadow: 'var(--shadow-popover)',
      }"
      @click.stop
    >
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="
          emit('toggleFreezeCol', headerCtxMenu.colIdx);
          closeContextMenus();
        "
      >
        <PinOff v-if="frozenSet.has(headerCtxMenu.colIdx)" class="w-3.5 h-3.5 text-[var(--accent)]" />
        <Pin v-else class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        {{ frozenSet.has(headerCtxMenu.colIdx) ? '取消冻结此列' : '冻结此列' }}
      </button>
      <button
        v-if="colPartition.frozen.length > 0"
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="
          emit('clearFrozenCols');
          closeContextMenus();
        "
      >
        <PinOff class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        取消全部冻结 ({{ colPartition.frozen.length }})
      </button>
      <div class="my-1 h-[1px]" style="background-color: var(--border-subtle);"></div>
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="
          autoFitColumn(headerCtxMenu.colIdx);
          closeContextMenus();
        "
      >
        <MoveHorizontal class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        自适应列宽
      </button>
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="
          selectWholeColumn(headerCtxMenu.colIdx);
          closeContextMenus();
        "
      >
        <Table2 class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        选中整列
      </button>
    </div>

    <!-- Cell Context Menu (Pure memory copy, zero backdrop-filter) -->
    <div
      v-if="ctxMenu.open"
      class="fixed z-50 w-[212px] rounded-lg p-1 border text-[12px]"
      :style="{
        left: `${ctxMenu.x}px`,
        top: `${ctxMenu.y}px`,
        backgroundColor: 'var(--bg-surface)',
        borderColor: 'var(--border-strong)',
        boxShadow: 'var(--shadow-popover)',
      }"
      @click.stop
    >
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center justify-between gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="copyRange('tsv')"
      >
        <span class="flex items-center gap-2">
          <Copy class="w-3.5 h-3.5 text-[var(--text-muted)]" />
          {{ (normalizedSelection?.cellCount ?? 1) > 1 ? '复制选区 (TSV)' : '复制值' }}
        </span>
        <kbd class="text-[10px] font-mono-code text-[var(--text-muted)]">Ctrl+C</kbd>
      </button>
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="copyRange('in')"
      >
        <ListFilter class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        复制为 SQL IN (...)
      </button>
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="copyRange('json')"
      >
        <FileJson class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        复制为 JSON
      </button>
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="copyRange('md')"
      >
        <Table2 class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        复制为 Markdown 表格
      </button>
      <div class="my-1 h-[1px]" style="background-color: var(--border-subtle);"></div>
      <button
        type="button"
        class="w-full px-2.5 py-1.5 rounded-md flex items-center gap-2 hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        @click="inspectCtxCell"
      >
        <Braces class="w-3.5 h-3.5 text-[var(--text-muted)]" />
        在检视面板查看
      </button>
    </div>
  </div>
</template>
