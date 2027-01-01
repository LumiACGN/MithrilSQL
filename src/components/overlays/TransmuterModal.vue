<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue';
import {
  AlertCircle,
  ArrowLeftRight,
  Check,
  ChevronRight,
  ClipboardPaste,
  Copy,
  Layers,
  ShieldCheck,
  Trash2,
  X,
} from 'lucide-vue-next';
import {
  AUTO_DETECT_THRESHOLD,
  findNestedChainTarget,
  runCodecTransform,
  sniffNextChain,
} from '@/core/codecs/engine';
import { LARGE_TEXT_THRESHOLD_BYTES, utf8ByteLength } from '@/core/codecs/ipcBridge';
import {
  detectCodecs,
  getCodecById,
  getCodecsByCategory,
  getDefaultOptions,
} from '@/core/codecs/registry';
import {
  CODEC_CATEGORIES,
  type ChainStep,
  type CodecCategory,
  type CodecPlugin,
  type DetectedCodec,
  type PreviewLanguage,
  type TransformMeta,
} from '@/core/codecs/types';
import { useSplitter } from '@/composables/useSplitter';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore } from '@/stores/ui';
import { copyToClipboard } from '@/utils/export';
import CodePreviewPane from '@/components/query/CodePreviewPane.vue';

const ui = useUiStore();
const transmuter = useTransmuterStore();

const inputRef = ref<HTMLTextAreaElement | null>(null);
const splitContainerRef = ref<HTMLElement | null>(null);

// Ephemeral in-memory buffers ONLY (wiped immediately on close / clear)
const rawInput = ref('');
const outputText = ref('');
const outputLang = ref<PreviewLanguage>('text');
const outputMeta = ref<readonly TransformMeta[]>([]);
const lastCanChain = ref(false);
const errorText = ref<string | null>(null);
const loading = ref(false);
const copied = ref(false);

const activeCategory = ref<'auto' | CodecCategory>('auto');
const activeCodecId = ref<string | null>(null);
const activeActionId = ref<string | null>(null);
const optionValues = ref<Record<string, unknown>>({});
const detectedList = ref<DetectedCodec[]>([]);
const chainStack = ref<ChainStep[]>([]);

const leftPanePct = ref(46);
let debounceTimer: number | undefined;
let runSeq = 0;
let nextStepId = 1;

const showTacticalHud = computed(() => ui.decorEnabled && ui.theme !== 'dark');

const inputByteCount = computed(() => utf8ByteLength(rawInput.value));
const isRustOffloaded = computed(
  () =>
    activeCodecId.value === 'compress' ||
    activeCodecId.value === 'hash' ||
    inputByteCount.value >= LARGE_TEXT_THRESHOLD_BYTES,
);

