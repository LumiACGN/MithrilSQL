import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { ConnectionConfig, EngineType, EnvTag } from '@/types/ipc';

export type ThemeMode = 'mithril' | 'dark' | 'light';
export type SidebarMode = 'connections' | 'scripts';

export interface ToastItem {
  readonly id: number;
  readonly message: string;
  readonly level: 'info' | 'success' | 'warn' | 'error';
}

export interface ConfirmRiskMeta {
  readonly level: 'critical' | 'high' | 'medium';
  readonly connectionName: string;
  readonly engine: EngineType;
  readonly env: EnvTag;
  readonly database: string;
  readonly reasons: readonly string[];
  readonly requireTypedConfirm: boolean;
  readonly expectedTargets: readonly string[];
}

export interface ConfirmDialogState {
  open: boolean;
  title: string;
  message: string;
  detail: string;
  confirmLabel: string;
  danger: boolean;
  riskMeta: ConfirmRiskMeta | null;
  onConfirm: (() => void) | null;
}

const THEME_KEY = 'mithrilsql.theme';
const DECOR_KEY = 'mithrilsql.decor';

function loadInitialTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === 'mithril' || saved === 'dark' || saved === 'light') return saved;
  } catch {
    // ignore storage failures
  }
  return 'mithril';
}

function loadInitialDecor(): boolean {
  try {
    const saved = localStorage.getItem(DECOR_KEY);
    if (saved === 'minimal') return false;
    if (saved === 'rich') return true;
  } catch {
    // ignore storage failures
  }
  return true;
}

export const useUiStore = defineStore('ui', () => {
  const theme = ref<ThemeMode>(loadInitialTheme());
  /** When `false`, Office Minimal Mode hides SVG magic circle, `✦` anchors, chamfers & flavor microcopy. */
  const decorEnabled = ref<boolean>(loadInitialDecor());
  /** Optional local mascot avatar slot (null by default — zero memory footprint). */
  const mascotAvatarUrl = ref<string | null>(null);

  const sidebarCollapsed = ref(false);
  const sidebarMode = ref<SidebarMode>('connections');
  const sidebarWidth = ref(262);
  const editorHeightPx = ref(230);
  const inspectorWidth = ref(340);

  const commandPaletteOpen = ref(false);
  const columnJumpOpen = ref(false);
  const historyModalOpen = ref(false);
  const connectionModalOpen = ref(false);
  const newConnectionEngine = ref<EngineType>('mysql');
  const editingConnection = ref<ConnectionConfig | null>(null);

  const confirmDialog = ref<ConfirmDialogState>({
    open: false,
    title: '',
    message: '',
    detail: '',
    confirmLabel: '确认执行',
    danger: false,
    riskMeta: null,
    onConfirm: null,
  });

  const toasts = ref<ToastItem[]>([]);
  const processRamMb = ref<number>(62.4);

  let nextToastId = 1;

  function applyTheme(next: ThemeMode) {
    theme.value = next;
    if (typeof document !== 'undefined') {
      const root = document.documentElement;
      root.setAttribute('data-theme', next);
      root.classList.toggle('dark', next !== 'light');
    }
    try {
      localStorage.setItem(THEME_KEY, next);
    } catch {
      // ignore
    }
  }

  function cycleTheme() {
    const order: ThemeMode[] = ['mithril', 'dark', 'light'];
    const idx = order.indexOf(theme.value);
    applyTheme(order[(idx + 1) % order.length]!);
  }

  function setDecorEnabled(enabled: boolean) {
    decorEnabled.value = enabled;
    if (typeof document !== 'undefined') {
      document.documentElement.setAttribute('data-decor', enabled ? 'rich' : 'minimal');
    }
    try {
      localStorage.setItem(DECOR_KEY, enabled ? 'rich' : 'minimal');
    } catch {
      // ignore
    }
  }

  function toggleDecor() {
    setDecorEnabled(!decorEnabled.value);
  }

  function toggleSidebar() {
    sidebarCollapsed.value = !sidebarCollapsed.value;
  }

  function openNewConnectionModal(engine: EngineType = 'mysql') {
    newConnectionEngine.value = engine;
    editingConnection.value = null;
    connectionModalOpen.value = true;
  }

  function openEditConnectionModal(conn: ConnectionConfig) {
    editingConnection.value = { ...conn };
    connectionModalOpen.value = true;
  }

  function closeConnectionModal() {
    connectionModalOpen.value = false;
    editingConnection.value = null;
  }

  function requestConfirm(opts: {
    title: string;
    message: string;
    detail?: string;
    confirmLabel?: string;
    danger?: boolean;
    riskMeta?: ConfirmRiskMeta | null;
    onConfirm: () => void;
  }) {
    confirmDialog.value = {
      open: true,
      title: opts.title,
      message: opts.message,
      detail: opts.detail ?? '',
      confirmLabel: opts.confirmLabel ?? '确认',
      danger: opts.danger ?? true,
      riskMeta: opts.riskMeta ?? null,
      onConfirm: opts.onConfirm,
    };
  }

  function closeConfirm(runCallback: boolean) {
    const cb = confirmDialog.value.onConfirm;
    confirmDialog.value = {
      open: false,
      title: '',
      message: '',
      detail: '',
      confirmLabel: '确认',
      danger: false,
      riskMeta: null,
      onConfirm: null,
    };
    if (runCallback && cb) {
      cb();
    }
  }

  function addToast(message: string, level: ToastItem['level'] = 'info', durationMs = 2400) {
    const id = nextToastId++;
    toasts.value.push({ id, message, level });
    setTimeout(() => {
      const idx = toasts.value.findIndex((t) => t.id === id);
      if (idx >= 0) toasts.value.splice(idx, 1);
    }, durationMs);
  }

  return {
    theme,
    decorEnabled,
    mascotAvatarUrl,
    sidebarCollapsed,
    sidebarMode,
    sidebarWidth,
    editorHeightPx,
    inspectorWidth,
    commandPaletteOpen,
    columnJumpOpen,
    historyModalOpen,
    connectionModalOpen,
    newConnectionEngine,
    editingConnection,
    confirmDialog,
    toasts,
    processRamMb,
    applyTheme,
    cycleTheme,
    setDecorEnabled,
    toggleDecor,
    toggleSidebar,
    openNewConnectionModal,
    openEditConnectionModal,
    closeConnectionModal,
    requestConfirm,
    closeConfirm,
    addToast,
  };
});
