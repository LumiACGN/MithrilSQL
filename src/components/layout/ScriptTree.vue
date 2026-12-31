<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import {
  ChevronRight,
  FileCode2,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  RefreshCw,
  Unlink,
} from 'lucide-vue-next';
import { useScriptsStore } from '@/stores/scripts';
import { useWorkspaceStore } from '@/stores/workspace';
import type { ScriptNode } from '@/types/ipc';
import ScriptTreeNode from './ScriptTreeNode.vue';

const props = defineProps<{ filter: string }>();

const scriptsStore = useScriptsStore();
const workspace = useWorkspaceStore();

const q = computed(() => props.filter.trim().toLowerCase());

const createPrompt = ref<{
  parentDir: string;
  isDir: boolean;
  name: string;
} | null>(null);
const createInputRef = ref<HTMLInputElement | null>(null);

function filterNodes(nodes: readonly ScriptNode[]): ScriptNode[] {
  if (!q.value) return [...nodes];
  const out: ScriptNode[] = [];
  for (const node of nodes) {
    if (node.kind === 'file') {
      if (node.name.toLowerCase().includes(q.value)) out.push(node);
    } else {
      const children = filterNodes(node.children);
      if (children.length > 0 || node.name.toLowerCase().includes(q.value)) {
        out.push({ ...node, children });
      }
    }
  }
  return out;
}

const visibleRoots = computed(() =>
  scriptsStore.tree.map((rootNode, i) => ({
    rootMeta: scriptsStore.roots[i],
    node: rootNode,
    filteredChildren: filterNodes(rootNode.children),
  })),
);

async function openCreatePrompt(parentDir: string, isDir: boolean) {
  createPrompt.value = { parentDir, isDir, name: '' };
  await nextTick();
  createInputRef.value?.focus();
}

async function commitCreate() {
  const p = createPrompt.value;
  if (!p) return;
  const name = p.name.trim();
  createPrompt.value = null;
  if (!name) return;
  const created = await scriptsStore.createEntry(p.parentDir, name, p.isDir);
  if (created && created.kind === 'file') {
    await workspace.openScriptTab(created);
  }
}
</script>

<template>
  <div class="space-y-1.5 text-[12px]">
    <!-- Empty state when no local folders mounted -->
    <div
      v-if="scriptsStore.tree.length === 0"
      class="py-10 px-3 flex flex-col items-center justify-center text-center gap-2.5"
    >
      <FolderOpen class="w-5 h-5 text-[var(--text-muted)] opacity-70" :stroke-width="1.6" />
      <div class="text-[12px] text-[var(--text-secondary)]">未挂载本地脚本目录</div>
      <div class="text-[11px] text-[var(--text-muted)] leading-relaxed">
        直接映射真实本地文件夹中的 .sql 文件，天然兼容 Git 同步
      </div>
      <button
        type="button"
        class="hud-chamfer mt-1 h-[26px] px-3 text-[11.5px] font-medium text-white flex items-center gap-1"
        style="background-color: var(--btn-run-bg);"
        @click="scriptsStore.mountFolder()"
      >
        <FolderPlus class="w-3.5 h-3.5" />
        挂载本地目录
      </button>
    </div>

    <!-- Inline Create Input Bar -->
    <div
      v-if="createPrompt"
      class="mx-1 px-2 py-1.5 rounded-md border flex items-center gap-1.5"
      style="background-color: var(--bg-surface); border-color: var(--accent);"
    >
      <FileCode2
        v-if="!createPrompt.isDir"
        class="w-3.5 h-3.5 shrink-0"
        style="color: var(--accent);"
      />
      <FolderPlus v-else class="w-3.5 h-3.5 shrink-0 text-[#f59e0b]" />
      <input
        ref="createInputRef"
        v-model="createPrompt.name"
        type="text"
        :placeholder="createPrompt.isDir ? '新文件夹名 (Enter)' : '文件名.sql (Enter)'"
        class="flex-1 min-w-0 bg-transparent text-[11.5px] font-mono-code text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
        @keydown.enter.prevent="commitCreate"
        @keydown.esc.prevent="createPrompt = null"
        @blur="commitCreate"
      />
    </div>

    <!-- Mounted Roots -->
    <div v-for="entry in visibleRoots" :key="entry.node.path" class="space-y-0.5">
      <!-- Root Header -->
      <div
        class="group flex items-center gap-1.5 px-1.5 py-[4px] rounded-md cursor-pointer hover:bg-[var(--bg-hover)] text-[var(--text-primary)]"
        :title="entry.node.path"
        @click="scriptsStore.toggleFolder(entry.node.path)"
      >
        <ChevronRight
          class="w-3 h-3 shrink-0 text-[var(--text-muted)] transition-transform duration-150"
          :class="{ 'rotate-90': scriptsStore.expandedFolders.has(entry.node.path) || Boolean(q) }"
        />
        <span class="font-semibold text-[11.5px] truncate flex-1">{{ entry.node.name }}</span>
        <span
          class="text-[9px] font-mono-code px-1 rounded border text-[var(--text-muted)] group-hover:hidden"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        >
          Git
        </span>

        <div class="hidden group-hover:flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            title="新建 .sql 文件"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click.stop="openCreatePrompt(entry.node.path, false)"
          >
            <FilePlus2 class="w-3 h-3" />
          </button>
          <button
            type="button"
            title="新建子文件夹"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click.stop="openCreatePrompt(entry.node.path, true)"
          >
            <FolderPlus class="w-3 h-3" />
          </button>
          <button
            type="button"
            title="刷新目录树"
            class="p-0.5 rounded hover:bg-[var(--bg-active)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click.stop="scriptsStore.loadTree()"
          >
            <RefreshCw class="w-3 h-3" />
          </button>
          <button
            v-if="entry.rootMeta"
            type="button"
            title="移除挂载（不会删除本地文件）"
            class="p-0.5 rounded hover:bg-[var(--env-prod-soft)] text-[var(--text-muted)] hover:text-[var(--env-prod)]"
            @click.stop="scriptsStore.unmountFolder(entry.rootMeta.id, entry.rootMeta.name)"
          >
            <Unlink class="w-3 h-3" />
          </button>
        </div>
      </div>

      <!-- Children -->
      <div
        v-if="scriptsStore.expandedFolders.has(entry.node.path) || Boolean(q)"
        class="space-y-[1px]"
      >
        <div
          v-if="entry.filteredChildren.length === 0"
          class="pl-6 py-2 text-[11px] text-[var(--text-muted)]"
        >
          {{ q ? '无匹配脚本' : '暂无 .sql 文件' }}
        </div>
        <ScriptTreeNode
          v-for="child in entry.filteredChildren"
          :key="child.path"
          :node="child"
          :depth="1"
          :force-expand="Boolean(q)"
          @request-create="openCreatePrompt"
        />
      </div>
    </div>
  </div>
</template>
