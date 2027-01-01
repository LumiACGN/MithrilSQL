# MithrilSQL v0.6.4

> **Light as Mithril. Swift as Starlight.** / **轻若秘银 · 快如星辉**
> First fully audited public milestone release — **MySQL 5.7/8.x + ClickHouse + Embedded DuckDB** in ~38–50 MB idle RAM.

---

## English

### Highlights
- **Ultra-Lightweight Tri-Engine Desktop SQL Client**: Built with Tauri v2, Rust, Vue 3, CodeMirror 6, and bidirectional virtual scrolling — idling at **~38–39 MB RSS** (measured on Windows x64 with embedded DuckDB + Parquet/JSON compiled in).
- **Zero Precision Loss & Anti-OOM Engine**: `BIGINT`/`DECIMAL`/`Int64`/`UInt64`/`HUGEINT`/`UHUGEINT` are transmitted as strings. Free SQL uses hybrid A+B streaming row caps with zero regex rewriting; table browsing uses `LIMIT {pageSize+1}` pagination without full `COUNT(*)` scans; pressing `Esc` cancels queries via real `KILL QUERY` (MySQL/ClickHouse) or native `InterruptHandle` (DuckDB).
- **Data Analysis Grid**: Snapshot refresh (`↻`), `BigInt`/decimal-aware 3-state sorting (`NULL` always last), frozen columns, column quick jump (`Ctrl+Shift+F`), vertical record view, live selection aggregation (`Sum/Avg/Min/Max`), right-click copy (`TSV` / `SQL IN` / `JSON` / `Markdown`), and **Rust streaming disk export** (CSV defaults to UTF-8 BOM for Windows Excel, cancellable with partial-file cleanup).
- **Mithril Transmuter (`Ctrl+Shift+T`)**: 17 declarative codec plugins (JSON, UTF-8 byte-accurate bidirectional PHP serialize, ClickHouse literals, timestamps, IPv4, JWT, Gzip/Zlib with 10 MB bomb cap, SQL `IN`, hashes, etc.), zero-click cell decoding with onion-peeling breadcrumbs, **100% in volatile RAM (zero disk writes)**.
- **Production Safety Shield & Themes**: Connection-level Read-Only mode (engine-level `AccessMode::ReadOnly` on DuckDB), lexical dangerous-SQL confirmation gate, tri-engine `EXPLAIN`, Git-friendly local `.sql` script tree, built-in `russh` SSH tunnel with TOFU SHA-256 verification, AppData physical isolation, and 3 themes (`Mithril` / `Dark` / `Light`) plus one-click **Stealth Mode**.
- **In-App Auto-Updater (Installer + Windows Portable)**: Both the NSIS installer and the **Windows portable zip** now support one-click in-place updates with `minisign` signature verification, download progress, atomic swap/rollback, and auto-generated real changelogs in `latest.json`.

### Key Fixes in v0.6.4 (Release Gate Audit)
- Fixed layered `Esc` priority (topmost modal/menu closes before cancelling a running query) and added `Esc` dismissal to all context/dropdown menus with `stopPropagation()`.
- Unified modal backdrop (`var(--backdrop)`) and top prism hairline (`var(--prism-gradient)`) across `UpdateModal`, `ExportModal`, and `TableStatsModal`.
- Updated Welcome telemetry (`MY / CH / DK`), fixed MySQL template line wrapping on 1080p screens, surfaced truncated local-sort badge at `lg`+, refined Light-theme active line & frozen-column shadow tokens, and restored SQL editor focus when overlays close.
- Enabled macOS `app,dmg` bundles in CI so `latest.json` includes signed `darwin-aarch64` and `darwin-x86_64` updater artifacts.

### Download Guide

| Platform | Asset | Notes |
| :--- | :--- | :--- |
| **Windows x64 (Recommended)** | `MithrilSQL_0.6.4_x64-setup.exe` (~11.9 MB) | Current-user NSIS installer, **no admin required**, passive in-app auto-updater |
| **Windows x64 (Portable)** | `MithrilSQL_0.6.4_windows_x64_portable.zip` (~16.8 MB) | Single `mithrilsql.exe`, **one-click in-place self-update** in writable folders (AppData preserved) |
| macOS (Apple Silicon / Intel) | `MithrilSQL_0.6.4_aarch64.dmg` / `MithrilSQL_0.6.4_x64.dmg` | Community-tested; if blocked, run `xattr -cr /Applications/MithrilSQL.app` |
| Linux x64 | `MithrilSQL_0.6.4_amd64.deb` / `MithrilSQL_0.6.4_amd64.AppImage` | Community-tested |

> **Windows SmartScreen**: This open-source release is currently unsigned (no commercial EV certificate). If SmartScreen prompts *"Windows protected your PC"*, click **"More info" → "Run anyway"**. Requires only Windows built-in WebView2 Runtime.

### Known Limitations
- Primary development & testing target is **Windows x64**; macOS and Linux builds are generated via GitHub Actions and welcome community verification.
- Unsigned open-source binaries trigger SmartScreen / Gatekeeper warnings on first launch.
- Focused on fast reading, analysis, and guarded SQL execution — inline cell editing is on the roadmap.

