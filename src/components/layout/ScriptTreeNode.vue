<script setup lang="ts">
import { nextTick, ref } from 'vue';
import {
  ChevronRight,
  FileCode2,
  FilePlus2,
  Folder,
  FolderOpen,
  FolderPlus,
  Pencil,
  Trash2,
} from 'lucide-vue-next';
import type { ScriptNode } from '@/types/ipc';
import { getConnectionAccent } from '@/types/connection';
import { useConnectionsStore } from '@/stores/connections';
import { useScriptsStore } from '@/stores/scripts';
import { useUiStore } from '@/stores/ui';
import { useWorkspaceStore } from '@/stores/workspace';

defineOptions({ name: 'ScriptTreeNode' });

const props = defineProps<{
  node: ScriptNode;
  depth: number;
  forceExpand: boolean;
}>();

const emit = defineEmits<{
  requestCreate: [parentDir: string, isDir: boolean];
}>();

const ui = useUiStore();
const scriptsStore = useScriptsStore();
const connStore = useConnectionsStore();
const workspace = useWorkspaceStore();

const isRenaming = ref(false);
const renameText = ref('');
const renameInputRef = ref<HTMLInputElement | null>(null);

function bindingColor(): string | null {
  if (!props.node.binding) return null;
  const conn = connStore.getById(props.node.binding.connectionId);
  if (!conn) return null;
  return getConnectionAccent(conn.env, conn.color);
}

function bindingTooltip(): string {
  if (!props.node.binding) return props.node.path;
  const conn = connStore.getById(props.node.binding.connectionId);
  const label = conn ? `${conn.name}${props.node.binding.database ? ` / ${props.node.binding.database}` : ''}` : props.node.binding.connectionId;
  return `${props.node.path}\n默认连接: ${label}`;
}

async function startRename() {
  renameText.value = props.node.name;
  isRenaming.value = true;
  await nextTick();
  renameInputRef.value?.focus();
  renameInputRef.value?.select();
}

async function commitRename() {
  if (!isRenaming.value) return;
  const next = renameText.value.trim();
  isRenaming.value = false;
  if (!next || next === props.node.name) return;
  const updatedPath = await scriptsStore.renameEntry(props.node.path, next);
  if (updatedPath) {
    workspace.syncRenamedScript(props.node.path, updatedPath);
  }
}

function confirmDelete() {
  const isDir = props.node.kind === 'directory';
  ui.requestConfirm({
    title: isDir ? '删除本地文件夹' : '删除 SQL 脚本',
    message: isDir
      ? `确定永久删除文件夹「${props.node.name}」及其中的所有文件吗？`
      : `确定永久删除脚本「${props.node.name}」吗？`,
    detail: props.node.path,
    confirmLabel: '永久删除',
    danger: true,
    onConfirm: async () => {
      const ok = await scriptsStore.deleteEntry(props.node.path);
      if (ok) workspace.detachDeletedScript(props.node.path);
    },
  });
}
</script>

