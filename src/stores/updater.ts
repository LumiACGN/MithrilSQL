import { defineStore } from 'pinia';
import { computed, ref } from 'vue';
import { listen } from '@tauri-apps/api/event';
import type { Update } from '@tauri-apps/plugin-updater';
import type { AppError, DistributionMode } from '@/types/ipc';
import {
  apiCanPortableSelfUpdate,
  apiGetDistributionMode,
  apiGetIgnoredUpdateVersion,
  apiInstallPortableUpdate,
  apiOpenReleaseUrl,
  apiSetIgnoredUpdateVersion,
  isTauriRuntime,
} from '@/api/tauri';
import { useWorkspaceStore } from './workspace';

export type UpdaterStatus =
  | 'idle'
  | 'checking'
  | 'available'
  | 'upToDate'
  | 'downloading'
  | 'installing'
  | 'readyToRestart'
  | 'error';

export type InstallPhase = 'downloading' | 'verifying' | 'installing';

interface PortableUpdateProgressPayload {
  phase: InstallPhase;
  downloadedBytes: number;
  totalBytes: number;
}

const RELEASES_PAGE_URL = 'https://github.com/LumiACGN/MithrilSQL/releases';

// Keep native Tauri Update handle outside Vue reactive proxy graph.
let pendingUpdate: Update | null = null;
let bgCheckTimer: number | undefined;

async function disposePendingUpdate() {
  if (!pendingUpdate) return;
  const old = pendingUpdate;
  pendingUpdate = null;
  try {
    await old.close();
  } catch {
    // ignore close failures
  }
}

