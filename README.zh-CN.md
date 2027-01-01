<p align="center">
  <img src="./docs/banner.png" alt="MithrilSQL Banner" width="100%" />
</p>

<h1 align="center">✦ MithrilSQL</h1>

<p align="center">
  <strong>轻若秘银 · 快如星辉</strong><br />
  面向 <strong>MySQL 5.7/8.x</strong>、<strong>ClickHouse</strong> 与<strong>嵌入式 DuckDB</strong> 的超轻量、极低内存桌面端 SQL 客户端
</p>

<p align="center">
  <a href="./README.md">English</a> | <strong>简体中文</strong>
</p>

<p align="center">
  <a href="https://github.com/LumiACGN/MithrilSQL/releases"><img src="https://img.shields.io/badge/version-v0.6.4-7DD3FC?style=flat-square" alt="Version v0.6.4" /></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-6EE7B7?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Rust-stable-CE422B?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Vue-3.5-4FC08D?style=flat-square&logo=vuedotjs&logoColor=white" alt="Vue 3.5" />
  <img src="https://img.shields.io/badge/MySQL-5.7%20%2F%208.x-4479A1?style=flat-square&logo=mysql&logoColor=white" alt="MySQL" />
  <img src="https://img.shields.io/badge/ClickHouse-HTTP%208123-FFCC01?style=flat-square&logo=clickhouse&logoColor=111" alt="ClickHouse" />
  <img src="https://img.shields.io/badge/DuckDB-Embedded-14B8A6?style=flat-square&logo=duckdb&logoColor=white" alt="DuckDB" />
  <img src="https://img.shields.io/badge/platform-Windows%20x64%20%7C%20macOS%20%7C%20Linux-93C5FD?style=flat-square" alt="Platforms" />
  <a href="https://github.com/LumiACGN/MithrilSQL/actions/workflows/ci.yml"><img src="https://github.com/LumiACGN/MithrilSQL/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
</p>

---

## 为什么做 MithrilSQL？

受够了打开一次传统 JVM 客户端（如 DBeaver）动辄等待好几秒、空闲常驻吃掉 **600 MB–1.2 GB+ 内存**、拖宽表还卡顿吗？

**MithrilSQL** 用 **Tauri v2 + Rust + Vue 3 + CodeMirror 6 + 行列双向虚拟滚动** 替代沉重底座：启动秒开，即使内嵌完整 DuckDB 分析引擎，空闲常驻内存也仅约 **38–50 MB**，万行宽表横向/纵向滚动保持 60fps 丝滑。

| 对比维度 | MithrilSQL | 传统 JVM 客户端（如 DBeaver） | 常见 Electron 客户端 |
| :--- | :--- | :--- | :--- |
| **空闲内存占用（RSS）** | **约 38–50 MB**（`v0.6.3` 含 DuckDB 实测） | 600 MB – 1.2 GB+ | 200 – 450 MB |
| **冷启动速度** | 亚秒级原生 WebView2 启动 | 数秒（JVM 预热） | 1.5 – 4 秒 |
| **运行环境依赖** | **免装 JDK / Node / Rust**（仅需系统内置 WebView2） | 需自带或安装 JRE | 内置完整 Chromium |
| **宽表渲染性能** | **行列双向虚拟滚动**（`shallowRef` + `Object.freeze`） | 重量级 Java 表格组件 | DOM 节点多时易卡顿 |
| **Windows 安装包体积** | **约 11.9 MB**（不含 DuckDB 版约 3.8 MB） | 100 – 150 MB+ | 80 – 150 MB+ |

---

## 视觉与主题展示

三套主题全部基于纯 CSS 变量、1px 银辉细线与静态内联 SVG 实现——**全仓零 `backdrop-filter: blur()`，零常驻循环高耗能动画**。

### `Mithril` 秘银星穹（默认 · 冷锻秘银 × 二次元现代战术 HUD）
<p align="center">
  <img src="./docs/preview-mithril.jpg" alt="MithrilSQL Mithril 主题" width="100%" />
</p>

### `Dark` 夜影极简（纯中性低干扰专注模式）
<p align="center">
  <img src="./docs/preview-dark.jpg" alt="MithrilSQL Dark 主题" width="100%" />
</p>

### `Light` 蔚蓝铂银（清透耐看的浅色办公风）
<p align="center">
  <img src="./docs/preview-light.jpg" alt="MithrilSQL Light 主题" width="100%" />
</p>

