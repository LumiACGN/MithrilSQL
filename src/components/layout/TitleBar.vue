<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  ArrowLeftRight,
  Check,
  Copy,
  Download,
  Minus,
  Moon,
  PanelLeft,
  Search,
  Sparkles,
  Square,
  Sun,
  Trash2,
  X,
} from 'lucide-vue-next';
import { isTauriRuntime } from '@/api/tauri';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore, type ThemeMode } from '@/stores/ui';
import { useUpdaterStore } from '@/stores/updater';
import { useWorkspaceStore } from '@/stores/workspace';

const ui = useUiStore();
const transmuter = useTransmuterStore();
const updater = useUpdaterStore();
const workspace = useWorkspaceStore();
const appVersion = __APP_VERSION__;
const isMaximized = ref(false);
const themeMenuOpen = ref(false);
const themeMenuRef = ref<HTMLElement | null>(null);

const THEME_OPTIONS: readonly {
  id: ThemeMode;
  label: string;
  desc: string;
  swatch: string;
}[] = [
  {
    id: 'mithril',
    label: 'Mithril 秘银星穹',
    desc: '冰蓝 × 星紫二次元战术 HUD',
    swatch: 'linear-gradient(135deg, #090d18 0%, #7dd3fc 58%, #c4b5fd 100%)',
  },
  {
    id: 'dark',
    label: 'Dark 夜影极简',
    desc: '纯中性石墨暗灰 · 低干扰专注',
    swatch: 'linear-gradient(135deg, #0d0e11 0%, #374151 60%, #60a5fa 100%)',
  },
  {
    id: 'light',
    label: 'Light 蔚蓝铂银',
    desc: '清透冷白画布 · 日系浅色科技感',
    swatch: 'linear-gradient(135deg, #f6f9fc 0%, #bae6fd 58%, #0284c7 100%)',
  },
];

const currentThemeLabel = computed(() => {
  if (ui.theme === 'mithril') return 'Mithril';
  if (ui.theme === 'dark') return 'Dark';
  return 'Light';
});

