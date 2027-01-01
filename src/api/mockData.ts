import type {
  ColumnMeta,
  ConnectionConfig,
  DatabaseInfo,
  QueryResult,
  SchemaCacheSnapshot,
  ScriptNode,
  TableInfo,
  TableSchema,
} from '@/types/ipc';

export const MOCK_CONNECTIONS: ConnectionConfig[] = [
  {
    id: 'mysql-analytics',
    name: 'MySQL · Staging',
    engine: 'mysql',
    env: 'bi',
    color: null,
    host: '127.0.0.1',
    port: 64002,
    username: 'demo_reader',
    defaultDatabase: 'app_core',
    useTls: false,
    hasPassword: true,
    ssh: {
      enabled: true,
      host: 'bastion.example.com',
      port: 22,
      username: 'ops',
      authType: 'privateKey',
      privateKeyPath: '~/.ssh/id_ed25519',
    },
    readOnlyGuard: false,
    sortOrder: 1,
  },
  {
    id: 'mysql-prod',
    name: 'MySQL · Production',
    engine: 'mysql',
    env: 'prod',
    color: null,
    host: '198.51.100.10',
    port: 3306,
    username: 'app_readonly',
    defaultDatabase: 'service_ops',
    useTls: true,
    hasPassword: true,
    ssh: null,
    readOnlyGuard: true,
    sortOrder: 2,
  },
  {
    id: 'mysql-local',
    name: 'MySQL · Local',
    engine: 'mysql',
    env: 'local',
    color: null,
    host: '127.0.0.1',
    port: 3306,
    username: 'root',
    defaultDatabase: 'sandbox',
    useTls: false,
    hasPassword: true,
    ssh: null,
    readOnlyGuard: false,
    sortOrder: 3,
  },
  {
    id: 'ch-analytics',
    name: 'ClickHouse · Analytics',
    engine: 'clickhouse',
    env: 'bi',
    color: null,
    host: '127.0.0.1',
    port: 64001,
    username: 'default',
    defaultDatabase: 'analytics',
    useTls: false,
    hasPassword: true,
    ssh: {
      enabled: true,
      host: 'bastion.example.com',
      port: 22,
      username: 'ops',
      authType: 'privateKey',
      privateKeyPath: '~/.ssh/id_ed25519',
    },
    readOnlyGuard: false,
    sortOrder: 4,
  },
  {
    id: 'ch-test',
    name: 'ClickHouse · Test',
    engine: 'clickhouse',
    env: 'test',
    color: null,
    host: '203.0.113.20',
    port: 8123,
    username: 'analyst',
    defaultDatabase: 'events_lab',
    useTls: false,
    hasPassword: false,
    ssh: null,
    readOnlyGuard: false,
    sortOrder: 5,
  },
  {
    id: 'duck-local',
    name: 'DuckDB · Local Lab',
    engine: 'duckdb',
    env: 'local',
    color: null,
    host: ':memory:',
    port: 0,
    username: '',
    defaultDatabase: 'main',
    useTls: false,
    hasPassword: false,
    ssh: null,
    readOnlyGuard: false,
    sortOrder: 6,
  },
];

export const MOCK_DATABASES: Record<string, DatabaseInfo[]> = {
  'mysql-analytics': [
    { name: 'app_core', charset: 'utf8mb4', tableCount: 4 },
    { name: 'app_reporting', charset: 'utf8mb4', tableCount: 2 },
  ],
  'mysql-prod': [{ name: 'service_ops', charset: 'utf8mb4', tableCount: 3 }],
  'mysql-local': [{ name: 'sandbox', charset: 'utf8mb4', tableCount: 2 }],
  'ch-analytics': [
    { name: 'analytics', charset: null, tableCount: 3 },
    { name: 'system', charset: null, tableCount: 2 },
  ],
  'ch-test': [{ name: 'events_lab', charset: null, tableCount: 2 }],
  'duck-local': [{ name: 'main', charset: null, tableCount: 1 }],
};

