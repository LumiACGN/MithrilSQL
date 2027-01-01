# MithrilSQL 更新签名与发版指南

MithrilSQL 使用 Tauri v2 官方 `tauri-plugin-updater` + minisign 签名机制，零自建服务器，直接基于 GitHub Releases 的 `latest.json` 实现安全的应用内自动更新。

## 1. 安全红线
- **严禁**将私钥 `mithrilsql.key` 或任意 `.sig` 临时文件放入 Git 仓库（`.gitignore` 已忽略 `*.key` / `*.sig`）。
- 仅将公钥（`mithrilsql.key.pub`）写入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`。

## 2. 配置 GitHub Actions 自动签名发版
在 GitHub 仓库 `Settings -> Secrets and variables -> Actions` 中添加：
- `TAURI_SIGNING_PRIVATE_KEY`：粘贴 `C:\Users\<用户名>\.tauri\mithrilsql.key` 的完整文件内容。
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`：若生成密钥时设置了口令，请填写该口令（留空则无需配置）。

每次从 **`main` 分支** 触发发版（推荐，确保跨版本共享 `main` 的 `rust-cache` 与 `sccache` 缓存）：
```bash
gh workflow run release.yml --ref main -f release_tag=v0.6.3
# 小版本若只想快速发布 Windows 安装包与绿色包，可加 -f windows_only=true
```
CI 会自动：
1. 编译带 `.sig` 签名的安装包，并使用 `pnpm tauri signer sign --app-version <ver>` 对 Windows 免安装绿色包（`MithrilSQL_<ver>_windows_x64_portable.zip`）生成 `.sig` 签名。
2. 基于 `git log <prev_tag>..<tag>`（在 `main` 上未建 tag 时自动对比 `<prev_tag>..HEAD`）提取真实更新日志（过滤纯 `chore(release): bump version` 提交，最多 20 条），生成并上传包含 `windows-x86_64-portable` 平台的 `latest.json` 到 Release 资产。
3. 使用 `--target "$GITHUB_SHA"` 创建 Release 与 Tag，不会重复触发 `on: push: tags` 工作流。

## 3. 本地手动签名发版命令（Windows PowerShell）
```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "$env:USERPROFILE\.tauri\mithrilsql.key"
# 若密钥设置了口令：
# $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<你的口令>"

pnpm tauri build --bundles nsis
```
编译完成后，将在 `src-tauri/target/release/bundle/nsis/` 下生成：
- `MithrilSQL_<version>_x64-setup.exe`
- `MithrilSQL_<version>_x64-setup.exe.sig`

## 4. `latest.json` 标准结构示例
```json
{
  "version": "0.6.3",
  "notes": "## 更新内容\n- 示例特性",
  "pub_date": "2027-01-01T08:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<MithrilSQL_0.6.3_x64-setup.exe.sig 内容>",
      "url": "https://github.com/LumiACGN/MithrilSQL/releases/download/v0.6.3/MithrilSQL_0.6.3_x64-setup.exe"
    },
    "windows-x86_64-portable": {
      "signature": "<MithrilSQL_0.6.3_windows_x64_portable.zip.sig 内容>",
      "url": "https://github.com/LumiACGN/MithrilSQL/releases/download/v0.6.3/MithrilSQL_0.6.3_windows_x64_portable.zip"
    }
  }
}
```
