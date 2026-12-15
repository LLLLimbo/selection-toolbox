# 版本号规范（Versioning Policy）

本项目（`selection-toolbox` / Ozon 智能选品）采用 **Semantic Versioning 2.0.0（语义化版本）**，并通过 Harness 合约检查脚本（`scripts/check-contracts.mjs`）在本地开发与 GitHub Actions CI/Release 中强制校验。

## 1. 版本号格式

```text
MAJOR.MINOR.PATCH[-PRERELEASE]
```

- **合法正则**：`^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$`
- **禁止使用 `+build` 元数据后缀**，以避免 Windows MSI/NSIS 与 macOS `CFBundleShortVersionString` 打包器兼容问题。
- **Git 发布标签（Tag）** 必须统一使用 `v` 前缀，且与清单版本号完全一致：
  - 正式版：`v0.1.0`、`v1.2.0`
  - 预发布版：`v0.2.0-rc.1`、`v1.0.0-beta.2`

## 2. 递增规则

### `0.y.z` 阶段（首个正式大版本 `1.0.0` 之前）

| 变更类型 | 递增位 | 示例 | 典型场景 |
| :--- | :--- | :--- | :--- |
| 新功能 / 协议演进 / 数据库迁移 | `MINOR` (`0.Y.0`) | `0.1.0 → 0.2.0` | 新增页面或核心功能、新增/调整 MCP 工具或 Skill 契约、新增 SQLite 迁移文件、重大体验改版 |
| 缺陷修复 / 工程与打包优化 | `PATCH` (`0.y.Z`) | `0.1.0 → 0.1.1` | Bug 修复、文案与样式微调、CI/签名脚本修复、Harness 与测试加固 |
| 内部灰度 / 发布候选 | `PRERELEASE` | `0.2.0-rc.1` | 正式发版前跨平台回归验证 |

### `1.0.0+` 阶段（稳定版）

| 变更类型 | 递增位 | 示例 | 典型场景 |
| :--- | :--- | :--- | :--- |
| 不兼容破坏性变更 | `MAJOR` (`X.0.0`) | `1.3.2 → 2.0.0` | 破坏性 MCP 契约变更、不兼容配置结构或架构重构 |
| 向后兼容的新功能 | `MINOR` (`x.Y.0`) | `1.3.2 → 1.4.0` | 新增业务功能、新增可选 MCP 工具/字段、向后兼容迁移 |
| 向后兼容的缺陷修复 | `PATCH` (`x.y.Z`) | `1.3.2 → 1.3.3` | 仅包含 Bug 修复、性能或安全性修补 |

## 3. 统一版本源与同步清单

以下三处清单文件的版本号必须**始终保持严格一致**，禁止单独修改其中任意一处：

| 文件 | 字段路径 | 用途 |
| :--- | :--- | :--- |
| `package.json` | `"version"` | 前端工程与 Vite 编译期注入 `__APP_VERSION__` 的单一真源 |
| `Cargo.toml` | `[workspace.package].version` | Rust Workspace 统一版本号（`ozon-sel-core`、`ozon-sel-mcp`、`ozon-selection-app`） |
| `src-tauri/tauri.conf.json` | `"version"` | Tauri 2 桌面应用元信息、Windows 安装包与 macOS `.app` / `.dmg` 版本号 |

### 继承与运行时传递约束

1. **Rust 子 Crate 强制继承 Workspace 版本**：
   - `crates/core/Cargo.toml`、`crates/mcp/Cargo.toml`、`src-tauri/Cargo.toml` 必须声明 `version.workspace = true`，禁止硬编码独立的 `version = "..."`。
   - Rust 运行时统一通过 `env!("CARGO_PKG_VERSION")` 读取（`CLIENT_VERSION`、MCP `serverInfo.version`）。
2. **前端版本注入**：
   - `vite.config.ts` 从 `package.json` 读取 `version` 并注入编译期常量 `__APP_VERSION__`；前端通过 `src/lib/version.ts`（并在 Tauri 运行时辅助对齐 `getVersion()`）展示版本号，禁止在组件中硬编码版本字符串。
3. **变更日志同步**：
   - `CHANGELOG.md` 必须维护 `## [Unreleased]` 以及当前版本对应的 `## [X.Y.Z] - YYYY-MM-DD` 章节。

## 4. Harness 自动校验（CI & 本地）

`scripts/check-contracts.mjs` 的 `version-sync` 守卫会在 `npm run check:contracts`、`npm run harness:fast`、`npm run harness:full`、CI（`.github/workflows/ci.yml`）以及 Release（`.github/workflows/release.yml`）中自动执行以下检查：

1. 三处清单版本号均符合 SemVer 规范且**完全一致**。
2. 全部 Rust Workspace 成员均使用 `version.workspace = true`，无私自覆写版本。
3. `vite.config.ts` 正确配置 `__APP_VERSION__` 注入。
4. `CHANGELOG.md` 存在且包含 `## [Unreleased]` 与当前版本 `## [<version>]` 条目。
5. 当处于 Git Tag 构建（`GITHUB_REF_TYPE=tag` 或 `refs/tags/v*`）或传入 `--expect-tag <tag>` 时，强制校验 Tag 去掉 `v` 前缀后与当前清单版本号完全一致。

## 5. 标准发版流程

推荐使用内置脚本一次性同步所有清单与变更日志：

```bash
# 递增修订号 / 次版本号 / 主版本号，或指定精确版本号
npm run version:bump -- patch
npm run version:bump -- minor
npm run version:bump -- 0.2.0-rc.1

# 仅预览变更不落盘
npm run version:bump -- minor --dry-run
```

标准发布步骤：

1. 运行 `npm run version:bump -- <patch|minor|major|X.Y.Z>` 同步三处清单与 `CHANGELOG.md`。
2. 在 `CHANGELOG.md` 对应版本下补充面向用户的变更说明。
3. 运行完整验证：`npm run harness:full`。
4. 提交变更并打标推送：
   ```bash
   git add package.json Cargo.toml src-tauri/tauri.conf.json CHANGELOG.md
   git commit -m "chore(release): vX.Y.Z"
   git tag -a vX.Y.Z -m "Release vX.Y.Z"
   git push origin main --follow-tags
   ```
5. 推送 `v*` 标签后，GitHub Actions `.github/workflows/release.yml` 将先校验版本号与标签一致性，再自动构建 Windows 与 macOS 发布包。
