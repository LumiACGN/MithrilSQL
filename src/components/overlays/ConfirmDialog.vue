<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { AlertTriangle, ShieldAlert } from 'lucide-vue-next';
import { ENGINE_META, ENV_META } from '@/types/connection';
import { useUiStore } from '@/stores/ui';

const ui = useUiStore();

const typedTarget = ref('');
const ackChecked = ref(false);
const inputRef = ref<HTMLInputElement | null>(null);
const confirmBtnRef = ref<HTMLButtonElement | null>(null);

const risk = computed(() => ui.confirmDialog.riskMeta);
const showTacticalHud = computed(() => ui.theme === 'mithril' && ui.decorEnabled);

const accentColor = computed(() => {
  if (!risk.value) return 'var(--env-prod)';
  return risk.value.level === 'medium' ? 'var(--env-bi)' : 'var(--env-prod)';
});

const accentSoft = computed(() => {
  if (!risk.value) return 'var(--env-prod-soft)';
  return risk.value.level === 'medium' ? 'var(--env-bi-soft)' : 'var(--env-prod-soft)';
});

const riskLabel = computed(() => {
  if (!risk.value) return '';
  if (risk.value.level === 'critical') return '极高危 · 强制二次验证';
  if (risk.value.level === 'high') return '高危 SQL 操作';
  return '生产写入确认';
});

const canConfirm = computed(() => {
  if (!risk.value?.requireTypedConfirm) return true;
  if (risk.value.expectedTargets.length === 0) return ackChecked.value;
  const val = typedTarget.value.trim().toLowerCase();
  if (!val) return false;
  return risk.value.expectedTargets.some((t) => t.toLowerCase() === val);
});

watch(
  () => ui.confirmDialog.open,
  async (open) => {
    typedTarget.value = '';
    ackChecked.value = false;
    if (!open) return;
    await nextTick();
    if (risk.value?.requireTypedConfirm && risk.value.expectedTargets.length > 0) {
      inputRef.value?.focus();
    } else {
      confirmBtnRef.value?.focus();
    }
  },
);

function submitIfAllowed() {
  if (!canConfirm.value) return;
  ui.closeConfirm(true);
}
</script>

