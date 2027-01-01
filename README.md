<p align="center">
  <img src="./docs/banner.png" alt="MithrilSQL Banner" width="100%" />
</p>

<h1 align="center">✦ MithrilSQL</h1>

<p align="center">
  <strong>Light as Mithril. Swift as Starlight.</strong><br />
  An ultra-lightweight, low-memory desktop SQL client for <strong>MySQL 5.7/8.x</strong>, <strong>ClickHouse</strong>, and <strong>embedded DuckDB</strong> — crafted with a refined anime tactical HUD.
</p>

<p align="center">
  <strong>English</strong> | <a href="./README.zh-CN.md">简体中文</a>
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

## Why MithrilSQL?

Tired of waiting several seconds for a JVM SQL client to launch, watching it idle at **600 MB – 1.2 GB+ of RAM**, and fighting laggy wide tables?

**MithrilSQL** replaces heavy JVM/Electron stacks with **Tauri v2 + Rust + Vue 3 + CodeMirror 6 + bidirectional virtual scrolling**. It opens in a blink, idles around **38–50 MB RSS** (even with an embedded DuckDB engine compiled right in), and keeps wide-table scrolling buttery smooth at 60fps.

| Metric | MithrilSQL | Typical JVM Client (e.g., DBeaver) | Typical Electron Client |
| :--- | :--- | :--- | :--- |
| **Idle Memory (RSS)** | **~38–50 MB** *(measured on v0.6.3 w/ DuckDB)* | 600 MB – 1.2 GB+ | 200 – 450 MB |
| **Cold Startup** | Sub-second native WebView2 window | Several seconds (JVM warmup) | 1.5 – 4 seconds |
| **Runtime Dependencies** | **None** (uses OS WebView2; no JDK/Node/Rust) | Bundled or system JRE | Bundled Chromium |
| **Wide Table Rendering** | **Row × Column virtual grid** (`shallowRef` + `Object.freeze`) | Heavy Java table widgets | Often DOM-heavy unless tuned |
| **Windows Installer Size** | **~11.9 MB** *(~3.8 MB without DuckDB)* | 100 – 150 MB+ | 80 – 150 MB+ |

---

## Visual Showcase

Three carefully tuned themes built purely with CSS variables, 1px hairline borders, and static inline SVG — **zero `backdrop-filter: blur()` and zero idle infinite animations**.

### `Mithril` (Default — Cold-Forged Mithril × Anime Tactical HUD)
<p align="center">
  <img src="./docs/preview-mithril.jpg" alt="MithrilSQL Mithril Theme" width="100%" />
</p>

### `Dark` (Minimal Graphite Focus)
<p align="center">
  <img src="./docs/preview-dark.jpg" alt="MithrilSQL Dark Theme" width="100%" />
</p>

### `Light` (Crisp Platinum Daylight)
<p align="center">
  <img src="./docs/preview-light.jpg" alt="MithrilSQL Light Theme" width="100%" />
</p>

### Mithril Transmuter Workbench (`Ctrl + Shift + T`)
<p align="center">
  <img src="./docs/preview-transmuter.jpg" alt="MithrilSQL Transmuter Workbench" width="100%" />
</p>

<!-- Optional screenshots you may add later under ./docs/:
- ./docs/preview-query-grid.jpg (Live query workspace with frozen columns, selection stats, and cell inspector)
- ./docs/preview-stealth-mode.jpg (One-click Stealth Mode for office screen sharing)
-->

> **One-Click Stealth Mode (Minimalist Office Mode)**
> Love the star-ring astrolabe and tactical HUD brackets for solo coding, but presenting in a meeting or code review? Toggle **Stealth Mode** in the theme menu (`Ctrl+K` → Stealth) to instantly hide grid patterns, corner brackets, chamfers, and flavor copy — turning MithrilSQL into a restrained, distraction-free engineering console with zero layout shift.

---

## Core Capabilities

### 1. Native Tri-Engine Fusion
- **MySQL 5.7 / 8.x**: Powered by `mysql_async` with pure-Rust `rustls` TLS (zero OpenSSL dependency on Windows).
- **ClickHouse (HTTP 8123)**: Streaming `JSONCompactEachRowWithNamesAndTypes` with gzip compression, preserving `Array`, `Tuple`, `Map`, `LowCardinality`, `DateTime64`, and `x-clickhouse-summary` scan stats. Auth travels in `X-ClickHouse-User` / `X-ClickHouse-Key` headers (never in URL query strings).
- **Embedded DuckDB**: Statically bundled with `parquet` and `json` extensions to query local `.duckdb` files, `:memory:` databases, Parquet, CSV, and JSON directly. Built-in guardrails enforce `memory_limit = 512MB`, `threads = clamp(cpus/2, 2, 4)`, `autoinstall/autoload = false`, temp spill under `AppData\Local`, and a 3-minute idle reaper on file-backed DBs so Windows never keeps `.duckdb` files locked.
- **Zero Precision Loss**: `BIGINT`, `DECIMAL`, `Int64`, `UInt64`, `HUGEINT`, and `UHUGEINT` travel from Rust to the UI as strings with column type metadata — never coerced into JS `Number`.

