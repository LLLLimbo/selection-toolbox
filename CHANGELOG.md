# Changelog

本文件记录 **Ozon 智能选品（`selection-toolbox`）** 的重要版本变更。
格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning 2.0.0](./VERSIONING.md)。

## [Unreleased]

### Added
- 制定项目语义化版本号规范（`VERSIONING.md`），并在 Harness (`scripts/check-contracts.mjs`) 中集成跨清单版本同步、Workspace 继承、变更日志与 Git Tag 一致性校验。
- 新增版本同步递增脚本 `scripts/bump-version.mjs`（`npm run version:bump`）。
- 在客户端左侧导航栏「系统设置」下方新增当前版本号展示与点击复制功能。

## [0.1.0] - 2026-12-15

### Added
- 跨平台 Tauri 2 + Rust (`ozon-sel-core` / `ozon-sel-mcp`) + React 19 桌面选品客户端与 MCP 桥接服务基础架构。
- SQLite WAL 持久化与前向迁移、选品经济模型、店小秘开放平台同步、Google Drive OAuth 备份/恢复与多设备只读锁。
- Antigravity 一键接入向导（MCP 配置、内置双 Skill 导出与定时自动化任务配置）。
- 工程化 Harness 校验体系（`AGENTS.md`、前后端 IPC/MCP 契约检查、文件行数护栏、Core/MCP 回归测试与 GitHub Actions 跨平台构建签名）。