export const MOCK_TABLES: Record<string, TableInfo[]> = {
  'mysql-analytics::app_core': [
    { name: 'pipeline_jobs', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '14820', comment: 'ETL 调度任务配置表' },
    { name: 'dim_product_catalog', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '4312', comment: '标准商品目录维表' },
    { name: 'sync_task_log', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '1892400', comment: '数据同步运行日志' },
    { name: 'v_active_jobs', tableType: 'VIEW', engine: null, approxRows: null, comment: '启用态任务视图' },
  ],
  'mysql-analytics::app_reporting': [
    { name: 'monthly_summary', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '92300', comment: '月度聚合汇总表' },
    { name: 'category_rules', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '640', comment: '行业类目规则' },
  ],
  'mysql-prod::service_ops': [
    { name: 'sys_alert_events', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '312040', comment: '核心告警事件表' },
    { name: 'worker_heartbeat', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '8420', comment: '节点心跳监控' },
    { name: 'audit_sql_log', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '192004', comment: 'SQL 审计记录' },
  ],
  'mysql-local::sandbox': [
    { name: 'test_orders', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '1000', comment: '本地测试订单' },
    { name: 'feature_flags', tableType: 'BASE TABLE', engine: 'InnoDB', approxRows: '24', comment: '特性开关' },
  ],
  'ch-analytics::analytics': [
    { name: 'dwd_sales_daily_ch', tableType: 'BASE TABLE', engine: 'ReplacingMergeTree', approxRows: '48291030', comment: '日级销售明细宽表' },
    { name: 'dws_brand_gmv_local', tableType: 'BASE TABLE', engine: 'SummingMergeTree', approxRows: '9102400', comment: '品牌 GMV 本地聚合表' },
    { name: 'dim_channel_dict', tableType: 'BASE TABLE', engine: 'MergeTree', approxRows: '184', comment: '渠道字典表' },
  ],
  'ch-analytics::system': [
    { name: 'query_log', tableType: 'SYSTEM', engine: 'MergeTree', approxRows: '1240800', comment: '查询执行日志' },
    { name: 'parts', tableType: 'SYSTEM', engine: 'SystemParts', approxRows: '412', comment: '分区数据片元数据' },
  ],
  'ch-test::events_lab': [
    { name: 'ods_order_items_ch', tableType: 'BASE TABLE', engine: 'ReplacingMergeTree', approxRows: '12840000', comment: '订单商品行明细' },
    { name: 'agg_sku_trend', tableType: 'BASE TABLE', engine: 'AggregatingMergeTree', approxRows: '890400', comment: 'SKU 趋势物化表' },
  ],
  'duck-local::main': [
    { name: 'events_parquet_lab', tableType: 'BASE TABLE', engine: 'DuckDB', approxRows: '42000', comment: '本地 Parquet / 内存分析表' },
  ],
};

