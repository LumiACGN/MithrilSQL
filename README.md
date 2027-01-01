<p align="center">
  <img src="./docs/banner.png" alt="MithrilSQL Banner" width="100%" />
</p>

<h1 align="center">✦ MithrilSQL</h1>

<p align="center">
  <strong>轻若秘银 · 快如星辉</strong><br />
  面向 MySQL 5.7/8.x、ClickHouse 与嵌入式 DuckDB 的超轻量、低内存、二次元战术 HUD 桌面端 SQL 客户端
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Rust-stable-CE422B?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Vue-3.5-4FC08D?style=flat-square&logo=vuedotjs&logoColor=white" alt="Vue 3" />
  <img src="https://img.shields.io/badge/MySQL-5.7%20%2F%208.x-4479A1?style=flat-square&logo=mysql&logoColor=white" alt="MySQL" />
  <img src="https://img.shields.io/badge/ClickHouse-HTTP%208123-FFCC01?style=flat-square&logo=clickhouse&logoColor=111" alt="ClickHouse" />
  <img src="https://img.shields.io/badge/DuckDB-Embedded-14B8A6?style=flat-square&logo=duckdb&logoColor=white" alt="DuckDB" />
  <img src="https://img.shields.io/badge/License-MIT-7DD3FC?style=flat-square" alt="MIT License" />
  <a href="https://github.com/LumiACGN/MithrilSQL/actions/workflows/ci.yml"><img src="https://github.com/LumiACGN/MithrilSQL/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
</p>

<p align="center">
  <em>An ultra-lightweight, low-memory desktop SQL client for MySQL &amp; ClickHouse — built with Tauri v2, Rust, Vue 3, and CodeMirror 6.</em>
</p>

---

## 为什么做 MithrilSQL？

厌倦了打开一个 DBeaver 动辄等待数秒、空闲吃掉 600MB–1.2GB 内存、横向拖宽表就卡顿？

**MithrilSQL** 专为高频使用 **MySQL + ClickHouse** 的开发者与数据工程师打造：用 **Tauri v2 + Rust** 取代沉重 JVM 底座，用 **CodeMirror 6 + 双向虚拟滚动表格** 取代重型编辑器与全量 DOM 渲染，并将「秘银冰蓝 × 星晶淡紫」的现代二次元战术 HUD 审美融进极客终端。

## 核心特性

- **极致轻量，启动秒开**：安装包仅 **~11.6 MB**（含完整嵌入式 DuckDB + Parquet / JSON 引擎），空闲常驻内存目标控制在 **120 MB** 以内；内置后台空闲连接池与 SSH 隧道自动回收机制（15 分钟闲置自动释放）。
- **专注三引擎，精度零损失**：
  - **MySQL 5.7 / 8.x**（`mysql_async` + 纯 Rust `rustls`，零 OpenSSL 依赖）
  - **ClickHouse HTTP 8123**（流式 `JSONCompactEachRowWithNamesAndTypes` + gzip，完整保留 `Array`、`Tuple`、`Map`、`LowCardinality`、`DateTime64` 与扫描统计）
  - **DuckDB 嵌入式分析引擎**（静态内置 `bundled` + **`parquet` / `json` 扩展**，支持本地 `.duckdb` 文件与 `:memory:` 纯内存库、只读并发打开、直接查询 Parquet / CSV / JSON 文件及原生 `InterruptHandle` 取消查询）
  - 所有 `BIGINT` / `HUGEINT` / `Int64` / `UInt64` / `Decimal` 统一以字符串传输，彻底杜绝 JavaScript `Number` 精度截断。
- **万行宽表 60fps 丝滑滚动**：基于 `@tanstack/vue-virtual` 实现**行列双向虚拟滚动**；查询结果集存入非响应式 `Map` + `Object.freeze` + `shallowRef`，严禁 Vue 深层代理。
- **安全护栏与真取消查询（A+B 混用防爆内存）**：
  - **自由 SQL 零改写保护**：不篡改用户原始 SQL；ClickHouse 自动附带 `max_result_rows={limit + 1}` 与 `result_overflow_mode=break`，MySQL / DuckDB 全链路流式熔断（MySQL 截断时自动下发 `KILL QUERY` 并销毁脏连接防止污染连接池）。
  - **单表真分页浏览**：左侧悬停 ▶ / 双击表名打开独立分页视图，按 `LIMIT {pageSize+1} OFFSET` 零负担翻页、服务端防注入安全排序、按需触发估算/精确总行数统计。
  - **结果集效率增强**：快照刷新（`↻` 不触碰编辑草稿）、`BigInt` / 任意精度小数三态本地排序（`NULL` 恒置底）、矩形框选实时聚合统计（Sum/Avg/Min/Max 与非空/去重）、右键复制 TSV / SQL `IN (...)` / JSON / Markdown、结果区一键最大化及视口自适应列宽。
  - 执行中按 `Esc` 或点击停止，立即中断流并向 MySQL / ClickHouse 发送真实 **`KILL QUERY`**（DuckDB 走原生 `InterruptHandle`）释放服务端负载。
  - 多实例 **四点环境色隔离**（侧栏色条 / Tab 顶条 / 工具栏微条 / 状态栏），`PROD` 实例执行写操作或 DDL 自动二次确认。
