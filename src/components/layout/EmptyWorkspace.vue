<script setup lang="ts">
import { computed } from 'vue';
import { Plus } from 'lucide-vue-next';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

const ui = useUiStore();
const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();

const showMagicCircle = computed(() => ui.decorEnabled && ui.theme !== 'dark');
</script>

<template>
  <div
    class="flex-1 flex flex-col items-center justify-center p-6 select-none relative overflow-hidden"
    style="background-color: var(--bg-app);"
  >
    <!-- Pure Inline SVG Mithril Magic Circle + 3-Layer SQL Crystal Core (Zero Idle Animation) -->
    <div v-if="showMagicCircle" class="relative w-[176px] h-[176px] mb-3 flex items-center justify-center">
      <svg
        viewBox="0 0 200 200"
        class="w-full h-full"
        fill="none"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="mithril-ring-grad" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.7" />
            <stop offset="52%" stop-color="var(--text-primary)" stop-opacity="0.35" />
            <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.72" />
          </linearGradient>
          <linearGradient id="mithril-core-grad" x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.22" />
            <stop offset="100%" stop-color="var(--accent-secondary)" stop-opacity="0.16" />
          </linearGradient>
        </defs>

        <!-- Outer tactical HUD circle + cardinal ticks -->
        <circle cx="100" cy="100" r="88" stroke="url(#mithril-ring-grad)" stroke-width="0.9" stroke-dasharray="6 4 1.5 4" opacity="0.65" />
        <circle cx="100" cy="100" r="76" stroke="var(--border-strong)" stroke-width="0.75" opacity="0.7" />
        <line x1="100" y1="4" x2="100" y2="16" stroke="var(--accent)" stroke-width="1.2" opacity="0.75" />
        <line x1="100" y1="184" x2="100" y2="196" stroke="var(--accent-secondary)" stroke-width="1.2" opacity="0.75" />
        <line x1="4" y1="100" x2="16" y2="100" stroke="var(--accent)" stroke-width="1.2" opacity="0.75" />
        <line x1="184" y1="100" x2="196" y2="100" stroke="var(--accent-secondary)" stroke-width="1.2" opacity="0.75" />

        <!-- Inner rotated geometric diamond frame -->
        <polygon points="100,26 174,100 100,174 26,100" stroke="url(#mithril-ring-grad)" stroke-width="0.9" opacity="0.7" />
        <polygon points="100,38 154,69 154,131 100,162 46,131 46,69" stroke="var(--border-subtle)" stroke-width="0.85" opacity="0.85" />

        <!-- 3-Layer SQL Crystal Core (Table / Relational Disks rendered as Mithril Crystal) -->
        <polygon points="100,62 128,78 100,94 72,78" fill="url(#mithril-core-grad)" stroke="var(--accent)" stroke-width="1.2" stroke-linejoin="round" />
        <polyline points="72,96 100,112 128,96" stroke="var(--text-primary)" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round" opacity="0.65" />
        <polyline points="72,113 100,129 128,113" stroke="var(--accent-secondary)" stroke-width="1.15" stroke-linecap="round" stroke-linejoin="round" opacity="0.82" />

        <!-- Minimal 4-point star anchors (✦) -->
        <path d="M100 44 L102 49 L107 51 L102 53 L100 58 L98 53 L93 51 L98 49 Z" fill="var(--accent)" opacity="0.85" />
        <path d="M150 54 L151.4 57.6 L155 59 L151.4 60.4 L150 64 L148.6 60.4 L145 59 L148.6 57.6 Z" fill="var(--accent-secondary)" opacity="0.7" />
        <path d="M52 138 L53.2 141 L56 142.2 L53.2 143.4 L52 146.4 L50.8 143.4 L48 142.2 L50.8 141 Z" fill="var(--accent)" opacity="0.6" />
      </svg>

      <!-- Optional Local Mascot Avatar Slot (zero cost when empty) -->
      <div
        v-if="$slots.mascot || ui.mascotAvatarUrl"
        class="absolute -right-2 -bottom-1 w-14 h-14 rounded-full overflow-hidden border"
        style="border-color: var(--border-strong); background-color: var(--bg-surface);"
      >
        <slot name="mascot">
          <img
            v-if="ui.mascotAvatarUrl"
            :src="ui.mascotAvatarUrl"
            alt="Mascot"
            class="w-full h-full object-cover"
          />
        </slot>
      </div>
    </div>

    <!-- Title & Subtle Microcopy -->
    <div class="text-center space-y-1.5 mb-5">
      <div class="flex items-center justify-center gap-2">
        <span
          v-if="ui.decorEnabled"
          class="text-[11px] leading-none"
          style="color: var(--accent);"
        >
          ✦
        </span>
        <h1 class="text-[17px] font-semibold tracking-[0.02em] text-[var(--text-primary)]">
          MithrilSQL
        </h1>
        <span
          v-if="ui.decorEnabled"
          class="text-[11px] leading-none"
          style="color: var(--accent-secondary);"
        >
          ✦
        </span>
      </div>

      <p class="text-[12px] text-[var(--text-secondary)]">
        <template v-if="ui.decorEnabled">
          Ready to Cast · 秘银轻量化 MySQL &amp; ClickHouse 终端
        </template>
        <template v-else>
          轻量级 MySQL &amp; ClickHouse 桌面客户端
        </template>
      </p>
    </div>

    <!-- High-frequency Actions -->
    <div class="flex items-center gap-2.5 mb-5">
      <button
        v-if="connStore.connections.length === 0"
        type="button"
        class="hud-chamfer h-[32px] px-4 text-[12px] font-medium text-white flex items-center gap-1.5 transition-colors"
        style="background-color: var(--btn-run-bg); box-shadow: var(--btn-run-ring);"
        @click="ui.openNewConnectionModal()"
      >
        <Plus class="w-3.5 h-3.5" />
        添加数据库连接
      </button>

      <button
        type="button"
        class="hud-chamfer h-[32px] px-4 text-[12px] font-medium flex items-center gap-1.5 transition-colors border"
        :class="connStore.connections.length === 0 ? 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]' : 'text-white'"
        :style="
          connStore.connections.length === 0
            ? { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-strong)' }
            : { backgroundColor: 'var(--btn-run-bg)', borderColor: 'transparent', boxShadow: 'var(--btn-run-ring)' }
        "
        @click="workspace.createQueryTab()"
      >
        <Plus class="w-3.5 h-3.5" />
        新建 SQL 查询
      </button>
    </div>

    <!-- Compact Keyboard Hints -->
    <div class="flex flex-wrap items-center justify-center gap-3 text-[11px] font-mono-code text-[var(--text-muted)]">
      <span class="flex items-center gap-1.5">
        <kbd class="px-1.5 py-[1px] rounded border text-[10px]" style="background-color: var(--bg-surface); border-color: var(--border-subtle); color: var(--text-secondary);">Ctrl+T</kbd>
        新建查询
      </span>
      <span class="flex items-center gap-1.5">
        <kbd class="px-1.5 py-[1px] rounded border text-[10px]" style="background-color: var(--bg-surface); border-color: var(--border-subtle); color: var(--text-secondary);">Ctrl+K</kbd>
        命令面板
      </span>
      <span class="flex items-center gap-1.5">
        <kbd class="px-1.5 py-[1px] rounded border text-[10px]" style="background-color: var(--bg-surface); border-color: var(--border-subtle); color: var(--text-secondary);">Ctrl+B</kbd>
        切换侧栏
      </span>
      <span class="flex items-center gap-1.5">
        <kbd class="px-1.5 py-[1px] rounded border text-[10px]" style="background-color: var(--bg-surface); border-color: var(--border-subtle); color: var(--text-secondary);">Ctrl+Enter</kbd>
        执行语句块
      </span>
    </div>
  </div>
</template>
