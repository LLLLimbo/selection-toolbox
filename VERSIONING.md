# 版本号规范（Versioning Policy）

本项目（`selection-toolbox` / Ozon 智能选品）采用 **Semantic Versioning 2.0.0（语义化版本）**，并通过纯 Rust Harness（`cargo xtask check-contracts`）在本地开发与 GitHub Actions CI/Release 中强制校验。

## 1. 版本号格式

```text
MAJOR.MINOR.PATCH[-PRERELEASE]
```

- **合法正则**：`^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$`
- **禁止使用 `+build` 元数据后缀**，以避免 Windows NSIS 与 macOS `CFBundleShortVersionString` 打包器兼容问题。
- **Git 发布标签（Tag）** 必须统一使用 `v` 前缀，且与 `Cargo.toml` 版本号完全一致（如 `v0.1.0`、`v0.2.0-rc.1`）。

## 2. 单一版本源与继承约束

- **唯一真源**：根 `Cargo.toml` 的 `[workspace.package].version`。
- **强制继承**：全部 Workspace 成员（`crates/core`、`crates/mcp`、`crates/app`、`xtask`）必须声明 `version.workspace = true`，禁止各自硬编码版本号。
- **运行时与打包读取**：
  - 应用界面、日志、MCP `serverInfo.version` 统一通过 `env!("CARGO_PKG_VERSION")` 编译期读取。
  - Windows 单一 NSIS 安装包（`cargo xtask package-windows`）与 macOS `.app` / `.dmg`（`cargo xtask stage-macos-app` + `scripts/macos-sign-and-package.sh`）自动从根 `Cargo.toml` 读取版本号。
- **变更日志同步**：`CHANGELOG.md` 必须维护 `## [Unreleased]` 以及当前版本对应的 `## [X.Y.Z] - YYYY-MM-DD` 章节。

## 3. 标准发版流程

```bash
# 递增修订号 / 次版本号 / 主版本号，或指定精确版本号
cargo xtask bump-version patch
cargo xtask bump-version minor
cargo xtask bump-version 0.2.0-rc.1

# 仅预览变更不落盘
cargo xtask bump-version minor --dry-run
```

标准发布步骤：
1. 运行 `cargo xtask bump-version <patch|minor|major|X.Y.Z>` 同步 `Cargo.toml` 与 `CHANGELOG.md`。
2. 在 `CHANGELOG.md` 对应版本下补充变更说明。
3. 运行完整纯 Rust 验证：`cargo xtask harness full`。
4. 提交变更并打标推送：
   ```bash
   git add Cargo.toml CHANGELOG.md
   git commit -m "chore(release): vX.Y.Z"
   git tag -a vX.Y.Z -m "Release vX.Y.Z"
   git push origin main --follow-tags
   ```
5. 推送 `v*` 标签后，GitHub Actions `.github/workflows/release.yml` 自动校验标签一致性并产出 Windows 单一 NSIS 安装包与 macOS DMG。
