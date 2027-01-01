<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import { ChevronDown, FolderOpen, KeyRound, Lock, PlugZap, ShieldCheck, Trash2, X } from 'lucide-vue-next';
import type { AppError, EngineType, EnvTag, SaveConnectionRequest, SshAuthType } from '@/types/ipc';
import { ENV_META } from '@/types/connection';
import { apiResetSshHostKey, apiTestConnection, isTauriRuntime } from '@/api/tauri';
import { useConnectionsStore } from '@/stores/connections';
import { useUiStore } from '@/stores/ui';

const ui = useUiStore();
const connStore = useConnectionsStore();

const form = reactive({
  id: '' as string,
  name: '',
  engine: 'mysql' as EngineType,
  env: 'dev' as EnvTag,
  host: '127.0.0.1',
  port: 3306,
  username: 'root',
  password: '',
  defaultDatabase: '',
  useTls: false,
  readOnlyGuard: false,
  sshEnabled: false,
  sshHost: '',
  sshPort: 22,
  sshUsername: '',
  sshAuthType: 'privateKey' as SshAuthType,
  sshPrivateKeyPath: '',
  sshSecret: '',
});

const testing = ref(false);
const saving = ref(false);
const sshExpanded = ref(false);
const testResult = ref<{ ok: boolean; text: string } | null>(null);

watch(
  () => ui.connectionModalOpen,
  (open) => {
    if (!open) {
      // Immediately clear plaintext secrets from JS heap when closing the modal
      form.password = '';
      form.sshSecret = '';
      testResult.value = null;
      return;
    }
    testResult.value = null;
    const edit = ui.editingConnection;
    if (edit) {
      form.id = edit.id;
      form.name = edit.name;
      form.engine = edit.engine;
      form.env = edit.env;
      form.host = edit.host;
      form.port = edit.port;
      form.username = edit.username;
      form.password = '';
      form.defaultDatabase = edit.defaultDatabase ?? '';
      form.useTls = edit.useTls;
      form.readOnlyGuard = edit.readOnlyGuard;
      form.sshEnabled = edit.ssh?.enabled ?? false;
      form.sshHost = edit.ssh?.host ?? '';
      form.sshPort = edit.ssh?.port ?? 22;
      form.sshUsername = edit.ssh?.username ?? '';
      form.sshAuthType = edit.ssh?.authType ?? 'privateKey';
      form.sshPrivateKeyPath = edit.ssh?.privateKeyPath ?? '';
      form.sshSecret = '';
      sshExpanded.value = form.sshEnabled;
    } else {
      const initEngine = ui.newConnectionEngine;
      form.id = '';
      form.name = '';
      form.engine = initEngine;
      form.env = initEngine === 'duckdb' ? 'local' : 'dev';
      form.host = initEngine === 'duckdb' ? ':memory:' : '127.0.0.1';
      form.port = initEngine === 'clickhouse' ? 8123 : initEngine === 'duckdb' ? 0 : 3306;
      form.username = initEngine === 'clickhouse' ? 'default' : initEngine === 'duckdb' ? '' : 'root';
      form.password = '';
      form.defaultDatabase = initEngine === 'duckdb' ? 'main' : '';
      form.useTls = false;
      form.readOnlyGuard = false;
      form.sshEnabled = false;
      form.sshHost = '';
      form.sshPort = 22;
      form.sshUsername = '';
      form.sshAuthType = 'privateKey';
      form.sshPrivateKeyPath = '';
      form.sshSecret = '';
      sshExpanded.value = false;
    }
  },
);

const isDuckdb = computed(() => form.engine === 'duckdb');

function setEngine(engine: EngineType) {
  form.engine = engine;
  if (!form.id) {
    if (engine === 'duckdb') {
      form.env = 'local';
      form.host = ':memory:';
      form.port = 0;
      form.username = '';
      form.defaultDatabase = 'main';
      form.useTls = false;
      form.sshEnabled = false;
      sshExpanded.value = false;
    } else {
      form.host = form.host === ':memory:' || !form.host ? '127.0.0.1' : form.host;
      form.port = engine === 'clickhouse' ? 8123 : 3306;
      form.username = engine === 'clickhouse' ? 'default' : 'root';
      if (form.defaultDatabase === 'main') form.defaultDatabase = '';
    }
  }
}