export const MOCK_SCHEMAS: Record<string, TableSchema> = {
  pipeline_jobs: {
    database: 'app_core',
    table: 'pipeline_jobs',
    engine: 'InnoDB',
    charsetOrCollation: 'utf8mb4_0900_ai_ci',
    partitionBy: null,
    orderBy: null,
    primaryKey: 'tenant_id, job_type, job_name',
    comment: 'ETL 调度任务配置表',
    columns: [
      { name: 'trace_id', rawType: 'bigint unsigned', nullable: false, keyRole: 'IDX', defaultValue: '0', extra: null, comment: '64位全局追踪ID（高精度字符串防截断）' },
      { name: 'tenant_id', rawType: 'int unsigned', nullable: false, keyRole: 'PRI', defaultValue: null, extra: null, comment: '租户唯一标识 ID' },
      { name: 'job_type', rawType: 'varchar(16)', nullable: false, keyRole: 'PRI', defaultValue: "'f'", extra: null, comment: '任务类型 (f=fact, d=dim)' },
      { name: 'job_name', rawType: 'varchar(128)', nullable: false, keyRole: 'PRI', defaultValue: null, extra: null, comment: '目标任务表名' },
      { name: 'source_id', rawType: 'int', nullable: false, keyRole: null, defaultValue: '0', extra: null, comment: '源数据集 ID' },
      { name: 'source_table', rawType: 'varchar(128)', nullable: false, keyRole: 'MUL', defaultValue: null, extra: null, comment: '源数据表名' },
      { name: 'partition_monthly', rawType: 'tinyint(1)', nullable: false, keyRole: null, defaultValue: '0', extra: null, comment: '是否按月聚合分区' },
      { name: 'enabled', rawType: 'tinyint(1)', nullable: false, keyRole: 'MUL', defaultValue: '1', extra: null, comment: '调度启用标志' },
      { name: 'weight_ratio', rawType: 'decimal(18,4)', nullable: false, keyRole: null, defaultValue: '1.0000', extra: null, comment: '权重系数' },
      { name: 'fields', rawType: 'text', nullable: true, keyRole: null, defaultValue: null, extra: null, comment: '同步字段列表 (逗号分隔)' },
      { name: 'tags', rawType: 'text', nullable: true, keyRole: null, defaultValue: null, extra: null, comment: '清洗属性标签列表' },
      { name: 'extra_config', rawType: 'json', nullable: true, keyRole: null, defaultValue: null, extra: null, comment: '扩展 JSON 调度配置' },
      { name: 'updated_at', rawType: 'datetime(3)', nullable: false, keyRole: null, defaultValue: 'CURRENT_TIMESTAMP(3)', extra: 'on update CURRENT_TIMESTAMP(3)', comment: '最近更新时间' },
    ],
    indexes: [
      { name: 'PRIMARY', columns: 'tenant_id, job_type, job_name', indexType: 'BTREE', unique: true, comment: null },
      { name: 'idx_enabled', columns: 'enabled, source_table', indexType: 'BTREE', unique: false, comment: '调度扫描索引' },
      { name: 'idx_trace_id', columns: 'trace_id', indexType: 'BTREE', unique: true, comment: null },
    ],
    ddl: `CREATE TABLE \`app_core\`.\`pipeline_jobs\` (
  \`trace_id\` bigint unsigned NOT NULL DEFAULT '0' COMMENT '64位全局追踪ID（高精度字符串防截断）',
  \`tenant_id\` int unsigned NOT NULL COMMENT '租户唯一标识 ID',
  \`job_type\` varchar(16) NOT NULL DEFAULT 'f' COMMENT '任务类型 (f=fact, d=dim)',
  \`job_name\` varchar(128) NOT NULL COMMENT '目标任务表名',
  \`source_id\` int NOT NULL DEFAULT '0' COMMENT '源数据集 ID',
  \`source_table\` varchar(128) NOT NULL COMMENT '源数据表名',
  \`partition_monthly\` tinyint(1) NOT NULL DEFAULT '0' COMMENT '是否按月聚合分区',
  \`enabled\` tinyint(1) NOT NULL DEFAULT '1' COMMENT '调度启用标志',
  \`weight_ratio\` decimal(18,4) NOT NULL DEFAULT '1.0000' COMMENT '权重系数',
  \`fields\` text COMMENT '同步字段列表 (逗号分隔)',
  \`tags\` text COMMENT '清洗属性标签列表',
  \`extra_config\` json COMMENT '扩展 JSON 调度配置',
  \`updated_at\` datetime(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3) COMMENT '最近更新时间',
  PRIMARY KEY (\`tenant_id\`, \`job_type\`, \`job_name\`),
  UNIQUE KEY \`idx_trace_id\` (\`trace_id\`),
  KEY \`idx_enabled\` (\`enabled\`, \`source_table\`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci COMMENT='ETL 调度任务配置表';`,
  },
  dwd_sales_daily_ch: {
    database: 'analytics',
    table: 'dwd_sales_daily_ch',
    engine: 'ReplacingMergeTree(updated_at)',
    charsetOrCollation: null,
    partitionBy: 'toYYYYMM(event_date)',
    orderBy: '(brand_name, event_date, sku_id)',
    primaryKey: '(brand_name, event_date)',
    comment: '日级销售明细宽表',
    columns: [
      { name: 'event_date', rawType: 'Date', nullable: false, keyRole: 'PART', defaultValue: null, extra: null, comment: '业务日期 (按月分区)' },
      { name: 'brand_name', rawType: 'LowCardinality(String)', nullable: false, keyRole: 'SORT', defaultValue: null, extra: null, comment: '品牌标准名' },
      { name: 'sku_id', rawType: 'UInt64', nullable: false, keyRole: 'SORT', defaultValue: null, extra: null, comment: '商品 SKU 64位ID' },
      { name: 'gmv_amount', rawType: 'UInt64', nullable: false, keyRole: null, defaultValue: '0', extra: null, comment: '成交额 (分)' },
      { name: 'unit_price', rawType: 'Decimal(18, 4)', nullable: false, keyRole: null, defaultValue: '0.0000', extra: null, comment: '成交均价' },
      { name: 'channel_tags', rawType: 'Array(String)', nullable: false, keyRole: null, defaultValue: '[]', extra: null, comment: '渠道标签数组' },
      { name: 'top_shop', rawType: 'Tuple(String, UInt64)', nullable: false, keyRole: null, defaultValue: null, extra: null, comment: 'Top 店铺名称与成交额' },
      { name: 'updated_at', rawType: 'DateTime64(3)', nullable: false, keyRole: 'VER', defaultValue: 'now64(3)', extra: null, comment: '版本去重时间戳' },
    ],
    indexes: [
      { name: 'PARTITION BY', columns: 'toYYYYMM(event_date)', indexType: 'MergeTree Partition', unique: false, comment: '按月分区裁剪' },
      { name: 'ORDER BY', columns: '(brand_name, event_date, sku_id)', indexType: 'Sorting Key', unique: false, comment: '主排序键' },
      { name: 'PRIMARY KEY', columns: '(brand_name, event_date)', indexType: 'Sparse Primary Index', unique: false, comment: 'index_granularity = 8192' },
    ],
    ddl: `CREATE TABLE analytics.dwd_sales_daily_ch
(
    \`event_date\` Date COMMENT '业务日期 (按月分区)',
    \`brand_name\` LowCardinality(String) COMMENT '品牌标准名',
    \`sku_id\` UInt64 COMMENT '商品 SKU 64位ID',
    \`gmv_amount\` UInt64 DEFAULT 0 COMMENT '成交额 (分)',
    \`unit_price\` Decimal(18, 4) DEFAULT 0.0000 COMMENT '成交均价',
    \`channel_tags\` Array(String) DEFAULT [] COMMENT '渠道标签数组',
    \`top_shop\` Tuple(String, UInt64) COMMENT 'Top 店铺名称与成交额',
    \`updated_at\` DateTime64(3) DEFAULT now64(3) COMMENT '版本去重时间戳'
)
ENGINE = ReplacingMergeTree(updated_at)
PARTITION BY toYYYYMM(event_date)
ORDER BY (brand_name, event_date, sku_id)
PRIMARY KEY (brand_name, event_date)
SETTINGS index_granularity = 8192
COMMENT '日级销售明细宽表';`,
  },
};

