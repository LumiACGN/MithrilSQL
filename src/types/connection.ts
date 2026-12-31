import type { EnvTag } from './ipc';

export interface EnvMeta {
  readonly label: string;
  readonly colorVar: string;
  readonly softVar: string;
  readonly isDangerous: boolean;
}

export const ENV_META: Record<EnvTag, EnvMeta> = {
  prod: {
    label: 'PROD',
    colorVar: 'var(--env-prod)',
    softVar: 'var(--env-prod-soft)',
    isDangerous: true,
  },
  bi: {
    label: 'BI',
    colorVar: 'var(--env-bi)',
    softVar: 'var(--env-bi-soft)',
    isDangerous: false,
  },
  staging: {
    label: 'STG',
    colorVar: 'var(--env-staging)',
    softVar: 'var(--env-staging-soft)',
    isDangerous: false,
  },
  test: {
    label: 'TEST',
    colorVar: 'var(--env-test)',
    softVar: 'var(--env-test-soft)',
    isDangerous: false,
  },
  dev: {
    label: 'DEV',
    colorVar: 'var(--env-dev)',
    softVar: 'var(--env-dev-soft)',
    isDangerous: false,
  },
  local: {
    label: 'LOCAL',
    colorVar: 'var(--env-local)',
    softVar: 'var(--env-local-soft)',
    isDangerous: false,
  },
};

export function getConnectionAccent(env: EnvTag, customColor: string | null): string {
  return customColor?.trim() ? customColor : ENV_META[env].colorVar;
}