### Mithril Transmuter 秘银文本转换工作台（`Ctrl + Shift + T`）
<p align="center">
  <img src="./docs/preview-transmuter.jpg" alt="MithrilSQL 文本转换工作台" width="100%" />
</p>

<!-- 可选补充截图占位（放入 ./docs/ 后取消注释即可）：
- ./docs/preview-query-grid.jpg（查询结果集与冻结列 / 单元格检视抽屉实拍）
- ./docs/preview-stealth-mode.jpg（一键「办公极简模式」投屏效果实拍）
-->

> **一键「办公极简模式（Stealth Mode）」**
> 平时自己写 SQL 享受秘银星环与战术 HUD 的仪式感；开会投屏或职场代码评审时，点右上角主题菜单一键开启 **办公极简模式**（或 `Ctrl+K` 搜 Stealth），立刻隐藏底纹网格、L 型角标、斜切角与 `✦` 氛围文案，秒变严肃克制的极客终端，零布局塌陷。

---

## 核心能力全景

### 1. 三引擎原生融合
- **MySQL 5.7 / 8.x**：基于 `mysql_async` + 纯 Rust `rustls`，Windows 下零 OpenSSL 依赖。
- **ClickHouse（HTTP 8123）**：流式读取 `JSONCompactEachRowWithNamesAndTypes` + gzip，完整保留 `Array`、`Tuple`、`Map`、`LowCardinality`、`DateTime64` 与扫描统计；凭据经 `X-ClickHouse-User` / `X-ClickHouse-Key` Header 传递，绝不拼在 URL 里。
- **嵌入式 DuckDB**：静态编译内置 `parquet` / `json` 扩展，直连本地 `.duckdb` 文件、`:memory:` 内存库，或直接分析 Parquet / CSV / JSON 文件。内置 `memory_limit = 512MB`、`threads = clamp(cpus/2, 2, 4)`、`autoinstall/autoload = false`、溢出临时目录指向 `AppData\Local`，文件库闲置 3 分钟自动释放句柄，防止在 Windows 上长期锁死 `.duckdb` 文件。
- **高精度数值零截断**：`BIGINT`、`DECIMAL`、`Int64`、`UInt64`、`HUGEINT`、`UHUGEINT` 全链路以字符串配合列类型元数据传前端，绝不转为 JS `Number` 丢精度。

### 2. 反 OOM 查询引擎与 60fps 极速结果表
- **A+B 混用防爆内存（不强改用户 SQL）**：ClickHouse 附带 `max_result_rows={limit+1}` 与 `result_overflow_mode=break`；MySQL / DuckDB 流式逐行读取硬熔断（MySQL 截断后立即发 `KILL QUERY` 并销毁脏连接，绝不污染连接池）。
- **结果栏快照刷新（`↻`）**：严格重跑生成当前结果的那份快照 SQL（`lastExecutedSnapshot`），即使上方编辑器改 SQL 改到一半，也不会误跑半成品。
- **分场景三态表头排序**：自由 SQL 标签页走前端本地类型感知排序（`BigInt` / 小数精准比较，`NULL` 始终置底，截断时显示 `仅当前 N 行本地排序` 提示）；单表浏览标签页走服务端防注入安全 `ORDER BY` 并重置回第 1 页。
- **无 `COUNT(*)` 轻分页**：单表浏览按 `LIMIT {pageSize + 1} OFFSET ...` 零负担翻页，按需点击再执行估算/精确总行数统计。
- **宽表阅读三件套 + 效率小功能**：
  - **冻结列**：任意列与左侧 `#` 行号列独立固定，横向滚动几十列也不会被虚拟滚动卸载。
  - **列名快速定位（`Ctrl + Shift + F`）**：按列名与缓存注释模糊搜索，`Enter` 横向平滑定位并闪动高亮。
  - **单行竖向透视**：双击行号 `#` 即可纵向展开宽表字段，支持过滤、仅看非空、上下翻行及内联解码预览。
  - **框选实时聚合统计**：拖选或 `Shift+Click` 矩形框选，状态栏实时显示数值 `Sum / Avg / Min / Max` 或文本 `非空 / 去重`。
  - **右键快捷复制**：支持 `TSV`（`Ctrl+C` 直贴 Excel / 飞书）、去重 `SQL IN (...)`、`JSON`、`Markdown` 表格，纯内存生成。
  - **双击自适应列宽 & 结果区最大化**：只采样当前视口可见行（O(1) 耗时），一键折叠编辑器全屏看宽表。