async function withWindow<T>(fn: (win: import('@tauri-apps/api/window').Window) => Promise<T>) {
  if (!isTauriRuntime()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  return fn(getCurrentWindow());
}

async function minimize() {
  await withWindow((w) => w.minimize());
}

async function toggleMaximize() {
  await withWindow(async (w) => {
    await w.toggleMaximize();
    isMaximized.value = await w.isMaximized();
  });
}

async function closeWindow() {
  await withWindow((w) => w.close());
}

function selectTheme(mode: ThemeMode) {
  ui.applyTheme(mode);
  themeMenuOpen.value = false;
}

function confirmClearLocalData() {
  themeMenuOpen.value = false;
  ui.requestConfirm({
    title: '清空本地历史与草稿',
    message: '将清空 AppData 中的所有 SQL 执行历史与自动保存的草稿 Tab。已保存的连接配置与系统密钥链密码会完整保留。',
    confirmLabel: '确认清空',
    danger: true,
    onConfirm: () => {
      void workspace.clearLocalHistoryAndDrafts();
    },
  });
}

function handleOutside(e: MouseEvent) {
  if (!themeMenuOpen.value) return;
  if (themeMenuRef.value && !themeMenuRef.value.contains(e.target as Node)) {
    themeMenuOpen.value = false;
  }
}

function handleDocEscape(e: KeyboardEvent) {
  if (e.key === 'Escape' && themeMenuOpen.value) {
    e.preventDefault();
    e.stopPropagation();
    themeMenuOpen.value = false;
  }
}

onMounted(async () => {
  document.addEventListener('mousedown', handleOutside);
  document.addEventListener('keydown', handleDocEscape);
  if (isTauriRuntime()) {
    await withWindow(async (w) => {
      isMaximized.value = await w.isMaximized();
    });
  }
});

onBeforeUnmount(() => {
  document.removeEventListener('mousedown', handleOutside);
  document.removeEventListener('keydown', handleDocEscape);
});
</script>

<template>
  <header
    data-tauri-drag-region
    class="h-[34px] shrink-0 flex items-center justify-between px-2.5 border-b select-none relative z-30"
    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
  >
    <!-- Left: Sidebar Toggle + MithrilSQL Brand Mark -->
    <div class="flex items-center gap-2 min-w-0" data-tauri-drag-region>
      <button
        type="button"
        title="折叠 / 展开侧边栏 (Ctrl+B)"
        class="p-1 rounded-md transition-colors hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        @click="ui.toggleSidebar()"
      >
        <PanelLeft class="w-4 h-4" :stroke-width="1.75" />
      </button>

      <div class="flex items-center gap-1.5" data-tauri-drag-region>
        <!-- Geometric Mithril Prism Emblem -->
        <div
          class="w-[19px] h-[19px] rounded-[5px] flex items-center justify-center shrink-0"
          :style="{
            background: 'var(--emblem-gradient)',
            boxShadow: 'var(--surface-highlight)',
          }"
        >
          <svg
            class="w-3 h-3"
            :style="{ color: ui.theme === 'mithril' ? '#07101f' : '#ffffff' }"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2.3"
            stroke-linejoin="round"
          >
            <polygon points="12 2 21 12 12 22 3 12 12 2" />
            <circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none" />
          </svg>
        </div>

        <span class="font-semibold tracking-[0.01em] text-[12.5px] text-[var(--text-primary)]">
          MithrilSQL
        </span>

        <span
          v-if="ui.decorEnabled && ui.theme !== 'dark'"
          class="text-[10px] leading-none"
          style="color: var(--accent);"
        >
          ✦
        </span>

        <button
          type="button"
          class="hidden sm:inline-flex items-center gap-1 text-[9.5px] font-mono-code px-1.5 py-[0.5px] rounded border transition-colors hover:border-[var(--accent)]"
          :style="
            updater.hasUnseenUpdate
              ? { backgroundColor: 'var(--accent-soft)', borderColor: 'var(--accent)', color: 'var(--accent)' }
              : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)', color: 'var(--text-muted)' }
          "
          :title="updater.hasUnseenUpdate ? `发现新版本 v${updater.availableVersion}，点击查看` : '点击检查更新'"
          @click="updater.openModalOrCheck()"
        >
          <span>v{{ appVersion }}</span>
          <span
            v-if="updater.hasUnseenUpdate && ui.decorEnabled && ui.theme !== 'dark'"
            class="text-[8.5px] font-semibold"
          >
            ✦ NEW
          </span>
          <span
            v-else-if="updater.hasUnseenUpdate"
            class="w-[5px] h-[5px] rounded-full"
            style="background-color: var(--accent);"
          ></span>
        </button>
      </div>
    </div>

    <!-- Center: Raycast-style Command Palette Trigger -->
    <button
      type="button"
      class="hidden sm:flex items-center justify-between w-[270px] md:w-[360px] h-[23px] px-2.5 rounded-md border transition-colors text-[11.5px] text-[var(--text-muted)] hover:text-[var(--text-secondary)] hover:border-[var(--border-strong)]"
      style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
      @click="ui.commandPaletteOpen = true"
    >
      <span class="flex items-center gap-1.5 truncate">
        <Search class="w-3 h-3 shrink-0" :stroke-width="2" />
        <span class="truncate">搜索连接、表名、脚本或命令...</span>
      </span>
      <kbd
        class="text-[10px] font-mono-code px-1.5 py-[0.5px] rounded border text-[var(--text-muted)] shrink-0"
        style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
      >
        Ctrl+K
      </kbd>
    </button>

    <!-- Right: Transmuter Entry + Three-Theme Popover Switcher + Window Controls -->
    <div class="flex items-center gap-0.5">
      <button
        type="button"
        title="秘银文本转换工作台 (Ctrl+Shift+T)"
        class="h-[24px] px-2 mr-0.5 rounded-md border flex items-center gap-1 text-[11px] font-medium transition-colors hover:border-[var(--border-strong)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        @click="transmuter.toggleTransmuter()"
      >
        <ArrowLeftRight class="w-3 h-3 shrink-0" style="color: var(--accent);" :stroke-width="2" />
        <span class="hidden lg:inline text-[10.5px]">转换</span>
      </button>

      <div ref="themeMenuRef" class="relative mr-1">
        <button
          type="button"
          title="切换主题与办公极简模式"
          class="h-[24px] px-2 rounded-md border flex items-center gap-1.5 text-[11px] font-medium transition-colors hover:border-[var(--border-strong)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
          @click="themeMenuOpen = !themeMenuOpen"
        >
          <Sparkles
            v-if="ui.theme === 'mithril'"
            class="w-3 h-3 shrink-0"
            style="color: var(--accent);"
            :stroke-width="2"
          />
          <Moon v-else-if="ui.theme === 'dark'" class="w-3 h-3 shrink-0" :stroke-width="2" />
          <Sun v-else class="w-3 h-3 shrink-0 text-[#0284c7]" :stroke-width="2" />
          <span class="hidden md:inline font-mono-code text-[10.5px]">{{ currentThemeLabel }}</span>
          <span
            v-if="!ui.decorEnabled"
            class="hidden lg:inline font-mono-code text-[9.5px] px-1 py-[0.5px] rounded border text-[var(--text-muted)]"
            style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
          >
            Stealth
          </span>
        </button>

        <!-- Theme Dropdown Menu (Zero backdrop-filter) -->
        <div
          v-if="themeMenuOpen"
          class="absolute right-0 top-[29px] z-50 w-[252px] rounded-lg border p-1.5"
          style="background-color: var(--bg-elevated); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
        >
          <div class="px-2 py-1 text-[10px] font-mono-code uppercase tracking-wider text-[var(--text-muted)]">
            视觉主题 (Theme)
          </div>

          <button
            v-for="opt in THEME_OPTIONS"
            :key="opt.id"
            type="button"
            class="w-full px-2 py-1.5 rounded-md flex items-center gap-2.5 text-left transition-colors hover:bg-[var(--bg-hover)]"
            :style="ui.theme === opt.id ? { backgroundColor: 'var(--accent-soft)' } : {}"
            @click="selectTheme(opt.id)"
          >
            <span
              class="w-4 h-4 rounded-[4px] border shrink-0"
              :style="{ background: opt.swatch, borderColor: 'var(--border-strong)' }"
            ></span>
            <div class="flex-1 min-w-0">
              <div class="text-[12px] font-medium text-[var(--text-primary)] flex items-center gap-1">
                <span>{{ opt.label }}</span>
              </div>
              <div class="text-[10.5px] text-[var(--text-muted)] truncate">{{ opt.desc }}</div>
            </div>
            <Check
              v-if="ui.theme === opt.id"
              class="w-3.5 h-3.5 shrink-0"
              style="color: var(--accent);"
            />
          </button>

          <div class="my-1.5 h-[1px]" style="background-color: var(--border-subtle);"></div>

          <!-- Office Minimal / Stealth Mode Toggle -->
          <button
            type="button"
            class="w-full px-2 py-1.5 rounded-md flex items-center justify-between gap-2 text-left transition-colors hover:bg-[var(--bg-hover)]"
            @click="ui.toggleDecor()"
          >
            <div class="min-w-0">
              <div class="text-[11.5px] font-medium text-[var(--text-primary)]">
                办公极简模式 (Stealth)
              </div>
              <div class="text-[10px] text-[var(--text-muted)]">
                {{ ui.decorEnabled ? '隐藏网格、角标、看板娘与氛围文案' : '已开启 · 纯净极客投屏模式' }}
              </div>
            </div>
            <span
              class="w-[30px] h-[16px] rounded-full p-[2px] flex items-center transition-colors shrink-0 border"
              :style="
                !ui.decorEnabled
                  ? { backgroundColor: 'var(--accent-soft)', borderColor: 'var(--accent)', justifyContent: 'flex-end' }
                  : { backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-strong)', justifyContent: 'flex-start' }
              "
            >
              <span
                class="w-[10px] h-[10px] rounded-full"
                :style="{ backgroundColor: !ui.decorEnabled ? 'var(--accent)' : 'var(--text-muted)' }"
              ></span>
            </span>
          </button>

          <div class="my-1.5 h-[1px]" style="background-color: var(--border-subtle);"></div>

          <button
            type="button"
            class="w-full px-2 py-1.5 rounded-md flex items-center justify-between gap-2 text-left transition-colors hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
            @click="
              themeMenuOpen = false;
              updater.checkForUpdates({ silent: false });
            "
          >
            <div class="flex items-center gap-2 min-w-0">
              <Download class="w-3.5 h-3.5 shrink-0" style="color: var(--accent);" />
              <div class="min-w-0">
                <div class="text-[11.5px] font-medium">检查更新</div>
                <div class="text-[10px] text-[var(--text-muted)]">
                  {{ updater.hasUnseenUpdate ? `发现新版本 v${updater.availableVersion}` : `当前 v${appVersion}` }}
                </div>
              </div>
            </div>
            <span
              v-if="updater.hasUnseenUpdate"
              class="text-[9px] font-mono-code font-semibold px-1.5 py-[1px] rounded"
              style="color: var(--accent); background-color: var(--accent-soft);"
            >
              NEW
            </span>
          </button>

          <button
            type="button"
            class="w-full px-2 py-1.5 rounded-md flex items-center gap-2 text-left transition-colors hover:bg-[var(--env-prod-soft)] text-[var(--text-secondary)] hover:text-[var(--env-prod)]"
            @click="confirmClearLocalData"
          >
            <Trash2 class="w-3.5 h-3.5 shrink-0" />
            <div class="min-w-0">
              <div class="text-[11.5px] font-medium">清空本地历史与草稿</div>
              <div class="text-[10px] opacity-80">保留连接配置与密钥链密码</div>
            </div>
          </button>
        </div>
      </div>

      <div class="w-[1px] h-3.5 mx-0.5" style="background-color: var(--border-subtle);"></div>

      <button
        type="button"
        title="最小化"
        class="w-7 h-6 flex items-center justify-center rounded transition-colors hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
        @click="minimize"
      >
        <Minus class="w-3.5 h-3.5" :stroke-width="1.8" />
      </button>
      <button
        type="button"
        :title="isMaximized ? '还原' : '最大化'"
        class="w-7 h-6 flex items-center justify-center rounded transition-colors hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
        @click="toggleMaximize"
      >
        <Copy v-if="isMaximized" class="w-3 h-3" :stroke-width="1.8" />
        <Square v-else class="w-3 h-3" :stroke-width="1.8" />
      </button>
      <button
        type="button"
        title="关闭"
        class="w-7 h-6 flex items-center justify-center rounded transition-colors hover:bg-[#f43f5e] hover:text-white text-[var(--text-secondary)]"
        @click="closeWindow"
      >
        <X class="w-3.5 h-3.5" :stroke-width="1.9" />
      </button>
    </div>
  </header>
</template>
