<script setup lang="ts">
import { computed } from 'vue';
import {
  ArrowUpRight,
  Command,
  Database,
  FolderOpen,
  Plus,
  Zap,
} from 'lucide-vue-next';
import { ENV_META, getConnectionAccent } from '@/types/connection';
import { useConnectionsStore } from '@/stores/connections';
import { useScriptsStore } from '@/stores/scripts';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const ui = useUiStore();
const connStore = useConnectionsStore();
const scriptsStore = useScriptsStore();
const workspace = useWorkspaceStore();

// Auto-discover optional local mascot illustration (zero build error when absent)
const mascotModules = import.meta.glob('@/assets/mascot.{png,webp,jpg,jpeg}', {
  eager: true,
  import: 'default',
}) as Record<string, string>;
const bundledMascotUrl = Object.values(mascotModules)[0] ?? null;

const mascotSrc = computed(() => ui.mascotAvatarUrl || bundledMascotUrl);
const showTacticalHud = computed(() => ui.decorEnabled && ui.theme !== 'dark');

const recentConnections = computed(() => connStore.connections.slice(0, 4));

const KEY_HINTS = [
  { key: 'Ctrl+K', label: '命令面板' },
  { key: 'Ctrl+T', label: '新建查询' },
  { key: 'Ctrl+Enter', label: '执行语句块' },
  { key: 'Ctrl+B', label: '切换侧栏' },
  { key: 'Ctrl+H', label: '执行历史' },
] as const;

async function openLocalScriptsWorkspace() {
  if (ui.sidebarCollapsed) {
    ui.sidebarCollapsed = false;
  }
  ui.sidebarMode = 'scripts';
  if (scriptsStore.roots.length === 0) {
    await scriptsStore.mountFolder();
  } else {
    ui.addToast('已切换至本地 .sql 脚本工作区', 'info', 1400);
  }
}
</script>