export function getMockSchema(database: string, table: string): TableSchema {
  const found = MOCK_SCHEMAS[table];
  if (found) return found;
  return {
    database,
    table,
    engine: database === 'analytics' || database === 'events_lab' ? 'MergeTree' : 'InnoDB',
    charsetOrCollation: database === 'analytics' || database === 'events_lab' ? null : 'utf8mb4_0900_ai_ci',
    partitionBy: database === 'analytics' || database === 'events_lab' ? 'toYYYYMM(created_at)' : null,
    orderBy: database === 'analytics' || database === 'events_lab' ? '(id, created_at)' : null,
    primaryKey: 'id',
    comment: '表结构示例 (在桌面端连接真实数据库查看)',
    columns: [
      { name: 'id', rawType: 'bigint unsigned', nullable: false, keyRole: 'PRI', defaultValue: null, extra: 'auto_increment', comment: '主键' },
      { name: 'name', rawType: 'varchar(128)', nullable: false, keyRole: 'MUL', defaultValue: null, extra: null, comment: '名称' },
      { name: 'payload', rawType: 'json', nullable: true, keyRole: null, defaultValue: null, extra: null, comment: '扩展 JSON' },
      { name: 'created_at', rawType: 'datetime(3)', nullable: false, keyRole: null, defaultValue: 'CURRENT_TIMESTAMP(3)', extra: null, comment: '创建时间' },
    ],
    indexes: [{ name: 'PRIMARY', columns: 'id', indexType: 'BTREE', unique: true, comment: null }],
    ddl: `CREATE TABLE \`${database}\`.\`${table}\` (\n  \`id\` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '主键',\n  \`name\` varchar(128) NOT NULL COMMENT '名称',\n  \`payload\` json DEFAULT NULL COMMENT '扩展 JSON',\n  \`created_at\` datetime(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),\n  PRIMARY KEY (\`id\`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;`,
  };
}

