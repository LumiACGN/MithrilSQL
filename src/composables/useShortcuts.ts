import { onBeforeUnmount, onMounted } from 'vue';
import { useTransmuterStore } from '@/stores/transmuter';
import { useUiStore } from '@/stores/ui';
import { useUpdaterStore } from '@/stores/updater';
import { useWorkspaceStore } from '@/stores/workspace';
import { extractStatementAtCursor } from '@/utils/sqlStatement';

/**
 * Single centralized global keyboard shortcut handler.
 * Priority for Esc: confirm dialog -> palette -> transmuter -> history -> connection modal -> update modal -> column jump -> cancel active query -> cell inspector.
 */
export function useShortcuts() {
  const ui = useUiStore();
  const transmuter = useTransmuterStore();
  const updater = useUpdaterStore();
  const workspace = useWorkspaceStore();

  function onKeyDown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();

    if (mod && key === 'k') {
      e.preventDefault();
      ui.commandPaletteOpen = !ui.commandPaletteOpen;
      return;
    }

    if (mod && key === 'h') {
      e.preventDefault();
      ui.historyModalOpen = !ui.historyModalOpen;
      return;
    }

    if (mod && key === 'b') {
      e.preventDefault();
      ui.toggleSidebar();
      return;
    }

    if (mod && e.shiftKey && key === 'f') {
      const qTab = workspace.activeQueryTab;
      if (qTab && workspace.activeResult?.kind === 'rows') {
        e.preventDefault();
        ui.columnJumpOpen = !ui.columnJumpOpen;
      }
      return;
    }

    if (mod && e.shiftKey && key === 'e') {
      const target = e.target as HTMLElement | null;
      if (target?.closest('.cm-editor')) return;
      const qTab = workspace.activeQueryTab;
      if (qTab && qTab.mode === 'sql') {
        e.preventDefault();
        const stmt = extractStatementAtCursor(qTab.sql, 0, 0) || qTab.sql;
        void workspace.explainQuery(qTab.id, stmt);
      }
      return;
    }

    if (mod && e.shiftKey && key === 't') {
      e.preventDefault();
      transmuter.toggleTransmuter();
      return;
    }

    if (mod && !e.shiftKey && key === 't') {
      e.preventDefault();
      workspace.createQueryTab();
      return;
    }

    if (mod && key === 'w') {
      e.preventDefault();
      workspace.closeActiveTab();
      return;
    }

    if (mod && key === 's') {
      e.preventDefault();
      void workspace.saveActiveScript();
      return;
    }

    if (mod && e.key === 'Enter') {
      // If CodeMirror has focus, its Prec.highest keymap executes the cursor statement block directly.
      const target = e.target as HTMLElement | null;
      if (target?.closest('.cm-editor')) return;
      const tab = workspace.activeQueryTab;
      if (tab) {
        e.preventDefault();
        if (tab.mode === 'tableBrowse') {
          void workspace.refreshResult(tab.id);
        } else {
          const stmt = extractStatementAtCursor(tab.sql, 0, 0) || tab.sql;
          void workspace.executeQuery(tab.id, stmt);
        }
      }
      return;
    }

    if (e.key === 'Escape') {
      if (ui.confirmDialog.open) {
        e.preventDefault();
        ui.closeConfirm(false);
        return;
      }
      if (ui.commandPaletteOpen) {
        e.preventDefault();
        ui.commandPaletteOpen = false;
        return;
      }
      if (transmuter.open) {
        e.preventDefault();
        transmuter.closeTransmuter();
        return;
      }
      if (ui.historyModalOpen) {
        e.preventDefault();
        ui.historyModalOpen = false;
        return;
      }
      if (ui.connectionModalOpen) {
        e.preventDefault();
        ui.closeConnectionModal();
        return;
      }
      if (updater.modalOpen) {
        e.preventDefault();
        if (updater.status !== 'downloading' && updater.status !== 'installing') {
          updater.closeModal();
        }
        return;
      }
      if (ui.columnJumpOpen) {
        e.preventDefault();
        ui.columnJumpOpen = false;
        return;
      }
      const qTab = workspace.activeQueryTab;
      if (qTab?.isRunning) {
        e.preventDefault();
        void workspace.cancelActiveQuery();
        return;
      }
      if (qTab?.inspectorOpen) {
        e.preventDefault();
        qTab.inspectorOpen = false;
      }
    }
  }

  onMounted(() => {
    window.addEventListener('keydown', onKeyDown);
  });

  onBeforeUnmount(() => {
    window.removeEventListener('keydown', onKeyDown);
  });
}