<template>
  <div>
    <!-- Inline Rename Mode -->
    <div
      v-if="isRenaming"
      class="flex items-center gap-1.5 pr-1 py-[2px]"
      :style="{ paddingLeft: `${props.depth * 12 + 6}px` }"
    >
      <FileCode2
        v-if="node.kind === 'file'"
        class="w-3.5 h-3.5 shrink-0"
        style="color: var(--accent);"
      />
      <Folder v-else class="w-3.5 h-3.5 shrink-0 text-[#f59e0b]" />
      <input
        ref="renameInputRef"
        v-model="renameText"
        type="text"
        class="flex-1 min-w-0 h-[22px] px-1.5 rounded border text-[11.5px] font-mono-code text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
        style="background-color: var(--bg-surface); border-color: var(--accent);"
        @keydown.enter.prevent="commitRename"
        @keydown.esc.prevent="isRenaming = false"
        @blur="commitRename"
      />
    </div>

    <!-- Directory Node -->
    <div
      v-else-if="node.kind === 'directory'"
      class="group flex items-center gap-1.5 pr-1 py-[4px] rounded-md cursor-pointer text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors"
      :style="{ paddingLeft: `${props.depth * 12 + 6}px` }"
      @click="scriptsStore.toggleFolder(node.path)"
    >
      <ChevronRight
        class="w-3 h-3 shrink-0 text-[var(--text-muted)] transition-transform duration-150"
        :class="{ 'rotate-90': scriptsStore.expandedFolders.has(node.path) || forceExpand }"
        :stroke-width="2"
      />
      <FolderOpen
        v-if="scriptsStore.expandedFolders.has(node.path) || forceExpand"
        class="w-3.5 h-3.5 shrink-0 text-[#f59e0b]"
        :stroke-width="1.75"
      />
      <Folder v-else class="w-3.5 h-3.5 shrink-0 text-[#f59e0b]/85" :stroke-width="1.75" />
      <span class="truncate font-medium flex-1" :title="node.path">{{ node.name }}</span>

      <div class="hidden group-hover:flex items-center gap-0.5 shrink-0">
        <button
          type="button"
          title="新建 .sql"
          class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          @click.stop="emit('requestCreate', node.path, false)"
        >
          <FilePlus2 class="w-3 h-3" />
        </button>
        <button
          type="button"
          title="新建文件夹"
          class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          @click.stop="emit('requestCreate', node.path, true)"
        >
          <FolderPlus class="w-3 h-3" />
        </button>
        <button
          type="button"
          title="重命名"
          class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          @click.stop="startRename"
        >
          <Pencil class="w-2.5 h-2.5" />
        </button>
        <button
          type="button"
          title="删除文件夹"
          class="p-0.5 rounded hover:bg-[var(--env-prod-soft)] text-[var(--text-muted)] hover:text-[var(--env-prod)]"
          @click.stop="confirmDelete"
        >
          <Trash2 class="w-2.5 h-2.5" />
        </button>
      </div>
    </div>

    <!-- File Node -->
    <div
      v-else
      class="group flex items-center gap-1.5 pr-1 py-[3.5px] rounded cursor-pointer text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors font-mono-code text-[11.5px]"
      :style="{ paddingLeft: `${props.depth * 12 + 20}px` }"
      :title="bindingTooltip()"
      @click="workspace.openScriptTab(node)"
    >
      <FileCode2 class="w-3.5 h-3.5 shrink-0" style="color: var(--accent);" :stroke-width="1.75" />
      <span class="truncate flex-1">{{ node.name }}</span>

      <span
        v-if="bindingColor()"
        class="w-[6px] h-[6px] rounded-full shrink-0 group-hover:hidden"
        :style="{ backgroundColor: bindingColor() ?? undefined }"
        title="已绑定默认连接"
      ></span>

      <div class="hidden group-hover:flex items-center gap-0.5 shrink-0">
        <button
          type="button"
          title="重命名"
          class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          @click.stop="startRename"
        >
          <Pencil class="w-2.5 h-2.5" />
        </button>
        <button
          type="button"
          title="删除脚本"
          class="p-0.5 rounded hover:bg-[var(--env-prod-soft)] text-[var(--text-muted)] hover:text-[var(--env-prod)]"
          @click.stop="confirmDelete"
        >
          <Trash2 class="w-2.5 h-2.5" />
        </button>
      </div>
    </div>

    <!-- Recursive Children -->
    <div
      v-if="
        node.kind === 'directory' &&
        (scriptsStore.expandedFolders.has(node.path) || forceExpand)
      "
    >
      <ScriptTreeNode
        v-for="child in node.children"
        :key="child.path"
        :node="child"
        :depth="depth + 1"
        :force-expand="forceExpand"
        @request-create="(p, isDir) => emit('requestCreate', p, isDir)"
      />
    </div>
  </div>
</template>