<template>
  <Transition name="fade">
    <div
      v-if="ui.confirmDialog.open"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="ui.closeConfirm(false)"
      @keydown.enter.prevent="submitIfAllowed"
    >
      <div
        class="relative w-full rounded-xl border overflow-hidden"
        :class="risk ? 'max-w-[540px]' : 'max-w-[440px]'"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-modal);"
      >
        <!-- Top Risk Hairline -->
        <span
          class="absolute top-0 left-0 right-0 h-[2px] pointer-events-none"
          :style="{ backgroundColor: accentColor }"
        ></span>

        <div class="p-4 space-y-3">
          <!-- Header -->
          <div class="flex items-start justify-between gap-2">
            <div class="flex items-center gap-2 font-semibold text-[13.5px] text-[var(--text-primary)]">
              <ShieldAlert v-if="risk?.level === 'critical'" class="w-4 h-4 shrink-0" :style="{ color: accentColor }" />
              <AlertTriangle v-else class="w-4 h-4 shrink-0" :style="{ color: accentColor }" />
              <span>{{ ui.confirmDialog.title }}</span>
            </div>
            <span
              v-if="risk"
              class="text-[10px] font-mono-code font-semibold px-2 py-[2px] rounded-full border shrink-0"
              :style="{ color: accentColor, backgroundColor: accentSoft, borderColor: accentColor }"
            >
              {{ showTacticalHud ? '✦ ' : '' }}{{ riskLabel }}
            </span>
          </div>

          <!-- Optional Tactical HUD Subtitle -->
          <div
            v-if="risk && showTacticalHud"
            class="text-[9.5px] font-mono-code tracking-[0.1em] text-[var(--text-muted)] -mt-1.5"
          >
            SHIELD // SQL_GUARD · ZERO_MISTAKE_PROTOCOL
          </div>

          <!-- Target Context Strip (Risk Mode) -->
          <div
            v-if="risk"
            class="flex flex-wrap items-center gap-2 px-3 py-2 rounded-lg border text-[11.5px]"
            style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
          >
            <span
              class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
              :style="{
                color: ENGINE_META[risk.engine].colorVar,
                backgroundColor: ENGINE_META[risk.engine].softVar,
              }"
            >
              {{ ENGINE_META[risk.engine].short }}
            </span>
            <span class="font-medium text-[var(--text-primary)]">{{ risk.connectionName }}</span>
            <span
              class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
              :style="{
                color: ENV_META[risk.env].colorVar,
                backgroundColor: ENV_META[risk.env].softVar,
              }"
            >
              {{ ENV_META[risk.env].label }}
            </span>
            <span class="text-[var(--text-muted)]">·</span>
            <span class="font-mono-code text-[var(--text-secondary)]">
              库: <strong class="text-[var(--text-primary)]">{{ risk.database || '（未选择）' }}</strong>
            </span>
          </div>

          <p v-if="!risk" class="text-[12.5px] text-[var(--text-secondary)]">
            {{ ui.confirmDialog.message }}
          </p>

          <!-- Risk Reasons -->
          <ul
            v-if="risk && risk.reasons.length > 0"
            class="space-y-1 px-3 py-2 rounded-lg border text-[12px]"
            :style="{ backgroundColor: accentSoft, borderColor: 'var(--border-subtle)', color: 'var(--text-primary)' }"
          >
            <li v-for="(r, idx) in risk.reasons" :key="idx" class="flex items-start gap-2">
              <span class="font-mono-code text-[10px] mt-[3px] shrink-0" :style="{ color: accentColor }">●</span>
              <span>{{ r }}</span>
            </li>
          </ul>

          <!-- Pure-Text SQL Preview (ZERO v-html) -->
          <pre
            v-if="ui.confirmDialog.detail"
            class="p-2.5 rounded-md border font-mono-code text-[11.5px] text-[var(--text-primary)] max-h-[180px] overflow-auto whitespace-pre-wrap break-all select-text"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
          >{{ ui.confirmDialog.detail }}</pre>

          <!-- Typed Target Verification Gate for Critical PROD Actions -->
          <div
            v-if="risk?.requireTypedConfirm"
            class="p-3 rounded-lg border space-y-2"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          >
            <template v-if="risk.expectedTargets.length > 0">
              <label class="block text-[11.5px] text-[var(--text-secondary)]">
                为防止误操作，请输入
                <span
                  v-for="(t, i) in risk.expectedTargets"
                  :key="t"
                  class="font-mono-code font-semibold text-[var(--text-primary)]"
                >
                  <template v-if="i > 0"> 或 </template>{{ t }}
                </span>
                以解锁执行按钮：
              </label>
              <input
                ref="inputRef"
                v-model="typedTarget"
                type="text"
                autocomplete="off"
                spellcheck="false"
                :placeholder="risk.expectedTargets[0]"
                class="w-full h-[30px] px-2.5 rounded-md border font-mono-code text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--env-prod)]"
                style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              />
            </template>
            <label v-else class="flex items-center gap-2 text-[12px] text-[var(--text-primary)] cursor-pointer select-none">
              <input v-model="ackChecked" type="checkbox" class="accent-[var(--env-prod)]" />
              <span>我已确认上述 SQL 对生产环境的影响，执意继续执行</span>
            </label>
          </div>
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
            ref="confirmBtnRef"
            type="button"
            :disabled="!canConfirm"
            class="hud-chamfer h-[28px] px-3.5 text-[12px] transition-opacity disabled:opacity-40 disabled:cursor-not-allowed"
            :class="ui.confirmDialog.danger ? 'font-semibold text-white' : 'btn-primary font-semibold'"
            :style="
              ui.confirmDialog.danger
                ? { backgroundColor: accentColor }
                : {}
            "
            @click="submitIfAllowed"
          >
            {{ ui.confirmDialog.confirmLabel }}
          </button>
        </div>
      </div>
    </div>
  </Transition>
</template>