async function pickDuckdbFile() {
  if (!isTauriRuntime()) {
    ui.addToast('请在 Tauri 桌面端浏览本地 .duckdb 文件', 'info');
    return;
  }
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      multiple: false,
      directory: false,
      title: '选择 DuckDB 数据库文件 (.duckdb / .db)',
      filters: [{ name: 'DuckDB Database', extensions: ['duckdb', 'db'] }],
    });
    if (selected && typeof selected === 'string') {
      form.host = selected;
    }
  } catch (err) {
    ui.addToast(`选择文件失败: ${String(err)}`, 'error', 2800);
  }
}

function defaultConnectionName(): string {
  if (form.engine === 'duckdb') {
    const raw = form.host.trim() || ':memory:';
    if (raw === ':memory:') return 'DuckDB (:memory:)';
    const base = raw.split(/[\\/]/).pop() || raw;
    return `DuckDB · ${base.replace(/\.(duckdb|db)$/i, '')}`;
  }
  return `${form.engine === 'clickhouse' ? 'ClickHouse' : 'MySQL'}@${form.host}`;
}

async function handleResetSshHostKey() {
  const host = form.sshHost.trim();
  const port = Number(form.sshPort) || 22;
  if (!host) return;
  try {
    await apiResetSshHostKey(host, port);
    ui.addToast(`已清除 ${host}:${port} 的已信任 SSH 指纹，下次连接将重新记录`, 'success', 2600);
  } catch (err) {
    ui.addToast(`重置 SSH 指纹失败: ${String(err)}`, 'error', 3000);
  }
}

async function pickPrivateKeyFile() {
  if (!isTauriRuntime()) {
    ui.addToast('请在 Tauri 桌面端浏览本地私钥文件', 'info');
    return;
  }
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      multiple: false,
      directory: false,
      title: '选择 SSH 私钥文件 (id_ed25519 / id_rsa / .pem)',
    });
    if (selected && typeof selected === 'string') {
      form.sshPrivateKeyPath = selected;
    }
  } catch (err) {
    ui.addToast(`选择文件失败: ${String(err)}`, 'error', 2800);
  }
}

function buildPayload(): SaveConnectionRequest {
  const duck = form.engine === 'duckdb';
  return {
    id: form.id || null,
    name: form.name.trim() || defaultConnectionName(),
    engine: form.engine,
    env: form.env,
    color: null,
    host: duck ? (form.host.trim() || ':memory:') : form.host.trim(),
    port: duck ? 0 : Number(form.port) || (form.engine === 'clickhouse' ? 8123 : 3306),
    username: duck ? '' : form.username.trim(),
    password: duck ? null : form.password || null,
    defaultDatabase: form.defaultDatabase.trim() || (duck ? 'main' : null),
    useTls: duck ? false : form.useTls,
    readOnlyGuard: form.readOnlyGuard,
    ssh:
      !duck && form.sshEnabled
        ? {
            enabled: true,
            host: form.sshHost.trim(),
            port: Number(form.sshPort) || 22,
            username: form.sshUsername.trim(),
            authType: form.sshAuthType,
            privateKeyPath:
              form.sshAuthType === 'privateKey' ? form.sshPrivateKeyPath.trim() || null : null,
          }
        : null,
    sshSecret: !duck && form.sshEnabled && form.sshSecret ? form.sshSecret : null,
  };
}

async function handleTest() {
  testing.value = true;
  testResult.value = null;
  try {
    const res = await apiTestConnection(buildPayload());
    testResult.value = {
      ok: res.ok,
      text: `${res.message} · ${res.latencyMs} ms${res.serverVersion ? ` · ${res.serverVersion}` : ''}`,
    };
  } catch (err) {
    const e = err as Partial<AppError>;
    const msg = e?.message ? (e.detail ? `${e.message} (${e.detail})` : e.message) : String(err);
    testResult.value = { ok: false, text: msg };
  } finally {
    testing.value = false;
  }
}

function handleDelete() {
  const id = form.id;
  if (!id) return;
  const label = form.name || form.host;
  ui.requestConfirm({
    title: '删除数据库连接',
    message: `确认删除连接「${label}」吗？系统凭据管理器中保存的密码也会一并清理。`,
    confirmLabel: '删除',
    danger: true,
    onConfirm: async () => {
      try {
        await connStore.deleteConnection(id);
        ui.addToast(`已删除连接 ${label}`, 'success', 1800);
        ui.closeConnectionModal();
      } catch (err) {
        ui.addToast(`删除失败: ${String(err)}`, 'error', 3200);
      }
    },
  });
}

