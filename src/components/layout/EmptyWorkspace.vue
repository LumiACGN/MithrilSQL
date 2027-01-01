<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  ArrowUpRight,
  Command,
  Database,
  FolderOpen,
  History,
  Plus,
  ShieldCheck,
  Sparkles,
  TerminalSquare,
  Zap,
} from 'lucide-vue-next';
import { ENGINE_META, ENV_META, formatConnectionEndpoint, getConnectionAccent } from '@/types/connection';
import { useConnectionsStore } from '@/stores/connections';
import { useScriptsStore } from '@/stores/scripts';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

interface SqlToken {
  readonly text: string;
  readonly cls?: string;
}

interface SqlTemplate {
  readonly id: 'mysql' | 'clickhouse' | 'duckdb';
  readonly label: string;
  readonly tabTitle: string;
  readonly subtitle: string;
  readonly sql: string;
  readonly lines: readonly (readonly SqlToken[])[];
}

const SQL_TEMPLATES: Record<'mysql' | 'clickhouse' | 'duckdb', SqlTemplate> = {
  mysql: {
    id: 'mysql',
    label: 'MySQL',
    tabTitle: 'MySQL 表体积排查',
    subtitle: 'MySQL · information_schema.tables',
    sql: `-- 表体积与行数 Top 50 排查
SELECT
  table_schema AS db_name,
  table_name,
  table_rows AS est_rows,
  ROUND((data_length + index_length) / 1024 / 1024, 2) AS size_mb
FROM information_schema.tables
WHERE table_schema NOT IN ('mysql', 'sys')
ORDER BY size_mb DESC
LIMIT 50;`,
    lines: [
      [{ text: '-- 表体积与行数 Top 50 排查', cls: 'sql-comment' }],
      [{ text: 'SELECT', cls: 'sql-kw' }],
      [{ text: '  table_schema ' }, { text: 'AS', cls: 'sql-kw' }, { text: ' db_name' }, { text: ',', cls: 'sql-op' }],
      [{ text: '  table_name' }, { text: ',', cls: 'sql-op' }],
      [{ text: '  table_rows ' }, { text: 'AS', cls: 'sql-kw' }, { text: ' est_rows' }, { text: ',', cls: 'sql-op' }],
      [
        { text: '  ' },
        { text: 'ROUND', cls: 'sql-fn' },
        { text: '((data_length ' },
        { text: '+', cls: 'sql-op' },
        { text: ' index_length) ' },
        { text: '/', cls: 'sql-op' },
        { text: ' ' },
        { text: '1048576', cls: 'sql-num' },
        { text: ', ' },
        { text: '2', cls: 'sql-num' },
        { text: ') ' },
        { text: 'AS', cls: 'sql-kw' },
        { text: ' size_mb' },
      ],
      [{ text: 'FROM', cls: 'sql-kw' }, { text: ' information_schema.tables' }],
      [
        { text: 'WHERE', cls: 'sql-kw' },
        { text: ' table_schema ' },
        { text: 'NOT IN', cls: 'sql-kw' },
        { text: ' (' },
        { text: "'mysql'", cls: 'sql-str' },
        { text: ', ' },
        { text: "'sys'", cls: 'sql-str' },
        { text: ')' },
      ],
      [{ text: 'ORDER BY', cls: 'sql-kw' }, { text: ' size_mb ' }, { text: 'DESC', cls: 'sql-kw' }],
      [{ text: 'LIMIT', cls: 'sql-kw' }, { text: ' ' }, { text: '50', cls: 'sql-num' }, { text: ';', cls: 'sql-op' }],
    ],
  },
  clickhouse: {
    id: 'clickhouse',
    label: 'ClickHouse',
    tabTitle: 'CH 分区压缩率分析',
    subtitle: 'ClickHouse · system.parts',
    sql: `-- 分区压缩率与磁盘占用 Top 30
SELECT
  database,
  table,
  count() AS parts,
  formatReadableSize(sum(bytes_on_disk)) AS disk_size,
  round(sum(data_uncompressed_bytes) / nullIf(sum(bytes_on_disk), 0), 2) AS ratio
FROM system.parts
WHERE active = 1
GROUP BY database, table
ORDER BY sum(bytes_on_disk) DESC
LIMIT 30;`,
    lines: [
      [{ text: '-- 分区压缩率与磁盘占用 Top 30', cls: 'sql-comment' }],
      [{ text: 'SELECT', cls: 'sql-kw' }],
      [{ text: '  database' }, { text: ',', cls: 'sql-op' }, { text: ' table' }, { text: ',', cls: 'sql-op' }],
      [{ text: '  ' }, { text: 'count', cls: 'sql-fn' }, { text: '() ' }, { text: 'AS', cls: 'sql-kw' }, { text: ' parts' }, { text: ',', cls: 'sql-op' }],
      [
        { text: '  ' },
        { text: 'formatReadableSize', cls: 'sql-fn' },
        { text: '(' },
        { text: 'sum', cls: 'sql-fn' },
        { text: '(bytes_on_disk)) ' },
        { text: 'AS', cls: 'sql-kw' },
        { text: ' disk_size' },
        { text: ',', cls: 'sql-op' },
      ],
      [
        { text: '  ' },
        { text: 'round', cls: 'sql-fn' },
        { text: '(' },
        { text: 'sum', cls: 'sql-fn' },
        { text: '(uncompressed) ' },
        { text: '/', cls: 'sql-op' },
        { text: ' ' },
        { text: 'nullIf', cls: 'sql-fn' },
        { text: '(' },
        { text: 'sum', cls: 'sql-fn' },
        { text: '(bytes_on_disk), ' },
        { text: '0', cls: 'sql-num' },
        { text: '), ' },
        { text: '2', cls: 'sql-num' },
        { text: ') ' },
        { text: 'AS', cls: 'sql-kw' },
        { text: ' ratio' },
      ],
      [{ text: 'FROM', cls: 'sql-kw' }, { text: ' system.parts' }],
      [{ text: 'WHERE', cls: 'sql-kw' }, { text: ' active ' }, { text: '=', cls: 'sql-op' }, { text: ' ' }, { text: '1', cls: 'sql-num' }],
      [{ text: 'GROUP BY', cls: 'sql-kw' }, { text: ' database' }, { text: ',', cls: 'sql-op' }, { text: ' table' }],
      [{ text: 'ORDER BY', cls: 'sql-kw' }, { text: ' ' }, { text: 'sum', cls: 'sql-fn' }, { text: '(bytes_on_disk) ' }, { text: 'DESC', cls: 'sql-kw' }],
      [{ text: 'LIMIT', cls: 'sql-kw' }, { text: ' ' }, { text: '30', cls: 'sql-num' }, { text: ';', cls: 'sql-op' }],
    ],
  },
  duckdb: {
    id: 'duckdb',
    label: 'DuckDB',
    tabTitle: 'DuckDB 本地分析模板',
    subtitle: 'DuckDB · read_parquet / duckdb_tables()',
    sql: `-- 直接分析本地 Parquet / CSV / JSON 文件
SELECT
  table_name,
  estimated_size AS est_rows,
  column_count
FROM duckdb_tables()
ORDER BY estimated_size DESC
LIMIT 50;`,
    lines: [
      [{ text: '-- 直接分析本地 Parquet / CSV / JSON 文件', cls: 'sql-comment' }],
      [{ text: 'SELECT', cls: 'sql-kw' }],
      [{ text: '  table_name' }, { text: ',', cls: 'sql-op' }],
      [{ text: '  estimated_size ' }, { text: 'AS', cls: 'sql-kw' }, { text: ' est_rows' }, { text: ',', cls: 'sql-op' }],
      [{ text: '  column_count' }],
      [{ text: 'FROM', cls: 'sql-kw' }, { text: ' ' }, { text: 'duckdb_tables', cls: 'sql-fn' }, { text: '()' }],
      [{ text: 'ORDER BY', cls: 'sql-kw' }, { text: ' estimated_size ' }, { text: 'DESC', cls: 'sql-kw' }],
      [{ text: 'LIMIT', cls: 'sql-kw' }, { text: ' ' }, { text: '50', cls: 'sql-num' }, { text: ';', cls: 'sql-op' }],
    ],
  },
};

