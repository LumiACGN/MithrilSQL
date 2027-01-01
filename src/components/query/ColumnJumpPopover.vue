<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Pin, Search } from 'lucide-vue-next';
import type { ColumnMeta } from '@/types/ipc';
import { filterColumnsForJump } from '@/utils/gridColumns';

const props = defineProps<{
  open: boolean;
  columns: readonly ColumnMeta[];
  frozenCols: readonly number[];
  commentMap?: ReadonlyMap<string, string>;
}>();

const emit = defineEmits<{
  jump: [colIdx: number];
  close: [];
}>();

const inputRef = ref<HTMLInputElement | null>(null);
const rootRef = ref<HTMLElement | null>(null);
const query = ref('');
const activeIndex = ref(0);

const frozenSet = computed(() => new Set(props.frozenCols));

const items = computed(() =>
  filterColumnsForJump(props.columns, query.value, props.commentMap),
);

watch(query, () => {
  activeIndex.value = 0;
});

watch(
  () => props.open,
  async (open) => {
    if (!open) {
      query.value = '';
      activeIndex.value = 0;
      return;
    }
    query.value = '';
    activeIndex.value = 0;
    await nextTick();
    inputRef.value?.focus();
  },
);

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    if (items.value.length > 0) {
      activeIndex.value = (activeIndex.value + 1) % items.value.length;
    }
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    if (items.value.length > 0) {
      activeIndex.value = (activeIndex.value - 1 + items.value.length) % items.value.length;
    }
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const target = items.value[activeIndex.value];
    if (target) {
      emit('jump', target.colIdx);
      emit('close');
    }
  } else if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    emit('close');
  }
}

function selectItem(colIdx: number) {
  emit('jump', colIdx);
  emit('close');
}

function typeBadgeStyle(logicalType: ColumnMeta['logicalType']): Record<string, string> {
  switch (logicalType) {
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

function handleOutside(e: MouseEvent) {
  if (!props.open) return;
  if (rootRef.value && !rootRef.value.contains(e.target as Node)) {
    emit('close');
  }
}

onMounted(() => document.addEventListener('mousedown', handleOutside));
onBeforeUnmount(() => document.removeEventListener('mousedown', handleOutside));
</script>

<template>
  <div
    v-if="open"
    ref="rootRef"
    class="absolute right-0 top-[28px] z-40 w-[300px] rounded-lg border overflow-hidden"
    style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
    @mousedown.stop
  >
    <div
      class="px-2.5 py-2 border-b flex items-center gap-2"
      style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
    >
      <Search class="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0" />
      <input
        ref="inputRef"
        v-model="query"
        type="text"
        placeholder="输入列名或注释定位..."
        class="flex-1 min-w-0 bg-transparent text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
        @keydown="onKeyDown"
      />
      <kbd class="text-[9.5px] font-mono-code text-[var(--text-muted)] shrink-0">↑↓ ↵</kbd>
    </div>

    <div class="max-h-[260px] overflow-y-auto p-1 space-y-[1px]">
      <button
        v-for="(item, idx) in items"
        :key="item.colIdx"
        type="button"
        class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left transition-colors"
        :style="
          idx === activeIndex
            ? { backgroundColor: 'var(--accent-soft)' }
            : {}
        "
        @mouseenter="activeIndex = idx"
        @click="selectItem(item.colIdx)"
      >
        <span class="w-[22px] text-[10px] font-mono-code text-[var(--text-muted)] tabular-nums shrink-0">
          #{{ item.colIdx + 1 }}
        </span>
        <div class="flex-1 min-w-0">
          <div class="flex items-center gap-1.5">
            <span class="font-mono-code text-[12px] font-medium text-[var(--text-primary)] truncate">
              {{ item.name }}
            </span>
            <Pin
              v-if="frozenSet.has(item.colIdx)"
              class="w-2.5 h-2.5 shrink-0"
              style="color: var(--accent);"
              title="已冻结"
            />
          </div>
          <div
            v-if="item.comment"
            class="text-[10.5px] text-[var(--text-muted)] truncate"
          >
            {{ item.comment }}
          </div>
        </div>
        <span
          class="text-[9.5px] font-mono-code px-1 py-[0.5px] rounded shrink-0"
          :style="typeBadgeStyle(item.logicalType)"
        >
          {{ item.rawType.length > 10 ? item.rawType.slice(0, 9) : item.rawType }}
        </span>
      </button>

      <div
        v-if="items.length === 0"
        class="py-6 text-center text-[11.5px] text-[var(--text-muted)]"
      >
        未找到匹配列名
      </div>
    </div>
  </div>
</template>