const BRANDS = [
  'AstralCraft', 'Starlight', 'NordicBrew', 'KuroTech', 'Celeste', 'Solstice',
  'Valkyrie', 'LumiaWorks', 'AetherLab', 'FrostPeak', 'PrismCo', 'NebulaHQ',
];
const OWNERS = ['data_eng', 'platform_ops', 'etl_runner', 'analytics_core', 'growth_eng'];
const ENVS = ['prod', 'staging', 'canary', 'dev'];
const CHANNELS = ['Web_Direct', 'Mobile_App', 'Partner_API', 'Live_Stream', 'VIP_Member', 'CrossBorder', 'Referral'];
const TAGS_POOL = [
  'SKU件数,渠道分类,区域,规格,套装类型',
  'Platform,Channel,Brand,SubCategory,Region',
  '店铺分类,一级类目,二级类目,核心标签,等级',
  'uid,create_time,link,likes,comments,bookmarks',
  '色号,属性,规格,编号,净含量',
  '系列,分类,来源,是否赠品,是否跨境',
];

function createMysqlWideResult(queryId: string, limit: number | null, executedSql: string): QueryResult {
  const columns: ColumnMeta[] = [
    { name: 'trace_id', rawType: 'bigint unsigned', logicalType: 'unsigned', nullable: false },
    { name: 'tenant_id', rawType: 'int unsigned', logicalType: 'unsigned', nullable: false },
    { name: 'job_type', rawType: 'varchar(16)', logicalType: 'string', nullable: false },
    { name: 'job_name', rawType: 'varchar(128)', logicalType: 'string', nullable: false },
    { name: 'source_id', rawType: 'int', logicalType: 'integer', nullable: false },
    { name: 'source_table', rawType: 'varchar(128)', logicalType: 'string', nullable: false },
    { name: 'partition_monthly', rawType: 'tinyint(1)', logicalType: 'boolean', nullable: false },
    { name: 'enabled', rawType: 'tinyint(1)', logicalType: 'boolean', nullable: false },
    { name: 'weight_ratio', rawType: 'decimal(18,4)', logicalType: 'decimal', nullable: false },
    { name: 'batch_size', rawType: 'int', logicalType: 'integer', nullable: false },
    { name: 'priority', rawType: 'varchar(16)', logicalType: 'string', nullable: false },
    { name: 'owner', rawType: 'varchar(32)', logicalType: 'string', nullable: true },
    { name: 'region', rawType: 'varchar(16)', logicalType: 'string', nullable: true },
    { name: 'fields', rawType: 'text', logicalType: 'string', nullable: true },
    { name: 'tags', rawType: 'text', logicalType: 'string', nullable: true },
    { name: 'extra_config', rawType: 'json', logicalType: 'json', nullable: true },
    { name: 'remark', rawType: 'varchar(255)', logicalType: 'string', nullable: true },
    { name: 'updated_at', rawType: 'datetime(3)', logicalType: 'datetime', nullable: false },
  ];

  const totalAvailable = 1000;
  const count = limit === null ? totalAvailable : Math.min(limit, totalAvailable);
  const rows: (string | null)[][] = new Array(count);

  for (let i = 0; i < count; i++) {
    const brand = BRANDS[i % BRANDS.length]!;
    const suffix = i >= BRANDS.length ? `_${Math.floor(i / BRANDS.length)}` : '';
    const tb = `${brand.toLowerCase()}${suffix}`;
    const bigTrace = (9007199254740993000n + BigInt(i * 137)).toString();
    const tenantId = String(1024 + (i % 64) * 19);
    const weight = `${(1 + (i % 45) * 0.125).toFixed(4)}`;
    const day = String(1 + (i % 28)).padStart(2, '0');
    const hr = String(i % 24).padStart(2, '0');
    const min = String((i * 7) % 60).padStart(2, '0');
    const ms = String((i * 31) % 1000).padStart(3, '0');
    const cfg = JSON.stringify({
      retry: (i % 4) + 1,
      priority: i % 3 === 0 ? 'high' : 'normal',
      env: ENVS[i % ENVS.length],
      cache: i % 2 === 0,
      notify: i % 5 === 0 ? ['alerts@example.com'] : [],
      partition: i % 2 === 0 ? 'month' : 'day',
    });

    rows[i] = [
      bigTrace,
      tenantId,
      i % 7 === 0 ? 'd' : 'f',
      tb,
      i % 4 === 0 ? '0' : String(5000 + (i % 30)),
      i % 3 === 0 ? `${tb}_v2` : tb,
      i % 5 === 0 ? '1' : '0',
      i % 11 === 0 ? '0' : '1',
      weight,
      String(((i % 10) + 1) * 1000),
      i % 3 === 0 ? 'P0' : i % 3 === 1 ? 'P1' : 'P2',
      i % 9 === 0 ? null : OWNERS[i % OWNERS.length]!,
      i % 13 === 0 ? '' : ['us-east-1', 'eu-west-1', 'ap-east-1'][i % 3]!,
      'id,tenant_id,channel,brand_id,item_id,title,price,origin_price,status,updated_at',
      TAGS_POOL[i % TAGS_POOL.length]!,
      i % 14 === 0 ? null : cfg,
      i % 6 === 0 ? null : i % 6 === 1 ? '' : `Auto-scheduled job #${i + 1}`,
      `2026-12-${day} ${hr}:${min}:12.${ms}`,
    ];
  }

  return {
    queryId,
    kind: 'rows',
    columns,
    rows,
    stats: {
      elapsedMs: 28 + Math.floor(Math.random() * 19),
      rowCount: count,
      affectedRows: null,
      bytesRead: null,
      rowsRead: null,
      appliedLimit: limit,
      truncated: limit !== null && totalAvailable > limit,
    },
    executedSql,
  };
}