- **三主题体系 + 一键「办公极简模式」**：
  - **`Mithril`（默认）**：秘银星穹深邃蓝灰 + 冰蓝/星紫棱镜光条 + 星晶 SQL 语法色盘。
  - **`Dark`**：纯中性石墨暗色，专注低干扰。
  - **`Light`**：蔚蓝学园 / 铂银浅色，白天办公清透耐看。
  - 内置 **「办公极简模式 (Stealth Mode)」** 开关，开启后立即隐藏底纹网格、L 型战术角标、看板娘插槽、微切角与 `✦` 氛围文案，随时切换纯净极客投屏模式。
- **零延迟开发体验**：
  - **CodeMirror 6** 编辑器：左侧当前 SQL 语句块指示条、`Ctrl+Enter` 智能执行光标所在语句块（有选区时仅执行选区）。
  - **0ms 本地 Schema 自动补全**：表/字段元数据异步缓存至本地 SQLite，输入表别名 `a.` 即可秒级补全列、类型与注释。
  - **本地 `.sql` 脚本树**：直接映射真实文件夹中的 `.sql` 文件，天然兼容 Git 同步；支持新建、内联重命名、删除与连接绑定持久化。
  - **内置纯 Rust SSH 隧道**：基于 `russh` 支持跳板机 **私钥（含 `~` 展开与 Passphrase）/ 密码** 端口转发，内置 **`~/.ssh/known_hosts` + TOFU SHA-256 主机公钥指纹校验与变更拦截**，密码与私钥口令全部存入 OS 凭据管理器（Windows Credential Manager），绝不明文落盘。
- **秘银文本转换引擎（Mithril Transmuter）与单元格自动解析**：
  - 内置 **17 种声明式编解码插件**（JSON/转义 JSON、严格按 UTF-8 字节长度计算的 PHP 双向序列化、ClickHouse 复合字面量、分隔符长列表、QueryString/XML、10/13/16/19 位时间戳、整型 IPv4、位掩码/字节、JWT、Base64/URL/Unicode/HTML 实体、Hex/Binary UUID、Gzip/Zlib、SQL `IN` 列表、MD5/SHA-1/SHA-256 摘要）。
  - 结果集右侧抽屉支持**零点击自动识别**与**剥洋葱式多层链式解码**（如 `RAW › Base64 › PHP › JSON`）；按 `Ctrl+Shift+T` 呼出独立转换工作台，实时转换并支持 `⇄` 双向互换。
  - **100% 纯内存阅后即焚**（零落盘、零日志泄露、关闭即销毁 CodeMirror 6 实例与缓冲区），Gzip/Zlib 解压内置 **`10 MB` 流式上限防炸弹保护**，超大文本（> 256 KB）与二进制运算自动卸载至 Rust 后台线程。

## 下载与使用（Windows / macOS / Linux）

