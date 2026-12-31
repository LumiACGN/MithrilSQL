<script setup lang="ts">
import { useUiStore } from '@/stores/ui';

const ui = useUiStore();

function dotColor(level: 'info' | 'success' | 'warn' | 'error'): string {
  if (level === 'success') return '#10b981';
  if (level === 'warn') return '#f0a43b';
  if (level === 'error') return '#f2555a';
  return 'var(--accent)';
}
</script>

<template>
  <div class="fixed bottom-8 right-4 z-50 flex flex-col gap-1.5 pointer-events-none">
    <TransitionGroup name="modal">
      <div
        v-for="toast in ui.toasts"
        :key="toast.id"
        class="pointer-events-auto px-3 py-2 rounded-lg border text-[12px] flex items-center gap-2 text-[var(--text-primary)]"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
      >
        <span
          class="w-[7px] h-[7px] rounded-full shrink-0"
          :style="{ backgroundColor: dotColor(toast.level) }"
        ></span>
        <span>{{ toast.message }}</span>
      </div>
    </TransitionGroup>
  </div>
</template>
