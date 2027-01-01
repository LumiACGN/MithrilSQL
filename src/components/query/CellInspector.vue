<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import {
  AlertCircle,
  ArrowUpRight,
  Check,
  ChevronRight,
  Copy,
  Layers,
  X,
} from 'lucide-vue-next';
import {
  AUTO_DETECT_THRESHOLD,
  findNestedChainTarget,
  runCodecTransform,
  sniffNextChain,
} from '@/core/codecs/engine';
import { detectCodecs } from '@/core/codecs/registry';
import type { ChainStep, DetectedCodec } from '@/core/codecs/types';
import { useSplitter } from '@/composables/useSplitter';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore } from '@/stores/ui';
import type { ColumnMeta } from '@/types/ipc';
import { copyToClipboard } from '@/utils/export';
import CodePreviewPane from './CodePreviewPane.vue';

const props = defineProps<{
  column: ColumnMeta;
  value: string | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const ui = useUiStore();
const transmuter = useTransmuterStore();

const copied = ref(false);
const loading = ref(false);
const errorText = ref<string | null>(null);
const candidates = ref<DetectedCodec[]>([]);
const chainStack = ref<ChainStep[]>([]);
const lastCanChain = ref(false);

let nextStepId = 1;
let runSeq = 0;

const showTacticalHud = computed(() => ui.decorEnabled && ui.theme !== 'dark');

const { isDragging, startDrag } = useSplitter({
  axis: 'x',
  min: 280,
  max: 620,
  reverse: true,
  onResize: (w) => {
    ui.inspectorWidth = w;
  },
});

const currentStep = computed<ChainStep | null>(
  () => chainStack.value[chainStack.value.length - 1] ?? null,
);

const activeRootCodecId = computed<string | null>(
  () => chainStack.value[1]?.codecId ?? null,
);

const nextDirectChain = computed<DetectedCodec | null>(() => {
  const step = currentStep.value;
  if (!step || !step.codecId || !lastCanChain.value) return null;
  return sniffNextChain(step.text, step.codecId, step.actionId);
});

const nextNestedChain = computed(() => {
  const step = currentStep.value;
  if (!step || step.language !== 'json' || nextDirectChain.value) return null;
  return findNestedChainTarget(step.text);
});

const listChips = computed<string[] | null>(() => {
  const step = currentStep.value;
  if (!step || step.codecId !== 'delimited-list' || step.actionId !== 'splitLines') return null;
  const items = step.text
    .split('\n')
    .map((line) => line.replace(/^\s*\d+\.\s*/, '').trim())
    .filter(Boolean);
  return items.length > 0 && items.length <= 80 ? items : null;
});

async function applyCodec(
  detected: DetectedCodec,
  sourceText: string,
  baseStack: ChainStep[],
  customLabel?: string,
) {
  const seq = ++runSeq;
  loading.value = true;
  errorText.value = null;
  try {
    const res = await runCodecTransform(
      detected.plugin.id,
      detected.match.defaultAction,
      sourceText,
      { indent: transmuter.defaultIndent },
    );
    if (seq !== runSeq) return;
    const step: ChainStep = {
      id: nextStepId++,
      label: customLabel ?? detected.plugin.name,
      codecId: detected.plugin.id,
      actionId: detected.match.defaultAction,
      text: res.output,
      language: res.language ?? 'text',
      meta: res.meta,
    };
    chainStack.value = [...baseStack, step];
    lastCanChain.value = Boolean(res.canChain);
  } catch (err) {
    if (seq !== runSeq) return;
    errorText.value = err instanceof Error ? err.message : String(err);
    lastCanChain.value = false;
  } finally {
    if (seq === runSeq) loading.value = false;
  }
}

watch(
  () => [props.value, props.column.name, props.column.logicalType],
  () => {
    runSeq++;
    errorText.value = null;
    lastCanChain.value = false;

    const raw = props.value;
    if (raw === null || raw === '') {
      candidates.value = [];
      chainStack.value = [];
      return;
    }

    const rawStep: ChainStep = {
      id: nextStepId++,
      label: 'RAW',
      codecId: null,
      actionId: null,
      text: raw,
      language: 'text',
    };
    chainStack.value = [rawStep];

    const detected = detectCodecs(raw).slice(0, 4);
    candidates.value = detected;

    const top = detected[0];
    if (top && top.match.confidence >= AUTO_DETECT_THRESHOLD) {
      void applyCodec(top, raw, [rawStep]);
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  // Immediately release decoded strings & chain stack from memory
  runSeq++;
  chainStack.value = [];
  candidates.value = [];
  errorText.value = null;
});

function selectRaw() {
  runSeq++;
  errorText.value = null;
  lastCanChain.value = false;
  const raw = chainStack.value[0];
  if (raw) chainStack.value = [raw];
}

function selectCandidate(cand: DetectedCodec) {
  const raw = chainStack.value[0];
  if (!raw) return;
  void applyCodec(cand, raw.text, [raw]);
}

function rewindChain(index: number) {
  runSeq++;
  errorText.value = null;
  chainStack.value = chainStack.value.slice(0, index + 1);
  const top = chainStack.value[chainStack.value.length - 1];
  lastCanChain.value = Boolean(top && top.codecId !== null);
}

function peelDirectChain() {
  const cur = currentStep.value;
  const next = nextDirectChain.value;
  if (!cur || !next) return;
  void applyCodec(next, cur.text, chainStack.value);
}

function peelNestedChain() {
  const nested = nextNestedChain.value;
  if (!nested) return;
  void applyCodec(
    nested.detected,
    nested.value,
    chainStack.value,
    `${nested.keyPath} → ${nested.detected.plugin.name}`,
  );
}

function openInTransmuter() {
  const target = currentStep.value?.text ?? props.value ?? '';
  transmuter.openTransmuter(target, currentStep.value?.codecId ?? null);
}

async function handleCopy() {
  const text = currentStep.value?.text ?? (props.value === null ? 'NULL' : props.value);
  const ok = await copyToClipboard(text);
  if (ok) {
    copied.value = true;
    ui.addToast('已复制当前视图内容', 'success', 1400);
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
        v-if="showTacticalHud"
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

        <div class="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            title="在秘银转换工作台打开 (Ctrl+Shift+T)"
            class="h-[22px] px-1.5 rounded flex items-center gap-1 text-[10.5px] hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--accent)] transition-colors"
            @click="openInTransmuter"
          >
            <span class="hidden sm:inline">转换台</span>
            <ArrowUpRight class="w-3 h-3" :stroke-width="2" />
          </button>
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

      <!-- Candidate Format Capsules -->
      <div
        v-if="props.value !== null && props.value !== ''"
        class="px-3 py-2 border-b flex flex-wrap items-center gap-1.5 shrink-0 text-[11px]"
        style="border-color: var(--border-subtle); background-color: var(--bg-sidebar);"
      >
        <button
          v-for="cand in candidates"
          :key="cand.plugin.id"
          type="button"
          class="hud-chamfer h-[22px] px-2 text-[10.5px] flex items-center gap-1 transition-colors border"
          :class="activeRootCodecId === cand.plugin.id ? 'btn-primary font-semibold' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]'"
          :style="
            activeRootCodecId === cand.plugin.id
              ? {}
              : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }
          "
          @click="selectCandidate(cand)"
        >
          <span v-if="showTacticalHud && activeRootCodecId === cand.plugin.id" class="text-[9px]">✦</span>
          <span>{{ cand.plugin.name }}</span>
          <span
            v-if="cand.match.badge"
            class="font-mono-code text-[9.5px] opacity-80"
          >
            · {{ cand.match.badge }}
          </span>
        </button>

        <button
          type="button"
          class="h-[22px] px-2 rounded border text-[10.5px] transition-colors"
          :class="
            chainStack.length <= 1
              ? 'text-[var(--text-primary)] font-medium border-[var(--accent)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
          "
          :style="
            chainStack.length <= 1
              ? { backgroundColor: 'var(--accent-soft)' }
              : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }
          "
          @click="selectRaw"
        >
          原始文本
        </button>

        <span class="ml-auto font-mono-code text-[10px] text-[var(--text-muted)]">
          {{ props.value.length }} chars
        </span>
      </div>

      <!-- Onion-Peeling Chain Breadcrumb & Quick Peel -->
      <div
        v-if="chainStack.length > 1 || nextDirectChain || nextNestedChain"
        class="px-3 py-1.5 border-b flex flex-wrap items-center justify-between gap-1.5 shrink-0 text-[10.5px]"
        style="border-color: var(--border-subtle); background-color: var(--bg-app);"
      >
        <div class="flex items-center gap-0.5 flex-wrap font-mono-code min-w-0">
          <Layers class="w-3 h-3 mr-1 text-[var(--text-muted)] shrink-0" />
          <template v-for="(step, idx) in chainStack" :key="step.id">
            <ChevronRight v-if="idx > 0" class="w-3 h-3 text-[var(--text-muted)] shrink-0" />
            <button
              type="button"
              class="px-1 py-[0.5px] rounded transition-colors truncate max-w-[120px]"
              :class="
                idx === chainStack.length - 1
                  ? 'font-semibold text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
              "
              @click="rewindChain(idx)"
            >
              {{ step.label }}
            </button>
          </template>
        </div>

        <button
          v-if="nextDirectChain"
          type="button"
          class="hud-chamfer h-[21px] px-2 text-[10px] font-medium border flex items-center gap-1 transition-colors hover:border-[var(--accent)] shrink-0"
          style="
            background-color: var(--accent-soft);
            border-color: var(--border-strong);
            color: var(--accent);
          "
          @click="peelDirectChain"
        >
          <span v-if="showTacticalHud">✦</span>
          继续解码为 {{ nextDirectChain.plugin.name }}
        </button>

        <button
          v-else-if="nextNestedChain"
          type="button"
          class="hud-chamfer h-[21px] px-2 text-[10px] font-medium border flex items-center gap-1 transition-colors hover:border-[var(--accent)] shrink-0"
          style="
            background-color: var(--accent-soft);
            border-color: var(--border-strong);
            color: var(--accent);
          "
          @click="peelNestedChain"
        >
          <span v-if="showTacticalHud">✦</span>
          剥离 {{ nextNestedChain.keyPath }} → {{ nextNestedChain.detected.plugin.name }}
        </button>
      </div>

      <!-- Structured Meta Cards (Timestamps, JWT status, Compression ratio, etc.) -->
      <div
        v-if="currentStep?.meta && currentStep.meta.length > 0"
        class="px-3 py-2 border-b grid grid-cols-2 gap-1.5 shrink-0 text-[10.5px]"
        style="border-color: var(--border-subtle); background-color: var(--bg-elevated);"
      >
        <div
          v-for="m in currentStep.meta"
          :key="m.label"
          class="px-2 py-1 rounded border min-w-0"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        >
          <div class="text-[9.5px] text-[var(--text-muted)] truncate">{{ m.label }}</div>
          <div
            class="font-mono-code font-medium truncate"
            :style="{
              color:
                m.value === '已过期'
                  ? 'var(--env-prod)'
                  : m.value === '有效'
                    ? 'var(--badge-str-fg)'
                    : 'var(--text-primary)',
            }"
            :title="m.value"
          >
            {{ m.value }}
          </div>
        </div>
      </div>

      <!-- Privacy-Safe Error Banner -->
      <div
        v-if="errorText"
        class="mx-3 mt-2.5 px-2.5 py-2 rounded-md border flex items-start gap-2 text-[11px] font-mono-code shrink-0"
        style="
          background-color: var(--env-prod-soft);
          border-color: var(--env-prod);
          color: var(--env-prod);
        "
      >
        <AlertCircle class="w-3.5 h-3.5 shrink-0 mt-0.5" />
        <span class="break-all">{{ errorText }}</span>
      </div>

      <!-- Body Content (ZERO v-html — Pure Text or CodeMirror 6 Read-Only) -->
      <div class="flex-1 min-h-0 flex flex-col overflow-hidden select-text">
        <div
          v-if="props.value === null"
          class="m-3 p-3 rounded-md border text-[12px] font-mono-code italic text-[var(--text-muted)]"
          style="background-color: var(--bg-app); border-color: var(--border-subtle);"
        >
          NULL
        </div>
        <div
          v-else-if="props.value === ''"
          class="m-3 p-3 rounded-md border text-[12px] font-mono-code italic text-[var(--text-muted)]"
          style="background-color: var(--bg-app); border-color: var(--border-subtle);"
        >
          (empty string)
        </div>
        <div
          v-else-if="loading"
          class="p-4 text-[11.5px] font-mono-code text-[var(--text-muted)]"
        >
          解码中...
        </div>
        <div
          v-else-if="listChips"
          class="flex-1 overflow-y-auto p-3 space-y-3"
        >
          <div class="flex flex-wrap gap-1.5">
            <span
              v-for="(item, i) in listChips"
              :key="`${item}-${i}`"
              class="px-2 py-[3px] rounded-md border font-mono-code text-[11.5px] text-[var(--text-primary)] break-all"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              {{ item }}
            </span>
          </div>
          <pre
            class="p-2.5 rounded-md border font-mono-code text-[11px] leading-relaxed text-[var(--text-secondary)] whitespace-pre-wrap break-all"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
          >{{ currentStep?.text }}</pre>
        </div>
        <CodePreviewPane
          v-else-if="currentStep && currentStep.language !== 'text'"
          :model-value="currentStep.text"
          :language="currentStep.language"
          class="flex-1 min-h-0"
        />
        <pre
          v-else
          class="flex-1 overflow-y-auto p-3 font-mono-code text-[12px] leading-[1.6] text-[var(--text-primary)] whitespace-pre-wrap break-all"
          style="background-color: var(--bg-app);"
        >{{ currentStep?.text ?? props.value }}</pre>
      </div>
    </aside>
  </div>
</template>