- **Rust 后端流式大表导出**：支持 `CSV`（**默认添加 UTF-8 BOM**，Windows Excel 打开中文不乱码）、`TSV`、`JSONL`、`JSON` 与分批 `SQL INSERT`，经 Rust `BufWriter` 逐行直写用户指定文件，零前端内存缓冲，支持随时取消并自动删除半成品残文件。

### 3. 秘银文本转换引擎（Mithril Transmuter）
- **零点击单元格自动解析**：点选结果集里的 JSON、PHP 序列化、Base64、JWT、时间戳或压缩字段，右侧抽屉自动嗅探并呈现解码视图。
- **“剥洋葱”多层链式解码**：面对 `RAW › Base64 › PHP › JSON` 等嵌套字段，点一下继续剥离，点面包屑任意节点无损回退；右上角 `↗` 一键带入独立转换台。
- **独立转换工作台（`Ctrl + Shift + T`）**：左右实时转换、一键 `⇄` 互换、复用只读 CodeMirror 6 高亮折叠与 `Ctrl+F` 查找。
- **纯内存阅后即焚**：100% 仅存易失内存，**零落盘、零日志泄露**，关闭或清空即擦除缓冲区并销毁编辑器实例；大于 256 KB 的文本及二进制运算自动卸载至 Rust 后台线程。

<details>
<summary><strong>展开查看全部 17 个声明式内置 Codec 插件</strong></summary>

| 分类 | 插件 | 核心能力 |
| :--- | :--- | :--- |
| **结构与序列化** | JSON / 转义 JSON | 格式化（2/4 空格、Key 排序）、压缩、去转义/加转义、`\uXXXX` 转中文 |
| | PHP 序列化（双向） | JSON ↔ PHP 互转，字符串长度严格按 **UTF-8 字节长（`TextEncoder`）** 计算，中文与 Emoji 100% 兼容真实 PHP |
| | ClickHouse 复合字面量 | 美化单行 `Array [...]`、`Tuple (...)`、`Map {...}` 缩进结构 |
| | QueryString | URL 查询串（`k=v&...`）与 JSON 互转 |
| | XML | 轻量缩进格式化 |
| | 分隔符长列表 | 自动嗅探逗号/竖线/分号串，支持按行编号拆解、去重排序或转 SQL `IN` |
| **时间与数值** | Unix 时间戳（双向） | 自动识别 10/13/16/19 位（本地时间、UTC ISO-8601、相对时间）；日期反向生成时间戳 |
| | 整型 IPv4（双向） | MySQL `INET_ATON` / ClickHouse `IPv4StringToNum` ↔ 点分十进制互转 |
| | 位掩码 | 整数展开为二进制 Bit Flag 对照视图 |
| | 字节换算 | 自动换算 `B / KB / MB / GB / TB` |
| **编解码与压缩** | JWT Token | 拆分 Header + Payload，自动转换 `iat`/`exp`/`nbf` 并标识有效/已过期 |
| | Gzip / Zlib | 自动识别 Base64/Hex `1F 8B` / `78 9C`（Rust 执行，内置 **10 MB 防解压炸弹上限**） |
| | URL / Unicode / HTML 实体 | 双向编解码（纯字符串替换，严禁使用 DOM `innerHTML`） |
| | Hex & Binary UUID | `0x...` 十六进制 ↔ UTF-8；MySQL `BINARY(16)` 32 位 Hex ↔ 标准带横杠 UUID |
| | Base64 / Base64URL | UTF-8 中文无损双向编解码，解码产物自动参与链式嗅探 |
| **SQL 效率助手** | SQL `IN` 列表生成器 | 自动清洗空行、去重、安全转义单引号，一键生成字符串或数值型 `IN (...)` |
| | 哈希摘要 | MD5 / SHA-1 / SHA-256（大小写切换），由 Rust 后台计算 |

</details>

