<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Check, Copy, HardDrive, Play, RefreshCw } from 'lucide-vue-next';
import { apiGetTableStats } from '@/api/tauri';
import { ENGINE_META } from '@/types/connection';
import type { TableStats } from '@/types/ipc';
import { tokenizeSqlDdl } from '@/utils/cellFormatter';
import { copyToClipboard, formatBytes } from '@/utils/export';
import { formatCompressionRatio } from '@/utils/sqlGen';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const ui = useUiStore();
const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();

const tab = computed(() => workspace.activeSchemaTab);
const schema = computed(() => workspace.activeSchema);
const conn = computed(() =>
  tab.value ? connStore.getById(tab.value.connectionId) : undefined,
);

const copiedDdl = ref(false);
const tableStats = ref<TableStats | null>(null);

const compressionLabel = computed(() => {
  if (!tableStats.value) return null;
  if (tableStats.value.compressionRatio) return `${tableStats.value.compressionRatio.toFixed(2)}x`;
  return formatCompressionRatio(tableStats.value.compressedBytes, tableStats.value.uncompressedBytes);
});

watch(
  () => [tab.value?.connectionId, tab.value?.database, tab.value?.tableName] as const,
  async ([cid, db, tb]) => {
    tableStats.value = null;
    if (!cid || !tb) return;
    try {
      tableStats.value = await apiGetTableStats(cid, db ?? '', tb);
    } catch {
      tableStats.value = null;
    }
  },
  { immediate: true },
);

const ddlTokens = computed(() => (schema.value ? tokenizeSqlDdl(schema.value.ddl) : []));

const hasClickHouseMeta = computed(() =>
  Boolean(schema.value?.partitionBy || schema.value?.orderBy),
);

async function copyDdl() {
  if (!schema.value) return;
  const ok = await copyToClipboard(schema.value.ddl);
  if (ok) {
    copiedDdl.value = true;
    ui.addToast('SHOW CREATE TABLE DDL 已复制', 'success', 1600);
    setTimeout(() => {
      copiedDdl.value = false;
    }, 1200);
  }
}

function keyBadgeStyle(role: string | null): Record<string, string> {
  switch (role) {
    case 'PRI':
      return {
        color: 'var(--badge-dt-fg)',
        backgroundColor: 'var(--badge-dt-bg)',
        borderColor: 'var(--border-strong)',
      };
    case 'SORT':
      return {
        color: 'var(--badge-num-fg)',
        backgroundColor: 'var(--badge-num-bg)',
        borderColor: 'var(--border-strong)',
      };
    case 'PART':
      return {
        color: 'var(--badge-json-fg)',
        backgroundColor: 'var(--badge-json-bg)',
        borderColor: 'var(--border-strong)',
      };
    case 'VER':
      return {
        color: 'var(--badge-str-fg)',
        backgroundColor: 'var(--badge-str-bg)',
        borderColor: 'var(--border-strong)',
      };
    default:
      return {
        color: 'var(--text-secondary)',
        backgroundColor: 'var(--bg-elevated)',
        borderColor: 'var(--border-subtle)',
      };
  }
}
</script>

