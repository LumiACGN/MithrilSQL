import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { AppError, ScriptNode, ScriptRoot } from '@/types/ipc';
import {
  apiAddScriptRoot,
  apiBindScriptConnection,
  apiCreateScriptEntry,
  apiDeleteScriptEntry,
  apiListScriptRoots,
  apiListScriptTree,
  apiReadScriptFile,
  apiRemoveScriptRoot,
  apiRenameScriptEntry,
  apiWriteScriptFile,
  isTauriRuntime,
} from '@/api/tauri';
import { useUiStore } from './ui';

function formatErr(err: unknown): string {
  if (typeof err === 'object' && err !== null) {
    const e = err as Partial<AppError>;
    if (e.message) return e.detail ? `${e.message} (${e.detail})` : e.message;
  }
  return String(err);
}

export const useScriptsStore = defineStore('scripts', () => {
  const roots = ref<ScriptRoot[]>([]);
  const tree = ref<ScriptNode[]>([]);
  const expandedFolders = ref<Set<string>>(new Set());

  async function loadTree() {
    try {
      const [loadedRoots, loadedTree] = await Promise.all([
        apiListScriptRoots(),
        apiListScriptTree(),
      ]);
      roots.value = loadedRoots;
      tree.value = loadedTree;

      // Expand root nodes by default
      const next = new Set(expandedFolders.value);
      for (const node of loadedTree) {
        if (node.kind === 'directory') {
          next.add(node.path);
          if (!isTauriRuntime()) {
            node.children.slice(0, 2).forEach((child) => {
              if (child.kind === 'directory') next.add(child.path);
            });
          }
        }
      }
      expandedFolders.value = next;
    } catch (err) {
      useUiStore().addToast(`加载脚本目录失败: ${formatErr(err)}`, 'error', 3200);
    }
  }

  function toggleFolder(path: string) {
    const next = new Set(expandedFolders.value);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    expandedFolders.value = next;
  }

  async function mountFolder() {
    const ui = useUiStore();
    if (!isTauriRuntime()) {
      ui.addToast('浏览器预览模式不支持挂载真实目录（请在 Tauri 桌面端使用）', 'info');
      return;
    }
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const selected = await open({
        directory: true,
        multiple: false,
        title: '选择本地 .sql 脚本目录（天然兼容 Git）',
      });
      if (!selected || typeof selected !== 'string') return;
      const root = await apiAddScriptRoot(selected);
      await loadTree();
      const next = new Set(expandedFolders.value);
      next.add(root.path);
      expandedFolders.value = next;
      ui.addToast(`已挂载目录 ${root.name}`, 'success', 1800);
    } catch (err) {
      ui.addToast(`挂载目录失败: ${formatErr(err)}`, 'error', 3200);
    }
  }

  async function unmountFolder(rootId: string, name: string) {
    const ui = useUiStore();
    try {
      await apiRemoveScriptRoot(rootId);
      await loadTree();
      ui.addToast(`已移除挂载 ${name}（本地文件未删除）`, 'info', 2000);
    } catch (err) {
      ui.addToast(`移除挂载失败: ${formatErr(err)}`, 'error', 3000);
    }
  }

  async function readScript(path: string): Promise<string> {
    return apiReadScriptFile(path);
  }

  async function saveScript(path: string, content: string): Promise<void> {
    await apiWriteScriptFile(path, content);
  }

  async function createEntry(parentDir: string, name: string, isDir: boolean): Promise<ScriptNode | null> {
    const ui = useUiStore();
    try {
      const created = await apiCreateScriptEntry(parentDir, name, isDir);
      const next = new Set(expandedFolders.value);
      next.add(parentDir);
      if (isDir) next.add(created.path);
      expandedFolders.value = next;
      await loadTree();
      ui.addToast(`已创建 ${created.name}`, 'success', 1500);
      return created;
    } catch (err) {
      ui.addToast(`创建失败: ${formatErr(err)}`, 'error', 3200);
      return null;
    }
  }

  async function renameEntry(oldPath: string, newName: string): Promise<string | null> {
    const ui = useUiStore();
    try {
      const newPath = await apiRenameScriptEntry(oldPath, newName);
      await loadTree();
      ui.addToast('已重命名', 'success', 1400);
      return newPath;
    } catch (err) {
      ui.addToast(`重命名失败: ${formatErr(err)}`, 'error', 3200);
      return null;
    }
  }

  async function deleteEntry(path: string): Promise<boolean> {
    const ui = useUiStore();
    try {
      await apiDeleteScriptEntry(path);
      await loadTree();
      ui.addToast('已删除', 'info', 1500);
      return true;
    } catch (err) {
      ui.addToast(`删除失败: ${formatErr(err)}`, 'error', 3200);
      return false;
    }
  }

  async function bindConnection(path: string, connectionId: string, database: string | null) {
    try {
      await apiBindScriptConnection(path, connectionId, database);
      await loadTree();
    } catch {
      // non-blocking
    }
  }

  function flattenFiles(nodes: readonly ScriptNode[] = tree.value): ScriptNode[] {
    const out: ScriptNode[] = [];
    for (const node of nodes) {
      if (node.kind === 'file') out.push(node);
      else out.push(...flattenFiles(node.children));
    }
    return out;
  }

  return {
    roots,
    tree,
    expandedFolders,
    loadTree,
    toggleFolder,
    mountFolder,
    unmountFolder,
    readScript,
    saveScript,
    createEntry,
    renameEntry,
    deleteEntry,
    bindConnection,
    flattenFiles,
  };
});
