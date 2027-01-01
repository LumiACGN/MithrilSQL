import type { ConnectionConfig, EngineType, EnvTag } from './ipc';

export interface EngineMeta {
  readonly short: string;
  readonly label: string;
  readonly colorVar: string;
  readonly softVar: string;
  readonly isEmbedded: boolean;
  readonly defaultEnv: EnvTag;
  readonly defaultHost: string;
  readonly defaultPort: number;
  readonly defaultUsername: string;
  readonly defaultDatabase: string;
  readonly quoteStyle: 'backtick' | 'doubleQuote';
  readonly backslashEscapesStrings: boolean;
  readonly codemirrorDialect: 'mysql' | 'postgres' | 'standard';
}

export const ENGINE_META: Record<EngineType, EngineMeta> = {
  mysql: {
    short: 'MY',
    label: 'MySQL',
    colorVar: 'var(--engine-mysql)',
    softVar: 'var(--engine-mysql-soft)',
    isEmbedded: false,
    defaultEnv: 'dev',
    defaultHost: '127.0.0.1',
    defaultPort: 3306,
    defaultUsername: 'root',
    defaultDatabase: '',
    quoteStyle: 'backtick',
    backslashEscapesStrings: true,
    codemirrorDialect: 'mysql',
  },
  clickhouse: {
    short: 'CH',
    label: 'ClickHouse',
    colorVar: 'var(--engine-clickhouse)',
    softVar: 'var(--engine-clickhouse-soft)',
    isEmbedded: false,
    defaultEnv: 'dev',
    defaultHost: '127.0.0.1',
    defaultPort: 8123,
    defaultUsername: 'default',
    defaultDatabase: '',
    quoteStyle: 'backtick',
    backslashEscapesStrings: true,
    codemirrorDialect: 'standard',
  },
  duckdb: {
    short: 'DK',
    label: 'DuckDB',
    colorVar: 'var(--engine-duckdb)',
    softVar: 'var(--engine-duckdb-soft)',
    isEmbedded: true,
    defaultEnv: 'local',
    defaultHost: ':memory:',
    defaultPort: 0,
    defaultUsername: '',
    defaultDatabase: 'main',
    quoteStyle: 'doubleQuote',
    backslashEscapesStrings: false,
    codemirrorDialect: 'postgres',
  },
};

export function formatConnectionEndpoint(
  conn: Pick<ConnectionConfig, 'engine' | 'host' | 'port'>,
): string {
  return ENGINE_META[conn.engine].isEmbedded ? conn.host || ':memory:' : `${conn.host}:${conn.port}`;
}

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