### 2. Anti-OOM Query Engine & 60fps Data Grid
- **Hybrid A+B Row Guard (No SQL Rewriting)**: Never mutates your free-form SQL with brittle regexes. ClickHouse sets `max_result_rows={limit+1}` + `result_overflow_mode=break`; MySQL and DuckDB stream row-by-row and hard-stop at the cap (MySQL immediately sends `KILL QUERY` and drops the truncated connection so dirty packets never pollute the pool).
- **Snapshot Refresh (`↻`)**: Re-executes the exact snapshot context (`lastExecutedSnapshot`) that produced the current result — safe even while you are halfway through editing a draft query above.
- **Scene-Aware 3-State Sorting**: Free SQL tabs perform instant local sorting using `BigInt` / decimal-aware comparators with `NULL` always pinned to the bottom (and a clear disclaimer badge when results are truncated). Table-browse tabs trigger safe server-side `ORDER BY` (column names verified against metadata) and reset to page 1.
- **Zero-Overhead Table Pagination**: Browse tables via `LIMIT {pageSize + 1} OFFSET ...` without running expensive `SELECT COUNT(*)` scans; on-demand estimate/exact row counting is one click away.
- **Wide-Table Power Tools**:
  - **Frozen Columns**: Pin any column alongside `#` independently of horizontal virtual scrolling.
  - **Column Quick Jump (`Ctrl + Shift + F`)**: Fuzzy search column names and cached comments, then smooth-scroll straight to the column with a brief highlight flash.
  - **Vertical Record View**: Double-click any row number `#` to inspect a single wide row vertically with field filtering, non-null toggle, row stepping, and inline Transmuter decoding.
  - **Selection Live Aggregation**: Drag-select or `Shift+Click` cells to see live `Sum / Avg / Min / Max` (numeric) or `Non-null / Distinct` (text/mixed) stats right in the status bar.
  - **Right-Click Smart Copy**: Copy as `TSV` (`Ctrl+C`, Excel/Sheets-ready), deduplicated `SQL IN (...)`, `JSON`, or `Markdown` table — generated purely in memory.
  - **Double-Click Auto-Fit & Grid Maximize**: O(1) column width fit sampling only visible rows, plus one-click full-height result expansion.
- **Rust Streaming Export**: Export `CSV` (**UTF-8 BOM enabled by default** for clean Chinese rendering in Windows Excel), `TSV`, `JSONL`, `JSON`, or batched `SQL INSERT` directly through Rust `BufWriter` to disk — zero frontend row buffering, throttled progress reporting, and instant cancel with automatic partial-file cleanup.

### 3. Mithril Transmuter (Built-In Text Transform Engine)
- **Zero-Click Cell Decoding**: Click any JSON, PHP-serialized, Base64, JWT, timestamp, or compressed cell in the grid to auto-detect and decode it in the side inspector.
- **Onion-Peeling Chained Decoding**: Peel multi-layer payloads (e.g., `RAW › Base64 › PHP › JSON`) with interactive breadcrumbs to rewind any step, or click `↗` to open it in the standalone workbench.
- **Standalone Workbench (`Ctrl + Shift + T`)**: Live side-by-side transformation with `⇄` input/output swap and a read-only CodeMirror 6 output pane (syntax highlighting, folding, `Ctrl+F`).
- **Ephemeral by Design**: 100% in volatile RAM — zero disk writes, zero logs, and immediate buffer wipe + editor `destroy()` on close. Payloads > 256 KB and binary ops offload to Rust background threads (`spawn_blocking`).

<details>
<summary><strong>View all 17 built-in declarative Codec plugins</strong></summary>

