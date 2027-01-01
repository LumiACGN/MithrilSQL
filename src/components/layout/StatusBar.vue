<script setup lang="ts">
import { computed } from 'vue';
import { Activity, Loader2, Lock } from 'lucide-vue-next';
import { ENV_META, formatConnectionEndpoint, getConnectionAccent } from '@/types/connection';
import { formatBytes, formatCompactCount } from '@/types/query';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const ui = useUiStore();
const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();

const activeConn = computed(() => {
  const tab = workspace.activeTab;
  return tab ? connStore.getById(tab.connectionId) : undefined;
});

const chStats = computed(() => {
  const res = workspace.activeResult;
  if (!res || res.stats.rowsRead === null) return null;
  const parts = [`Scan ${formatCompactCount(res.stats.rowsRead)} rows`];
  if (res.stats.bytesRead !== null) parts.push(formatBytes(res.stats.bytesRead));
  return parts.join(' · ');
});

const manaPct = computed(() =>
  Math.min(100, Math.max(8, Math.round((ui.processRamMb / 120) * 100))),
);

const manaLevel = computed(() => {
  const ram = ui.processRamMb;
  if (ram <= 75) return { label: 'LOW MANA', color: '#10b981' };
  if (ram <= 120) return { label: 'STABLE', color: 'var(--env-bi)' };
  return { label: 'HIGH', color: 'var(--env-prod)' };
});
</script>

<template>
  <footer
    class="h-[24px] shrink-0 px-3 border-t flex items-center justify-between text-[11px] select-none"
    style="background-color: var(--bg-surface); border-color: var(--border-subtle); color: var(--text-secondary);"
  >
    <!-- Left: Active connection context -->
    <div class="flex items-center gap-2.5 min-w-0 truncate">
      <template v-if="activeConn">
        <span class="flex items-center gap-1.5 shrink-0">
          <span
            class="w-[7px] h-[7px] rounded-full"
            :style="{ backgroundColor: getConnectionAccent(activeConn.env, activeConn.color) }"
          ></span>
          <span class="font-mono-code text-[var(--text-primary)] truncate max-w-[260px]" :title="formatConnectionEndpoint(activeConn)">
            {{ formatConnectionEndpoint(activeConn) }}
          </span>
        </span>

        <span
          class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[0.5px] rounded"
          :style="{
            color: ENV_META[activeConn.env].colorVar,
            backgroundColor: ENV_META[activeConn.env].softVar,
          }"
        >
          {{ ENV_META[activeConn.env].label }}
        </span>

        <span
          v-if="activeConn.readOnlyGuard"
          class="inline-flex items-center gap-0.5 px-1.5 py-[0.5px] rounded text-[9.5px] font-mono-code font-semibold"
          style="color: var(--env-bi); background-color: var(--env-bi-soft);"
          title="连接已开启只读保护"
        >
          <Lock class="w-2.5 h-2.5" />
          RO
        </span>

        <span
          v-if="activeConn.ssh?.enabled"
          class="hidden sm:inline-flex items-center gap-1 px-1.5 py-[0.5px] rounded text-[9.5px] font-mono-code text-[#a78bfa] bg-[#a78bfa]/12"
        >
          <Lock class="w-2.5 h-2.5" />
          SSH Tunnel
        </span>

        <span class="hidden md:inline font-mono-code text-[var(--text-muted)]">
          {{
            activeConn.engine === 'clickhouse'
              ? 'ClickHouse HTTP 8123'
              : activeConn.engine === 'duckdb'
                ? (activeConn.readOnlyGuard ? 'DuckDB Embedded (RO)' : 'DuckDB Embedded')
                : 'MySQL 8.0'
          }}
        </span>
      </template>
      <span v-else class="text-[var(--text-muted)]">无活动连接</span>
    </div>

    <!-- Right: Status microcopy, Memory, Exec time, Cursor -->
    <div class="flex items-center gap-3 font-mono-code shrink-0">
      <span
        v-if="workspace.activeQueryTab?.isRunning"
        class="inline-flex items-center gap-1.5"
        style="color: var(--accent);"
      >
        <Loader2 class="w-3 h-3 animate-spin" />
        <span>{{ ui.decorEnabled && ui.theme !== 'dark' ? '✦ Casting Query...' : 'Executing...' }}</span>
      </span>
      <span
        v-else-if="ui.decorEnabled && ui.theme !== 'dark'"
        class="hidden md:inline text-[10.5px]"
        style="color: var(--accent-secondary);"
      >
        ✦ Ready
      </span>

      <span
        v-if="chStats"
        class="hidden lg:inline text-[var(--text-muted)]"
      >
        {{ chStats }}
      </span>

      <!-- Micro Mana / Memory Capsule (Mithril / Light rich mode) -->
      <span
        v-if="ui.decorEnabled && ui.theme !== 'dark'"
        class="inline-flex items-center gap-1.5 h-[17px] px-2 rounded-full border text-[10px]"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        title="后端常驻内存占用（目标 < 120 MB）"
      >
        <span
          class="w-[5px] h-[5px] rounded-full shrink-0"
          :style="{ backgroundColor: manaLevel.color }"
        ></span>
        <span
          class="w-[22px] h-[3.5px] rounded-full overflow-hidden shrink-0"
          style="background-color: var(--border-subtle);"
        >
          <span
            class="block h-full rounded-full"
            :style="{ width: `${manaPct}%`, backgroundColor: manaLevel.color }"
          ></span>
        </span>
        <span :style="{ color: manaLevel.color }">
          ✦ {{ ui.processRamMb.toFixed(0) }} MB · {{ manaLevel.label }}
        </span>
      </span>

      <span
        v-else
        class="flex items-center gap-1 text-[#10b981]"
        title="后端常驻内存占用（目标 < 120 MB）"
      >
        <Activity class="w-3 h-3" :stroke-width="2" />
        <span>RAM {{ ui.processRamMb.toFixed(0) }} MB</span>
      </span>

      <span
        v-if="workspace.activeQueryTab?.execTimeMs !== null && workspace.activeQueryTab?.execTimeMs !== undefined"
        class="text-[var(--text-secondary)]"
      >
        {{ workspace.activeQueryTab.execTimeMs }} ms
      </span>

      <span
        v-if="workspace.activeQueryTab"
        class="hidden sm:inline text-[var(--text-muted)]"
      >
        Ln {{ workspace.activeQueryTab.cursorLine }}, Col {{ workspace.activeQueryTab.cursorCol }}
      </span>

      <span class="hidden md:inline text-[var(--text-muted)]">UTF-8</span>
    </div>
  </footer>
</template>
