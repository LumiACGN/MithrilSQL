export type ErrorCode =
  | 'connectionRefused'
  | 'authFailed'
  | 'cancelled'
  | 'readOnlyBlocked'
  | 'sqlError'
  | 'timeout'
  | 'keyringError'
  | 'fsError'
  | 'notFound'
  | 'notImplemented'
  | 'internal';

export interface AppError {
  readonly code: ErrorCode;
  readonly message: string;
  readonly detail: string | null;
}

export type EngineType = 'mysql' | 'clickhouse' | 'duckdb';
export type EnvTag = 'prod' | 'staging' | 'bi' | 'test' | 'dev' | 'local';
export type SshAuthType = 'password' | 'privateKey';

export interface SshTunnelConfig {
  enabled: boolean;
  host: string;
  port: number;
  username: string;
  authType: SshAuthType;
  privateKeyPath: string | null;
}

export interface ConnectionConfig {
  id: string;
  name: string;
  engine: EngineType;
  env: EnvTag;
  color: string | null;
  host: string;
  port: number;
  username: string;
  defaultDatabase: string | null;
  useTls: boolean;
  hasPassword: boolean;
  ssh: SshTunnelConfig | null;
  readOnlyGuard: boolean;
  sortOrder: number;
}

export interface SaveConnectionRequest {
  id?: string | null;
  name: string;
  engine: EngineType;
  env: EnvTag;
  color: string | null;
  host: string;
  port: number;
  username: string;
  password?: string | null;
  defaultDatabase: string | null;
  useTls: boolean;
  ssh: SshTunnelConfig | null;
  sshSecret?: string | null;
  readOnlyGuard: boolean;
  sortOrder?: number | null;
}

export interface ConnectionTestResult {
  ok: boolean;
  latencyMs: number;
  serverVersion: string | null;
  message: string;
}

export interface ExecuteQueryRequest {
  queryId: string;
  connectionId: string;
  database: string | null;
  sql: string;
  limit: number | null;
}

export type SortDirection = 'asc' | 'desc';

export interface BrowseTableRequest {
  queryId: string;
  connectionId: string;
  database: string;
  table: string;
  page: number;
  pageSize: number;
  sortColumn: string | null;
  sortDir: SortDirection | null;
}

export interface TableBrowseResult {
  readonly result: QueryResult;
  readonly page: number;
  readonly pageSize: number;
  readonly hasNextPage: boolean;
  readonly sortColumn: string | null;
  readonly sortDir: SortDirection | null;
}

export interface EstimateTableRowsRequest {
  connectionId: string;
  database: string;
  table: string;
  exact: boolean;
}

export interface TableRowCountResult {
  readonly count: string;
  readonly exact: boolean;
  readonly elapsedMs: number;
}

export type LogicalType =
  | 'integer'
  | 'unsigned'
  | 'decimal'
  | 'float'
  | 'boolean'
  | 'string'
  | 'datetime'
  | 'json'
  | 'array'
  | 'tuple'
  | 'binary'
  | 'other';

export interface ColumnMeta {
  readonly name: string;
  readonly rawType: string;
  readonly logicalType: LogicalType;
  readonly nullable: boolean;
}

export type QueryResultKind = 'rows' | 'affected';

export interface QueryStats {
  readonly elapsedMs: number;
  readonly rowCount: number;
  readonly affectedRows: number | null;
  readonly bytesRead: number | null;
  readonly rowsRead: number | null;
  readonly appliedLimit: number | null;
  readonly truncated: boolean;
}

/**
 * Immutable query result slice.
 * Always store via `shallowRef` + `freezeQueryResult` — never deep reactive.
 */
export interface QueryResult {
  readonly queryId: string;
  readonly kind: QueryResultKind;
  readonly columns: readonly ColumnMeta[];
  readonly rows: readonly (readonly (string | null)[])[];
  readonly stats: QueryStats;
  readonly executedSql: string;
}

export interface DatabaseInfo {
  readonly name: string;
  readonly charset: string | null;
  readonly tableCount: number | null;
}

export interface TableInfo {
  readonly name: string;
  readonly tableType: string;
  readonly engine: string | null;
  readonly approxRows: string | null;
  readonly comment: string | null;
}

export interface ColumnSchema {
  readonly name: string;
  readonly rawType: string;
  readonly nullable: boolean;
  readonly keyRole: string | null;
  readonly defaultValue: string | null;
  readonly extra: string | null;
  readonly comment: string | null;
}

export interface IndexSchema {
  readonly name: string;
  readonly columns: string;
  readonly indexType: string;
  readonly unique: boolean;
  readonly comment: string | null;
}

export interface TableSchema {
  readonly database: string;
  readonly table: string;
  readonly engine: string;
  readonly charsetOrCollation: string | null;
  readonly partitionBy: string | null;
  readonly orderBy: string | null;
  readonly primaryKey: string | null;
  readonly comment: string | null;
  readonly columns: readonly ColumnSchema[];
  readonly indexes: readonly IndexSchema[];
  readonly ddl: string;
}

export interface CachedColumnSnapshot {
  readonly name: string;
  readonly rawType: string;
  readonly comment: string | null;
}

export interface CachedTableSnapshot {
  readonly name: string;
  readonly comment: string | null;
  readonly columns: readonly CachedColumnSnapshot[];
}

