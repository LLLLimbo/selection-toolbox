# Ozon 智能选品系统 (`selection-toolbox`)

基于 **Tauri 2 + Rust (`sqlx`, `rmcp`, `keyring`) + React 19 + Tailwind CSS v4** 构建的跨平台桌面端 Ozon 智能选品客户端与 MCP 桥接程序，完整实现《Ozon 智能选品系统：产品需求与技术架构文档 v1.0》。

## 架构概览

- `crates/core` (`ozon-sel-core`):
  - SQLite WAL 数据库与前向迁移（17 张核心业务与镜像表 + `VACUUM INTO` + zstd 一致性快照）
  - 选品经济模型（500 g / 1,500 ₽ 物流台阶、采购价上限倒推、实测类目校准）
  - 店小秘开放平台 API 客户端（HMAC-SHA256 签名、`token_expired` 自动刷新、限速与指数退避、30 天切片 + 180 天回补、全部 15 个数据接口）
  - Google Drive OAuth PKCE 桌面授权、`appDataFolder` 快照备份/恢复（保留 14 日 + 8 周）、多设备只读锁与接管
  - 操作系统钥匙串安全存储（macOS Keychain / Windows 凭据管理器）与审计日志
  - Antigravity 一键接入（安全合并 `~/.gemini/config/mcp_config.json` 并自动备份、导出内置 v2.0 双 Skill）
- `crates/mcp` (`ozon-sel-mcp`):
  - 基于官方 Rust SDK `rmcp` 的 `ozon-selection` MCP 服务，暴露全部 15 个工具（完全对齐 `references/mcp-contract.md`）
  - 本机加密令牌认证 IPC 桥接（macOS/Linux `0600` Unix Socket / Windows Named Pipe），另含 `127.0.0.1` Origin + Bearer 校验 HTTP 备选传输
- `src-tauri` (`ozon-selection-app`):
  - 常驻托盘桌面客户端，支持 macOS 原生 `NSVisualEffectView`、Windows 11 Mica 与 Windows 10 自动降级 L0 渐变画布
  - 内置 `seerfar-ozon-product-selection` 与 `ozon-deep-research` v2.0 Skill 资源
- `src/`:
  - 低信息密度毛玻璃单焦距探索队列、全键盘快捷键（`1`–`4` / `Space` / `←` `→` / `Ctrl+Z` / `Esc`）、杂志风深度调研报告阅读器、三池分段选品管理与 5 步 Antigravity 接入向导

## 构建与测试

本项目构建、Lint 与自动化测试统一由 **GitHub Actions** 执行（见 `.github/workflows/ci.yml`）：
- **Frontend**: TypeScript 类型检查 + Vitest 单元测试 + Vite 生产打包
- **Rust Core & MCP**: Ubuntu / Windows / macOS 三平台 `cargo clippy -D warnings` + `cargo test`
- **Tauri 2 Desktop**: Windows / macOS 跨平台桌面端与 `ozon-sel-mcp` 桥接程序打包