### 4. 生产安全护盾与极客工作流
- **连接级只读模式**：侧栏与顶栏醒目展示 `RO` 锁定徽章，Rust 层拦截写操作/DDL（无视前置注释与多语句拼接）；DuckDB 额外启用引擎级 **`AccessMode::ReadOnly`**，可与外部只读进程安全共享文件。
- **危险 SQL 二次拦截弹窗**：词法扫描自动跳过字符串与注释，精准拦截 `DROP`、`TRUNCATE`、无 `WHERE` 或 `WHERE 1=1` 的 `UPDATE`/`DELETE`、DuckDB 文件写入/扩展语句（`COPY ... TO`、`EXPORT DATABASE`、`ATTACH`、`INSTALL`、`LOAD`），以及 `PROD` 环境下的写入操作；极高危生产操作需输入目标库名/表名方可解锁。
- **三引擎 `EXPLAIN` 可视化**：MySQL 优先 `EXPLAIN FORMAT=JSON`（低版本自动回退标准 `EXPLAIN` 并标注全表扫描/filesort 警示）；ClickHouse 联动 `EXPLAIN PLAN indexes=1` 与 `EXPLAIN ESTIMATE`（直观展示 Parts/Marks/Rows 预估）；DuckDB 支持纯规划 `EXPLAIN`。
- **本地 `.sql` 脚本树**：直接映射真实文件夹（新建、内联重命名、删除、绑定默认连接/库），天然适配 Git 同步。
- **内置纯 Rust SSH 隧道（`russh`）**：支持私钥（含 `~` 展开与口令）/ 密码转发，内置 `~/.ssh/known_hosts` + TOFU SHA-256 主机指纹校验与变更拦截。
- **草稿自动恢复 & 0ms 本地补全**：查询 Tab 元信息与 SQL 草稿 1.5s 防抖保存至 `AppData`（绝不保存查询结果与密码）；Schema 缓存异步写入本地 SQLite，CodeMirror 6 补全 0ms 响应不卡光标。

---

## 隐私与安全架构宣言

MithrilSQL 采用类似“游戏存档”的物理隔离设计：

- **运行期数据物理隔离**：
  - 连接元数据、偏好设置、查询历史（保留最新 2,000 条）、脚本绑定与 SQL 草稿存入 **`AppData\Roaming\io.mithrilsql.desktop\mithrilsql.db`**。
  - 可重建的 Schema 补全缓存与 DuckDB 临时溢出目录存入 **`AppData\Local\io.mithrilsql.desktop\`**。
  - **绝不**向项目源码目录或 `mithrilsql.exe` 同级目录写入任何文件。
- **凭据交由系统密钥链**：数据库密码与 SSH 口令全部经由 `keyring`（Windows 凭据管理器 / macOS Keychain / Secret Service）加密托管，绝不明文落盘、绝不进日志。
- **严防 XSS 与路径穿越**：全前端 **0 处 `v-html` / `innerHTML`**（覆盖表格、透视视图、Transmuter、EXPLAIN、危险 SQL 弹窗及远程更新日志）；所有 `.sql` 脚本读写均经 `canonicalize` + 根目录越界校验。
- **零遥测、零云端上传**：唯一的外网请求是启动 3 秒后的非阻塞 GitHub Releases 静默更新检查（8s 超时，断网或纯内网自动静默跳过，绝不弹窗打扰）。

---

## 下载与零门槛使用

前往 [GitHub Releases](https://github.com/LumiACGN/MithrilSQL/releases/latest) 获取最新版本：

| 发行包 | 体积（参考 `v0.6.3`） | 适用场景 | 应用内更新 |
| :--- | :--- | :--- | :--- |
| **`MithrilSQL_0.6.4_x64-setup.exe`** | 约 11.9 MB | 日常长期使用（NSIS **当前用户安装，无需管理员权限**） | 支持（被动下载、minisign 验签并自动重启） |
| **`MithrilSQL_0.6.4_windows_x64_portable.zip`** | 约 16.8 MB | 受限办公电脑 / U 盘随身携带（解压即运行单个 `mithrilsql.exe`） | **支持一键原地自动更新**（目录可写时自动下载、验签、原子替换并支持失败回滚） |
| `MithrilSQL_0.6.4_aarch64.dmg` / `x64.dmg` | 约 23–25 MB | macOS（Apple Silicon / Intel） | 欢迎社区测试（`v0.6.4` 起生成 `.app.tar.gz` 签名） |
| `MithrilSQL_0.6.4_amd64.deb` / `.AppImage` | 约 17.6 / 90.4 MB | Linux（Debian/Ubuntu / 通用便携镜像） | AppImage 内置更新支持 |

### 首次运行须知
- **零环境依赖**：Windows 10 / 11 仅依赖系统内置的 **Microsoft Edge WebView2 Runtime**，无需安装 JDK、Node.js 或 Rust。
- **Windows SmartScreen 提示**：由于个人开源项目暂未购买商业代码签名证书，首次运行如遇 *“Windows 已保护你的电脑”*，点击 **「更多信息 → 仍要运行」** 即可。
- **macOS 提示**：若首次打开提示无法验证开发者，可执行 `xattr -cr /Applications/MithrilSQL.app` 或在「系统设置 → 隐私与安全性」中放行。
- **升级不丢配置**：所有配置与草稿均存放于系统 `AppData`，无论自动更新还是手动覆盖替换 `mithrilsql.exe`，连接与历史均完整保留。

---

## 高频快捷键速查

| 快捷键 | 功能 |
| :--- | :--- |
| `Ctrl + Enter` | 智能执行光标所在 SQL 语句块（有选区时仅执行选区） |
| `Ctrl + Shift + E` | 对光标所在语句块执行 `EXPLAIN` 分析 |
| `Ctrl + Space` | 呼出 0ms 本地 Schema 自动补全 |
| `Ctrl + K` | 打开全局命令面板（`>` 命令 · `#` 连接 · `@` 表 · `/` 脚本 · `!` 历史） |
| `Ctrl + H` | 打开 SQL 执行历史面板 |
| `Ctrl + Shift + T` | 打开 / 关闭独立文本转换工作台（关闭即清空内存） |
| `Ctrl + Shift + F` | 结果表列名快速定位跳转 |
| `Ctrl + T` | 基于当前连接新建查询标签页 |
| `Ctrl + W` | 关闭当前标签页并立即回收结果集内存 |
| `Ctrl + S` | 保存当前绑定的本地 `.sql` 脚本 |
| `Ctrl + B` | 折叠 / 展开左侧边栏 |
| `Ctrl + C` | 复制选中的结果单元格（TSV 格式，直贴 Excel） |
| `Esc` | 分层退出：关闭最顶层弹窗/右键菜单 → 中止运行中查询（`KILL QUERY` / 中断句柄） → 关闭单元格检视抽屉 |