async function handleSave() {
  if (!isDuckdb.value && !form.host.trim()) {
    ui.addToast('请填写主机地址', 'warn');
    return;
  }
  saving.value = true;
  try {
    const saved = await connStore.saveConnection(buildPayload());
    form.password = '';
    form.sshSecret = '';
    ui.addToast(`已保存连接 ${saved.name}`, 'success');
    ui.closeConnectionModal();
  } catch (err) {
    ui.addToast(`保存失败: ${String(err)}`, 'error');
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <Transition name="fade">
    <div
      v-if="ui.connectionModalOpen"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="ui.closeConnectionModal()"
    >
      <div
        class="relative w-full max-w-[500px] rounded-xl border overflow-hidden flex flex-col max-h-[88vh]"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-modal);"
      >
        <span
          v-if="ui.theme === 'mithril' && ui.decorEnabled"
          class="absolute top-0 left-0 right-0 h-[1.5px] pointer-events-none"
          style="background: var(--prism-gradient);"
        ></span>
        <!-- Header -->
        <div
          class="h-[46px] px-4 border-b flex items-center justify-between shrink-0"
          style="border-color: var(--border-subtle);"
        >
          <span class="font-semibold text-[13.5px] text-[var(--text-primary)]">
            {{ form.id ? '编辑数据库连接' : '新建数据库连接' }}
          </span>
          <button
            type="button"
            class="p-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            @click="ui.closeConnectionModal()"
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        <!-- Body -->
        <div class="p-4 overflow-y-auto space-y-3.5 text-[12px]">
          <!-- Engine Selector -->
          <div class="grid grid-cols-3 gap-2">
            <button
              type="button"
              class="h-[36px] rounded-lg border font-medium flex items-center justify-center gap-1.5 text-[11.5px] transition-colors"
              :style="
                form.engine === 'mysql'
                  ? { backgroundColor: 'var(--engine-mysql-soft)', borderColor: 'var(--engine-mysql)', color: 'var(--engine-mysql)' }
                  : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)' }
              "
              @click="setEngine('mysql')"
            >
              MySQL 5.7/8.x
            </button>
            <button
              type="button"
              class="h-[36px] rounded-lg border font-medium flex items-center justify-center gap-1.5 text-[11.5px] transition-colors"
              :style="
                form.engine === 'clickhouse'
                  ? { backgroundColor: 'var(--engine-clickhouse-soft)', borderColor: 'var(--engine-clickhouse)', color: 'var(--engine-clickhouse)' }
                  : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)' }
              "
              @click="setEngine('clickhouse')"
            >
              ClickHouse
            </button>
            <button
              type="button"
              class="h-[36px] rounded-lg border font-medium flex items-center justify-center gap-1.5 text-[11.5px] transition-colors"
              :style="
                form.engine === 'duckdb'
                  ? { backgroundColor: 'var(--engine-duckdb-soft)', borderColor: 'var(--engine-duckdb)', color: 'var(--engine-duckdb)' }
                  : { backgroundColor: 'var(--bg-elevated)', borderColor: 'var(--border-subtle)', color: 'var(--text-secondary)' }
              "
              @click="setEngine('duckdb')"
            >
              DuckDB
            </button>
          </div>

          <!-- Name & Env -->
          <div class="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
            <label class="sm:col-span-2 block space-y-1">
              <span class="text-[11px] text-[var(--text-secondary)]">连接别名</span>
              <input
                v-model="form.name"
                type="text"
                :placeholder="defaultConnectionName()"
                class="w-full h-[30px] px-2.5 rounded-md border text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
              />
            </label>
            <div class="space-y-1">
              <span class="text-[11px] text-[var(--text-secondary)] block">环境标识</span>
              <div class="flex flex-wrap gap-1">
                <button
                  v-for="tag in (['prod', 'bi', 'staging', 'test', 'dev', 'local'] as EnvTag[])"
                  :key="tag"
                  type="button"
                  class="px-1.5 py-[3px] rounded text-[10px] font-mono-code font-semibold border transition-all"
                  :style="
                    form.env === tag
                      ? {
                          color: ENV_META[tag].colorVar,
                          backgroundColor: ENV_META[tag].softVar,
                          borderColor: ENV_META[tag].colorVar,
                        }
                      : {
                          color: 'var(--text-muted)',
                          backgroundColor: 'var(--bg-elevated)',
                          borderColor: 'var(--border-subtle)',
                        }
                  "
                  @click="form.env = tag"
                >
                  {{ ENV_META[tag].label }}
                </button>
              </div>
            </div>
          </div>

          <!-- Gentle PROD Read-Only Recommendation (user-controlled, never forced) -->
          <div
            v-if="form.env === 'prod' && !form.readOnlyGuard"
            class="px-3 py-2 rounded-lg border flex items-center justify-between gap-2 text-[11.5px]"
            style="background-color: var(--env-bi-soft); border-color: var(--border-subtle); color: var(--text-primary);"
          >
            <span class="flex items-center gap-1.5 min-w-0">
              <Lock class="w-3.5 h-3.5 shrink-0" style="color: var(--env-bi);" />
              <span class="truncate">生产环境建议开启「只读模式 (RO)」以防误写或删库</span>
            </span>
            <button
              type="button"
              class="px-2 py-0.5 rounded border text-[11px] font-medium shrink-0 hover:opacity-90"
              style="background-color: var(--bg-surface); border-color: var(--env-bi); color: var(--env-bi);"
              @click="form.readOnlyGuard = true"
            >
              开启只读
            </button>
          </div>

          <!-- DuckDB Local File / Memory Fields -->
          <template v-if="isDuckdb">
            <div class="space-y-1">
              <span class="text-[11px] text-[var(--text-secondary)] block">
                数据库文件 / 内存模式
              </span>
              <div class="flex items-center gap-1.5">
                <input
                  v-model="form.host"
                  type="text"
                  placeholder=":memory: 或 C:\data\analytics.duckdb"
                  class="flex-1 min-w-0 h-[30px] px-2.5 rounded-md border font-mono-code text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
                <button
                  type="button"
                  title="切换为纯内存临时库"
                  class="h-[30px] px-2 rounded-md border font-mono-code text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] shrink-0"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  @click="form.host = ':memory:'"
                >
                  :memory:
                </button>
                <button
                  type="button"
                  title="选择本地 .duckdb / .db 文件"
                  class="h-[30px] px-2.5 rounded-md border text-[11.5px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] shrink-0"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                  @click="pickDuckdbFile"
                >
                  <FolderOpen class="w-3.5 h-3.5" />
                  浏览
                </button>
              </div>
              <p class="text-[10.5px] text-[var(--text-muted)] pt-0.5">
                支持直接查询本地 Parquet / CSV / JSON 文件（内置扩展，零外部依赖）。
              </p>
            </div>

            <div class="grid grid-cols-2 gap-2.5 items-end">
              <label class="block space-y-1">
                <span class="text-[11px] text-[var(--text-secondary)]">默认 Schema</span>
                <input
                  v-model="form.defaultDatabase"
                  type="text"
                  placeholder="main"
                  class="w-full h-[30px] px-2.5 rounded-md border font-mono-code text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
              </label>
              <div class="flex items-center h-[30px]">
                <label
                  class="flex items-center gap-1.5 cursor-pointer text-[var(--text-secondary)]"
                  title="允许与其他进程并发只读访问同一 .duckdb 文件"
                >
                  <input v-model="form.readOnlyGuard" type="checkbox" class="accent-[var(--engine-duckdb)]" />
                  <span>只读模式 (Read-Only)</span>
                </label>
              </div>
            </div>
          </template>

          <!-- Network Engine Fields (MySQL / ClickHouse) -->
          <template v-else>
            <!-- Host & Port -->
            <div class="grid grid-cols-3 gap-2.5">
              <label class="col-span-2 block space-y-1">
                <span class="text-[11px] text-[var(--text-secondary)]">主机 (Host)</span>
                <input
                  v-model="form.host"
                  type="text"
                  class="w-full h-[30px] px-2.5 rounded-md border font-mono-code text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
              </label>
              <label class="block space-y-1">
                <span class="text-[11px] text-[var(--text-secondary)]">端口 (Port)</span>
                <input
                  v-model.number="form.port"
                  type="number"
                  class="w-full h-[30px] px-2.5 rounded-md border font-mono-code text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
              </label>
            </div>

            <!-- User & Password -->
            <div class="grid grid-cols-2 gap-2.5">
              <label class="block space-y-1">
                <span class="text-[11px] text-[var(--text-secondary)]">用户名</span>
                <input
                  v-model="form.username"
                  type="text"
                  class="w-full h-[30px] px-2.5 rounded-md border font-mono-code text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
              </label>
              <label class="block space-y-1">
                <span class="text-[11px] text-[var(--text-secondary)] flex items-center gap-1">
                  密码
                  <ShieldCheck class="w-3 h-3 text-[#10b981]" title="存储于 Windows 凭据管理器，不明文落盘" />
                </span>
                <input
                  v-model="form.password"
                  type="password"
                  :placeholder="form.id ? '留空保持不变' : '存入系统密钥链'"
                  class="w-full h-[30px] px-2.5 rounded-md border text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
              </label>
            </div>

            <!-- Default DB & Toggles -->
            <div class="grid grid-cols-2 gap-2.5 items-end">
              <label class="block space-y-1">
                <span class="text-[11px] text-[var(--text-secondary)]">默认数据库（可选）</span>
                <input
                  v-model="form.defaultDatabase"
                  type="text"
                  placeholder="留空自动加载列表"
                  class="w-full h-[30px] px-2.5 rounded-md border font-mono-code text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                />
              </label>
              <div class="flex items-center gap-4 h-[30px]">
                <label class="flex items-center gap-1.5 cursor-pointer text-[var(--text-secondary)]">
                  <input v-model="form.useTls" type="checkbox" class="accent-[var(--accent)]" />
                  <span>TLS / HTTPS</span>
                </label>
                <label
                  class="flex items-center gap-1.5 cursor-pointer text-[var(--text-secondary)]"
                  title="开启后仅放行 SELECT / WITH / SHOW / DESC / EXPLAIN / USE"
                >
                  <input v-model="form.readOnlyGuard" type="checkbox" class="accent-[var(--env-bi)]" />
                  <span class="inline-flex items-center gap-1">
                    <Lock class="w-3 h-3" style="color: var(--env-bi);" />
                    只读模式 (RO)
                  </span>
                </label>
              </div>
            </div>

            <!-- Collapsible SSH Tunnel (Built-in russh) -->
            <div
              class="rounded-lg border overflow-hidden"
              style="border-color: var(--border-subtle); background-color: var(--bg-sidebar);"
            >
            <button
              type="button"
              class="w-full px-3 py-2 flex items-center justify-between text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              @click="sshExpanded = !sshExpanded"
            >
              <span class="flex items-center gap-1.5 font-medium">
                <Lock class="w-3.5 h-3.5 text-[#a78bfa]" />
                SSH 隧道跳板机
                <span
                  v-if="form.sshEnabled"
                  class="text-[9.5px] font-mono-code px-1 rounded bg-[#a78bfa]/15 text-[#a78bfa]"
                >
                  已启用
                </span>
              </span>
              <ChevronDown
                class="w-3.5 h-3.5 transition-transform"
                :class="{ 'rotate-180': sshExpanded }"
              />
            </button>
            <div v-if="sshExpanded" class="px-3 pb-3 pt-2 space-y-2.5 border-t" style="border-color: var(--border-subtle);">
              <label class="flex items-center gap-1.5 cursor-pointer text-[var(--text-secondary)]">
                <input v-model="form.sshEnabled" type="checkbox" class="accent-[#a78bfa]" />
                <span>启用内置 SSH 端口转发（基于 russh 纯 Rust 加密引擎）</span>
              </label>

              <template v-if="form.sshEnabled">
                <div class="grid grid-cols-3 gap-2">
                  <input
                    v-model="form.sshHost"
                    type="text"
                    placeholder="bastion.example.com"
                    class="col-span-2 h-[28px] px-2 rounded border font-mono-code text-[11.5px] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                  />
                  <input
                    v-model.number="form.sshPort"
                    type="number"
                    placeholder="22"
                    class="h-[28px] px-2 rounded border font-mono-code text-[11.5px] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                  />
                </div>

                <div class="grid grid-cols-2 gap-2">
                  <input
                    v-model="form.sshUsername"
                    type="text"
                    placeholder="SSH 用户名 (如 ops)"
                    class="h-[28px] px-2 rounded border font-mono-code text-[11.5px] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                  />
                  <div
                    class="grid grid-cols-2 p-[2px] rounded border text-[11px]"
                    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                  >
                    <button
                      type="button"
                      class="rounded-[3px] transition-colors"
                      :class="form.sshAuthType === 'privateKey' ? 'text-[var(--text-primary)] font-medium' : 'text-[var(--text-muted)]'"
                      :style="form.sshAuthType === 'privateKey' ? { backgroundColor: 'var(--bg-elevated)' } : {}"
                      @click="form.sshAuthType = 'privateKey'"
                    >
                      私钥
                    </button>
                    <button
                      type="button"
                      class="rounded-[3px] transition-colors"
                      :class="form.sshAuthType === 'password' ? 'text-[var(--text-primary)] font-medium' : 'text-[var(--text-muted)]'"
                      :style="form.sshAuthType === 'password' ? { backgroundColor: 'var(--bg-elevated)' } : {}"
                      @click="form.sshAuthType = 'password'"
                    >
                      密码
                    </button>
                  </div>
                </div>

                <div v-if="form.sshAuthType === 'privateKey'" class="flex items-center gap-1.5">
                  <input
                    v-model="form.sshPrivateKeyPath"
                    type="text"
                    placeholder="私钥路径 (如 ~/.ssh/id_ed25519)"
                    class="flex-1 min-w-0 h-[28px] px-2 rounded border font-mono-code text-[11.5px] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                    style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                  />
                  <button
                    type="button"
                    title="选择私钥文件"
                    class="h-[28px] px-2 rounded border text-[11px] flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] shrink-0"
                    style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                    @click="pickPrivateKeyFile"
                  >
                    <FolderOpen class="w-3.5 h-3.5" />
                    浏览
                  </button>
                </div>

                <input
                  v-model="form.sshSecret"
                  type="password"
                  :placeholder="
                    form.sshAuthType === 'privateKey'
                      ? (form.id ? '私钥口令（留空保持不变/无口令）' : '私钥口令 Passphrase（可选，存系统密钥链）')
                      : (form.id ? 'SSH 密码（留空保持不变）' : 'SSH 密码（存入系统密钥链）')
                  "
                  class="w-full h-[28px] px-2 rounded border text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
                  style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
                />

                <div class="flex items-center justify-between gap-2 pt-0.5 text-[10.5px] text-[var(--text-muted)]">
                  <span>校验模式：~/.ssh/known_hosts + TOFU 指纹锁定</span>
                  <button
                    v-if="form.sshHost.trim()"
                    type="button"
                    class="inline-flex items-center gap-1 hover:text-[var(--accent)] transition-colors shrink-0"
                    @click="handleResetSshHostKey"
                  >
                    <KeyRound class="w-3 h-3" />
                    重置跳板机指纹 (TOFU)
                  </button>
                </div>
              </template>
            </div>
          </div>
          </template>

          <!-- Test Feedback -->
          <div
            v-if="testResult"
            class="px-3 py-2 rounded-md border text-[11.5px] font-mono-code"
            :style="
              testResult.ok
                ? { backgroundColor: 'rgba(16,185,129,0.1)', borderColor: 'rgba(16,185,129,0.3)', color: '#4fd1a5' }
                : { backgroundColor: 'rgba(242,85,90,0.1)', borderColor: 'rgba(242,85,90,0.3)', color: '#f2555a' }
            "
          >
            {{ testResult.text }}
          </div>
        </div>

        <!-- Footer -->
        <div
          class="px-4 py-3 border-t flex items-center justify-between shrink-0"
          style="background-color: var(--bg-sidebar); border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              :disabled="testing"
              class="h-[30px] px-3 rounded-md border text-[12px] flex items-center gap-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] disabled:opacity-50"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              @click="handleTest"
            >
              <PlugZap class="w-3.5 h-3.5" />
              {{ testing ? '测试中...' : '测试连接' }}
            </button>
            <button
              v-if="form.id"
              type="button"
              title="删除此连接"
              class="h-[30px] px-2.5 rounded-md border text-[12px] flex items-center gap-1 text-[var(--env-prod)] hover:bg-[var(--env-prod-soft)]"
              style="border-color: var(--border-subtle);"
              @click="handleDelete"
            >
              <Trash2 class="w-3.5 h-3.5" />
              删除
            </button>
          </div>

          <div class="flex items-center gap-2">
            <button
              type="button"
              class="h-[30px] px-3 rounded-md text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
              @click="ui.closeConnectionModal()"
            >
              取消
            </button>
            <button
              type="button"
              :disabled="saving"
              class="btn-primary hud-chamfer h-[30px] px-4 text-[12px] font-semibold disabled:opacity-50"
              @click="handleSave"
            >
              {{ saving ? '保存中...' : '保存连接' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </Transition>
</template>
