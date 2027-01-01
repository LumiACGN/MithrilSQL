<script setup lang="ts">
import { computed } from 'vue';
import {
  ArrowRight,
  CheckCircle2,
  Download,
  ExternalLink,
  Info,
  Loader2,
  RefreshCw,
  Sparkles,
  WifiOff,
  X,
} from 'lucide-vue-next';
import { formatBytes } from '@/utils/export';
import { parseReleaseNotes } from '@/utils/releaseNotes';
import { useUiStore } from '@/stores/ui';
import { useUpdaterStore } from '@/stores/updater';

const ui = useUiStore();
const updater = useUpdaterStore();

const noteBlocks = computed(() => parseReleaseNotes(updater.releaseNotes));
const isPortable = computed(() => updater.distributionMode === 'portable');
const canSelfUpdate = computed(() => !isPortable.value || updater.portableSelfUpdateSupported);
const canDismiss = computed(
  () => updater.status !== 'downloading' && updater.status !== 'installing',
);

const progressLabel = computed(() => {
  if (updater.status === 'readyToRestart') {
    return '验签完成，正在重启应用...';
  }
  if (updater.installPhase === 'verifying') {
    return '正在校验 minisign 签名...';
  }
  if (updater.status === 'installing' || updater.installPhase === 'installing') {
    return isPortable.value ? '正在原子替换可执行文件并准备重启...' : '正在校验签名并安装更新...';
  }
  return isPortable.value ? '正在下载新版绿色包...' : '正在下载安装包...';
});

const progressDetail = computed(() => {
  if (updater.totalBytes > 0) {
    return `${formatBytes(updater.downloadedBytes)} / ${formatBytes(updater.totalBytes)} · ${updater.downloadPercent}%`;
  }
  return formatBytes(updater.downloadedBytes);
});

