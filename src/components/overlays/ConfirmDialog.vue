<script setup lang="ts">
import { AlertTriangle } from 'lucide-vue-next';
import { useUiStore } from '@/stores/ui';

const ui = useUiStore();
</script>

<template>
  <Transition name="fade">
    <div
      v-if="ui.confirmDialog.open"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="ui.closeConfirm(false)"
    >
      <div
        class="w-full max-w-[440px] rounded-xl border overflow-hidden"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-modal);"
      >
        <div class="p-4 space-y-2.5">
          <div class="flex items-center gap-2 font-semibold text-[13.5px] text-[var(--text-primary)]">
            <AlertTriangle class="w-4 h-4 text-[var(--env-prod)] shrink-0" />
            <span>{{ ui.confirmDialog.title }}</span>
          </div>
          <p class="text-[12.5px] text-[var(--text-secondary)]">
            {{ ui.confirmDialog.message }}
          </p>
          <pre
            v-if="ui.confirmDialog.detail"
            class="p-2.5 rounded-md border font-mono-code text-[11.5px] text-[var(--text-primary)] max-h-[140px] overflow-auto whitespace-pre-wrap break-all"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
          >{{ ui.confirmDialog.detail }}</pre>
        </div>

        <div
          class="px-4 py-2.5 border-t flex items-center justify-end gap-2"
          style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
        >
          <button
            type="button"
            class="h-[28px] px-3 rounded-md text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
            @click="ui.closeConfirm(false)"
          >
            取消
          </button>
          <button
            type="button"
            class="hud-chamfer h-[28px] px-3.5 text-[12px]"
            :class="ui.confirmDialog.danger ? 'font-medium text-white' : 'btn-primary font-semibold'"
            :style="
              ui.confirmDialog.danger
                ? { backgroundColor: 'var(--env-prod)' }
                : {}
            "
            @click="ui.closeConfirm(true)"
          >
            {{ ui.confirmDialog.confirmLabel }}
          </button>
        </div>
      </div>
    </div>
  </Transition>
</template>