---

## 本地开发、构建与插件扩展

### 前置依赖
- Node.js 20+ 与 `pnpm`
- Rust stable 工具链（`rust-version = 1.88`）
- Windows 下需安装 Visual Studio Build Tools（C++ 桌面开发工具集 + Windows SDK）

```bash
# 安装前端依赖
pnpm install

# 浏览器端 UI 预览（内置脱敏演示数据，无需 Rust）
pnpm dev

# 启动完整 Tauri v2 桌面端开发模式（连接真实数据库）
pnpm tauri dev

# 类型检查、单元测试与前端构建
pnpm typecheck
pnpm test
pnpm build

# Rust 静态检查与单元测试
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# 打包 Windows Release 安装包（产出至 src-tauri/target/release/bundle/）
pnpm tauri build
```

### 如何新增一个文本转换插件？
所有自动嗅探、单元格抽屉按钮、工作台分类与参数开关均由插件注册表驱动，扩展新格式只需 **1 个新文件 + 1 行注册**：

1. 在 `src/core/codecs/<category>/` 下新建文件实现 `CodecPlugin` 接口：
   ```ts
   import type { CodecPlugin } from '../types';

   export const myCodec: CodecPlugin = {
     id: 'my-format',
     name: 'My Format',
     category: 'encoding', // 'structure' | 'time' | 'encoding' | 'sql'
     priority: 50,
     detect(input) {
       return input.startsWith('MY:')
         ? { confidence: 90, badge: 'MY', defaultAction: 'decode' }
         : null;
     },
     actions: [{ id: 'decode', label: '解码' }],
     transform(input) {
       return { output: input.slice(3), language: 'text', canChain: true };
     },
   };
   ```
2. 在 `src/core/codecs/registry.ts` 的 `CODEC_PLUGINS` 数组中导入并加入即可生效。

---

## 路线图（Roadmap）

- [ ] 持续完善 **macOS / Linux** 实机体验与社区验证（`v0.6.4` 起 macOS 生成自动更新签名）
- [ ] 扩充更多 Transmuter 插件（YAML、MessagePack、雪花 ID 解析、Protobuf 线格式解码）
- [ ] 带 `UPDATE` 预览与二次确认的安全行内编辑
- [ ] 常用 SQL 片段库与参数化模板
- [ ] 在保持零 `backdrop-filter` 架构前提下提供更多配色预设

## 参与贡献与协议

欢迎提交 Issue、建议或 PR 一起打磨这款轻量级 SQL 工具！
本项目基于 [MIT License](./LICENSE) 开源。