### Feedback & Contributions
Found a bug, tested on macOS/Linux, or have a Codec plugin idea? Please open an [Issue](https://github.com/LumiACGN/MithrilSQL/issues) or submit a PR. Released under the MIT License.

---

## 简体中文

### 核心亮点
- **极致轻量的三引擎桌面 SQL 客户端**：基于 Tauri v2 + Rust + Vue 3 + CodeMirror 6 + 双向虚拟滚动，内嵌完整 DuckDB（含 Parquet / JSON）后空闲常驻内存实测仍仅约 **38–39 MB**。
- **精度无损与反 OOM 查询引擎**：`BIGINT` / `DECIMAL` / `Int64` / `UInt64` / `HUGEINT` / `UHUGEINT` 全程字符串传输防截断；自由 SQL 走 A+B 混用流式熔断（不强改 SQL），单表浏览走 `LIMIT {pageSize+1}` 无全表 `COUNT(*)` 轻分页；`Esc` 触发真实 `KILL QUERY`（MySQL/CH）或原生 `InterruptHandle`（DuckDB）。
- **宽表分析与流式导出**：支持快照刷新（`↻`）、`BigInt`/小数感知三态排序（`NULL` 置底）、冻结列、列名快跳（`Ctrl+Shift+F`）、单行竖向透视、框选实时聚合统计、右键复制（`TSV` / `SQL IN` / `JSON` / `Markdown`），以及 **Rust `BufWriter` 流式大表导出**（CSV 默认 UTF-8 BOM 防 Excel 乱码，可随时取消并自动清理残文件）。
- **秘银文本转换引擎（`Ctrl+Shift+T`）**：内置 17 个声明式 Codec 插件（JSON、严格 UTF-8 字节长的双向 PHP 序列化、ClickHouse 字面量、多精度时间戳、IPv4、JWT、带 10 MB 防炸弹上限的 Gzip/Zlib、SQL `IN`、哈希摘要等），单元格零点击自动识别与“剥洋葱”链式解码，**100% 纯内存阅后即焚、零落盘**。
- **生产护盾与三主题视觉**：连接级只读模式（DuckDB 引擎级 `AccessMode::ReadOnly`）、危险 SQL 二次确认、三引擎 `EXPLAIN`、Git 友好本地 `.sql` 脚本树、`russh` SSH 隧道（TOFU SHA-256 校验）、`AppData` 物理隔离，提供 `Mithril` / `Dark` / `Light` 三套主题及一键 **办公极简模式（Stealth Mode）**。
- **应用内自动更新（安装版 + 绿色版双支持）**：NSIS 安装版与 **Windows 免安装绿色版** 均支持一键原地自动更新（`minisign` 验签、下载进度条、原子替换与失败回滚），`latest.json` 自动注入真实 Git 更新日志。

### v0.6.4 审计门禁修复
- 修正 `Esc` 分层优先级（先关最顶层弹窗/菜单再中止查询），补齐右键菜单与下拉菜单 `Esc` 关闭及防事件穿透。
- 修复 `UpdateModal` / `ExportModal` / `TableStatsModal` 的遮罩变量（`var(--backdrop)`）与顶部 2px 棱镜光条（`var(--prism-gradient)`）。
- 欢迎页统计补齐 `DK`、优化 MySQL 模板在 1080p 下的排版、截断排序提示改为 `lg` 以上可见、优化浅色模式当前行与冻结列阴影、浮层关闭后自动归还编辑器焦点。
- CI 中 macOS 构建改为 `app,dmg`，后续 `latest.json` 同步涵盖 `darwin-aarch64` 与 `darwin-x86_64`。

### 下载选型说明

| 平台 | 文件 | 说明 |
| :--- | :--- | :--- |
| **Windows x64（推荐）** | `MithrilSQL_0.6.4_x64-setup.exe`（约 11.9 MB） | 当前用户 NSIS 安装版，**无需管理员权限**，支持应用内静默下载更新 |
| **Windows x64（绿色版）** | `MithrilSQL_0.6.4_windows_x64_portable.zip`（约 16.8 MB） | 单个 `mithrilsql.exe`，目录可写时支持**一键原地自动更新**（`AppData` 配置保留） |
| macOS（Apple Silicon / Intel） | `MithrilSQL_0.6.4_aarch64.dmg` / `MithrilSQL_0.6.4_x64.dmg` | 欢迎社区测试；若提示无法验证开发者，执行 `xattr -cr /Applications/MithrilSQL.app` |
| Linux x64 | `MithrilSQL_0.6.4_amd64.deb` / `MithrilSQL_0.6.4_amd64.AppImage` | 欢迎社区测试 |

> **Windows SmartScreen 提示**：开源项目暂无商业签名证书，首次运行如提示“Windows 已保护你的电脑”，点击 **「更多信息 → 仍要运行」** 即可。仅依赖系统内置 WebView2 Runtime，无需任何开发环境。

### 已知限制
- 当前主要在 **Windows x64** 实机充分验证，macOS / Linux 产物由 GitHub Actions 自动构建，欢迎社区反馈兼容性。
- 无商业代码签名证书，首次打开会触发系统安全提示。
- 当前版本专注高效查询、分析与安全护盾，结果集安全行内编辑在后续 Roadmap 中。

### 反馈与致谢
欢迎通过 [GitHub Issues](https://github.com/LumiACGN/MithrilSQL/issues) 提交建议、缺陷或 PR。本项目遵循 MIT 开源协议，感谢每一位关注与支持 MithrilSQL 的开发者。
