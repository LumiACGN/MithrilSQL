import type { SortDirection } from './ipc';
import type { LimitOption, PageSizeOption, QueryMessage, SelectedCellRef } from './query';

export type ResultSubTab = 'grid' | 'messages' | 'quickSchema' | 'explain';
export type ResultViewMode = 'grid' | 'record';
export type SchemaSubTab = 'columns' | 'indexes' | 'ddl';

export interface ExecutedSnapshot {
  readonly sql: string;
  readonly connectionId: string;
  readonly database: string;
  readonly limit: LimitOption;
}

export interface TableBrowseState {
  database: string;
  table: string;
  page: number;
  pageSize: PageSizeOption;
  hasNextPage: boolean;
  sortColumn: string | null;
  sortDir: SortDirection | null;
  rowCountText: string | null;
  rowCountExact: boolean;
  countingRows: boolean;
}

export interface QueryTab {
  readonly id: string;
  readonly kind: 'query';
  mode: 'sql' | 'tableBrowse';
  title: string;
  connectionId: string;
  database: string;
  sql: string;
  scriptPath: string | null;
  savedSql: string | null;
  dirty: boolean;
  limit: LimitOption;
  lastExecutedSnapshot: ExecutedSnapshot | null;
  browseState: TableBrowseState | null;
  resultMaximized: boolean;
  isRunning: boolean;
  runningQueryId: string | null;
  runningElapsedMs: number;
  execTimeMs: number | null;
  activeSubTab: ResultSubTab;
  resultViewMode: ResultViewMode;
  recordRowIdx: number;
  frozenCols: number[];
  gridFilter: string;
  sortCol: number | null;
  sortDir: 'asc' | 'desc';
  selectedCell: SelectedCellRef | null;
  inspectorOpen: boolean;
  cursorLine: number;
  cursorCol: number;
  quickSchemaTable: string | null;
  messages: QueryMessage[];
}

export interface SchemaTab {
  readonly id: string;
  readonly kind: 'schema';
  title: string;
  connectionId: string;
  database: string;
  tableName: string;
  activeSubTab: SchemaSubTab;
}

export type WorkspaceTab = QueryTab | SchemaTab;