const byteSizeLabel = computed(() => {
  const b = inputByteCount.value;
  if (b < 1024) return `${b} B`;
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`;
  return `${(b / (1024 * 1024)).toFixed(2)} MB`;
});

const categoryPlugins = computed<CodecPlugin[]>(() =>
  activeCategory.value === 'auto' ? [] : getCodecsByCategory(activeCategory.value),
);

const activePlugin = computed<CodecPlugin | undefined>(() =>
  activeCodecId.value ? getCodecById(activeCodecId.value) : undefined,
);

const activeAction = computed(() =>
  activePlugin.value?.actions.find((a) => a.id === activeActionId.value),
);

const nextDirectChain = computed<DetectedCodec | null>(() => {
  if (!outputText.value || !lastCanChain.value) return null;
  return sniffNextChain(outputText.value, activeCodecId.value, activeActionId.value);
});

const nextNestedChain = computed(() => {
  if (!outputText.value || outputLang.value !== 'json' || nextDirectChain.value) return null;
  return findNestedChainTarget(outputText.value);
});

const splitCtrl = useSplitter({
  axis: 'x',
  min: 220,
  max: 800,
  onResize: (px) => {
    const total = splitContainerRef.value?.clientWidth ?? 1040;
    const pct = (px / Math.max(400, total)) * 100;
    leftPanePct.value = Math.min(70, Math.max(28, Math.round(pct * 10) / 10));
  },
});

function wipeAllMemory() {
  if (debounceTimer !== undefined) {
    window.clearTimeout(debounceTimer);
    debounceTimer = undefined;
  }
  runSeq++;
  rawInput.value = '';
  outputText.value = '';
  outputLang.value = 'text';
  outputMeta.value = [];
  lastCanChain.value = false;
  errorText.value = null;
  loading.value = false;
  detectedList.value = [];
  chainStack.value = [];
}

function selectPluginAndAction(codecId: string, actionId: string) {
  activeCodecId.value = codecId;
  activeActionId.value = actionId;
  const defaults = getDefaultOptions(codecId, actionId);
  if ('indent' in defaults) {
    defaults.indent = transmuter.defaultIndent;
  }
  optionValues.value = defaults;
}

async function executeTransform(resetChain = true) {
  const src = rawInput.value;
  if (!src) {
    outputText.value = '';
    outputLang.value = 'text';
    outputMeta.value = [];
    errorText.value = null;
    lastCanChain.value = false;
    chainStack.value = [];
    return;
  }

  const codecId = activeCodecId.value;
  const actionId = activeActionId.value;
  if (!codecId || !actionId) {
    outputText.value = '';
    outputLang.value = 'text';
    outputMeta.value = [];
    errorText.value = null;
    lastCanChain.value = false;
    return;
  }

  const seq = ++runSeq;
  loading.value = true;
  errorText.value = null;
  try {
    const res = await runCodecTransform(codecId, actionId, src, optionValues.value);
    if (seq !== runSeq) return;
    outputText.value = res.output;
    outputLang.value = res.language ?? 'text';
    outputMeta.value = res.meta ?? [];
    lastCanChain.value = Boolean(res.canChain);

    const plugin = getCodecById(codecId);
    const step: ChainStep = {
      id: nextStepId++,
      label: plugin?.name ?? codecId,
      codecId,
      actionId,
      text: res.output,
      language: res.language ?? 'text',
      meta: res.meta,
    };
    if (resetChain) {
      chainStack.value = [
        {
          id: nextStepId++,
          label: 'RAW',
          codecId: null,
          actionId: null,
          text: src,
          language: 'text',
        },
        step,
      ];
    }
  } catch (err) {
    if (seq !== runSeq) return;
    outputText.value = '';
    outputMeta.value = [];
    lastCanChain.value = false;
    errorText.value = err instanceof Error ? err.message : String(err);
  } finally {
    if (seq === runSeq) loading.value = false;
  }
}

function sniffAndRunAuto(preferredCodecId?: string | null) {
  const src = rawInput.value;
  if (!src.trim()) {
    detectedList.value = [];
    if (activeCategory.value === 'auto') {
      activeCodecId.value = null;
      activeActionId.value = null;
    }
    outputText.value = '';
    outputMeta.value = [];
    errorText.value = null;
    chainStack.value = [];
    return;
  }

  const detected = detectCodecs(src);
  detectedList.value = detected;

  if (preferredCodecId) {
    const matched = detected.find((d) => d.plugin.id === preferredCodecId);
    const fallback = getCodecById(preferredCodecId);
    if (matched) {
      selectPluginAndAction(matched.plugin.id, matched.match.defaultAction);
      void executeTransform(true);
      return;
    }
    if (fallback && fallback.actions[0]) {
      activeCategory.value = fallback.category;
      selectPluginAndAction(fallback.id, fallback.actions[0].id);
      void executeTransform(true);
      return;
    }
  }

  if (activeCategory.value === 'auto') {
    const top = detected[0];
    if (top && top.match.confidence >= AUTO_DETECT_THRESHOLD) {
      selectPluginAndAction(top.plugin.id, top.match.defaultAction);
      void executeTransform(true);
    } else if (top) {
      selectPluginAndAction(top.plugin.id, top.match.defaultAction);
      void executeTransform(true);
    } else {
      activeCodecId.value = null;
      activeActionId.value = null;
      outputText.value = '';
      outputMeta.value = [];
      errorText.value = null;
      chainStack.value = [];
    }
  } else {
    void executeTransform(true);
  }
}

function onInputChanged() {
  if (debounceTimer !== undefined) window.clearTimeout(debounceTimer);
  debounceTimer = window.setTimeout(() => {
    sniffAndRunAuto();
  }, 120);
}

function switchCategory(cat: 'auto' | CodecCategory) {
  activeCategory.value = cat;
  errorText.value = null;
  if (cat === 'auto') {
    sniffAndRunAuto();
    return;
  }
  const plugins = getCodecsByCategory(cat);
  const first = plugins[0];
  if (first && first.actions[0]) {
    selectPluginAndAction(first.id, first.actions[0].id);
    if (rawInput.value.trim()) void executeTransform(true);
  }
}

function pickPlugin(plugin: CodecPlugin, defaultAction?: string) {
  const act = defaultAction ?? plugin.actions[0]?.id;
  if (!act) return;
  selectPluginAndAction(plugin.id, act);
  if (rawInput.value.trim()) void executeTransform(true);
}

function pickAction(actionId: string) {
  if (!activeCodecId.value) return;
  selectPluginAndAction(activeCodecId.value, actionId);
  if (rawInput.value.trim()) void executeTransform(true);
}

function setOption(key: string, value: unknown) {
  optionValues.value = { ...optionValues.value, [key]: value };
  if (key === 'indent' && (value === '2' || value === '4')) {
    transmuter.setDefaultIndent(value);
  }
  if (rawInput.value.trim()) void executeTransform(true);
}

async function peelChain(
  next: DetectedCodec,
  sourceText: string,
  customLabel?: string,
) {
  const seq = ++runSeq;
  loading.value = true;
  errorText.value = null;
  try {
    const res = await runCodecTransform(
      next.plugin.id,
      next.match.defaultAction,
      sourceText,
      { indent: transmuter.defaultIndent },
    );
    if (seq !== runSeq) return;
    outputText.value = res.output;
    outputLang.value = res.language ?? 'text';
    outputMeta.value = res.meta ?? [];
    lastCanChain.value = Boolean(res.canChain);
    activeCodecId.value = next.plugin.id;
    activeActionId.value = next.match.defaultAction;
    chainStack.value = [
      ...chainStack.value,
      {
        id: nextStepId++,
        label: customLabel ?? next.plugin.name,
        codecId: next.plugin.id,
        actionId: next.match.defaultAction,
        text: res.output,
        language: res.language ?? 'text',
        meta: res.meta,
      },
    ];
  } catch (err) {
    if (seq !== runSeq) return;
    errorText.value = err instanceof Error ? err.message : String(err);
  } finally {
    if (seq === runSeq) loading.value = false;
  }
}

function rewindChain(idx: number) {
  const step = chainStack.value[idx];
  if (!step) return;
  chainStack.value = chainStack.value.slice(0, idx + 1);
  outputText.value = step.text;
  outputLang.value = step.language;
  outputMeta.value = step.meta ?? [];
  errorText.value = null;
  lastCanChain.value = Boolean(step.codecId);
  if (step.codecId) activeCodecId.value = step.codecId;
  if (step.actionId) activeActionId.value = step.actionId;
}

function swapOutputToInput() {
  if (!outputText.value) return;
  rawInput.value = outputText.value;
  activeCategory.value = 'auto';
  sniffAndRunAuto();
  inputRef.value?.focus();
}

async function pasteFromClipboard() {
  try {
    const text = await navigator.clipboard.readText();
    if (text) {
      rawInput.value = text;
      sniffAndRunAuto();
      inputRef.value?.focus();
    }
  } catch {
    ui.addToast('无法读取剪贴板，请在输入框内按 Ctrl+V 粘贴', 'warn', 2000);
  }
}

async function copyOutput() {
  if (!outputText.value) return;
  const ok = await copyToClipboard(outputText.value);
  if (ok) {
    copied.value = true;
    ui.addToast('已复制转换结果', 'success', 1400);
    setTimeout(() => {
      copied.value = false;
    }, 1200);
  }
}

function startSplitDrag(e: PointerEvent) {
  const total = splitContainerRef.value?.clientWidth ?? 1040;
  splitCtrl.startDrag(e, (leftPanePct.value / 100) * total);
}

watch(
  () => transmuter.open,
  async (open) => {
    if (!open) {
      wipeAllMemory();
      return;
    }
    activeCategory.value = 'auto';
    if (transmuter.seedText) {
      rawInput.value = transmuter.seedText;
      sniffAndRunAuto(transmuter.seedCodecId);
    } else if (transmuter.readClipboardOnOpen) {
      try {
        const text = await navigator.clipboard.readText();
        if (text && transmuter.open) {
          rawInput.value = text;
          sniffAndRunAuto();
        }
      } catch {
        // Silent opt-in best-effort read
      }
    }
    await nextTick();
    inputRef.value?.focus();
  },
);

onBeforeUnmount(() => {
  wipeAllMemory();
});
</script>

<template>
  <Transition name="fade">
    <div
      v-if="transmuter.open"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="transmuter.closeTransmuter()"
    >
      <div
        class="mithril-prism-card relative w-full max-w-[1120px] h-[82vh] max-h-[780px] rounded-xl overflow-hidden flex flex-col"
        style="box-shadow: var(--shadow-modal);"
      >
        <!-- Top 2px Prism Hairline -->
        <span
          v-if="showTacticalHud"
          class="absolute top-0 left-0 right-0 h-[1.5px] pointer-events-none z-20"
          style="background: var(--prism-gradient);"
        ></span>

        <!-- 4x 1px L-Shaped Tactical Corner Brackets -->
        <template v-if="showTacticalHud">
          <span class="absolute top-1.5 left-1.5 w-2.5 h-2.5 border-t border-l pointer-events-none z-20" style="border-color: var(--accent);"></span>
          <span class="absolute top-1.5 right-1.5 w-2.5 h-2.5 border-t border-r pointer-events-none z-20" style="border-color: var(--accent-secondary);"></span>
          <span class="absolute bottom-1.5 left-1.5 w-2.5 h-2.5 border-b border-l pointer-events-none z-20" style="border-color: var(--accent-secondary);"></span>
          <span class="absolute bottom-1.5 right-1.5 w-2.5 h-2.5 border-b border-r pointer-events-none z-20" style="border-color: var(--accent);"></span>
        </template>

        <!-- Header -->
        <header
          class="h-[46px] px-4 border-b flex items-center justify-between gap-3 shrink-0 select-none"
          style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-2.5 min-w-0">
            <div class="flex items-center gap-1.5">
              <span v-if="showTacticalHud" style="color: var(--accent);">✦</span>
              <span class="font-semibold text-[13.5px] text-[var(--text-primary)] truncate">
                {{ showTacticalHud ? '秘银转换台' : '文本转换工具' }}
              </span>
            </div>
            <span
              v-if="showTacticalHud"
              class="hidden lg:inline font-mono-code text-[9.5px] tracking-[0.08em] text-[var(--text-muted)]"
            >
              TRANSMUTER // CODEC.ENGINE
            </span>
            <span
              class="hidden sm:inline-flex items-center gap-1 text-[10px] font-mono-code px-1.5 py-[1px] rounded border"
              style="
                color: var(--badge-str-fg);
                background-color: var(--badge-str-bg);
                border-color: var(--border-subtle);
              "
              title="所有输入与结果仅存于易失内存，关闭即销毁，绝不落盘"
            >
              <ShieldCheck class="w-3 h-3" />
              纯内存 · 零落盘
            </span>
          </div>

          <!-- Category Tabs -->
          <div
            class="hidden md:flex items-center p-[2px] rounded-md border text-[11.5px]"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          >
            <button
              type="button"
              class="px-2.5 py-[3px] rounded-[4px] transition-colors"
              :class="
                activeCategory === 'auto'
                  ? 'text-[var(--text-primary)] font-medium'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              "
              :style="activeCategory === 'auto' ? { backgroundColor: 'var(--bg-surface)' } : {}"
              @click="switchCategory('auto')"
            >
              {{ showTacticalHud ? '✦ 自动识别' : '自动识别' }}
            </button>
            <button
              v-for="cat in CODEC_CATEGORIES"
              :key="cat.id"
              type="button"
              class="px-2.5 py-[3px] rounded-[4px] transition-colors"
              :class="
                activeCategory === cat.id
                  ? 'text-[var(--text-primary)] font-medium'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              "
              :style="activeCategory === cat.id ? { backgroundColor: 'var(--bg-surface)' } : {}"
              @click="switchCategory(cat.id)"
            >
              {{ cat.label }}
            </button>
          </div>

          <!-- Right Controls -->
          <div class="flex items-center gap-2 shrink-0">
            <label
              class="hidden sm:flex items-center gap-1.5 text-[11px] text-[var(--text-muted)] hover:text-[var(--text-secondary)] cursor-pointer"
              title="默认关闭；开启后仅在打开转换台瞬间读取一次剪贴板，绝不后台轮询"
            >
              <input
                type="checkbox"
                :checked="transmuter.readClipboardOnOpen"
                class="accent-[var(--accent)]"
                @change="transmuter.setReadClipboardOnOpen(($event.target as HTMLInputElement).checked)"
              />
              <span>打开时读剪贴板</span>
            </label>

            <button
              type="button"
              title="关闭并清空内存缓冲区 (Esc)"
              class="p-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              @click="transmuter.closeTransmuter()"
            >
              <X class="w-4 h-4" />
            </button>
          </div>
        </header>

        <!-- Registry-Driven Plugin & Action Toolbar -->
        <div
          class="px-4 py-2 border-b space-y-1.5 shrink-0 select-none text-[11.5px]"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        >
          <!-- Row 1: Detected Candidates (Auto) OR Category Plugins -->
          <div class="flex flex-wrap items-center gap-1.5">
            <template v-if="activeCategory === 'auto'">
              <template v-if="detectedList.length > 0">
                <button
                  v-for="cand in detectedList.slice(0, 6)"
                  :key="cand.plugin.id"
                  type="button"
                  class="hud-chamfer h-[24px] px-2.5 text-[11px] flex items-center gap-1 border transition-colors"
                  :class="activeCodecId === cand.plugin.id ? 'btn-primary font-semibold' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]'"
                  :style="
                    activeCodecId === cand.plugin.id
                      ? {}
                      : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }
                  "
                  @click="pickPlugin(cand.plugin, cand.match.defaultAction)"
                >
                  <span v-if="showTacticalHud && activeCodecId === cand.plugin.id" class="text-[9px]">✦</span>
                  <span>{{ cand.plugin.name }}</span>
                  <span v-if="cand.match.badge" class="font-mono-code text-[9.5px] opacity-80">
                    · {{ cand.match.badge }}
                  </span>
                </button>
              </template>
              <span v-else class="text-[11px] text-[var(--text-muted)]">
                粘贴或输入文本后自动识别格式（支持 JSON / PHP / Base64 / JWT / Gzip / 时间戳 / IPv4 / UUID / SQL IN）
              </span>
            </template>

            <template v-else>
              <button
                v-for="plugin in categoryPlugins"
                :key="plugin.id"
                type="button"
                class="hud-chamfer h-[24px] px-2.5 text-[11px] flex items-center gap-1 border transition-colors"
                :class="activeCodecId === plugin.id ? 'btn-primary font-semibold' : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]'"
                :style="
                  activeCodecId === plugin.id
                    ? {}
                    : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }
                "
                @click="pickPlugin(plugin)"
              >
                <span v-if="showTacticalHud && activeCodecId === plugin.id" class="text-[9px]">✦</span>
                <span>{{ plugin.name }}</span>
              </button>
            </template>
          </div>

          <!-- Row 2: Active Plugin Actions & Options -->
          <div
            v-if="activePlugin"
            class="flex flex-wrap items-center gap-2 pt-1 border-t"
            style="border-color: var(--border-subtle);"
          >
            <div class="flex flex-wrap items-center gap-1">
              <button
                v-for="act in activePlugin.actions"
                :key="act.id"
                type="button"
                class="h-[22px] px-2 rounded border text-[11px] transition-colors"
                :class="
                  activeActionId === act.id
                    ? 'text-[var(--accent)] font-medium border-[var(--accent)]'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]'
                "
                :style="
                  activeActionId === act.id
                    ? { backgroundColor: 'var(--accent-soft)' }
                    : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)' }
                "
                @click="pickAction(act.id)"
              >
                {{ act.label }}
              </button>
            </div>

            <div
              v-if="activeAction?.options && activeAction.options.length > 0"
              class="flex flex-wrap items-center gap-2 ml-auto text-[10.5px]"
            >
              <template v-for="opt in activeAction.options" :key="opt.key">
                <div
                  v-if="opt.type === 'select' && opt.choices"
                  class="flex items-center gap-1"
                >
                  <span class="text-[var(--text-muted)]">{{ opt.label }}</span>
                  <div
                    class="flex p-[1.5px] rounded border"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  >
                    <button
                      v-for="ch in opt.choices"
                      :key="ch.value"
                      type="button"
                      class="px-1.5 py-[1px] rounded-[3px] transition-colors"
                      :class="
                        String(optionValues[opt.key] ?? opt.defaultValue) === ch.value
                          ? 'text-[var(--text-primary)] font-medium'
                          : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'
                      "
                      :style="
                        String(optionValues[opt.key] ?? opt.defaultValue) === ch.value
                          ? { backgroundColor: 'var(--bg-surface)' }
                          : {}
                      "
                      @click="setOption(opt.key, ch.value)"
                    >
                      {{ ch.label }}
                    </button>
                  </div>
                </div>

                <label
                  v-else
                  class="flex items-center gap-1 text-[var(--text-secondary)] cursor-pointer"
                >
                  <input
                    type="checkbox"
                    class="accent-[var(--accent)]"
                    :checked="Boolean(optionValues[opt.key] ?? opt.defaultValue)"
                    @change="setOption(opt.key, ($event.target as HTMLInputElement).checked)"
                  />
                  <span>{{ opt.label }}</span>
                </label>
              </template>
            </div>
          </div>
        </div>

        <!-- Split Workspace: Left Input | Splitter | Right Read-Only CodeMirror 6 Output -->
        <div ref="splitContainerRef" class="flex-1 flex min-h-0 overflow-hidden">
          <!-- Left Input Pane -->
          <div
            class="flex flex-col min-w-0 min-h-0"
            :style="{ width: `${leftPanePct}%`, backgroundColor: 'var(--editor-bg)' }"
          >
            <div
              class="h-[32px] px-3 border-b flex items-center justify-between gap-2 shrink-0 text-[11px] select-none"
              style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
            >
              <div class="flex items-center gap-2">
                <span class="font-medium text-[var(--text-secondary)]">输入</span>
                <span class="font-mono-code text-[10px] text-[var(--text-muted)]">
                  {{ byteSizeLabel }}
                </span>
                <span
                  v-if="isRustOffloaded"
                  class="text-[9.5px] font-mono-code px-1 rounded"
                  style="color: var(--accent-secondary); background-color: var(--accent-violet-soft);"
                  title="当前操作或大文本由 Rust 后台线程处理，不阻塞前端 UI"
                >
                  Rust 后台
                </span>
              </div>
              <div class="flex items-center gap-1">
                <button
                  type="button"
                  class="h-[22px] px-2 rounded border text-[10.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  @click="pasteFromClipboard"
                >
                  <ClipboardPaste class="w-3 h-3" />
                  粘贴
                </button>
                <button
                  type="button"
                  :disabled="!rawInput"
                  class="h-[22px] px-2 rounded border text-[10.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--env-prod)] disabled:opacity-40"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  @click="wipeAllMemory(); inputRef?.focus();"
                >
                  <Trash2 class="w-3 h-3" />
                  清空
                </button>
              </div>
            </div>

            <textarea
              ref="inputRef"
              v-model="rawInput"
              spellcheck="false"
              placeholder="在此 Ctrl+V 粘贴 JSON / 转义串 / PHP 序列化 / Base64 / JWT / Gzip / 时间戳 / IPv4 / UUID..."
              class="flex-1 w-full p-3 bg-transparent font-mono-code text-[12px] leading-[1.6] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] resize-none focus:outline-none"
              @input="onInputChanged"
            ></textarea>
          </div>

          <!-- Draggable Vertical Splitter -->
          <div
            class="splitter-x"
            :class="{ 'is-dragging': splitCtrl.isDragging.value }"
            @pointerdown="startSplitDrag"
          ></div>

          <!-- Right Output Pane -->
          <div
            class="flex-1 flex flex-col min-w-0 min-h-0"
            style="background-color: var(--editor-bg);"
          >
            <div
              class="h-[32px] px-3 border-b flex items-center justify-between gap-2 shrink-0 text-[11px] select-none"
              style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
            >
              <div class="flex items-center gap-2">
                <span class="font-medium text-[var(--text-secondary)]">输出</span>
                <span
                  class="font-mono-code text-[9.5px] uppercase px-1.5 py-[0.5px] rounded border text-[var(--text-muted)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                >
                  {{ outputLang }}
                </span>
                <span v-if="loading" class="font-mono-code text-[10px]" style="color: var(--accent);">
                  转换中...
                </span>
              </div>

              <div class="flex items-center gap-1">
                <button
                  type="button"
                  :disabled="!outputText"
                  title="将右侧输出送回左侧输入（二次转换 / 往返校验）"
                  class="h-[22px] px-2 rounded border text-[10.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] disabled:opacity-40"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  @click="swapOutputToInput"
                >
                  <ArrowLeftRight class="w-3 h-3" />
                  互换
                </button>
                <button
                  type="button"
                  :disabled="!outputText"
                  class="h-[22px] px-2.5 rounded border text-[10.5px] flex items-center gap-1 text-[var(--text-primary)] hover:border-[var(--accent)] disabled:opacity-40"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  @click="copyOutput"
                >
                  <Check v-if="copied" class="w-3 h-3 text-[#10b981]" />
                  <Copy v-else class="w-3 h-3" />
                  复制
                </button>
              </div>
            </div>

            <!-- Chain Breadcrumb & One-Click Peel Bar -->
            <div
              v-if="chainStack.length > 1 || nextDirectChain || nextNestedChain"
              class="px-3 py-1.5 border-b flex flex-wrap items-center justify-between gap-2 shrink-0 text-[10.5px] select-none"
              style="border-color: var(--border-subtle); background-color: var(--bg-app);"
            >
              <div class="flex items-center gap-0.5 flex-wrap font-mono-code min-w-0">
                <Layers class="w-3 h-3 mr-1 text-[var(--text-muted)] shrink-0" />
                <template v-for="(step, idx) in chainStack" :key="step.id">
                  <ChevronRight v-if="idx > 0" class="w-3 h-3 text-[var(--text-muted)] shrink-0" />
                  <button
                    type="button"
                    class="px-1 py-[0.5px] rounded transition-colors truncate max-w-[140px]"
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
                @click="peelChain(nextDirectChain, outputText)"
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
                @click="peelChain(nextNestedChain.detected, nextNestedChain.value, `${nextNestedChain.keyPath} → ${nextNestedChain.detected.plugin.name}`)"
              >
                <span v-if="showTacticalHud">✦</span>
                剥离 {{ nextNestedChain.keyPath }} → {{ nextNestedChain.detected.plugin.name }}
              </button>
            </div>

            <!-- Structured Meta Telemetry Strip -->
            <div
              v-if="outputMeta.length > 0"
              class="px-3 py-2 border-b flex flex-wrap gap-1.5 shrink-0 select-text"
              style="border-color: var(--border-subtle); background-color: var(--bg-surface);"
            >
              <div
                v-for="m in outputMeta"
                :key="m.label"
                class="px-2 py-1 rounded border text-[10.5px]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              >
                <span class="text-[var(--text-muted)] mr-1.5">{{ m.label }}</span>
                <span
                  class="font-mono-code font-medium"
                  :style="{
                    color:
                      m.value === '已过期'
                        ? 'var(--env-prod)'
                        : m.value === '有效'
                          ? 'var(--badge-str-fg)'
                          : 'var(--text-primary)',
                  }"
                >{{ m.value }}</span>
              </div>
            </div>

            <!-- Privacy-Safe Error Banner -->
            <div
              v-if="errorText"
              class="m-3 px-3 py-2 rounded-md border flex items-start gap-2 text-[11.5px] font-mono-code shrink-0"
              style="
                background-color: var(--env-prod-soft);
                border-color: var(--env-prod);
                color: var(--env-prod);
              "
            >
              <AlertCircle class="w-4 h-4 shrink-0 mt-0.5" />
              <span class="break-all">{{ errorText }}</span>
            </div>

            <!-- Read-Only CodeMirror 6 Output (Syntax Highlighting, Folding, Ctrl+F, ZERO v-html) -->
            <CodePreviewPane
              v-else-if="outputText"
              :model-value="outputText"
              :language="outputLang"
              class="flex-1 min-h-0"
            />
            <div
              v-else
              class="flex-1 flex items-center justify-center p-6 text-[12px] text-[var(--text-muted)] select-none"
            >
              {{ rawInput.trim() ? '请选择上方分类与转换器' : '转换结果将在此实时呈现（支持 Ctrl+F 查找）' }}
            </div>
          </div>
        </div>

        <!-- Footer -->
        <footer
          class="h-[26px] px-4 border-t flex items-center justify-between text-[10.5px] font-mono-code text-[var(--text-muted)] shrink-0 select-none"
          style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
        >
          <span>Esc 关闭并清空内存 · Ctrl+Shift+T 随时呼出 · Ctrl+F 输出区查找</span>
          <span>{{ showTacticalHud ? '✦ MITHRIL TRANSMUTER' : 'MithrilSQL' }}</span>
        </footer>
      </div>
    </div>
  </Transition>
</template>
