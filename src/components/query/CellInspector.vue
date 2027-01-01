<script setup lang="ts">
import { computed, ref } from 'vue';
import { Check, Copy, X } from 'lucide-vue-next';
import type { ColumnMeta } from '@/types/ipc';
import { inspectCellValue } from '@/utils/cellFormatter';
import { copyToClipboard } from '@/utils/export';
import { useSplitter } from '@/composables/useSplitter';
import { useUiStore } from '@/stores/ui';

const props = defineProps<{
  column: ColumnMeta;
  value: string | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const ui = useUiStore();
const mode = ref<'pretty' | 'raw'>('pretty');
const copied = ref(false);

const inspected = computed(() => inspectCellValue(props.value, props.column.logicalType));

const { isDragging, startDrag } = useSplitter({
  axis: 'x',
  min: 260,
  max: 560,
  reverse: true,
  onResize: (w) => {
    ui.inspectorWidth = w;
  },
});

async function handleCopy() {
  const text = mode.value === 'pretty' ? inspected.value.prettyText : inspected.value.rawText;
  const ok = await copyToClipboard(text);
  if (ok) {
    copied.value = true;
    ui.addToast('已复制单元格内容', 'success', 1400);
    setTimeout(() => {
      copied.value = false;
    }, 1200);
  }
}
</script>

<template>
  <div class="flex shrink-0 min-h-0 h-full">
    <div
      class="splitter-x"
      :class="{ 'is-dragging': isDragging }"
      @pointerdown="startDrag($event, ui.inspectorWidth)"
    ></div>

    <aside
      class="hud-panel relative flex flex-col min-h-0 h-full select-none"
      :style="{
        width: `${ui.inspectorWidth}px`,
        backgroundColor: 'var(--bg-surface)',
      }"
    >
      <span
        v-if="ui.theme === 'mithril' && ui.decorEnabled"
        class="absolute top-0 left-0 right-0 h-[1.5px] pointer-events-none z-10"
        style="background: var(--prism-gradient);"
      ></span>
      <!-- Header -->
      <div
        class="h-[34px] px-3 border-b flex items-center justify-between gap-2 shrink-0"
        style="border-color: var(--border-subtle);"
      >
        <div class="flex items-center gap-2 min-w-0">
          <span class="font-mono-code font-semibold text-[12px] text-[var(--text-primary)] truncate">
            {{ column.name }}
          </span>
          <span
            class="text-[9.5px] font-mono-code px-1.5 py-[1px] rounded shrink-0"
            style="background-color: var(--bg-elevated); color: var(--sql-type);"
          >
            {{ column.rawType }}
          </span>
        </div>

        <div class="flex items-center gap-1 shrink-0">
          <button
            type="button"
            title="复制当前视图内容"
            class="p-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            @click="handleCopy"
          >
            <Check v-if="copied" class="w-3.5 h-3.5 text-[#10b981]" />
            <Copy v-else class="w-3.5 h-3.5" :stroke-width="1.8" />
          </button>
          <button
            type="button"
            title="关闭检视器 (Esc)"
            class="p-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            @click="emit('close')"
          >
            <X class="w-3.5 h-3.5" :stroke-width="1.9" />
          </button>
        </div>
      </div>

      <!-- Mode Switch + Meta -->
      <div
        class="px-3 py-2 border-b flex items-center justify-between gap-2 shrink-0 text-[11px]"
        style="border-color: var(--border-subtle);"
      >
        <div
          class="flex p-[2px] rounded-md border"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        >
          <button
            type="button"
            class="px-2 py-[2px] rounded-[4px] transition-colors"
            :class="
              mode === 'pretty'
                ? 'text-[var(--text-primary)] font-medium'
                : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'
            "
            :style="mode === 'pretty' ? { backgroundColor: 'var(--bg-surface)' } : {}"
            @click="mode = 'pretty'"
          >
            Pretty
          </button>
          <button
            type="button"
            class="px-2 py-[2px] rounded-[4px] transition-colors"
            :class="
              mode === 'raw'
                ? 'text-[var(--text-primary)] font-medium'
                : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'
            "
            :style="mode === 'raw' ? { backgroundColor: 'var(--bg-surface)' } : {}"
            @click="mode = 'raw'"
          >
            Raw
          </button>
        </div>

        <span class="font-mono-code text-[10.5px] text-[var(--text-muted)] truncate">
          {{ inspected.label }} · {{ inspected.charCount }} chars
        </span>
      </div>

      <!-- Content -->
      <div class="flex-1 overflow-y-auto p-3 select-text min-h-0">
        <template v-if="mode === 'pretty'">
          <!-- NULL / Empty -->
          <div
            v-if="inspected.kind === 'null' || inspected.kind === 'empty'"
            class="p-3 rounded-md border text-[12px] font-mono-code italic text-[var(--text-muted)]"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
          >
            {{ inspected.prettyText }}
          </div>

          <!-- Tag chips for comma-separated lists / simple arrays / tuples -->
          <div
            v-else-if="inspected.items && inspected.items.length > 0 && inspected.kind !== 'json'"
            class="space-y-3"
          >
            <div class="flex flex-wrap gap-1.5">
              <span
                v-for="(item, i) in inspected.items"
                :key="`${item}-${i}`"
                class="px-2 py-[3px] rounded-md border font-mono-code text-[11.5px] text-[var(--text-primary)] break-all"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              >
                {{ item }}
              </span>
            </div>
            <pre
              class="p-2.5 rounded-md border font-mono-code text-[11.5px] leading-relaxed text-[var(--text-secondary)] whitespace-pre-wrap break-all"
              style="background-color: var(--bg-app); border-color: var(--border-subtle);"
            >{{ inspected.prettyText }}</pre>
          </div>

          <!-- Formatted JSON -->
          <pre
            v-else-if="inspected.kind === 'json'"
            class="p-3 rounded-md border font-mono-code text-[11.5px] leading-[1.6] whitespace-pre-wrap break-all"
            style="background-color: var(--bg-app); border-color: var(--border-subtle); color: var(--badge-str-fg);"
          >{{ inspected.prettyText }}</pre>

          <!-- Plain / Multiline Text -->
          <pre
            v-else
            class="p-3 rounded-md border font-mono-code text-[12px] leading-[1.6] text-[var(--text-primary)] whitespace-pre-wrap break-all"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
          >{{ inspected.prettyText }}</pre>
        </template>

        <!-- Raw Mode -->
        <pre
          v-else
          class="p-3 rounded-md border font-mono-code text-[11.5px] leading-[1.6] text-[var(--text-secondary)] whitespace-pre-wrap break-all"
          style="background-color: var(--bg-app); border-color: var(--border-subtle);"
        >{{ inspected.rawText }}</pre>
      </div>
    </aside>
  </div>
</template>
