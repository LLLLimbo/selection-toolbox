# Ozon 智能选品系统 (`selection-toolbox`)

基于 **100% 纯 Rust（GPUI / `gpui-kit` + `sqlx` + `rmcp` + `keyring`）** 构建的跨平台原生 GPU 加速桌面端 Ozon 智能选品客户端与 MCP 桥接程序（零 WebView、零 Node.js 运行时依赖）。

## 架构概览

- `crates/core` (`ozon-sel-core`):
  - SQLite WAL 数据库与前向迁移（17 张核心业务与镜像表 + `VACUUM INTO` + zstd 一致性快照）
  - 选品经济模型（500 g / 1,500 ₽ 物流台阶、采购价上限倒推、实测类目校准）
  - 店小秘开放平台 API 客户端（HMAC-SHA256 签名、`token_expired` 自动刷新、限速与指数退避）
  - Google Drive OAuth PKCE 桌面授权、`appDataFolder` 快照备份/恢复、多设备只读锁与接管
  - 操作系统钥匙串安全存储（macOS Keychain / Windows 凭据管理器）与审计日志
  - Antigravity、WorkBuddy 国内版和国际版一键接入，支持合并 MCP 配置、同步两套内置技能和配置选品与调研任务
- `crates/mcp` (`ozon-sel-mcp`):
  - 独立轻量 `rmcp` MCP stdio Sidecar，暴露全部 16 个工具（与 `resources/skills/*/references/mcp-contract.md` 严格对齐）
  - 本机加密令牌认证 IPC 桥接（macOS/Linux `0600` Unix Socket / Windows Named Pipe），另含 `127.0.0.1` HTTP 备选传输
- `crates/app` (`ozon-selection-app`):
  - 基于 **GPUI + `gpui-kit`** 的原生 120 FPS 跨平台桌面客户端（Windows DirectX 11 + DirectWrite + Win11 Mica / macOS Metal + Vibrancy）
  - 常驻系统托盘（`tray-icon` + `muda`），关闭主窗口释放 GPU 表面并后台保活 MCP IPC 与云备份任务
  - 6 大业务视图：市场大盘、今日选品（卡片精审 + 列表模式 + 全键盘快捷键 + 详情抽屉）、深度调研（原生 GPU 24 个月趋势曲线 + 直连 Core 的利润试算器 + 原生 Markdown 渲染）、历史报告、选品池与系统设置（含自动选品任务与类目定向配额）
- `xtask` (`cargo xtask`):
  - 纯 Rust 工程工具链：契约与护栏检查、确定性 `.skill` 打包、SemVer 同步递增、本地/CI 验证 Harness、Windows 单一 NSIS 安装包构建与 macOS `.app` 组装

## 自动选品任务

在「系统设置 → 自动选品任务」选择一个助手，同时负责每日选品和深度调研。每日选品默认 07:30，可修改。旧版配置默认使用 Antigravity。请将 `ozon-sel-mcp` 和主程序放在同一目录，运行任务时保持电脑和两个客户端在线。

| 助手 | 用户级 MCP 文件 | 深度调研 |
| --- | --- | --- |
| Antigravity | `~/.gemini/config/mcp_config.json` | 默认每 10 分钟，每轮一件，间隔可调 |
| WorkBuddy 国内版 | `~/.workbuddy/mcp.json` | 每小时一次，每轮依次处理最多 5 件 |
| WorkBuddy 国际版 | `~/.workbuddy-ai/mcp.json` | 每小时一次，每轮依次处理最多 5 件 |

一键配置仅更新所选助手的 `ozon-selection` 服务和相应 `skills/` 下的两套技能。已有 MCP 文件变更前在原目录备份，技能中被替换的文件备份到相应助手配置目录的 `.ozon-skill-backups/`。切换助手后请在原助手中暂停两项定时任务，以免继续消耗额度。工具箱会拒绝未选中助手的调用。

- **Antigravity** 会生成两份任务文件。刷新或重启后在 Automations 中确认两项任务已启用。
- **WorkBuddy** 会打开所选版本并复制任务指令。首次使用时，在「连接器 → 自定义连接器 → 我的 MCP」核对 `ozon-selection` 指向的程序并确认信任。在新对话中粘贴并发送一次指令，确认两项本机任务的时间和权限。修改时间后请更新配置并再次发送，指令会要求更新同名任务。
- 工具箱显示最近成功调用和任务调用情况。WorkBuddy 中定时任务的启用状态以该客户端的「定时任务」页面为准。

## 本地开发与验证

```bash
# 直接运行原生 GPUI 桌面端
cargo run -p ozon-selection-app

# 快速检查（契约 + core/mcp lint）
cargo xtask harness fast

# 完整验证（契约 + 全工作区编译与单测）
cargo xtask harness full

# 打包根目录下 *.skill 归档
cargo xtask pack-skills
```

## CI 与跨平台发布

构建、测试与打包由 GitHub Actions 自动执行（见 `.github/workflows/ci.yml` 与 `.github/workflows/release.yml`）：
- **Windows**：构建 `ozon-selection-app.exe` + `ozon-sel-mcp.exe`，经 `cargo xtask package-windows` 产出单一 NSIS 安装包（`OzonSelection_<version>_x64-setup.exe`）。
- **macOS**：构建原生 Metal 客户端与 sidecar，经 `cargo xtask stage-macos-app` 与 `scripts/macos-sign-and-package.sh` 完成签名、校验与 DMG 打包。
- **未公证测试版在 Apple Silicon macOS 首次打开**：拖入 `应用程序 (Applications)` 后在终端执行一次：
  ```bash
  xattr -cr /Applications/OzonSelection.app && open /Applications/OzonSelection.app
  ```