<template>
  <div v-if="tab" class="flex-1 flex flex-col min-h-0 overflow-hidden bg-[var(--bg-app)]">
    <!-- Top Header -->
    <div
      class="h-[42px] shrink-0 px-4 border-b flex items-center justify-between gap-3 select-none"
      style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
    >
      <div class="flex items-center gap-2.5 min-w-0">
        <span class="font-mono-code font-semibold text-[13.5px] text-[var(--text-primary)] truncate">
          {{ tab.database }}.{{ tab.tableName }}
        </span>
        <span
          v-if="schema"
          class="text-[10.5px] font-mono-code px-2 py-[1.5px] rounded border shrink-0"
          :style="
            conn
              ? {
                  color: ENGINE_META[conn.engine].colorVar,
                  backgroundColor: ENGINE_META[conn.engine].softVar,
                  borderColor: 'var(--border-subtle)',
                }
              : {
                  color: 'var(--engine-mysql)',
                  backgroundColor: 'var(--engine-mysql-soft)',
                  borderColor: 'var(--border-subtle)',
                }
          "
        >
          {{ schema.engine }}<template v-if="schema.charsetOrCollation"> · {{ schema.charsetOrCollation }}</template>
        </span>
      </div>

      <div class="flex items-center gap-2 h-full shrink-0">
        <button
          type="button"
          title="重新拉取表结构与 DDL"
          class="h-[24px] w-[24px] rounded-md border flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="workspace.loadTableSchemaForTab(tab, true)"
        >
          <RefreshCw class="w-3 h-3" :class="{ 'animate-spin': workspace.schemaLoading }" />
        </button>
        <button
          type="button"
          class="h-[24px] px-2 rounded-md border text-[11.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] mr-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="workspace.openQuickPreview(tab.connectionId, tab.database, tab.tableName)"
        >
          <Play class="w-3 h-3 text-[#10b981] fill-current" />
          预览数据
        </button>

        <div class="flex items-center h-full text-[12px]">
          <button
            v-for="item in [
              { id: 'columns', label: '字段 (Columns)' },
              { id: 'indexes', label: '索引 / 分区' },
              { id: 'ddl', label: '建表 DDL' },
            ] as const"
            :key="item.id"
            type="button"
            class="h-full px-3 border-b-[1.5px] transition-colors"
            :class="
              tab.activeSubTab === item.id
                ? 'border-[var(--accent)] text-[var(--text-primary)] font-medium'
                : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
            "
            @click="tab.activeSubTab = item.id"
          >
            {{ item.label }}
          </button>
        </div>
      </div>
    </div>

    <!-- ClickHouse / Key Metadata & Storage Stats Strip -->
    <div
      v-if="(schema && hasClickHouseMeta) || tableStats"
      class="shrink-0 px-4 py-2 border-b flex flex-wrap items-center gap-x-5 gap-y-1.5 text-[11px] font-mono-code"
      style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
    >
      <template v-if="tableStats">
        <div class="flex items-center gap-1.5">
          <HardDrive class="w-3 h-3 shrink-0" style="color: var(--accent);" />
          <span class="text-[var(--text-muted)]">行数</span>
          <span class="text-[var(--text-primary)] font-medium">
            {{ (tableStats.exactRows ?? tableStats.approxRows ?? 0).toLocaleString() }}
          </span>
        </div>
        <div v-if="tableStats.engine === 'clickhouse' && tableStats.compressedBytes !== null" class="flex items-center gap-1.5">
          <span class="text-[var(--text-muted)]">压缩体积</span>
          <span style="color: var(--accent);">{{ formatBytes(tableStats.compressedBytes) }}</span>
          <template v-if="tableStats.uncompressedBytes !== null">
            <span class="text-[var(--text-muted)]">/ 原始 {{ formatBytes(tableStats.uncompressedBytes) }}</span>
          </template>
          <span v-if="compressionLabel" style="color: var(--badge-str-fg);">({{ compressionLabel }})</span>
        </div>
        <div v-else-if="tableStats.totalBytes !== null" class="flex items-center gap-1.5">
          <span class="text-[var(--text-muted)]">体积</span>
          <span style="color: var(--accent);">{{ formatBytes(tableStats.totalBytes) }}</span>
          <span v-if="tableStats.dataBytes !== null" class="text-[var(--text-muted)]">
            (数据 {{ formatBytes(tableStats.dataBytes) }}<template v-if="tableStats.indexBytes !== null"> · 索引 {{ formatBytes(tableStats.indexBytes) }}</template>)
          </span>
        </div>
        <div v-if="tableStats.activeParts !== null" class="flex items-center gap-1.5">
          <span class="text-[var(--text-muted)]">活跃 Parts</span>
          <span class="text-[var(--text-primary)]">{{ tableStats.activeParts }}</span>
        </div>
      </template>
      <template v-if="schema && hasClickHouseMeta">
        <div v-if="schema.partitionBy" class="flex items-center gap-1.5">
          <span class="text-[var(--text-muted)]">PARTITION BY</span>
          <span style="color: var(--badge-json-fg);">{{ schema.partitionBy }}</span>
        </div>
        <div v-if="schema.orderBy" class="flex items-center gap-1.5">
          <span class="text-[var(--text-muted)]">ORDER BY</span>
          <span style="color: var(--badge-num-fg);">{{ schema.orderBy }}</span>
        </div>
        <div v-if="schema.primaryKey" class="flex items-center gap-1.5">
          <span class="text-[var(--text-muted)]">PRIMARY KEY</span>
          <span style="color: var(--badge-dt-fg);">{{ schema.primaryKey }}</span>
        </div>
      </template>
    </div>

    <!-- Body -->
    <div v-if="schema" class="flex-1 overflow-auto p-4 min-h-0">
      <!-- Columns Table -->
      <div
        v-if="tab.activeSubTab === 'columns'"
        class="rounded-lg border overflow-hidden"
        style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
      >
        <table class="w-full text-left border-collapse text-[12px]">
          <thead
            class="border-b text-[11px] uppercase tracking-wider text-[var(--text-muted)]"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          >
            <tr>
              <th class="py-2 px-3 font-medium w-[40px]">#</th>
              <th class="py-2 px-3 font-medium">字段名</th>
              <th class="py-2 px-3 font-medium">数据类型</th>
              <th class="py-2 px-3 font-medium">Nullable</th>
              <th class="py-2 px-3 font-medium">键 / 角色</th>
              <th class="py-2 px-3 font-medium">默认值</th>
              <th class="py-2 px-3 font-medium">注释</th>
            </tr>
          </thead>
          <tbody class="font-mono-code">
            <tr
              v-for="(col, idx) in schema.columns"
              :key="col.name"
              class="border-b last:border-b-0 hover:bg-[var(--bg-hover)] transition-colors"
              style="border-color: var(--border-subtle);"
            >
              <td class="py-2 px-3 text-[var(--text-muted)] text-[11px]">{{ idx + 1 }}</td>
              <td class="py-2 px-3 text-[var(--text-primary)] font-medium">{{ col.name }}</td>
              <td class="py-2 px-3 text-[var(--sql-type)]">{{ col.rawType }}</td>
              <td class="py-2 px-3 text-[var(--text-secondary)]">
                {{ col.nullable ? 'YES' : 'NO' }}
              </td>
              <td class="py-2 px-3">
                <span
                  v-if="col.keyRole"
                  class="text-[10px] px-1.5 py-[1px] rounded border font-medium"
                  :style="keyBadgeStyle(col.keyRole)"
                >
                  {{ col.keyRole }}
                </span>
                <span v-else class="text-[var(--text-muted)]">—</span>
              </td>
              <td class="py-2 px-3 text-[var(--text-muted)]">{{ col.defaultValue ?? '—' }}</td>
              <td class="py-2 px-3 font-sans text-[var(--text-secondary)]">
                {{ col.comment ?? '' }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <!-- Indexes / Partitions -->
      <div
        v-else-if="tab.activeSubTab === 'indexes'"
        class="rounded-lg border overflow-hidden"
        style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
      >
        <table class="w-full text-left border-collapse text-[12px]">
          <thead
            class="border-b text-[11px] uppercase tracking-wider text-[var(--text-muted)]"
            style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          >
            <tr>
              <th class="py-2 px-3 font-medium">名称</th>
              <th class="py-2 px-3 font-medium">字段 / 表达式</th>
              <th class="py-2 px-3 font-medium">类型</th>
              <th class="py-2 px-3 font-medium">唯一</th>
              <th class="py-2 px-3 font-medium">说明</th>
            </tr>
          </thead>
          <tbody class="font-mono-code">
            <tr
              v-for="idx in schema.indexes"
              :key="idx.name"
              class="border-b last:border-b-0 hover:bg-[var(--bg-hover)]"
              style="border-color: var(--border-subtle);"
            >
              <td class="py-2 px-3 text-[var(--text-primary)] font-medium">{{ idx.name }}</td>
              <td class="py-2 px-3" style="color: var(--badge-str-fg);">{{ idx.columns }}</td>
              <td class="py-2 px-3 text-[var(--text-secondary)]">{{ idx.indexType }}</td>
              <td class="py-2 px-3 text-[var(--text-secondary)]">{{ idx.unique ? 'YES' : 'NO' }}</td>
              <td class="py-2 px-3 font-sans text-[var(--text-secondary)]">{{ idx.comment ?? '—' }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <!-- DDL -->
      <div
        v-else
        class="rounded-lg border overflow-hidden"
        style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
      >
        <div
          class="px-3.5 py-2 border-b flex items-center justify-between"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        >
          <span class="font-mono-code text-[11.5px] text-[var(--text-secondary)]">
            SHOW CREATE TABLE {{ tab.database }}.{{ tab.tableName }}
          </span>
          <button
            type="button"
            class="h-[24px] px-2.5 rounded-md border text-[11.5px] flex items-center gap-1.5 text-[var(--text-primary)] hover:border-[var(--border-strong)]"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            @click="copyDdl"
          >
            <Check v-if="copiedDdl" class="w-3.5 h-3.5 text-[#10b981]" />
            <Copy v-else class="w-3.5 h-3.5" />
            复制 DDL
          </button>
        </div>
        <pre
          class="p-4 font-mono-code text-[12.5px] leading-[1.65] overflow-x-auto select-text text-[var(--text-primary)]"
        ><span v-for="(tok, i) in ddlTokens" :key="i" :class="tok.cls">{{ tok.text }}</span></pre>
      </div>
    </div>

    <div
      v-else-if="workspace.schemaError"
      class="flex-1 flex flex-col items-center justify-center gap-2.5 p-6 text-center"
    >
      <div class="text-[13px] font-medium text-[var(--env-prod)]">表结构加载失败</div>
      <div class="text-[12px] font-mono-code text-[var(--text-muted)] max-w-[520px] break-all">
        {{ workspace.schemaError }}
      </div>
      <button
        type="button"
        class="h-[28px] px-3 rounded-md border text-[12px] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="workspace.loadTableSchemaForTab(tab, true)"
      >
        重试
      </button>
    </div>

    <div v-else class="flex-1 flex items-center justify-center text-[var(--text-muted)] text-[12.5px]">
      正在加载表结构...
    </div>
  </div>
</template>