<template>
  <div
    class="tactical-canvas-bg flex-1 flex flex-col items-center justify-center p-5 sm:p-8 overflow-y-auto select-none relative"
    style="background-color: var(--bg-app);"
  >
    <!-- Central Tactical Dashboard Card -->
    <section
      class="w-full max-w-[780px] relative rounded-xl border overflow-hidden"
      style="
        background-color: var(--bg-surface);
        border-color: var(--border-subtle);
        box-shadow: var(--surface-highlight);
      "
    >
      <!-- Top 1.5px Prism Hairline -->
      <span
        v-if="showTacticalHud"
        class="absolute top-0 left-0 right-0 h-[1.5px] pointer-events-none z-10"
        style="background: var(--prism-gradient);"
      ></span>

      <!-- 4x 1px L-Shaped Tactical Corner Brackets (⌜ ⌝ ⌞ ⌟) -->
      <template v-if="showTacticalHud">
        <span
          class="absolute top-2 left-2 w-3 h-3 border-t border-l pointer-events-none z-10"
          style="border-color: var(--accent);"
        ></span>
        <span
          class="absolute top-2 right-2 w-3 h-3 border-t border-r pointer-events-none z-10"
          style="border-color: var(--accent-secondary);"
        ></span>
        <span
          class="absolute bottom-2 left-2 w-3 h-3 border-b border-l pointer-events-none z-10"
          style="border-color: var(--accent-secondary);"
        ></span>
        <span
          class="absolute bottom-2 right-2 w-3 h-3 border-b border-r pointer-events-none z-10"
          style="border-color: var(--accent);"
        ></span>
      </template>

      <!-- Top HUD Telemetry Strip -->
      <div
        v-if="showTacticalHud"
        class="px-5 py-2 border-b flex items-center justify-between text-[10px] font-mono-code tracking-[0.08em] text-[var(--text-muted)]"
        style="border-color: var(--border-subtle); background-color: var(--bg-sidebar);"
      >
        <span class="flex items-center gap-1.5">
          <span style="color: var(--accent);">✦</span>
          <span>SYS.TERMINAL // MITHRIL.ENGINE</span>
        </span>
        <span>MYSQL · CLICKHOUSE</span>
      </div>

      <!-- Hero Header Row -->
      <div class="relative px-6 pt-6 pb-5 flex items-center gap-5 overflow-hidden">
        <!-- Optional Mascot Illustration Slot / Pure-SVG Mithril Star-Chart Fallback -->
        <div
          v-if="showTacticalHud"
          class="hidden sm:block pointer-events-none absolute right-0 top-0 bottom-0 w-[240px] overflow-hidden"
          aria-hidden="true"
        >
          <img
            v-if="mascotSrc"
            :src="mascotSrc"
            alt=""
            class="w-full h-full object-cover object-top opacity-85"
            style="
              mask-image: linear-gradient(to left, rgba(0, 0, 0, 0.92) 44%, transparent 100%);
              -webkit-mask-image: linear-gradient(to left, rgba(0, 0, 0, 0.92) 44%, transparent 100%);
            "
          />
          <svg
            v-else
            viewBox="0 0 240 160"
            class="w-full h-full opacity-35"
            fill="none"
          >
            <defs>
              <linearGradient id="starchart-grad" x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.7" />
                <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.6" />
              </linearGradient>
            </defs>
            <circle cx="195" cy="88" r="96" stroke="url(#starchart-grad)" stroke-width="0.75" stroke-dasharray="4 5" />
            <circle cx="195" cy="88" r="68" stroke="var(--border-strong)" stroke-width="0.6" />
            <circle cx="195" cy="88" r="42" stroke="url(#starchart-grad)" stroke-width="0.7" opacity="0.75" />
            <line x1="90" y1="88" x2="240" y2="88" stroke="var(--border-subtle)" stroke-width="0.6" />
            <line x1="195" y1="0" x2="195" y2="160" stroke="var(--border-subtle)" stroke-width="0.6" />
            <polyline
              points="116,124 148,72 195,46 226,96"
              stroke="url(#starchart-grad)"
              stroke-width="0.8"
              opacity="0.75"
            />
            <circle cx="116" cy="124" r="2" fill="var(--accent)" opacity="0.7" />
            <circle cx="148" cy="72" r="2.2" fill="var(--accent-secondary)" opacity="0.85" />
            <circle cx="195" cy="46" r="2" fill="var(--accent)" opacity="0.8" />
            <circle cx="226" cy="96" r="1.8" fill="var(--accent-secondary)" opacity="0.65" />
            <path
              d="M168 32 L170 37 L175 39 L170 41 L168 46 L166 41 L161 39 L166 37 Z"
              fill="var(--accent)"
              opacity="0.7"
            />
            <path
              d="M132 112 L133.4 115.6 L137 117 L133.4 118.4 L132 122 L130.6 118.4 L127 117 L130.6 115.6 Z"
              fill="var(--accent-secondary)"
              opacity="0.65"
            />
          </svg>
        </div>

        <!-- Mithril Star Ring x 3-Layer SQL Crystal Core Emblem -->
        <div
          v-if="showTacticalHud"
          class="relative w-[96px] h-[96px] shrink-0 flex items-center justify-center z-10"
        >
          <svg viewBox="0 0 200 200" class="w-full h-full" fill="none" aria-hidden="true">
            <defs>
              <linearGradient id="mithril-ring-grad" x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.88" />
                <stop offset="52%" stop-color="var(--text-primary)" stop-opacity="0.52" />
                <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.86" />
              </linearGradient>
              <linearGradient id="mithril-core-grad" x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.3" />
                <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.22" />
              </linearGradient>
              <radialGradient id="mithril-core-glow" cx="50%" cy="50%" r="50%">
                <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.2" />
                <stop offset="100%" stop-color="var(--accent)" stop-opacity="0" />
              </radialGradient>
            </defs>

            <!-- Soft static core halo -->
            <circle cx="100" cy="100" r="68" fill="url(#mithril-core-glow)" />

            <!-- Outer HUD ring + cardinal reticles -->
            <circle
              cx="100"
              cy="100"
              r="90"
              stroke="url(#mithril-ring-grad)"
              stroke-width="1.2"
              stroke-dasharray="10 5 2 5"
              opacity="0.82"
            />
            <circle cx="100" cy="100" r="78" stroke="var(--border-strong)" stroke-width="0.9" opacity="0.8" />
            <line x1="100" y1="2" x2="100" y2="18" stroke="var(--accent)" stroke-width="1.6" />
            <line x1="100" y1="182" x2="100" y2="198" stroke="var(--accent-secondary)" stroke-width="1.6" />
            <line x1="2" y1="100" x2="18" y2="100" stroke="var(--accent)" stroke-width="1.6" />
            <line x1="182" y1="100" x2="198" y2="100" stroke="var(--accent-secondary)" stroke-width="1.6" />

            <!-- Rotated diamond & hexagon prism frames -->
            <polygon
              points="100,24 176,100 100,176 24,100"
              stroke="url(#mithril-ring-grad)"
              stroke-width="1.1"
              opacity="0.85"
            />
            <polygon
              points="100,36 156,68 156,132 100,164 44,132 44,68"
              stroke="var(--border-strong)"
              stroke-width="0.9"
              opacity="0.7"
            />

            <!-- 3-Layer SQL Crystal Core -->
            <polygon
              points="100,58 132,76 100,94 68,76"
              fill="url(#mithril-core-grad)"
              stroke="var(--accent)"
              stroke-width="1.8"
              stroke-linejoin="round"
            />
            <polyline
              points="68,97 100,115 132,97"
              stroke="var(--text-primary)"
              stroke-width="1.5"
              stroke-linecap="round"
              stroke-linejoin="round"
              opacity="0.78"
            />
            <polyline
              points="68,116 100,134 132,116"
              stroke="var(--accent-secondary)"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
              opacity="0.92"
            />

            <!-- 4-point Star Highlights (✦) -->
            <path d="M100 38 L102.4 44.6 L109 47 L102.4 49.4 L100 56 L97.6 49.4 L91 47 L97.6 44.6 Z" fill="var(--accent)" />
            <path d="M154 50 L155.8 54.4 L160 56 L155.8 57.6 L154 62 L152.2 57.6 L148 56 L152.2 54.4 Z" fill="var(--accent-secondary)" opacity="0.88" />
            <path d="M48 136 L49.6 139.8 L53.4 141.4 L49.6 143 L48 146.8 L46.4 143 L42.6 141.4 L46.4 139.8 Z" fill="var(--accent)" opacity="0.78" />
          </svg>
        </div>

        <!-- Compact Geometric Emblem for Stealth / Dark Mode -->
        <div
          v-else
          class="w-[44px] h-[44px] rounded-xl shrink-0 flex items-center justify-center relative z-10 border"
          :style="{
            background: 'var(--emblem-gradient)',
            borderColor: 'var(--border-strong)',
          }"
        >
          <svg
            class="w-5 h-5 text-white"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linejoin="round"
          >
            <polygon points="12 2 21 12 12 22 3 12 12 2" />
            <circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none" />
          </svg>
        </div>

        <!-- Title, Microcopy & Primary CTAs -->
        <div class="relative z-10 min-w-0 flex-1 space-y-2.5">
          <div>
            <div class="flex items-center gap-2 flex-wrap">
              <h1 class="text-[20px] font-semibold tracking-[0.02em] text-[var(--text-primary)] leading-tight">
                MithrilSQL
              </h1>
              <span
                v-if="ui.decorEnabled"
                class="text-[11px] leading-none"
                style="color: var(--accent);"
              >
                ✦
              </span>
              <span
                class="text-[10px] font-mono-code px-1.5 py-[1px] rounded border text-[var(--text-muted)]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              >
                v0.1
              </span>
            </div>

            <p class="mt-1 text-[12.5px] text-[var(--text-secondary)]">
              <template v-if="ui.decorEnabled">
                Ready to Cast · 秘银轻量化 MySQL &amp; ClickHouse 战术终端
              </template>
              <template v-else>
                轻量级 MySQL &amp; ClickHouse 桌面客户端
              </template>
            </p>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              class="btn-primary hud-chamfer h-[30px] px-4 text-[12px] font-semibold flex items-center gap-1.5"
              @click="workspace.createQueryTab()"
            >
              <Plus class="w-3.5 h-3.5" :stroke-width="2.2" />
              <span>新建 SQL 查询</span>
            </button>

            <button
              type="button"
              class="btn-secondary hud-chamfer h-[30px] px-3.5 text-[12px] font-medium flex items-center gap-1.5"
              @click="ui.commandPaletteOpen = true"
            >
              <Command class="w-3.5 h-3.5 text-[var(--text-muted)]" />
              <span>命令面板</span>
              <kbd class="text-[10px] font-mono-code opacity-75">Ctrl+K</kbd>
            </button>
          </div>
        </div>
      </div>

      <!-- 3-Card High-Efficiency SQL Quick-Start Matrix -->
      <div class="px-6 pb-5 grid grid-cols-1 sm:grid-cols-3 gap-2.5">
        <!-- Card 1: MySQL -->
        <button
          type="button"
          class="group rounded-lg border p-3.5 text-left transition-colors hover:bg-[var(--bg-hover)] hover:border-[var(--accent)] flex flex-col gap-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="ui.openNewConnectionModal('mysql')"
        >
          <div class="flex items-center justify-between gap-2">
            <div
              class="w-7 h-7 rounded-md flex items-center justify-center border"
              style="background-color: var(--engine-mysql-soft); border-color: var(--border-subtle);"
            >
              <Database class="w-3.5 h-3.5" style="color: var(--engine-mysql);" :stroke-width="2" />
            </div>
            <span
              class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
              style="color: var(--engine-mysql); background-color: var(--engine-mysql-soft);"
            >
              MY · 3306
            </span>
          </div>
          <div class="min-w-0">
            <div class="text-[12.5px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
              <span class="truncate">
                <span v-if="ui.decorEnabled" class="mr-1 text-[10px]" style="color: var(--accent);">✦</span>接入 MySQL 实例
              </span>
              <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
            </div>
            <p class="mt-0.5 text-[11px] text-[var(--text-muted)] leading-snug">
              支持 5.7 / 8.x 与内置 SSH 隧道
            </p>
          </div>
        </button>

        <!-- Card 2: ClickHouse -->
        <button
          type="button"
          class="group rounded-lg border p-3.5 text-left transition-colors hover:bg-[var(--bg-hover)] hover:border-[var(--accent)] flex flex-col gap-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="ui.openNewConnectionModal('clickhouse')"
        >
          <div class="flex items-center justify-between gap-2">
            <div
              class="w-7 h-7 rounded-md flex items-center justify-center border"
              style="background-color: var(--engine-clickhouse-soft); border-color: var(--border-subtle);"
            >
              <Zap class="w-3.5 h-3.5" style="color: var(--engine-clickhouse);" :stroke-width="2" />
            </div>
            <span
              class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
              style="color: var(--engine-clickhouse); background-color: var(--engine-clickhouse-soft);"
            >
              CH · 8123
            </span>
          </div>
          <div class="min-w-0">
            <div class="text-[12.5px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
              <span class="truncate">
                <span v-if="ui.decorEnabled" class="mr-1 text-[10px]" style="color: var(--accent);">✦</span>接入 ClickHouse
              </span>
              <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
            </div>
            <p class="mt-0.5 text-[11px] text-[var(--text-muted)] leading-snug">
              HTTP 8123 高速分析引擎 · 复杂类型无损
            </p>
          </div>
        </button>

        <!-- Card 3: Local .sql Workspace -->
        <button
          type="button"
          class="group rounded-lg border p-3.5 text-left transition-colors hover:bg-[var(--bg-hover)] hover:border-[var(--accent)] flex flex-col gap-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="openLocalScriptsWorkspace"
        >
          <div class="flex items-center justify-between gap-2">
            <div
              class="w-7 h-7 rounded-md flex items-center justify-center border"
              style="background-color: var(--accent-soft); border-color: var(--border-subtle);"
            >
              <FolderOpen class="w-3.5 h-3.5" style="color: var(--accent);" :stroke-width="2" />
            </div>
            <span
              class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
              style="color: var(--accent); background-color: var(--accent-soft);"
            >
              .SQL · GIT
            </span>
          </div>
          <div class="min-w-0">
            <div class="text-[12.5px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
              <span class="truncate">
                <span v-if="ui.decorEnabled" class="mr-1 text-[10px]" style="color: var(--accent);">✦</span>打开本地 .sql 工作区
              </span>
              <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
            </div>
            <p class="mt-0.5 text-[11px] text-[var(--text-muted)] leading-snug">
              直接映射本地目录 · 天然支持 Git 同步
            </p>
          </div>
        </button>
      </div>

      <!-- Recent Connections Quick-Launch Section -->
      <div v-if="recentConnections.length > 0" class="px-6 pb-4 space-y-2">
        <div class="flex items-center justify-between text-[10.5px] font-mono-code text-[var(--text-muted)]">
          <span>最近连接</span>
          <span>{{ connStore.connections.length }} 实例</span>
        </div>
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
          <button
            v-for="conn in recentConnections"
            :key="conn.id"
            type="button"
            class="px-2.5 py-2 rounded-md border flex items-center gap-2 text-left transition-colors hover:bg-[var(--bg-hover)] hover:border-[var(--border-strong)]"
            style="background-color: var(--bg-app); border-color: var(--border-subtle);"
            @click="workspace.createQueryTab({ connectionId: conn.id })"
          >
            <span
              class="w-[6px] h-[6px] rounded-full shrink-0"
              :style="{ backgroundColor: getConnectionAccent(conn.env, conn.color) }"
            ></span>
            <span
              class="text-[9px] font-mono-code font-semibold px-1 py-[0.5px] rounded shrink-0"
              :style="
                conn.engine === 'mysql'
                  ? { color: 'var(--engine-mysql)', backgroundColor: 'var(--engine-mysql-soft)' }
                  : { color: 'var(--engine-clickhouse)', backgroundColor: 'var(--engine-clickhouse-soft)' }
              "
            >
              {{ conn.engine === 'mysql' ? 'MY' : 'CH' }}
            </span>
            <span class="text-[12px] font-medium text-[var(--text-primary)] truncate">
              {{ conn.name }}
            </span>
            <span class="ml-auto text-[10px] font-mono-code text-[var(--text-muted)] truncate max-w-[110px]">
              {{ conn.host }}:{{ conn.port }}
            </span>
            <span
              class="text-[9px] font-mono-code font-semibold px-1 py-[0.5px] rounded shrink-0"
              :style="{
                color: ENV_META[conn.env].colorVar,
                backgroundColor: ENV_META[conn.env].softVar,
              }"
            >
              {{ ENV_META[conn.env].label }}
            </span>
          </button>
        </div>
      </div>

      <!-- Keyboard Shortcut Keycap Strip -->
      <div
        class="px-6 py-3 border-t flex flex-wrap items-center justify-center gap-x-5 gap-y-1.5 text-[11px] font-mono-code text-[var(--text-muted)]"
        style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
      >
        <span
          v-for="item in KEY_HINTS"
          :key="item.key"
          class="flex items-center gap-1.5"
        >
          <kbd
            class="px-1.5 py-[1px] rounded border text-[10px]"
            style="
              background-color: var(--bg-surface);
              border-color: var(--border-subtle);
              color: var(--text-secondary);
            "
          >{{ item.key }}</kbd>
          <span>{{ item.label }}</span>
        </span>
      </div>
    </section>
  </div>
</template>