function createClickHouseResult(queryId: string, limit: number | null, executedSql: string): QueryResult {
  const columns: ColumnMeta[] = [
    { name: 'brand_name', rawType: 'LowCardinality(String)', logicalType: 'string', nullable: false },
    { name: 'ym', rawType: 'UInt32', logicalType: 'unsigned', nullable: false },
    { name: 'sku_id', rawType: 'UInt64', logicalType: 'unsigned', nullable: false },
    { name: 'total_gmv', rawType: 'UInt64', logicalType: 'unsigned', nullable: false },
    { name: 'order_cnt', rawType: 'UInt64', logicalType: 'unsigned', nullable: false },
    { name: 'avg_price', rawType: 'Decimal(18, 4)', logicalType: 'decimal', nullable: false },
    { name: 'channel_tags', rawType: 'Array(String)', logicalType: 'array', nullable: false },
    { name: 'top_shop', rawType: 'Tuple(String, UInt64)', logicalType: 'tuple', nullable: false },
    { name: 'note', rawType: 'Nullable(String)', logicalType: 'string', nullable: true },
    { name: 'last_sync', rawType: 'DateTime64(3)', logicalType: 'datetime', nullable: false },
  ];

  const totalAvailable = 500;
  const count = limit === null ? totalAvailable : Math.min(limit, totalAvailable);
  const rows: (string | null)[][] = new Array(count);

  for (let i = 0; i < count; i++) {
    const brand = BRANDS[i % BRANDS.length]!;
    const ym = `2026${String(1 + (i % 12)).padStart(2, '0')}`;
    const sku = (18446744073709000000n - BigInt(i * 997)).toString();
    const gmv = (18492034812n - BigInt(i * 19234100)).toString();
    const orders = String(Math.max(1200, 428910 - i * 710));
    const avgPrice = `${(89.5 + (i % 80) * 12.25).toFixed(4)}`;
    const tags = JSON.stringify([
      CHANNELS[i % CHANNELS.length],
      CHANNELS[(i + 2) % CHANNELS.length],
      CHANNELS[(i + 4) % CHANNELS.length],
    ]);
    const shopTuple = `('${brand}_Official', ${Math.max(10000, 920400 - i * 1120)})`;
    const day = String(1 + (i % 28)).padStart(2, '0');
    const ms = String((i * 43) % 1000).padStart(3, '0');

    rows[i] = [
      brand,
      ym,
      sku,
      gmv,
      orders,
      avgPrice,
      tags,
      shopTuple,
      i % 5 === 0 ? null : i % 5 === 1 ? '' : `partition_2026_${String(1 + (i % 12)).padStart(2, '0')}`,
      `2026-12-${day} 14:${String(i % 60).padStart(2, '0')}:11.${ms}`,
    ];
  }

  return {
    queryId,
    kind: 'rows',
    columns,
    rows,
    stats: {
      elapsedMs: 16 + Math.floor(Math.random() * 14),
      rowCount: count,
      affectedRows: null,
      bytesRead: 50_541_363,
      rowsRead: 1_240_800,
      appliedLimit: limit,
      truncated: limit !== null && totalAvailable > limit,
    },
    executedSql,
  };
}