function formatDate(raw: string | null): string {
  if (!raw) return '';
  const d = new Date(raw);
  if (Number.isNaN(d.getTime())) return raw.slice(0, 10);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="updater.modalOpen"
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background-color: var(--backdrop);"
      @mousedown.self="updater.closeModal()"
    >
      <div
        class="relative w-full max-w-[500px] rounded-xl border overflow-hidden select-none"
        style="background-color: var(--bg-surface); border-color: var(--border-strong); box-shadow: var(--shadow-popover);"
      >
        <!-- Top gradient bar -->
        <div class="h-[2px] w-full" style="background: var(--prism-gradient);"></div>

        <!-- Subtle L-shaped HUD corner brackets (rich mithril mode only) -->
        <template v-if="ui.decorEnabled && ui.theme === 'mithril'">
          <span class="pointer-events-none absolute top-2 left-2 w-2.5 h-2.5 border-t border-l border-[var(--accent)] opacity-45"></span>
          <span class="pointer-events-none absolute top-2 right-2 w-2.5 h-2.5 border-t border-r border-[var(--accent)] opacity-45"></span>
          <span class="pointer-events-none absolute bottom-2 left-2 w-2.5 h-2.5 border-b border-l border-[var(--accent)] opacity-45"></span>
          <span class="pointer-events-none absolute bottom-2 right-2 w-2.5 h-2.5 border-b border-r border-[var(--accent)] opacity-45"></span>
        </template>

        <!-- Header -->
        <div
          class="px-5 py-3.5 border-b flex items-center justify-between gap-2"
          style="border-color: var(--border-subtle);"
        >
          <div class="flex items-center gap-2.5 min-w-0">
            <Sparkles
              v-if="ui.decorEnabled && ui.theme !== 'dark'"
              class="w-4 h-4 shrink-0"
              style="color: var(--accent);"
            />
            <Download v-else class="w-4 h-4 shrink-0" style="color: var(--accent);" />
            <div class="min-w-0">
              <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                {{ updater.status === 'available' ? '发现新版本' : '应用更新' }}
              </div>
              <div class="text-[10.5px] font-mono-code text-[var(--text-muted)]">
                <template v-if="ui.decorEnabled && ui.theme !== 'dark'">
                  SYS.UPDATER // {{ isPortable ? 'PORTABLE_MODE' : 'NSIS_PASSIVE' }}
                </template>
                <template v-else>
                  {{ isPortable ? '绿色免安装版' : 'NSIS 安装版' }} · GitHub Releases
                </template>
              </div>
            </div>
          </div>

          <button
            type="button"
            :disabled="!canDismiss"
            class="p-1 rounded-md text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-40"
            @click="updater.closeModal()"
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        <!-- Body -->
        <div class="px-5 py-4 space-y-3.5 text-[12px]">
          <!-- Checking State -->
          <div v-if="updater.status === 'checking'" class="py-8 flex flex-col items-center gap-2.5 text-[var(--text-muted)]">
            <Loader2 class="w-5 h-5 animate-spin" style="color: var(--accent);" />
            <span>正在连接 GitHub Releases 检查更新...</span>
          </div>

          <!-- Up to Date State -->
          <div v-else-if="updater.status === 'upToDate'" class="py-7 flex flex-col items-center gap-2 text-center">
            <CheckCircle2 class="w-7 h-7" style="color: var(--badge-str-fg);" />
            <div class="text-[13px] font-medium text-[var(--text-primary)]">
              当前已是最新版本 v{{ updater.currentVersion }}
            </div>
            <div class="text-[11px] text-[var(--text-muted)]">
              运行形态：{{
                isPortable
                  ? updater.portableSelfUpdateSupported
                    ? '绿色免安装版 (Portable · 支持原地自动更新)'
                    : '绿色免安装版 (Portable)'
                  : 'NSIS 安装版 (Installer)'
              }}
            </div>
          </div>

          <!-- Error State -->
          <div v-else-if="updater.status === 'error'" class="py-4 space-y-3">
            <div
              class="rounded-lg border p-3.5 flex items-start gap-2.5"
              style="background-color: var(--env-bi-soft); border-color: var(--border-subtle); color: var(--text-primary);"
            >
              <WifiOff class="w-4 h-4 shrink-0 mt-0.5" style="color: var(--env-bi);" />
              <div class="space-y-1 min-w-0">
                <div class="font-medium text-[12px]">更新检查暂未成功</div>
                <div class="text-[11.5px] text-[var(--text-secondary)] break-all">
                  {{ updater.errorMessage }}
                </div>
              </div>
            </div>
            <div class="flex items-center justify-end gap-2">
              <button
                type="button"
                class="h-[27px] px-3 rounded-md border text-[11.5px] flex items-center gap-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)]"
                style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                @click="updater.openReleasesPage()"
              >
                <ExternalLink class="w-3.5 h-3.5" />
                手动访问 Releases
              </button>
              <button
                type="button"
                class="btn-primary hud-chamfer h-[27px] px-3 text-[11.5px] font-semibold flex items-center gap-1.5"
                @click="updater.checkForUpdates({ silent: false })"
              >
                <RefreshCw class="w-3.5 h-3.5" />
                重试
              </button>
            </div>
          </div>

          <!-- Available / Downloading / Installing / Ready -->
          <template v-else-if="updater.availableVersion">
            <!-- Version Transition Badge -->
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div
                class="hud-chamfer inline-flex items-center gap-1.5 px-3 py-1 text-[12px] font-mono-code font-semibold border"
                :style="{
                  background: ui.theme === 'mithril' ? 'var(--prism-gradient)' : 'var(--accent-soft)',
                  color: ui.theme === 'mithril' ? '#07111f' : 'var(--accent)',
                  borderColor: 'var(--border-strong)',
                }"
              >
                <span>v{{ updater.currentVersion }}</span>
                <ArrowRight class="w-3.5 h-3.5" />
                <span>v{{ updater.availableVersion }}</span>
              </div>

              <div class="flex items-center gap-1.5 text-[10.5px] font-mono-code text-[var(--text-muted)]">
                <span
                  class="px-1.5 py-[1px] rounded border"
                  style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
                >
                  {{ isPortable ? '绿色版' : '安装版' }}
                </span>
                <span v-if="updater.releaseDate">{{ formatDate(updater.releaseDate) }}</span>
              </div>
            </div>

            <!-- Pure-Text Release Notes (STRICTLY NO v-html — XSS Safe!) -->
            <div
              class="rounded-lg border p-3 max-h-[210px] overflow-y-auto space-y-1.5 select-text"
              style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
            >
              <template v-if="noteBlocks.length > 0">
                <div
                  v-for="(block, i) in noteBlocks"
                  :key="i"
                  :class="
                    block.kind === 'heading'
                      ? 'text-[11.5px] font-semibold text-[var(--text-primary)] pt-1 first:pt-0'
                      : block.kind === 'bullet'
                        ? 'text-[11.5px] text-[var(--text-secondary)] pl-3 relative leading-relaxed'
                        : 'text-[11.5px] text-[var(--text-secondary)] leading-relaxed'
                  "
                >
                  <span
                    v-if="block.kind === 'bullet'"
                    class="absolute left-0 text-[var(--accent)]"
                  >
                    ·
                  </span>
                  {{ block.text }}
                </div>
              </template>
              <div v-else class="text-[11.5px] text-[var(--text-muted)]">
                暂无详细更新日志，可前往 GitHub Releases 查看完整说明。
              </div>
            </div>

            <!-- Portable Mode Hint -->
            <div
              v-if="isPortable"
              class="rounded-lg border px-3 py-2 text-[11px] flex items-start gap-2"
              style="background-color: var(--accent-soft); border-color: var(--border-subtle); color: var(--text-primary);"
            >
              <Info class="w-3.5 h-3.5 shrink-0 mt-0.5" style="color: var(--accent);" />
              <span v-if="updater.portableFallbackNotice">
                {{ updater.portableFallbackNotice }}；下载新版绿色包后替换 <code class="font-mono-code">mithrilsql.exe</code> 即可，<code class="font-mono-code">AppData</code> 中的配置会自动保留。
              </span>
              <span v-else-if="canSelfUpdate">
                当前为免安装绿色版：点击「立即更新并重启」将自动下载、校验 <code class="font-mono-code">minisign</code> 签名并原地替换 <code class="font-mono-code">mithrilsql.exe</code>，<code class="font-mono-code">AppData</code> 配置与 SQL 草稿完整保留。
              </span>
              <span v-else>
                当前目录暂不支持原地自动替换：下载新版绿色包后替换 <code class="font-mono-code">mithrilsql.exe</code> 即可升级，<code class="font-mono-code">AppData</code> 中的连接配置、历史与 SQL 草稿会自动保留。
              </span>
            </div>

            <!-- Download / Verify / Install Progress -->
            <div
              v-if="updater.status === 'downloading' || updater.status === 'installing' || updater.status === 'readyToRestart'"
              class="space-y-1.5"
            >
              <div class="flex items-center justify-between text-[11px] font-mono-code">
                <span class="text-[var(--text-primary)]">{{ progressLabel }}</span>
                <span style="color: var(--accent);">{{ progressDetail }}</span>
              </div>
              <div
                class="h-[5px] w-full rounded-full overflow-hidden"
                style="background-color: var(--bg-elevated);"
              >
                <div
                  class="h-full transition-[width] duration-150"
                  :style="{
                    width: `${updater.status === 'downloading' ? Math.max(4, updater.downloadPercent) : 100}%`,
                    background: 'var(--prism-gradient)',
                  }"
                ></div>
              </div>
            </div>
          </template>
        </div>

        <!-- Footer -->
        <div
          class="px-5 py-3 border-t flex items-center justify-between gap-2"
          style="background-color: var(--bg-elevated); border-color: var(--border-subtle);"
        >
          <button
            v-if="updater.status === 'available' && updater.availableVersion"
            type="button"
            class="text-[11.5px] text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-colors"
            @click="updater.ignoreCurrentUpdate()"
          >
            忽略此版本
          </button>
          <span v-else class="text-[10.5px] font-mono-code text-[var(--text-muted)]">
            MithrilSQL v{{ updater.currentVersion }}
          </span>

          <div class="flex items-center gap-2 shrink-0">
            <button
              type="button"
              :disabled="!canDismiss"
              class="h-[28px] px-3 rounded-md border text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] disabled:opacity-40"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              @click="updater.closeModal()"
            >
              {{ updater.status === 'available' ? '稍后' : '关闭' }}
            </button>

            <button
              v-if="updater.status === 'available' && isPortable && canSelfUpdate"
              type="button"
              class="h-[28px] px-2.5 rounded-md border text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] flex items-center gap-1"
              style="background-color: var(--bg-surface); border-color: var(--border-subtle);"
              @click="updater.openPortableDownload()"
            >
              <ExternalLink class="w-3 h-3" />
              手动下载
            </button>

            <button
              v-if="updater.status === 'available' && canSelfUpdate"
              type="button"
              class="btn-primary hud-chamfer h-[28px] px-3.5 text-[11.5px] font-semibold flex items-center gap-1.5"
              @click="updater.installUpdate()"
            >
              <Download class="w-3.5 h-3.5" />
              立即更新并重启
            </button>

            <button
              v-else-if="updater.status === 'available' && !canSelfUpdate"
              type="button"
              class="btn-primary hud-chamfer h-[28px] px-3.5 text-[11.5px] font-semibold flex items-center gap-1.5"
              @click="updater.openPortableDownload()"
            >
              <ExternalLink class="w-3.5 h-3.5" />
              前往下载新版绿色包
            </button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