const KEY_HINTS = [
  { key: 'Ctrl+K', label: '命令面板' },
  { key: 'Ctrl+T', label: '新建查询' },
  { key: 'Ctrl+Enter', label: '执行语句块' },
  { key: 'Ctrl+Space', label: 'Schema 补全' },
  { key: 'Ctrl+B', label: '切换侧栏' },
  { key: 'Ctrl+H', label: '执行历史' },
] as const;

const ui = useUiStore();
const connStore = useConnectionsStore();
const scriptsStore = useScriptsStore();
const workspace = useWorkspaceStore();

const appVersion = __APP_VERSION__;
const activeTemplate = ref<'mysql' | 'clickhouse' | 'duckdb'>('mysql');
const currentTemplate = computed(() => SQL_TEMPLATES[activeTemplate.value]);

const showTacticalHud = computed(() => ui.decorEnabled && ui.theme !== 'dark');
const recentConnections = computed(() => connStore.connections.slice(0, 4));
const manaPct = computed(() => Math.min(100, Math.max(8, Math.round((ui.processRamMb / 120) * 100))));

function loadTemplateIntoTab() {
  const tpl = currentTemplate.value;
  const matched =
    connStore.connections.find((c) => c.engine === tpl.id) ?? connStore.connections[0];
  workspace.createQueryTab({
    connectionId: matched?.id,
    title: tpl.tabTitle,
    sql: tpl.sql,
  });
}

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
    class="tactical-canvas-bg flex-1 flex flex-col items-center justify-center p-5 sm:p-8 lg:p-10 overflow-y-auto select-none relative"
    style="background-color: var(--bg-app);"
  >
    <!-- Viewport-Level Tactical HUD Backdrop (Direction A — Pure CSS + Static Inline SVG) -->
    <template v-if="showTacticalHud">
      <!-- Top-Left Viewport Coordinate Bracket -->
      <div class="hidden md:flex items-center gap-2 absolute top-3.5 left-5 pointer-events-none font-mono-code text-[10px] tracking-[0.08em] text-[var(--text-muted)] opacity-75">
        <span class="w-2.5 h-2.5 border-t border-l inline-block" style="border-color: var(--accent);"></span>
        <span><span style="color: var(--accent);">✦</span> SYS.01 // MITHRIL_SQL_TERMINAL</span>
      </div>

      <!-- Top-Right Viewport Coordinate Bracket -->
      <div class="hidden md:flex items-center gap-2 absolute top-3.5 right-5 pointer-events-none font-mono-code text-[10px] tracking-[0.08em] text-[var(--text-muted)] opacity-75">
        <span>ENGINES: MYSQL · CLICKHOUSE · DUCKDB</span>
        <span class="w-2.5 h-2.5 border-t border-r inline-block" style="border-color: var(--accent-secondary);"></span>
      </div>

      <!-- Bottom-Left Viewport Coordinate Bracket -->
      <div class="hidden md:flex items-center gap-2 absolute bottom-3.5 left-5 pointer-events-none font-mono-code text-[10px] tracking-[0.08em] text-[var(--text-muted)] opacity-70">
        <span class="w-2.5 h-2.5 border-b border-l inline-block" style="border-color: var(--accent-secondary);"></span>
        <span>ZERO_JVM // RUST_CORE</span>
      </div>

      <!-- Bottom-Right Viewport Coordinate Bracket -->
      <div class="hidden md:flex items-center gap-2 absolute bottom-3.5 right-5 pointer-events-none font-mono-code text-[10px] tracking-[0.08em] text-[var(--text-muted)] opacity-70">
        <span>3306 · 8123 · .DUCKDB</span>
        <span class="w-2.5 h-2.5 border-b border-r inline-block" style="border-color: var(--accent);"></span>
      </div>

      <!-- Giant Architectural Watermark -->
      <div
        class="hidden xl:block absolute left-6 bottom-8 font-mono-code font-bold text-[76px] leading-none tracking-[0.16em] italic pointer-events-none select-none"
        style="color: var(--watermark-fg);"
        aria-hidden="true"
      >
        MITHRIL
      </div>

      <!-- Large-Scale Pure-SVG Mithril Astral Astrolabe × Hex Crystal Blueprint (460px) -->
      <svg
        viewBox="0 0 460 460"
        class="hidden lg:block absolute right-[-44px] bottom-[-44px] w-[460px] h-[460px] opacity-40 pointer-events-none"
        fill="none"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="astrolabe-grad" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.72" />
            <stop offset="50%" stop-color="var(--text-primary)" stop-opacity="0.3" />
            <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.68" />
          </linearGradient>
        </defs>

        <!-- Outer Orbital Rings -->
        <circle cx="240" cy="240" r="210" stroke="url(#astrolabe-grad)" stroke-width="0.9" stroke-dasharray="10 6 2 6" />
        <circle cx="240" cy="240" r="184" stroke="var(--border-strong)" stroke-width="0.7" opacity="0.65" />
        <circle cx="240" cy="240" r="142" stroke="url(#astrolabe-grad)" stroke-width="0.8" opacity="0.75" />
        <circle cx="240" cy="240" r="96" stroke="var(--border-subtle)" stroke-width="0.8" stroke-dasharray="3 4" />

        <!-- Tilted Ecliptic Ellipses -->
        <ellipse
          cx="240"
          cy="240"
          rx="202"
          ry="74"
          transform="rotate(-24 240 240)"
          stroke="url(#astrolabe-grad)"
          stroke-width="0.75"
          opacity="0.55"
        />
        <ellipse
          cx="240"
          cy="240"
          rx="168"
          ry="52"
          transform="rotate(36 240 240)"
          stroke="var(--accent-secondary)"
          stroke-width="0.65"
          stroke-dasharray="5 6"
          opacity="0.5"
        />

        <!-- Cardinal Axis & Scale Ticks -->
        <line x1="16" y1="240" x2="454" y2="240" stroke="var(--border-subtle)" stroke-width="0.65" />
        <line x1="240" y1="16" x2="240" y2="454" stroke="var(--border-subtle)" stroke-width="0.65" />
        <line x1="240" y1="26" x2="240" y2="48" stroke="var(--accent)" stroke-width="1.2" opacity="0.8" />
        <line x1="26" y1="240" x2="48" y2="240" stroke="var(--accent-secondary)" stroke-width="1.2" opacity="0.8" />

        <!-- Hexagonal SQL Crystal Lattice -->
        <polygon points="240,126 339,183 339,297 240,354 141,297 141,183" stroke="url(#astrolabe-grad)" stroke-width="0.95" opacity="0.7" />
        <polygon points="240,148 332,240 240,332 148,240" stroke="var(--border-strong)" stroke-width="0.75" opacity="0.6" />
        <polygon points="240,186 286,213 240,240 194,213" stroke="var(--accent)" stroke-width="1" opacity="0.6" />
        <polyline points="194,238 240,265 286,238" stroke="var(--text-primary)" stroke-width="0.8" opacity="0.45" />
        <polyline points="194,262 240,289 286,262" stroke="var(--accent-secondary)" stroke-width="0.9" opacity="0.65" />

        <!-- 4-Point Star Anchors (✦) -->
        <path d="M126 116 L128.4 123.6 L136 126 L128.4 128.4 L126 136 L123.6 128.4 L116 126 L123.6 123.6 Z" fill="var(--accent)" opacity="0.85" />
        <path d="M352 104 L353.8 109.2 L359 111 L353.8 112.8 L352 118 L350.2 112.8 L345 111 L350.2 109.2 Z" fill="var(--accent-secondary)" opacity="0.8" />
        <path d="M158 342 L159.5 346.5 L164 348 L159.5 349.5 L158 354 L156.5 349.5 L152 348 L156.5 346.5 Z" fill="var(--accent)" opacity="0.65" />
        <circle cx="96" cy="212" r="2.2" fill="var(--accent-secondary)" opacity="0.7" />
        <circle cx="384" cy="186" r="2" fill="var(--accent)" opacity="0.7" />
      </svg>
    </template>

    <!-- Full-Canvas Asymmetric 2-Column Tactical Bento Grid -->
    <div class="w-full max-w-[1080px] relative z-10 grid grid-cols-1 lg:grid-cols-12 gap-4 items-stretch">
      <!-- ==================== LEFT COLUMN (7/12) ==================== -->
      <div class="lg:col-span-7 flex flex-col gap-3.5 min-w-0">
        <!-- A. Hero Command Card (Prism 1px Metallic Border) -->
        <section class="mithril-prism-card rounded-xl p-5 sm:p-6 relative overflow-hidden">
          <span
            v-if="showTacticalHud"
            class="absolute top-0 left-0 right-0 h-[2px] pointer-events-none"
            style="background: var(--prism-gradient);"
          ></span>

          <div class="flex items-start sm:items-center gap-4 sm:gap-5">
            <!-- Pure-SVG Mithril Star Ring × 3-Layer SQL Crystal Core -->
            <div
              v-if="showTacticalHud"
              class="w-[76px] h-[76px] shrink-0 flex items-center justify-center"
            >
              <svg viewBox="0 0 200 200" class="w-full h-full" fill="none" aria-hidden="true">
                <defs>
                  <linearGradient id="hero-ring-grad" x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.92" />
                    <stop offset="50%" stop-color="var(--text-primary)" stop-opacity="0.56" />
                    <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.9" />
                  </linearGradient>
                  <linearGradient id="hero-core-grad" x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.34" />
                    <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.24" />
                  </linearGradient>
                </defs>
                <circle cx="100" cy="100" r="90" stroke="url(#hero-ring-grad)" stroke-width="1.4" stroke-dasharray="12 5 2 5" />
                <circle cx="100" cy="100" r="76" stroke="var(--border-strong)" stroke-width="1" />
                <line x1="100" y1="2" x2="100" y2="20" stroke="var(--accent)" stroke-width="2" />
                <line x1="100" y1="180" x2="100" y2="198" stroke="var(--accent-secondary)" stroke-width="2" />
                <line x1="2" y1="100" x2="20" y2="100" stroke="var(--accent)" stroke-width="2" />
                <line x1="180" y1="100" x2="198" y2="100" stroke="var(--accent-secondary)" stroke-width="2" />
                <polygon points="100,24 176,100 100,176 24,100" stroke="url(#hero-ring-grad)" stroke-width="1.2" opacity="0.88" />
                <polygon points="100,56 134,75 100,94 66,75" fill="url(#hero-core-grad)" stroke="var(--accent)" stroke-width="2.2" stroke-linejoin="round" />
                <polyline points="66,98 100,117 134,98" stroke="var(--text-primary)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" opacity="0.82" />
                <polyline points="66,118 100,137 134,118" stroke="var(--accent-secondary)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
                <path d="M100 34 L102.6 41.4 L110 44 L102.6 46.6 L100 54 L97.4 46.6 L90 44 L97.4 41.4 Z" fill="var(--accent)" />
              </svg>
            </div>

            <!-- Minimal Emblem for Dark / Stealth Mode -->
            <div
              v-else
              class="w-[48px] h-[48px] rounded-xl shrink-0 flex items-center justify-center border"
              :style="{
                background: 'var(--emblem-gradient)',
                borderColor: 'var(--border-strong)',
              }"
            >
              <svg
                class="w-6 h-6 text-white"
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

            <div class="min-w-0 flex-1 space-y-2.5">
              <div class="space-y-1.5">
                <!-- Skewed Tactical Unit Tag -->
                <div v-if="showTacticalHud">
                  <span
                    class="hud-slant-tag px-2.5 py-[2px] rounded-[2px] font-mono-code text-[9.5px] font-semibold tracking-[0.08em] border"
                    style="
                      background-color: var(--accent-soft);
                      border-color: var(--border-strong);
                      color: var(--accent);
                    "
                  >
                    <span>✦ UNIT.01 // TRI-ENGINE SQL CONSOLE</span>
                  </span>
                </div>

                <div class="flex items-baseline gap-2.5 flex-wrap">
                  <h1 class="text-[26px] sm:text-[28px] font-semibold tracking-[0.015em] text-[var(--text-primary)] leading-none">
                    MithrilSQL
                  </h1>
                  <span v-if="showTacticalHud" class="text-[12px] leading-none" style="color: var(--accent-secondary);">✦</span>
                  <span
                    class="text-[10.5px] font-mono-code px-1.5 py-[1px] rounded border text-[var(--text-muted)]"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  >
                    v{{ appVersion }}
                  </span>
                </div>

                <p class="text-[12.5px] text-[var(--text-secondary)]">
                  <template v-if="showTacticalHud">
                    Ready to Cast · 秘银星穹三引擎 SQL 战术终端
                  </template>
                  <template v-else>
                    轻量级 MySQL / ClickHouse / DuckDB 桌面端 SQL 工作台
                  </template>
                </p>
              </div>

              <!-- Primary Action Row -->
              <div class="flex flex-wrap items-center gap-2 pt-0.5">
                <button
                  type="button"
                  class="btn-primary hud-chamfer h-[34px] px-4 text-[12.5px] font-semibold flex items-center gap-1.5"
                  @click="workspace.createQueryTab()"
                >
                  <Plus class="w-4 h-4" :stroke-width="2.2" />
                  <span>新建 SQL 查询</span>
                </button>

                <button
                  type="button"
                  class="btn-secondary hud-chamfer h-[34px] px-3.5 text-[12.5px] font-medium flex items-center gap-1.5"
                  @click="ui.commandPaletteOpen = true"
                >
                  <Command class="w-3.5 h-3.5 text-[var(--text-muted)]" />
                  <span>命令面板</span>
                  <kbd class="text-[10px] font-mono-code opacity-75">Ctrl+K</kbd>
                </button>

                <button
                  type="button"
                  class="btn-secondary hud-chamfer h-[34px] px-3 text-[12px] font-medium flex items-center gap-1.5"
                  @click="ui.historyModalOpen = true"
                >
                  <History class="w-3.5 h-3.5 text-[var(--text-muted)]" />
                  <span>执行历史</span>
                  <kbd class="hidden sm:inline text-[10px] font-mono-code opacity-75">Ctrl+H</kbd>
                </button>
              </div>
            </div>
          </div>
        </section>

        <!-- B. 2x2 Numbered SQL Quick-Start Matrix -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <!-- 01 MySQL -->
          <button
            type="button"
            class="group relative rounded-xl border p-4 text-left transition-colors hover:border-[var(--accent)] hover:bg-[var(--bg-elevated)] flex flex-col gap-3 overflow-hidden"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            @click="ui.openNewConnectionModal('mysql')"
          >
            <span
              class="absolute top-0 left-0 right-0 h-[1.5px] opacity-60 group-hover:opacity-100 transition-opacity"
              style="background-color: var(--engine-mysql);"
            ></span>
            <div class="flex items-center justify-between gap-2">
              <span class="font-mono-code text-[9.5px] tracking-[0.08em] text-[var(--text-muted)]">
                01 // MYSQL
              </span>
              <span
                class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
                style="color: var(--engine-mysql); background-color: var(--engine-mysql-soft);"
              >
                MY · 3306
              </span>
            </div>
            <div class="space-y-1.5">
              <div
                class="w-8 h-8 rounded-lg flex items-center justify-center border"
                style="background-color: var(--engine-mysql-soft); border-color: var(--border-subtle);"
              >
                <Database class="w-4 h-4" style="color: var(--engine-mysql);" :stroke-width="2" />
              </div>
              <div class="text-[13px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
                <span class="truncate">接入 MySQL 实例</span>
                <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
              </div>
              <p class="text-[11px] text-[var(--text-muted)] leading-snug">
                5.7 / 8.x · 内置 SSH 隧道
              </p>
            </div>
          </button>

          <!-- 02 ClickHouse -->
          <button
            type="button"
            class="group relative rounded-xl border p-4 text-left transition-colors hover:border-[var(--accent)] hover:bg-[var(--bg-elevated)] flex flex-col gap-3 overflow-hidden"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            @click="ui.openNewConnectionModal('clickhouse')"
          >
            <span
              class="absolute top-0 left-0 right-0 h-[1.5px] opacity-60 group-hover:opacity-100 transition-opacity"
              style="background-color: var(--engine-clickhouse);"
            ></span>
            <div class="flex items-center justify-between gap-2">
              <span class="font-mono-code text-[9.5px] tracking-[0.08em] text-[var(--text-muted)]">
                02 // CLICKHOUSE
              </span>
              <span
                class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
                style="color: var(--engine-clickhouse); background-color: var(--engine-clickhouse-soft);"
              >
                CH · 8123
              </span>
            </div>
            <div class="space-y-1.5">
              <div
                class="w-8 h-8 rounded-lg flex items-center justify-center border"
                style="background-color: var(--engine-clickhouse-soft); border-color: var(--border-subtle);"
              >
                <Zap class="w-4 h-4" style="color: var(--engine-clickhouse);" :stroke-width="2" />
              </div>
              <div class="text-[13px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
                <span class="truncate">接入 ClickHouse</span>
                <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
              </div>
              <p class="text-[11px] text-[var(--text-muted)] leading-snug">
                HTTP 8123 · 复杂类型无损
              </p>
            </div>
          </button>

          <!-- 03 DuckDB -->
          <button
            type="button"
            class="group relative rounded-xl border p-4 text-left transition-colors hover:border-[var(--accent)] hover:bg-[var(--bg-elevated)] flex flex-col gap-3 overflow-hidden"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            @click="ui.openNewConnectionModal('duckdb')"
          >
            <span
              class="absolute top-0 left-0 right-0 h-[1.5px] opacity-60 group-hover:opacity-100 transition-opacity"
              style="background-color: var(--engine-duckdb);"
            ></span>
            <div class="flex items-center justify-between gap-2">
              <span class="font-mono-code text-[9.5px] tracking-[0.08em] text-[var(--text-muted)]">
                03 // DUCKDB
              </span>
              <span
                class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
                style="color: var(--engine-duckdb); background-color: var(--engine-duckdb-soft);"
              >
                DK · LOCAL
              </span>
            </div>
            <div class="space-y-1.5">
              <div
                class="w-8 h-8 rounded-lg flex items-center justify-center border"
                style="background-color: var(--engine-duckdb-soft); border-color: var(--border-subtle);"
              >
                <TerminalSquare class="w-4 h-4" style="color: var(--engine-duckdb);" :stroke-width="2" />
              </div>
              <div class="text-[13px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
                <span class="truncate">接入 DuckDB</span>
                <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
              </div>
              <p class="text-[11px] text-[var(--text-muted)] leading-snug">
                嵌入式 / :memory: · 直查 Parquet / JSON
              </p>
            </div>
          </button>

          <!-- 04 Local .sql Workspace -->
          <button
            type="button"
            class="group relative rounded-xl border p-4 text-left transition-colors hover:border-[var(--accent)] hover:bg-[var(--bg-elevated)] flex flex-col gap-3 overflow-hidden"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
            @click="openLocalScriptsWorkspace"
          >
            <span
              class="absolute top-0 left-0 right-0 h-[1.5px] opacity-60 group-hover:opacity-100 transition-opacity"
              style="background-color: var(--accent);"
            ></span>
            <div class="flex items-center justify-between gap-2">
              <span class="font-mono-code text-[9.5px] tracking-[0.08em] text-[var(--text-muted)]">
                04 // GIT.SQL
              </span>
              <span
                class="text-[9.5px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
                style="color: var(--accent); background-color: var(--accent-soft);"
              >
                .SQL · GIT
              </span>
            </div>
            <div class="space-y-1.5">
              <div
                class="w-8 h-8 rounded-lg flex items-center justify-center border"
                style="background-color: var(--accent-soft); border-color: var(--border-subtle);"
              >
                <FolderOpen class="w-4 h-4" style="color: var(--accent);" :stroke-width="2" />
              </div>
              <div class="text-[13px] font-medium text-[var(--text-primary)] flex items-center justify-between gap-1">
                <span class="truncate">本地 .sql 工作区</span>
                <ArrowUpRight class="w-3.5 h-3.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 transition-opacity shrink-0" />
              </div>
              <p class="text-[11px] text-[var(--text-muted)] leading-snug">
                真实目录映射 · Git 同步
              </p>
            </div>
          </button>
        </div>

        <!-- C. Recent Connections OR Engineering Safety Guarantees -->
        <section
          class="rounded-xl border px-4 py-3 mt-auto"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        >
          <template v-if="recentConnections.length > 0">
            <div class="flex items-center justify-between text-[10.5px] font-mono-code text-[var(--text-muted)] mb-2">
              <span>最近连接</span>
              <span>{{ connStore.connections.length }} 实例</span>
            </div>
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
              <button
                v-for="conn in recentConnections"
                :key="conn.id"
                type="button"
                class="px-2.5 py-2 rounded-lg border flex items-center gap-2 text-left transition-colors hover:bg-[var(--bg-hover)] hover:border-[var(--border-strong)]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                @click="workspace.createQueryTab({ connectionId: conn.id })"
              >
                <span
                  class="w-[6px] h-[6px] rounded-full shrink-0"
                  :style="{ backgroundColor: getConnectionAccent(conn.env, conn.color) }"
                ></span>
                <span
                  class="text-[9px] font-mono-code font-semibold px-1 py-[0.5px] rounded shrink-0"
                  :style="{
                    color: ENGINE_META[conn.engine].colorVar,
                    backgroundColor: ENGINE_META[conn.engine].softVar,
                  }"
                >
                  {{ ENGINE_META[conn.engine].short }}
                </span>
                <span class="text-[12px] font-medium text-[var(--text-primary)] truncate">
                  {{ conn.name }}
                </span>
                <span class="ml-auto text-[10px] font-mono-code text-[var(--text-muted)] truncate max-w-[100px]">
                  {{ formatConnectionEndpoint(conn) }}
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
          </template>

          <div v-else class="grid grid-cols-1 sm:grid-cols-3 gap-2.5 text-[11.5px] text-[var(--text-secondary)]">
            <div class="flex items-center gap-2">
              <ShieldCheck class="w-4 h-4 shrink-0" style="color: var(--badge-str-fg);" />
              <span class="truncate">OS 密钥链加密存储</span>
            </div>
            <div class="flex items-center gap-2">
              <Sparkles class="w-4 h-4 shrink-0" style="color: var(--accent);" />
              <span class="truncate">默认 LIMIT 200 防爆保护</span>
            </div>
            <div class="flex items-center gap-2">
              <TerminalSquare class="w-4 h-4 shrink-0" style="color: var(--badge-json-fg);" />
              <span class="truncate">Esc 中断流 + KILL QUERY</span>
            </div>
          </div>
        </section>
      </div>

      <!-- ==================== RIGHT COLUMN (5/12) ==================== -->
      <div class="lg:col-span-5 flex flex-col gap-3.5 min-w-0">
        <!-- A. SQL Star-Crystal Template Card (Zero CodeMirror Instance Overhead) -->
        <section class="mithril-prism-card rounded-xl overflow-hidden flex flex-col flex-1 min-h-[250px]">
          <div
            class="px-3.5 py-2 border-b flex items-center justify-between gap-2 shrink-0"
            style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
          >
            <span class="text-[11.5px] font-medium text-[var(--text-primary)] flex items-center gap-1.5 truncate">
              <span v-if="showTacticalHud" style="color: var(--accent);">✦</span>
              <span>{{ showTacticalHud ? 'SQL 速启模板' : 'SQL 快捷模板' }}</span>
            </span>

            <div
              class="flex p-[2px] rounded-md border text-[10.5px] font-mono-code shrink-0"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <button
                type="button"
                class="px-2 py-[1.5px] rounded-[4px] transition-colors"
                :class="activeTemplate === 'mysql' ? 'font-semibold text-[var(--text-primary)]' : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'"
                :style="activeTemplate === 'mysql' ? { backgroundColor: 'var(--bg-surface)', color: 'var(--engine-mysql)' } : {}"
                @click="activeTemplate = 'mysql'"
              >
                MySQL
              </button>
              <button
                type="button"
                class="px-2 py-[1.5px] rounded-[4px] transition-colors"
                :class="activeTemplate === 'clickhouse' ? 'font-semibold text-[var(--text-primary)]' : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'"
                :style="activeTemplate === 'clickhouse' ? { backgroundColor: 'var(--bg-surface)', color: 'var(--engine-clickhouse)' } : {}"
                @click="activeTemplate = 'clickhouse'"
              >
                ClickHouse
              </button>
              <button
                type="button"
                class="px-2 py-[1.5px] rounded-[4px] transition-colors"
                :class="activeTemplate === 'duckdb' ? 'font-semibold text-[var(--text-primary)]' : 'text-[var(--text-muted)] hover:text-[var(--text-secondary)]'"
                :style="activeTemplate === 'duckdb' ? { backgroundColor: 'var(--bg-surface)', color: 'var(--engine-duckdb)' } : {}"
                @click="activeTemplate = 'duckdb'"
              >
                DuckDB
              </button>
            </div>
          </div>

          <!-- Static Syntax-Highlighted SQL Preview with CM6-Style Left Indicator -->
          <div
            class="flex-1 p-3.5 font-mono-code text-[11px] leading-[1.68] overflow-x-auto select-text relative"
            style="background-color: var(--editor-bg);"
          >
            <div class="space-y-[1px]">
              <div
                v-for="(tokens, idx) in currentTemplate.lines"
                :key="idx"
                class="flex items-start gap-2.5 whitespace-pre"
              >
                <span
                  class="w-[18px] text-right text-[10px] text-[var(--text-muted)] select-none shrink-0 leading-[1.85]"
                >{{ String(idx + 1).padStart(2, '0') }}</span>
                <span
                  class="w-[2px] self-stretch shrink-0 rounded-full"
                  :style="{
                    background:
                      showTacticalHud
                        ? 'linear-gradient(180deg, var(--accent) 0%, var(--accent-secondary) 100%)'
                        : 'var(--editor-stmt-bar)',
                    opacity: idx === 0 ? 0.35 : 0.85,
                  }"
                ></span>
                <span>
                  <span
                    v-for="(tok, ti) in tokens"
                    :key="ti"
                    :class="tok.cls"
                  >{{ tok.text }}</span>
                </span>
              </div>
            </div>
          </div>

          <div
            class="px-3.5 py-2 border-t flex items-center justify-between gap-2 shrink-0"
            style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
          >
            <span class="font-mono-code text-[10px] text-[var(--text-muted)] truncate">
              {{ currentTemplate.subtitle }}
            </span>
            <button
              type="button"
              class="h-[24px] px-2.5 rounded-md border text-[11px] font-medium flex items-center gap-1 transition-colors hover:border-[var(--accent)] hover:text-[var(--text-primary)] shrink-0"
              style="
                background-color: var(--bg-elevated);
                border-color: var(--border-subtle);
                color: var(--accent);
              "
              @click="loadTemplateIntoTab"
            >
              <span>载入编辑器</span>
              <ArrowUpRight class="w-3 h-3" />
            </button>
          </div>
        </section>

        <!-- B. Compact Telemetry & Shortcut Keycap Card -->
        <section
          class="rounded-xl border p-4 space-y-3"
          style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
        >
          <!-- 3-Column Live Telemetry -->
          <div class="grid grid-cols-3 gap-2 font-mono-code">
            <div
              class="px-2.5 py-2 rounded-lg border"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <div class="text-[9.5px] text-[var(--text-muted)] uppercase">RAM</div>
              <div class="mt-0.5 text-[13px] font-semibold text-[#10b981] tabular-nums">
                {{ ui.processRamMb.toFixed(0) }} MB
              </div>
              <div
                class="mt-1 w-full h-[3px] rounded-full overflow-hidden"
                style="background-color: var(--border-subtle);"
              >
                <div
                  class="h-full rounded-full"
                  :style="{ width: `${manaPct}%`, backgroundColor: '#10b981' }"
                ></div>
              </div>
            </div>

            <div
              class="px-2.5 py-2 rounded-lg border"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <div class="text-[9.5px] text-[var(--text-muted)]">连接实例</div>
              <div class="mt-0.5 text-[15px] font-semibold text-[var(--text-primary)] tabular-nums leading-tight">
                {{ connStore.connections.length }}
              </div>
              <div class="text-[9.5px] text-[var(--text-muted)] mt-0.5">MY / CH</div>
            </div>

            <div
              class="px-2.5 py-2 rounded-lg border"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <div class="text-[9.5px] text-[var(--text-muted)]">脚本目录</div>
              <div class="mt-0.5 text-[15px] font-semibold text-[var(--text-primary)] tabular-nums leading-tight">
                {{ scriptsStore.roots.length }}
              </div>
              <div class="text-[9.5px] text-[var(--text-muted)] mt-0.5">Git .sql</div>
            </div>
          </div>

          <div class="h-[1px]" style="background-color: var(--border-subtle);"></div>

          <!-- 2-Column Compact Keycap Matrix -->
          <div class="grid grid-cols-2 gap-x-3 gap-y-2 text-[11px] font-mono-code">
            <div
              v-for="item in KEY_HINTS"
              :key="item.key"
              class="flex items-center justify-between gap-2 min-w-0"
            >
              <span class="text-[var(--text-muted)] truncate">{{ item.label }}</span>
              <kbd
                class="px-1.5 py-[1px] rounded border text-[10px] shrink-0"
                style="
                  background-color: var(--bg-elevated);
                  border-color: var(--border-subtle);
                  color: var(--text-secondary);
                "
              >{{ item.key }}</kbd>
            </div>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>