export interface CachedDatabaseSnapshot {
  readonly name: string;
  readonly tables: readonly CachedTableSnapshot[];
}

export interface SchemaCacheSnapshot {
  readonly connectionId: string;
  readonly updatedAt: number;
  readonly databases: readonly CachedDatabaseSnapshot[];
}

export interface ScriptRoot {
  readonly id: string;
  readonly name: string;
  readonly path: string;
}

export type ScriptNodeKind = 'directory' | 'file';

export interface ScriptBinding {
  readonly path: string;
  readonly connectionId: string;
  readonly database: string | null;
}

export interface ScriptNode {
  readonly name: string;
  readonly path: string;
  readonly kind: ScriptNodeKind;
  readonly binding: ScriptBinding | null;
  readonly children: readonly ScriptNode[];
}

export interface QueryHistoryEntry {
  readonly id: string;
  readonly connectionId: string;
  readonly database: string | null;
  readonly sql: string;
  readonly elapsedMs: number;
  readonly rowCount: number | null;
  readonly status: string;
  readonly errorMessage: string | null;
  readonly executedAt: number;
}

export type ExportFormat = 'csv' | 'tsv' | 'jsonl' | 'json' | 'sqlInsert';
export type NullMode = 'empty' | 'literalNull';

export type ExportSource =
  | {
      readonly kind: 'sql';
      readonly database: string | null;
      readonly sql: string;
    }
  | {
      readonly kind: 'tableBrowse';
      readonly database: string;
      readonly table: string;
      readonly sortColumn: string | null;
      readonly sortDir: SortDirection | null;
    };

export interface ExportOptions {
  readonly format: ExportFormat;
  readonly includeBom: boolean;
  readonly includeHeader: boolean;
  readonly nullMode: NullMode;
  readonly jsonPreserveBigNumbers: boolean;
  readonly sqlTableName: string | null;
  readonly sqlBatchSize: number;
}

export interface ExportQueryRequest {
  readonly exportId: string;
  readonly connectionId: string;
  readonly source: ExportSource;
  readonly outputPath: string;
  readonly options: ExportOptions;
}

export interface WriteTextExportRequest {
  readonly outputPath: string;
  readonly content: string;
  readonly includeBom: boolean;
}

export interface ExportProgressEvent {
  readonly exportId: string;
  readonly rowsWritten: number;
  readonly bytesWritten: number;
  readonly elapsedMs: number;
  readonly status: 'running' | 'done' | 'cancelled' | 'error';
}

export interface ExportSummary {
  readonly exportId: string;
  readonly rowsWritten: number;
  readonly bytesWritten: number;
  readonly elapsedMs: number;
  readonly outputPath: string;
}

export interface ExplainQueryRequest {
  readonly queryId: string;
  readonly connectionId: string;
  readonly database: string | null;
  readonly sql: string;
}

export interface ExplainBadge {
  readonly level: 'danger' | 'warn' | 'positive';
  readonly label: string;
  readonly detail: string | null;
}

export interface MysqlExplainStep {
  readonly id: string | null;
  readonly selectType: string | null;
  readonly table: string;
  readonly accessType: string | null;
  readonly possibleKeys: string | null;
  readonly key: string | null;
  readonly keyLen: string | null;
  readonly rows: number | null;
  readonly filtered: number | null;
  readonly extra: string | null;
  readonly cost: string | null;
}

export interface ClickHouseEstimate {
  readonly parts: number;
  readonly marks: number;
  readonly rows: number;
  readonly tables: readonly string[];
}

export interface ExplainResult {
  readonly queryId: string;
  readonly engine: EngineType;
  readonly elapsedMs: number;
  readonly format: 'mysql_json' | 'mysql_table' | 'clickhouse_plan' | 'duckdb_plan';
  readonly warnings: readonly ExplainBadge[];
  readonly positives: readonly ExplainBadge[];
  readonly mysqlSteps: readonly MysqlExplainStep[];
  readonly clickhouseEstimate: ClickHouseEstimate | null;
  readonly planText: string | null;
  readonly rawText: string;
  readonly executedSql: string;
}

export interface TableStats {
  readonly engine: EngineType;
  readonly database: string;
  readonly table: string;
  readonly tableEngine: string | null;
  readonly approxRows: number | null;
  readonly exactRows: number | null;
  readonly dataBytes: number | null;
  readonly indexBytes: number | null;
  readonly totalBytes: number | null;
  readonly compressedBytes: number | null;
  readonly uncompressedBytes: number | null;
  readonly compressionRatio: number | null;
  readonly activeParts: number | null;
  readonly charsetOrCollation: string | null;
  readonly partitionBy: string | null;
  readonly orderBy: string | null;
  readonly comment: string | null;
  readonly elapsedMs: number;
}

export interface WorkspaceDraftTab {
  readonly id: string;
  readonly title: string;
  readonly connectionId: string;
  readonly database: string;
  readonly sql: string;
  readonly limit: number | null;
  readonly scriptPath: string | null;
  readonly isActive: boolean;
}

export interface WorkspaceDraftSnapshot {
  readonly tabs: readonly WorkspaceDraftTab[];
  readonly updatedAt: number;
}

export interface ClearLocalDataResult {
  readonly clearedHistory: number;
  readonly clearedDrafts: number;
}

export type DistributionMode = 'installer' | 'portable';