export function createMockQueryResult(
  connectionId: string,
  queryId: string,
  limit: number | null,
  executedSql: string,
): QueryResult {
  const conn = MOCK_CONNECTIONS.find((c) => c.id === connectionId);
  if (conn?.engine === 'clickhouse') {
    return createClickHouseResult(queryId, limit, executedSql);
  }
  if (conn?.engine === 'duckdb') {
    return {
      queryId,
      kind: 'rows',
      columns: [
        { name: 'id', rawType: 'BIGINT', logicalType: 'integer', nullable: false },
        { name: 'engine', rawType: 'VARCHAR', logicalType: 'string', nullable: false },
        { name: 'tags', rawType: 'VARCHAR[]', logicalType: 'array', nullable: true },
        { name: 'meta', rawType: 'STRUCT(mode VARCHAR, zero_disk BOOLEAN)', logicalType: 'tuple', nullable: true },
      ],
      rows: [
        ['9007199254740993', 'DuckDB', '["parquet","json"]', '{"mode":"embedded","zero_disk":true}'],
        ['9007199254740994', 'DuckDB', '["olap","local"]', '{"mode":"in-memory","zero_disk":true}'],
      ],
      stats: {
        elapsedMs: 3,
        rowCount: 2,
        affectedRows: null,
        bytesRead: null,
        rowsRead: null,
        appliedLimit: limit,
        truncated: false,
      },
      executedSql,
    };
  }
  return createMysqlWideResult(queryId, limit, executedSql);
}

export const MOCK_SCRIPT_TREE: ScriptNode[] = [
  {
    name: 'pipelines',
    path: '/demo-scripts/pipelines',
    kind: 'directory',
    binding: null,
    children: [
      {
        name: 'pipeline_jobs.sql',
        path: '/demo-scripts/pipelines/pipeline_jobs.sql',
        kind: 'file',
        binding: { path: '/demo-scripts/pipelines/pipeline_jobs.sql', connectionId: 'mysql-analytics', database: 'app_core' },
        children: [],
      },
      {
        name: 'sync_health_check.sql',
        path: '/demo-scripts/pipelines/sync_health_check.sql',
        kind: 'file',
        binding: { path: '/demo-scripts/pipelines/sync_health_check.sql', connectionId: 'mysql-analytics', database: 'app_core' },
        children: [],
      },
    ],
  },
  {
    name: 'clickhouse',
    path: '/demo-scripts/clickhouse',
    kind: 'directory',
    binding: null,
    children: [
      {
        name: 'sales_gmv_agg.sql',
        path: '/demo-scripts/clickhouse/sales_gmv_agg.sql',
        kind: 'file',
        binding: { path: '/demo-scripts/clickhouse/sales_gmv_agg.sql', connectionId: 'ch-analytics', database: 'analytics' },
        children: [],
      },
      {
        name: 'parts_health.sql',
        path: '/demo-scripts/clickhouse/parts_health.sql',
        kind: 'file',
        binding: { path: '/demo-scripts/clickhouse/parts_health.sql', connectionId: 'ch-test', database: 'events_lab' },
        children: [],
      },
    ],
  },
  {
    name: 'ops',
    path: '/demo-scripts/ops',
    kind: 'directory',
    binding: null,
    children: [
      {
        name: 'prod_alert_audit.sql',
        path: '/demo-scripts/ops/prod_alert_audit.sql',
        kind: 'file',
        binding: { path: '/demo-scripts/ops/prod_alert_audit.sql', connectionId: 'mysql-prod', database: 'service_ops' },
        children: [],
      },
    ],
  },
];

