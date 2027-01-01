<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Copy,
  Layers,
  Route,
  Rows3,
  Sparkles,
} from 'lucide-vue-next';
import { ENGINE_META } from '@/types/connection';
import type { ExplainResult } from '@/types/ipc';
import { copyToClipboard } from '@/utils/export';
import { useUiStore } from '@/stores/ui';

const props = defineProps<{
  plan: ExplainResult | null;
  isRunning: boolean;
}>();

const ui = useUiStore();
const viewMode = ref<'structured' | 'raw'>('structured');
const copied = ref(false);

const engineMeta = computed(() => (props.plan ? ENGINE_META[props.plan.engine] : null));

function accessTypeStyle(type: string | null): Record<string, string> {
  const lower = (type ?? '').toLowerCase();
  if (lower === 'all') {
    return {
      color: 'var(--env-prod)',
      backgroundColor: 'var(--env-prod-soft)',
      borderColor: 'var(--env-prod)',
    };
  }
  if (lower === 'const' || lower === 'eq_ref' || lower === 'ref' || lower === 'system') {
    return {
      color: 'var(--badge-str-fg)',
      backgroundColor: 'var(--badge-str-bg)',
      borderColor: 'var(--border-strong)',
    };
  }
  if (lower === 'index') {
    return {
      color: 'var(--env-bi)',
      backgroundColor: 'var(--env-bi-soft)',
      borderColor: 'var(--border-subtle)',
    };
  }
  return {
    color: 'var(--text-secondary)',
    backgroundColor: 'var(--bg-elevated)',
    borderColor: 'var(--border-subtle)',
  };
}

function extraParts(extra: string | null): string[] {
  if (!extra) return [];
  return extra
    .split(';')
    .map((s) => s.trim())
    .filter(Boolean);
}

function extraBadgeStyle(part: string): Record<string, string> {
  const lower = part.toLowerCase();
  if (lower.includes('filesort') || lower.includes('temporary')) {
    return {
      color: 'var(--env-prod)',
      backgroundColor: 'var(--env-prod-soft)',
      borderColor: 'var(--border-subtle)',
    };
  }
  if (lower === 'using index') {
    return {
      color: 'var(--accent)',
      backgroundColor: 'var(--accent-soft)',
      borderColor: 'var(--border-strong)',
    };
  }
  return {
    color: 'var(--text-secondary)',
    backgroundColor: 'var(--bg-elevated)',
    borderColor: 'var(--border-subtle)',
  };
}

async function copyRaw() {
  if (!props.plan) return;
  const ok = await copyToClipboard(props.plan.rawText);
  if (ok) {
    copied.value = true;
    ui.addToast('原始执行计划已复制', 'success', 1500);
    setTimeout(() => {
      copied.value = false;
    }, 1200);
  }
}
</script>

