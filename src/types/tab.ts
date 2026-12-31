import type { LimitOption, QueryMessage, SelectedCellRef } from './query';

export type ResultSubTab = 'grid' | 'messages' | 'quickSchema';
export type SchemaSubTab = 'columns' | 'indexes' | 'ddl';

export interface QueryTab {
  readonly id: string;
  readonly kind: 'query';
  title: string;
  connectionId: string;
  database: string;
  sql: string;
  scriptPath: string | null;
  savedSql: string | null;
  dirty: boolean;
  limit: LimitOption;
  isRunning: boolean;
  runningQueryId: string | null;
  runningElapsedMs: number;
  execTimeMs: number | null;
  activeSubTab: ResultSubTab;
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