| Category | Plugin | Highlights |
| :--- | :--- | :--- |
| **Structure** | JSON / Escaped JSON | Pretty print (2/4 spaces, key sort), minify, unescape/escape, `\uXXXX` decode |
| | PHP Serialize | Bidirectional JSON ↔ PHP; string lengths computed strictly via UTF-8 bytes (`TextEncoder`) for Chinese & Emoji accuracy |
| | ClickHouse Literals | Pretty formats compact `Array [...]`, `Tuple (...)`, `Map {...}` values |
| | QueryString | `k=v&...` ↔ JSON conversion |
| | XML | Lightweight indented XML formatting |
| | Delimited Long List | Auto-detects comma/pipe/semicolon lists; numbered split, dedupe sort, or SQL `IN` |
| **Time & Numeric** | Unix Timestamp | Auto-detects 10/13/16/19-digit epochs (local time, UTC ISO-8601, relative); date → epoch |
| | Integer IPv4 | Bidirectional `INET_ATON` / `IPv4StringToNum` ↔ dotted decimal |
| | Bitmask | Expands integers into binary bit-flag views |
| | Byte Size | Converts bytes across `B / KB / MB / GB / TB` |
| **Encoding** | JWT Token | Splits Header + Payload, formats `iat`/`exp`/`nbf`, shows valid/expired badge |
| | Gzip / Zlib | Auto-detects Base64/Hex `1F 8B` & `78 9C` via Rust with **10 MB streaming bomb cap** |
| | Web Encoding | URL, Unicode (`\uXXXX`), and HTML entity bidirectional coding (pure string, zero `innerHTML`) |
| | Hex & Binary UUID | `0x...` hex ↔ UTF-8 text; MySQL `BINARY(16)` 32-hex ↔ hyphenated UUID |
| | Base64 / Base64URL | Full UTF-8 safe bidirectional encoding with chain detection |
| **SQL Helper** | SQL `IN` Builder | Cleans blank lines, deduplicates, escapes single quotes for string or numeric `IN (...)` |
| | Hash Digest | MD5 / SHA-1 / SHA-256 (upper/lower toggle) computed in Rust |

</details>

### 4. Production Safety Shield & Geek Workflow
- **Read-Only Connection Mode**: Shows a clear `RO` lock badge and enforces a Rust lexical guard (blocking writes/DDL even behind comments or multi-statements). On DuckDB, opens the file with engine-level **`AccessMode::ReadOnly`**, letting external Python/CLI readers coexist safely.
- **Dangerous SQL Confirmation Gate**: Lexical scanner skips strings/comments and intercepts `DROP`, `TRUNCATE`, unfiltered `UPDATE`/`DELETE` (including `WHERE 1=1`), DuckDB file-write/extension statements (`COPY ... TO`, `EXPORT DATABASE`, `ATTACH`, `INSTALL`, `LOAD`), and writes against `PROD` connections. Critical production actions require typing the target DB/table name to unlock execution.
- **Tri-Engine `EXPLAIN`**: MySQL `EXPLAIN FORMAT=JSON` (table fallback + full-scan/filesort risk badges), ClickHouse `EXPLAIN PLAN indexes=1` + `EXPLAIN ESTIMATE` (parts/marks/rows), and DuckDB `EXPLAIN`.
- **Git-Friendly `.sql` Script Tree**: Directly mounts real local folders (create, rename, delete, bind default connection/DB) — sync with Git natively.
- **Built-In SSH Tunnel (`russh`)**: Supports password and private key (`~` expansion + passphrase) with `~/.ssh/known_hosts` + TOFU SHA-256 host key verification.
- **Workspace Draft Auto-Restore**: Debounces (1.5s) open tab titles, bindings, and SQL draft text to `AppData` SQLite (never results or passwords). One-click clear included.
- **0ms Local Schema Autocomplete**: Background-cached tables, columns, types, and comments in `AppData\Local` feed CodeMirror 6 completions instantly without blocking keystrokes.

---

## Privacy & Security Architecture

MithrilSQL treats local data isolation like a game save file:

- **Physical Path Isolation**:
  - Durable connection metadata, preferences, query history (capped at 2,000 entries), script bindings, and SQL drafts live in **`AppData\Roaming\io.mithrilsql.desktop\mithrilsql.db`**.
  - Rebuildable Schema autocomplete caches and DuckDB temp spill files live in **`AppData\Local\io.mithrilsql.desktop\`**.
  - **Zero writes** to the repository directory or next to `mithrilsql.exe`.
- **Credentials in OS Keychain**: Database passwords and SSH secrets are stored strictly via system `keyring` (Windows Credential Manager / macOS Keychain / Secret Service) — never in SQLite, JSON, `localStorage`, or logs.
- **XSS & Path-Traversal Hardening**: Zero `v-html` and zero `innerHTML` anywhere in the codebase (including query cells, vertical view, Transmuter, EXPLAIN, danger dialogs, and remote release notes). All `.sql` workspace IPC paths are verified via `canonicalize` + `starts_with`.
- **Zero Telemetry**: No analytics, no crash reporters, no cloud sync. The only optional outbound request is the non-blocking GitHub Releases update check (8s timeout, silently skipped when offline or on air-gapped intranets).

---

## Download & Getting Started

Grab the latest release from [GitHub Releases](https://github.com/LumiACGN/MithrilSQL/releases/latest):

| Asset | Size *(v0.6.3 ref)* | Best For | Auto-Update |
| :--- | :--- | :--- | :--- |
| **`MithrilSQL_0.6.4_x64-setup.exe`** | ~11.9 MB | Daily desktop use (NSIS **current-user install, no admin needed**) | Yes — passive in-app download, minisign verify & restart |
| **`MithrilSQL_0.6.4_windows_x64_portable.zip`** | ~16.8 MB | Restricted office PCs, USB drives, zero-install use (single `mithrilsql.exe`) | **Yes** — one-click in-place self-update (minisign verify + atomic swap + rollback) when the folder is writable |
| `MithrilSQL_0.6.4_aarch64.dmg` / `x64.dmg` | ~23–25 MB | macOS (Apple Silicon / Intel) | Community-tested (signed `.app.tar.gz` enabled from v0.6.4) |
| `MithrilSQL_0.6.4_amd64.deb` / `.AppImage` | ~17.6 / 90.4 MB | Linux (Debian/Ubuntu / Universal) | AppImage updater included |

### First-Launch Notes
- **Runtime**: Windows 10/11 requires only the built-in **Microsoft Edge WebView2 Runtime** — no Java, Node.js, or Rust installation required.
- **Windows SmartScreen**: Because this open-source project does not yet hold a commercial code-signing certificate, Windows Defender SmartScreen may display *"Windows protected your PC"* on first launch. Click **"More info" → "Run anyway"**.
- **macOS Gatekeeper**: If macOS blocks the unsigned app, run `xattr -cr /Applications/MithrilSQL.app` or allow it under *System Settings → Privacy & Security*.
- **Portable Upgrade Safety**: All settings, connections, history, and drafts live in `AppData`, so upgrading or replacing `mithrilsql.exe` never wipes your data.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Enter` | Execute statement block at cursor (or selected SQL only) |
| `Ctrl + Shift + E` | Run `EXPLAIN` on statement block at cursor |
| `Ctrl + Space` | Trigger 0ms local Schema autocomplete |
| `Ctrl + K` | Command Palette (`>` commands · `#` connections · `@` tables · `/` scripts · `!` history) |
| `Ctrl + H` | Open SQL query history modal |
| `Ctrl + Shift + T` | Toggle Mithril Transmuter workbench (wipes RAM on close) |
| `Ctrl + Shift + F` | Quick-jump to a column in the result grid |
| `Ctrl + T` | New query tab on active connection |
| `Ctrl + W` | Close active tab and release result memory |
| `Ctrl + S` | Save bound local `.sql` script |
| `Ctrl + B` | Collapse / expand left sidebar |
| `Ctrl + C` | Copy selected grid cells as TSV (Excel / Sheets ready) |
| `Esc` | Layered dismiss: topmost modal/menu → cancel running query (`KILL QUERY` / DuckDB interrupt) → close cell inspector |

---

## Local Development & Extending Codecs

### Prerequisites
- Node.js 20+ and `pnpm`
- Rust stable toolchain (`rust-version = 1.88`)
- On Windows: Visual Studio Build Tools (*Desktop development with C++* + Windows SDK)

```bash
# Install frontend dependencies
pnpm install

# Browser-only UI preview (built-in mock data, no Rust required)
pnpm dev

# Full Tauri v2 desktop dev mode (real MySQL / ClickHouse / DuckDB)
pnpm tauri dev

# Type check, unit tests, and production frontend build
pnpm typecheck
pnpm test
pnpm build

# Rust checks and unit tests
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# Build Windows installer (outputs to src-tauri/target/release/bundle/)
pnpm tauri build
```

### Adding a Custom Transmuter Codec Plugin
Adding a new format requires **only 1 new file + 1 array entry** — the UI, auto-detection, cell inspector pills, and workbench tabs all render declaratively from the registry:

1. Create a file under `src/core/codecs/<category>/myCodec.ts` implementing `CodecPlugin`:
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
     actions: [{ id: 'decode', label: 'Decode' }],
     transform(input) {
       return { output: input.slice(3), language: 'text', canChain: true };
     },
   };
   ```
2. Import and append `myCodec` to `CODEC_PLUGINS` in `src/core/codecs/registry.ts`.

---

## Roadmap

- [ ] Community testing & polish for **macOS (Apple Silicon / Intel)** and **Linux** builds (including signed macOS updates from `v0.6.4`)
- [ ] Additional Transmuter plugins (YAML, MessagePack, Snowflake ID parser, Protobuf wire decoder)
- [ ] Guarded inline cell editing with generated `UPDATE` preview & confirmation
- [ ] Saved SQL snippets & parameterized query templates
- [ ] Optional theme accent presets while keeping the zero-blur CSS variable architecture

## Contributing & License

Issues, bug reports, and pull requests are warmly welcome!
Licensed under the [MIT License](./LICENSE).