<template>
  <div class="flex-1 flex flex-col min-h-0 overflow-hidden" style="background-color: var(--bg-app);">
    <div v-if="!plan && !isRunning" class="flex-1 flex flex-col items-center justify-center gap-2 text-[var(--text-muted)] text-[12px]">
      <Route class="w-6 h-6 opacity-50" :stroke-width="1.5" />
      <span>点击工具栏 <span class="font-mono-code text-[var(--text-secondary)]">EXPLAIN</span> 或按 <kbd class="font-mono-code px-1 py-0.5 rounded border text-[10.5px]" style="border-color: var(--border-subtle); background-color: var(--bg-elevated);">Ctrl+Shift+E</kbd> 分析当前 SQL 执行计划</span>
    </div>

    <div v-else-if="!plan && isRunning" class="flex-1 flex items-center justify-center text-[var(--text-muted)] text-[12px]">
      正在分析执行计划...
    </div>

    <template v-else-if="plan">
      <!-- Top Summary & Risk/Positive Badges -->
      <div
        class="shrink-0 px-3.5 py-2.5 border-b flex flex-wrap items-center justify-between gap-2.5"
        style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
      >
        <div class="flex flex-wrap items-center gap-1.5 min-w-0">
          <span
            v-if="engineMeta"
            class="text-[10px] font-mono-code font-semibold px-1.5 py-[1px] rounded border shrink-0"
            :style="{
              color: engineMeta.colorVar,
              backgroundColor: engineMeta.softVar,
              borderColor: 'var(--border-subtle)',
            }"
          >
            {{ engineMeta.short }}
          </span>
          <span class="text-[10.5px] font-mono-code text-[var(--text-muted)] shrink-0">
            {{ plan.format }} · {{ plan.elapsedMs }} ms
          </span>

          <!-- Warning Badges -->
          <span
            v-for="w in plan.warnings"
            :key="w.label"
            :title="w.detail ?? ''"
            class="inline-flex items-center gap-1 text-[10.5px] font-medium px-2 py-[1.5px] rounded-full border"
            :style="
              w.level === 'danger'
                ? { color: 'var(--env-prod)', backgroundColor: 'var(--env-prod-soft)', borderColor: 'var(--env-prod)' }
                : { color: 'var(--env-bi)', backgroundColor: 'var(--env-bi-soft)', borderColor: 'var(--border-subtle)' }
            "
          >
            <AlertTriangle class="w-3 h-3 shrink-0" />
            <span>{{ w.label }}</span>
          </span>

          <!-- Positive Badges -->
          <span
            v-for="p in plan.positives"
            :key="p.label"
            :title="p.detail ?? ''"
            class="inline-flex items-center gap-1 text-[10.5px] font-medium px-2 py-[1.5px] rounded-full border"
            style="color: var(--accent); background-color: var(--accent-soft); border-color: var(--border-strong);"
          >
            <CheckCircle2 class="w-3 h-3 shrink-0" />
            <span>{{ p.label }}</span>
          </span>

          <span
            v-if="plan.warnings.length === 0 && plan.positives.length === 0 && plan.format !== 'duckdb_plan'"
            class="text-[10.5px] text-[var(--text-muted)]"
          >
            未检测到明显全表扫描或临时表风险
          </span>
        </div>

        <div class="flex items-center gap-1.5 shrink-0">
          <div
            class="inline-flex p-[1.5px] rounded-md border"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          >
            <button
              type="button"
              class="h-[20px] px-2 rounded-[4px] text-[10.5px] transition-colors"
              :style="
                viewMode === 'structured'
                  ? { backgroundColor: 'var(--bg-surface)', color: 'var(--accent)' }
                  : { color: 'var(--text-muted)' }
              "
              @click="viewMode = 'structured'"
            >
              结构化
            </button>
            <button
              type="button"
              class="h-[20px] px-2 rounded-[4px] text-[10.5px] transition-colors"
              :style="
                viewMode === 'raw'
                  ? { backgroundColor: 'var(--bg-surface)', color: 'var(--accent)' }
                  : { color: 'var(--text-muted)' }
              "
              @click="viewMode = 'raw'"
            >
              原始输出
            </button>
          </div>
          <button
            type="button"
            class="h-[23px] px-2 rounded-md border text-[11px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            @click="copyRaw"
          >
            <Check v-if="copied" class="w-3 h-3 text-[#10b981]" />
            <Copy v-else class="w-3 h-3" />
            <span>复制</span>
          </button>
        </div>
      </div>

      <!-- Body -->
      <div class="flex-1 overflow-auto p-3.5 space-y-3 min-h-0 select-text">
        <!-- Raw Text / JSON Mode (Pure text rendering — ZERO v-html) -->
        <pre
          v-if="viewMode === 'raw'"
          class="p-3.5 rounded-lg border font-mono-code text-[12px] leading-[1.6] overflow-x-auto text-[var(--text-primary)]"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        >{{ plan.rawText }}</pre>

        <!-- Structured Table Plan (e.g. MySQL EXPLAIN JSON / table fallback) -->
        <template v-else-if="plan.format === 'mysql_json' || plan.format === 'mysql_table' || plan.mysqlSteps.length > 0">
          <div
            v-if="plan.mysqlSteps.length > 0"
            class="rounded-lg border overflow-x-auto"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >
            <table class="w-full text-left border-collapse text-[11.5px]">
              <thead
                class="border-b text-[10.5px] uppercase tracking-wider text-[var(--text-muted)]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              >
                <tr>
                  <th class="py-2 px-3 font-medium">table</th>
                  <th class="py-2 px-2.5 font-medium">type</th>
                  <th class="py-2 px-2.5 font-medium">possible_keys</th>
                  <th class="py-2 px-2.5 font-medium">key</th>
                  <th class="py-2 px-2.5 font-medium text-right">rows</th>
                  <th class="py-2 px-2.5 font-medium text-right">filtered</th>
                  <th class="py-2 px-3 font-medium">Extra</th>
                </tr>
              </thead>
              <tbody class="font-mono-code">
                <tr
                  v-for="(step, idx) in plan.mysqlSteps"
                  :key="`${step.table}-${idx}`"
                  class="border-b last:border-b-0 hover:bg-[var(--bg-hover)]"
                  style="border-color: var(--border-subtle);"
                >
                  <td class="py-2 px-3 text-[var(--text-primary)] font-medium">
                    {{ step.table }}
                    <span v-if="step.id" class="ml-1 text-[10px] text-[var(--text-muted)]">#{{ step.id }}</span>
                  </td>
                  <td class="py-2 px-2.5">
                    <span
                      v-if="step.accessType"
                      class="inline-block text-[10.5px] font-semibold px-1.5 py-[1px] rounded border"
                      :style="accessTypeStyle(step.accessType)"
                    >
                      {{ step.accessType }}
                    </span>
                    <span v-else class="text-[var(--text-muted)]">—</span>
                  </td>
                  <td class="py-2 px-2.5 text-[var(--text-secondary)] max-w-[180px] truncate" :title="step.possibleKeys ?? ''">
                    {{ step.possibleKeys ?? '—' }}
                  </td>
                  <td class="py-2 px-2.5" :style="step.key ? { color: 'var(--accent)' } : { color: 'var(--text-muted)' }">
                    {{ step.key ?? '—' }}
                  </td>
                  <td class="py-2 px-2.5 text-right text-[var(--text-primary)]">
                    {{ step.rows !== null ? step.rows.toLocaleString() : '—' }}
                  </td>
                  <td class="py-2 px-2.5 text-right text-[var(--text-secondary)]">
                    {{ step.filtered !== null ? `${step.filtered.toFixed(1)}%` : '—' }}
                  </td>
                  <td class="py-2 px-3">
                    <div v-if="extraParts(step.extra).length > 0" class="flex flex-wrap gap-1">
                      <span
                        v-for="part in extraParts(step.extra)"
                        :key="part"
                        class="text-[10px] px-1.5 py-[0.5px] rounded border"
                        :style="extraBadgeStyle(part)"
                      >
                        {{ part }}
                      </span>
                    </div>
                    <span v-else class="text-[var(--text-muted)]">—</span>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <pre
            v-else
            class="p-3.5 rounded-lg border font-mono-code text-[12px] leading-[1.6] overflow-x-auto text-[var(--text-primary)]"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >{{ plan.rawText }}</pre>
        </template>

        <!-- Columnar Estimate + Index Pruning Plan (e.g. ClickHouse) -->
        <template v-else-if="plan.clickhouseEstimate !== null || plan.format === 'clickhouse_plan'">
          <div
            v-if="plan.clickhouseEstimate"
            class="grid grid-cols-1 sm:grid-cols-3 gap-2.5"
          >
            <div
              class="rounded-lg border px-3.5 py-2.5"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            >
              <div class="flex items-center gap-1.5 text-[10.5px] text-[var(--text-muted)]">
                <Layers class="w-3 h-3" style="color: var(--engine-clickhouse);" />
                <span>预估扫描 Parts</span>
              </div>
              <div class="mt-1 text-[18px] font-mono-code font-semibold text-[var(--text-primary)]">
                {{ plan.clickhouseEstimate.parts.toLocaleString() }}
              </div>
            </div>
            <div
              class="rounded-lg border px-3.5 py-2.5"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            >
              <div class="flex items-center gap-1.5 text-[10.5px] text-[var(--text-muted)]">
                <Sparkles class="w-3 h-3" style="color: var(--accent);" />
                <span>预估扫描 Marks / Granules</span>
              </div>
              <div class="mt-1 text-[18px] font-mono-code font-semibold" style="color: var(--accent);">
                {{ plan.clickhouseEstimate.marks.toLocaleString() }}
              </div>
            </div>
            <div
              class="rounded-lg border px-3.5 py-2.5"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            >
              <div class="flex items-center gap-1.5 text-[10.5px] text-[var(--text-muted)]">
                <Rows3 class="w-3 h-3" style="color: var(--badge-str-fg);" />
                <span>预估总行数</span>
              </div>
              <div class="mt-1 text-[18px] font-mono-code font-semibold text-[var(--text-primary)]">
                {{ plan.clickhouseEstimate.rows.toLocaleString() }}
              </div>
            </div>
          </div>

          <div
            class="rounded-lg border overflow-hidden"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >
            <div
              class="px-3 py-1.5 border-b text-[10.5px] font-mono-code text-[var(--text-muted)] flex items-center justify-between"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <span>EXPLAIN PLAN indexes=1</span>
              <span v-if="plan.clickhouseEstimate?.tables.length">
                {{ plan.clickhouseEstimate.tables.join(', ') }}
              </span>
            </div>
            <pre class="p-3.5 font-mono-code text-[12px] leading-[1.65] overflow-x-auto text-[var(--text-primary)]">{{ plan.planText ?? plan.rawText }}</pre>
          </div>
        </template>

        <!-- DuckDB Plan -->
        <pre
          v-else
          class="p-3.5 rounded-lg border font-mono-code text-[12px] leading-[1.6] overflow-x-auto text-[var(--text-primary)]"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        >{{ plan.planText ?? plan.rawText }}</pre>
      </div>
    </template>
  </div>
</template>
