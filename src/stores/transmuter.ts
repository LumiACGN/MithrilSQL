import { defineStore } from 'pinia';
import { ref } from 'vue';

const INDENT_KEY = 'mithrilsql.transmuter.indent';
const READ_CLIPBOARD_KEY = 'mithrilsql.transmuter.readClipboardOnOpen';

function loadDefaultIndent(): '2' | '4' {
  try {
    return localStorage.getItem(INDENT_KEY) === '4' ? '4' : '2';
  } catch {
    return '2';
  }
}

function loadReadClipboard(): boolean {
  try {
    return localStorage.getItem(READ_CLIPBOARD_KEY) === 'true';
  } catch {
    return false;
  }
}

/**
 * Ephemeral UI store for Mithril Transmuter.
 *
 * PRIVACY RED LINE:
 * - `seedText`, inputs, outputs, and chain history NEVER touch disk, SQLite,
 *   localStorage, sessionStorage, or IndexedDB.
 * - Only 2 non-sensitive UI preferences are persisted (`indent`, `readClipboardOnOpen`).
 */
export const useTransmuterStore = defineStore('transmuter', () => {
  const open = ref(false);
  const seedText = ref('');
  const seedCodecId = ref<string | null>(null);

  const defaultIndent = ref<'2' | '4'>(loadDefaultIndent());
  const readClipboardOnOpen = ref<boolean>(loadReadClipboard());

  function openTransmuter(initialText?: string, codecId?: string | null) {
    seedText.value = initialText ?? '';
    seedCodecId.value = codecId ?? null;
    open.value = true;
  }

  function closeTransmuter() {
    open.value = false;
    // Immediately wipe any seeded payload from JS heap
    seedText.value = '';
    seedCodecId.value = null;
  }

  function toggleTransmuter() {
    if (open.value) closeTransmuter();
    else openTransmuter();
  }

  function setDefaultIndent(indent: '2' | '4') {
    defaultIndent.value = indent;
    try {
      localStorage.setItem(INDENT_KEY, indent);
    } catch {
      // ignore storage errors
    }
  }

  function setReadClipboardOnOpen(enabled: boolean) {
    readClipboardOnOpen.value = enabled;
    try {
      localStorage.setItem(READ_CLIPBOARD_KEY, enabled ? 'true' : 'false');
    } catch {
      // ignore storage errors
    }
  }

  return {
    open,
    seedText,
    seedCodecId,
    defaultIndent,
    readClipboardOnOpen,
    openTransmuter,
    closeTransmuter,
    toggleTransmuter,
    setDefaultIndent,
    setReadClipboardOnOpen,
  };
});