前往 [GitHub Releases](https://github.com/LumiACGN/MithrilSQL/releases) 下载最新 **`v0.5.0`** 版本：

| 安装包 | 说明 | 适用场景 |
|---|---|---|
| `MithrilSQL_0.5.0_x64-setup.exe` | NSIS 安装版（**当前用户模式，无需管理员权限**，自动检测 WebView2） | 日常长期使用、开始菜单快捷方式 |
| `MithrilSQL_0.5.0_windows_x64_portable.zip` | 绿色免安装版，解压即运行单个 `mithrilsql.exe` | U 盘随身携带、临时环境、免安装 |

### 跨平台构建（macOS / Linux）
仓库已配置 GitHub Actions 多平台自动化发布工作流（`.github/workflows/release.yml`），后续推送 `v*` 标签将自动构建并上传以下产物至 GitHub Releases：
- **macOS**：Apple Silicon（`aarch64.dmg`）与 Intel（`x64.dmg`）。若首次打开提示“无法验证开发者”，可执行 `xattr -cr /Applications/MithrilSQL.app` 或在「系统设置 → 隐私与安全性」中放行。
- **Linux**：Debian/Ubuntu 安装包（`.deb`）与通用免安装镜像（`.AppImage`）。

### 重要提示
- **环境依赖**：仅依赖 Windows 10 / 11 系统内置的 **Microsoft Edge WebView2 Runtime**，无需安装 Java、Node.js 或 Rust。
- **SmartScreen 提示**：由于开源早期版本暂未购买商业代码签名证书，首次运行时若 Windows Defender SmartScreen 弹出“Windows 已保护你的电脑”，请点击 **“更多信息” → “仍要运行”**。
- **数据存储位置**：连接元数据、脚本绑定与执行历史保存在 `AppData\Roaming\io.mithrilsql.desktop\mithrilsql.db`（自动保留最新 2,000 条历史）；可重建的自动补全 Schema 缓存物理隔离存放于 `AppData\Local\io.mithrilsql.desktop\schema_cache.db`；数据库密码与 SSH 口令加密保存于 **Windows 凭据管理器**，绝不明文落盘。

## 高频快捷键

| 快捷键 | 功能 |
|---|---|
| `Ctrl + Enter` | 智能执行光标所在 SQL 语句块（有选中文本时仅执行选区） |
| `Ctrl + Space` | 触发基于本地 Schema 缓存的 0ms 自动补全 |
| `Ctrl + K` | 打开全局命令面板（前缀：`>` 命令 · `#` 连接 · `@` 缓存表 · `/` 脚本 · `!` 历史） |
| `Ctrl + H` | 打开 SQL 执行历史面板（支持插入当前编辑器 / 新 Tab / 复制） |
| `Ctrl + T` | 基于当前连接新建查询标签页 |
| `Ctrl + W` | 关闭当前标签页并立即回收结果集内存 |
| `Ctrl + S` | 保存当前绑定的本地 `.sql` 脚本文件 |
| `Ctrl + Shift + T` | 打开 / 关闭独立文本转换工作台（Mithril Transmuter，关闭即清空内存） |
| `Ctrl + B` | 折叠 / 展开左侧边栏 |
| `Esc` | 查询中立即中止并发送 `KILL QUERY`；空闲时关闭弹窗或单元格检视面板 |

## 界面预览

### `Mithril` 秘银星穹主题（默认 · 空闲常驻仅 36 MB）
<p align="center">
  <img src="./docs/preview-mithril.jpg" alt="MithrilSQL Mithril Theme" width="100%" />
</p>

### `Dark` 夜影极简主题（纯中性低干扰专注模式）
<p align="center">
  <img src="./docs/preview-dark.jpg" alt="MithrilSQL Dark Theme" width="100%" />
</p>

### `Light` 蔚蓝铂银主题（日系浅色科技感）
<p align="center">
  <img src="./docs/preview-light.jpg" alt="MithrilSQL Light Theme" width="100%" />
</p>

### Mithril Transmuter 秘银文本转换工作台（`Ctrl + Shift + T`）
<p align="center">
  <img src="./docs/preview-transmuter.jpg" alt="MithrilSQL Transmuter Workbench" width="100%" />
</p>

## 本地开发与构建

### 前置依赖
- Node.js 20+ 与 `pnpm`
- Rust 工具链（`stable-x86_64-pc-windows-msvc`）
- Windows 下需安装 Visual Studio Build Tools（C++ 桌面工具集 + Windows SDK）

### 常用命令

```bash
# 安装前端依赖
pnpm install

# 仅启动前端界面预览（浏览器内置脱敏演示数据，无需 Rust）
pnpm dev

# 启动完整 Tauri v2 桌面端开发模式（连接真实 MySQL / ClickHouse）
pnpm tauri dev

# 类型检查与前端生产构建
pnpm typecheck
pnpm build

# 打包 Windows Release 安装包（产出至 src-tauri/target/release/bundle/）
pnpm tauri build
```

## 技术栈

- **桌面底座**：Tauri v2 · Rust · Tokio
- **前端界面**：Vite · TypeScript (`strict: true`) · Vue 3 (`<script setup>`) · Pinia · Tailwind CSS v4 · Lucide Icons
- **编辑器与表格**：CodeMirror 6（按需引入） · `@tanstack/vue-virtual`
- **引擎与存储**：`mysql_async` · `reqwest` · `duckdb (bundled + parquet + json)` · `russh` · `rusqlite` (bundled) · `keyring`

## 许可证

本项目基于 [MIT License](./LICENSE) 开源。
