# Changelog

本文件记录 **Ozon 智能选品（`selection-toolbox`）** 的重要版本变更。
格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning 2.0.0](./VERSIONING.md)。

## [Unreleased]

## [0.3.2] - 2026-12-22

### 升级须知
- 使用原工具箱账号登录即可迁移已有工作区和平台连接。尚未绑定账号的旧库可在核对账号后导入，也可选择空白工作区。升级前请退出其他设备的旧版客户端。
- 请在各账号的「自动选品任务」中重新配置助手和定时任务，停用旧的通用任务。每个账号只运行自己的任务。已导出到下载目录的报告保持原样。

### Added
- 支持同一台电脑使用多个工具箱账号。登录时自动进入对应工作区，可在侧栏切换账号。
- 选品库、图片、报告、平台凭据、助手连接和云端备份按账号独立保存。切换账号会停止原会话的工具调用和后台同步。

## [0.3.1] - 2026-12-21

### 升级须知
- 正式版支持 Google 注册和登录。升级后请继续使用原账号，已有工作区和平台连接会保留。如需改用密码登录，请管理员在原账号上开通，另建账号无法访问原工作区。
- Windows 请下载 `x64-setup.exe`，Apple 芯片的 Mac 请下载 `aarch64.dmg`。Windows 安装包未做发布者签名，macOS 使用临时签名，未做 Apple 公证。两份安装包均提供 SHA-256 校验值。

### Added
- 客户端支持管理员开通的手机号或英文小写用户名配合密码登录。已有用户可在原账号上增加登录方式，同一账号的两种登录名共用一个密码。
- 在「系统设置 → 平台账号连接」选择「管理密码」，即可在浏览器核对账号并改密。手机号在客户端脱敏展示，忘记密码请联系管理员。Google Drive 备份仍需单独授权。

### Fixed
- 修复缺少邮箱和姓名的账号无法登录或续期的问题。登录名变化不影响已绑定工作区和快照的归属。

## [0.3.0] - 2026-12-18

### 升级须知
- 首次启动请联网并使用 Google 登录。核对账号后再确认绑定，已有选品库、平台连接和自动任务会保留。每个系统用户的工作区只绑定一个账号，解绑入口暂未开放。
- 开发版和正式版的工作区相互独立。正式版首次使用需要单独登录。Google Drive 备份仍需另行授权。
- Windows 请下载 `x64-setup.exe` 安装包，macOS 请按芯片架构选择 DMG。Windows 安装包未做发布者签名，macOS 使用临时签名，未做 Apple 公证。两份安装包均提供 SHA-256 校验值。

### Added
- 通过 Logto Cloud 在系统浏览器使用 Google 注册和登录，支持本机工作区归属确认、启动恢复和自动续期。
- 未登录、退出或会话失效时锁定业务界面、MCP 工具和后台任务。本次登录领取但未完成的调研任务在可写时退回队列。
- 自动选品支持 WorkBuddy 国内版和国际版，可与 Antigravity 切换使用。每次只启用一个助手。
- 选品偏好支持自定义预设和目标类目筛选。

### Changed
- 登录与 Google Drive 授权分离。快照恢复和设备接管会校验账号归属，旧版快照需手动确认导入。
- 两套内置技能收到 `AUTH_REQUIRED` 时结束本轮，已安装的助手需重新同步技能及任务指令。

### Fixed
- 修复 macOS 打包脚本读取工作区版本号的问题。

## [0.2.0] - 2026-12-16

### Changed
- 移除 Tauri 2 / WebView / React / Node.js 前端栈，全量迁移为基于 **GPUI (`gpui-kit`)** 的 100% 纯 Rust 跨平台原生 GPU 加速桌面客户端（`crates/app`），1:1 保留原版毛玻璃视觉、交互动画、全部 6 大业务视图与中文文案。
- 移除 Node.js 脚本工具链，迁移为纯 Rust `cargo xtask`（契约检查、Skill 打包、版本同步、验证 Harness、Windows 单一 NSIS 安装包与 macOS `.app` 组装）。
- 经济学利润试算器直接复用 `ozon-sel-core::economics`，实现单一事实源。

### Added
- 精简 Windows 分发为单一 NSIS 安装包（支持中文 UTF-8 界面，并自动识别旧版 `v0.1.0` Tauri 安装目录实现无缝升级覆盖，保留本地数据与系统钥匙串凭证）。
- GitHub Actions `release.yml` 打标自动构建并发布 Windows NSIS 安装包与 macOS DMG 至 GitHub Release。
- 制定项目语义化版本号规范（`VERSIONING.md`），并在纯 Rust Harness (`cargo xtask check-contracts`) 中集成跨 Crate 版本继承、变更日志与 Git Tag 一致性校验。
- 在客户端左侧导航栏「系统设置」下方新增当前版本号展示与点击复制功能。

## [0.1.0] - 2026-12-15

### Added
- 跨平台 Tauri 2 + Rust (`ozon-sel-core` / `ozon-sel-mcp`) + React 19 桌面选品客户端与 MCP 桥接服务基础架构。
- SQLite WAL 持久化与前向迁移、选品经济模型、店小秘开放平台同步、Google Drive OAuth 备份/恢复与多设备只读锁。
- Antigravity 一键接入向导（MCP 配置、内置双 Skill 导出与定时自动化任务配置）。
- 工程化 Harness 校验体系（`AGENTS.md`、前后端 IPC/MCP 契约检查、文件行数护栏、Core/MCP 回归测试与 GitHub Actions 跨平台构建签名）。