export const MOCK_SCRIPT_CONTENTS: Record<string, string> = {
  '/demo-scripts/pipelines/pipeline_jobs.sql': `-- 光标放在任意语句块内按 Ctrl+Enter 即可智能执行该段
-- 提示：注释中包含 "-- slow" 可体验执行中按 Esc 中止查询
SELECT
  trace_id,
  tenant_id,
  job_type,
  job_name,
  source_table,
  weight_ratio,
  fields,
  tags,
  extra_config,
  updated_at
FROM app_core.pipeline_jobs
WHERE enabled = 1
ORDER BY tenant_id ASC
LIMIT 200;

-- 第二段语句：统计启用态任务
SELECT job_type, COUNT(*) AS cnt
FROM app_core.pipeline_jobs
WHERE enabled = 1
GROUP BY job_type;`,
  '/demo-scripts/pipelines/sync_health_check.sql': `SELECT tenant_id, job_name, source_table, partition_monthly, enabled
FROM app_core.pipeline_jobs
WHERE job_type = 'f'
  AND partition_monthly = 0
ORDER BY updated_at DESC;`,
  '/demo-scripts/clickhouse/sales_gmv_agg.sql': `-- ClickHouse HTTP 8123 · 流式 JSONCompactEachRowWithNamesAndTypes
SELECT
  brand_name,
  toYYYYMM(event_date) AS ym,
  sku_id,
  sum(gmv_amount) AS total_gmv,
  count() AS order_cnt,
  avg(unit_price) AS avg_price,
  groupUniqArray(3)(channel_tags) AS channel_tags,
  any(top_shop) AS top_shop,
  max(updated_at) AS last_sync
FROM analytics.dwd_sales_daily_ch
WHERE event_date >= today() - 30
GROUP BY brand_name, ym, sku_id
ORDER BY total_gmv DESC;`,
  '/demo-scripts/clickhouse/parts_health.sql': `SELECT database, table, count() AS part_cnt, sum(bytes_on_disk) AS bytes
FROM system.parts
WHERE active = 1
GROUP BY database, table
ORDER BY bytes DESC;`,
  '/demo-scripts/ops/prod_alert_audit.sql': `-- [PROD] 只读审计脚本（执行写操作会触发二次确认）
SELECT id, job_name, status, duration_ms, created_at
FROM service_ops.sys_alert_events
WHERE status != 'OK'
ORDER BY created_at DESC
LIMIT 100;`,
};

export function createMockSchemaSnapshot(connectionId: string): SchemaCacheSnapshot {
  const dbs = MOCK_DATABASES[connectionId] ?? [];
  return {
    connectionId,
    updatedAt: Date.now(),
    databases: dbs.map((db) => {
      const tables = MOCK_TABLES[`${connectionId}::${db.name}`] ?? [];
      return {
        name: db.name,
        tables: tables.map((tb) => {
          const schema = getMockSchema(db.name, tb.name);
          return {
            name: tb.name,
            comment: tb.comment,
            columns: schema.columns.map((c) => ({
              name: c.name,
              rawType: c.rawType,
              comment: c.comment,
            })),
          };
        }),
      };
    }),
  };
}
