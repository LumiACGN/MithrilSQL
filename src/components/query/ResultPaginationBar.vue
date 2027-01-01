<script setup lang="ts">
import {
  ChevronLeft,
  ChevronRight,
  ChevronsLeft,
  Loader2,
  Sigma,
} from 'lucide-vue-next';
import { PAGE_SIZE_OPTIONS, type PageSizeOption } from '@/types/query';
import type { TableBrowseState } from '@/types/tab';
import type { SelectionStats } from '@/utils/gridSelection';
import { useUiStore } from '@/stores/ui';

defineProps<{
  browseState: TableBrowseState | null;
  isRunning: boolean;
  selectionStats: SelectionStats | null;
}>();

const emit = defineEmits<{
  changePage: [page: number];
  changePageSize: [size: PageSizeOption];
  estimateRows: [exact: boolean];
}>();

const ui = useUiStore();
</script>

<template>
  <div
    class="h-[29px] shrink-0 px-3 border-t flex items-center justify-between gap-3 text-[11px] select-none font-mono-code overflow-x-auto"
    style="background-color: var(--bg-surface); border-color: var(--border-subtle); color: var(--text-secondary);"
  >
    <!-- Left: Server-Side Pagination Controls (Table Browse Mode) -->
    <div v-if="browseState" class="flex items-center gap-1.5 shrink-0">
      <button
        type="button"
        title="首页"
        :disabled="browseState.page <= 1 || isRunning"
        class="h-[20px] w-[22px] rounded border flex items-center justify-center hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-35"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="emit('changePage', 1)"
      >
        <ChevronsLeft class="w-3 h-3" />
      </button>
      <button
        type="button"
        title="上一页"
        :disabled="browseState.page <= 1 || isRunning"
        class="h-[20px] w-[22px] rounded border flex items-center justify-center hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-35"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="emit('changePage', Math.max(1, browseState.page - 1))"
      >
        <ChevronLeft class="w-3 h-3" />
      </button>

      <span class="px-1.5 text-[var(--text-primary)] tabular-nums">
        第 {{ browseState.page }} 页
      </span>

      <button
        type="button"
        title="下一页"
        :disabled="!browseState.hasNextPage || isRunning"
        class="h-[20px] w-[22px] rounded border flex items-center justify-center hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-35"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="emit('changePage', browseState.page + 1)"
      >
        <ChevronRight class="w-3 h-3" />
      </button>

      <div class="w-[1px] h-3.5 mx-1" style="background-color: var(--border-subtle);"></div>

      <!-- Page Size Switcher -->
      <div
        class="flex items-center p-[1px] rounded border"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
      >
        <button
          v-for="sz in PAGE_SIZE_OPTIONS"
          :key="sz"
          type="button"
          :disabled="isRunning"
          class="px-1.5 h-[18px] rounded-[3px] text-[10px] transition-colors disabled:opacity-50"
          :class="
            browseState.pageSize === sz
              ? 'font-semibold text-[var(--text-primary)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'
          "
          :style="
            browseState.pageSize === sz
              ? { backgroundColor: 'var(--bg-surface)', color: 'var(--accent)' }
              : {}
          "
          @click="emit('changePageSize', sz)"
        >
          {{ sz }}
        </button>
      </div>
      <span class="text-[10px] text-[var(--text-muted)] font-sans">行/页</span>

      <div class="w-[1px] h-3.5 mx-1" style="background-color: var(--border-subtle);"></div>

      <!-- On-demand Row Count (avoids expensive automatic COUNT(*)) -->
      <button
        v-if="browseState.countingRows"
        type="button"
        disabled
        class="h-[20px] px-2 rounded border flex items-center gap-1 text-[10.5px] text-[var(--text-muted)]"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
      >
        <Loader2 class="w-2.5 h-2.5 animate-spin" />
        <span>统计中...</span>
      </button>
      <template v-else-if="browseState.rowCountText !== null">
        <span class="text-[10.5px] text-[var(--text-primary)] tabular-nums">
          {{ browseState.rowCountExact ? `共 ${browseState.rowCountText} 行` : `≈ ${browseState.rowCountText} 行` }}
        </span>
        <button
          v-if="!browseState.rowCountExact"
          type="button"
          title="执行 SELECT COUNT(*) 获取精确总行数"
          class="h-[19px] px-1.5 rounded text-[10px] font-sans hover:underline"
          style="color: var(--accent);"
          @click="emit('estimateRows', true)"
        >
          精确统计
        </button>
      </template>
      <button
        v-else
        type="button"
        title="先读取元数据估算行数（零全表扫描开销）"
        class="h-[20px] px-2 rounded border flex items-center gap-1 text-[10.5px] font-sans text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="emit('estimateRows', false)"
      >
        <Sigma class="w-2.5 h-2.5" />
        <span>估算行数</span>
      </button>
    </div>
    <div v-else class="shrink-0"></div>

    <!-- Right: Live Cell Range Aggregation Capsule -->
    <div
      v-if="selectionStats"
      class="inline-flex items-center gap-2 h-[20px] px-2.5 rounded-full border text-[10.5px] shrink-0 tabular-nums"
      style="background-color: var(--accent-soft); border-color: var(--border-strong); color: var(--text-primary);"
      :title="selectionStats.sampled ? '选区超过 50,000 格，统计基于前 50,000 格采样' : '纯内存实时框选统计'"
    >
      <span v-if="ui.decorEnabled && ui.theme === 'mithril'" style="color: var(--accent);">✦</span>
      <span class="font-sans text-[var(--text-secondary)]">
        选中 <strong class="font-mono-code text-[var(--text-primary)]">{{ selectionStats.cellCount }}</strong> 格
      </span>
      <template v-if="selectionStats.isNumericMode">
        <span class="opacity-40">·</span>
        <span>Sum <strong class="text-[var(--accent)]">{{ selectionStats.sumText }}</strong></span>
        <span class="opacity-40">·</span>
        <span>Avg <strong>{{ selectionStats.avgText }}</strong></span>
        <span class="opacity-40">·</span>
        <span>Min <strong>{{ selectionStats.minText }}</strong></span>
        <span class="opacity-40">·</span>
        <span>Max <strong>{{ selectionStats.maxText }}</strong></span>
      </template>
      <template v-else>
        <span class="opacity-40">·</span>
        <span class="font-sans text-[var(--text-secondary)]">
          非空 <strong class="font-mono-code text-[var(--text-primary)]">{{ selectionStats.nonNullCount }}</strong>
        </span>
        <span class="opacity-40">·</span>
        <span class="font-sans text-[var(--text-secondary)]">
          去重 <strong class="font-mono-code text-[var(--accent)]">{{ selectionStats.distinctCount }}</strong>
        </span>
      </template>
      <span v-if="selectionStats.sampled" class="text-[9.5px] text-[var(--text-muted)] font-sans">
        (采样)
      </span>
    </div>
  </div>
</template>
