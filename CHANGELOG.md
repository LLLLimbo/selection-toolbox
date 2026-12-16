# Changelog

本文件记录 **Ozon 智能选品（`selection-toolbox`）** 的重要版本变更。
格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning 2.0.0](./VERSIONING.md)。

## [Unreleased]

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