export const useUpdaterStore = defineStore('updater', () => {
  const modalOpen = ref(false);
  const distributionMode = ref<DistributionMode>('portable');
  const portableSelfUpdateSupported = ref(false);
  const portableFallbackNotice = ref<string | null>(null);
  const status = ref<UpdaterStatus>('idle');
  const installPhase = ref<InstallPhase>('downloading');
  const currentVersion = ref<string>(__APP_VERSION__);
  const availableVersion = ref<string | null>(null);
  const releaseDate = ref<string | null>(null);
  const releaseNotes = ref<string | null>(null);
  const ignoredVersion = ref<string | null>(null);
  const errorMessage = ref<string | null>(null);
  const downloadedBytes = ref(0);
  const totalBytes = ref(0);

  const downloadPercent = computed(() => {
    if (totalBytes.value <= 0) return 0;
    return Math.min(100, Math.round((downloadedBytes.value / totalBytes.value) * 100));
  });

  const hasUnseenUpdate = computed(() =>
    Boolean(availableVersion.value && availableVersion.value !== ignoredVersion.value),
  );

  const isBusy = computed(
    () => status.value === 'checking' || status.value === 'downloading' || status.value === 'installing',
  );

  function initBackgroundCheck() {
    if (bgCheckTimer !== undefined) {
      window.clearTimeout(bgCheckTimer);
      bgCheckTimer = undefined;
    }

    void (async () => {
      try {
        distributionMode.value = await apiGetDistributionMode();
      } catch {
        distributionMode.value = 'portable';
      }
      if (distributionMode.value === 'portable') {
        try {
          portableSelfUpdateSupported.value = await apiCanPortableSelfUpdate();
        } catch {
          portableSelfUpdateSupported.value = false;
        }
      } else {
        portableSelfUpdateSupported.value = false;
      }
      try {
        ignoredVersion.value = await apiGetIgnoredUpdateVersion();
      } catch {
        ignoredVersion.value = null;
      }

      if (!isTauriRuntime()) return;

      bgCheckTimer = window.setTimeout(() => {
        bgCheckTimer = undefined;
        void checkForUpdates({ silent: true });
      }, 3000);
    })();
  }

  async function checkForUpdates(opts?: { silent?: boolean }) {
    const silent = opts?.silent ?? false;
    if (isBusy.value) return;

    errorMessage.value = null;
    if (!silent) {
      modalOpen.value = true;
    }

    if (!isTauriRuntime()) {
      status.value = silent ? 'idle' : 'upToDate';
      return;
    }

    status.value = 'checking';
    try {
      const { check } = await import('@tauri-apps/plugin-updater');
      const update = await check({ timeout: 8000 });
      await disposePendingUpdate();

      if (update) {
        pendingUpdate = update;
        availableVersion.value = update.version;
        releaseDate.value = update.date ?? null;
        releaseNotes.value = update.body ?? null;
        status.value = 'available';

        if (!silent || update.version !== ignoredVersion.value) {
          modalOpen.value = true;
        }
      } else {
        availableVersion.value = null;
        releaseDate.value = null;
        releaseNotes.value = null;
        status.value = silent ? 'idle' : 'upToDate';
      }
    } catch {
      if (silent) {
        // Silent background check MUST never disturb offline/intranet users.
        status.value = 'idle';
      } else {
        status.value = 'error';
        errorMessage.value = '无法连接到 GitHub 更新源，可稍后重试或手动访问 Releases。';
      }
    }
  }

  function openModalOrCheck() {
    if (hasUnseenUpdate.value) {
      modalOpen.value = true;
      return;
    }
    void checkForUpdates({ silent: false });
  }

  async function installUpdate() {
    const isPortable = distributionMode.value === 'portable';
    if (isPortable) {
      if (!portableSelfUpdateSupported.value || !availableVersion.value) return;
      errorMessage.value = null;
      portableFallbackNotice.value = null;
      downloadedBytes.value = 0;
      totalBytes.value = 0;
      installPhase.value = 'downloading';
      status.value = 'downloading';

      let unlisten: (() => void) | null = null;
      try {
        // Flush active SQL drafts to AppData before swapping executable & restarting.
        await useWorkspaceStore().flushWorkspaceDrafts();

        unlisten = await listen<PortableUpdateProgressPayload>(
          'portable-update:progress',
          (event) => {
            const payload = event.payload;
            installPhase.value = payload.phase;
            downloadedBytes.value = payload.downloadedBytes;
            if (payload.totalBytes > 0) {
              totalBytes.value = payload.totalBytes;
            }
            if (payload.phase === 'verifying' || payload.phase === 'installing') {
              status.value = 'installing';
            } else {
              status.value = 'downloading';
            }
          },
        );

        await apiInstallPortableUpdate(availableVersion.value);
        status.value = 'readyToRestart';
      } catch (err) {
        const appErr = err as Partial<AppError> | null;
        if (appErr && typeof appErr === 'object' && appErr.code === 'notFound') {
          // Target release lacks portable signature — downgrade gracefully to manual download.
          portableSelfUpdateSupported.value = false;
          portableFallbackNotice.value =
            appErr.message || '当前版本未包含绿色版自动更新签名，请点击手动下载新版绿色包。';
          status.value = 'available';
        } else {
          status.value = 'error';
          const detail =
            appErr && typeof appErr === 'object' && typeof appErr.message === 'string'
              ? appErr.message
              : err instanceof Error
                ? err.message
                : String(err);
          errorMessage.value = `绿色版自动更新失败：${detail}`;
        }
      } finally {
        if (unlisten) {
          unlisten();
        }
      }
      return;
    }

    if (!pendingUpdate) return;
    errorMessage.value = null;
    downloadedBytes.value = 0;
    totalBytes.value = 0;
    installPhase.value = 'downloading';
    status.value = 'downloading';

    try {
      // Flush active SQL drafts to AppData before restarting into installer.
      await useWorkspaceStore().flushWorkspaceDrafts();

      await pendingUpdate.downloadAndInstall((event) => {
        if (event.event === 'Started') {
          totalBytes.value = event.data.contentLength ?? 0;
          downloadedBytes.value = 0;
        } else if (event.event === 'Progress') {
          downloadedBytes.value += event.data.chunkLength;
        } else if (event.event === 'Finished') {
          installPhase.value = 'installing';
          status.value = 'installing';
        }
      });

      status.value = 'readyToRestart';
      const { relaunch } = await import('@tauri-apps/plugin-process');
      await relaunch();
    } catch (err) {
      status.value = 'error';
      const detail = err instanceof Error ? err.message : String(err);
      errorMessage.value = `下载或安装更新失败：${detail}`;
    }
  }

  async function openPortableDownload() {
    const tag = availableVersion.value
      ? `v${availableVersion.value.replace(/^v/i, '')}`
      : null;
    const url = tag ? `${RELEASES_PAGE_URL}/tag/${tag}` : `${RELEASES_PAGE_URL}/latest`;
    try {
      await apiOpenReleaseUrl(url);
    } catch {
      errorMessage.value = '无法唤起系统浏览器，请手动访问 GitHub Releases 页面。';
    }
  }

  async function openReleasesPage() {
    try {
      await apiOpenReleaseUrl(RELEASES_PAGE_URL);
    } catch {
      errorMessage.value = '无法唤起系统浏览器，请手动访问 GitHub Releases 页面。';
    }
  }

  async function ignoreCurrentUpdate() {
    const ver = availableVersion.value;
    if (!ver) {
      modalOpen.value = false;
      return;
    }
    ignoredVersion.value = ver;
    modalOpen.value = false;
    try {
      await apiSetIgnoredUpdateVersion(ver);
    } catch {
      // best-effort preference persistence
    }
  }

  function closeModal() {
    if (status.value === 'downloading' || status.value === 'installing') return;
    modalOpen.value = false;
  }

  function cleanup() {
    if (bgCheckTimer !== undefined) {
      window.clearTimeout(bgCheckTimer);
      bgCheckTimer = undefined;
    }
    void disposePendingUpdate();
  }

  return {
    modalOpen,
    distributionMode,
    portableSelfUpdateSupported,
    portableFallbackNotice,
    status,
    installPhase,
    currentVersion,
    availableVersion,
    releaseDate,
    releaseNotes,
    ignoredVersion,
    errorMessage,
    downloadedBytes,
    totalBytes,
    downloadPercent,
    hasUnseenUpdate,
    isBusy,
    initBackgroundCheck,
    checkForUpdates,
    openModalOrCheck,
    installUpdate,
    openPortableDownload,
    openReleasesPage,
    ignoreCurrentUpdate,
    closeModal,
    cleanup,
  };
});
