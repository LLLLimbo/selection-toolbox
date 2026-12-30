# Ozon Selection Toolbox (`selection-toolbox`)

[中文用户手册（图文 PDF）](docs/guide/Ozon智能选品用户手册.pdf)

Cross-platform native GPU-accelerated desktop Ozon smart product selection client and MCP bridge built with **100% Pure Rust (GPUI / `gpui-kit` + `sqlx` + `rmcp` + `keyring`)** — zero WebView and zero Node.js runtime dependencies.

## Sign-In & Workspace

Download the official client from [GitHub Releases](https://github.com/LLLLimbo/selection-toolbox/releases/latest). Development and release builds use separate identity services and local workspaces; sign-in state from a development build does not migrate to the release build.

Choose **Sign in via browser** to open Logto in your system browser. You can register or sign in with Google. In version 0.3.1 and later, you can also sign in with a password and an administrator-provisioned phone number or username (lowercase letters a–z). Select the correct country code for a phone number. Enter your password only on the Logto page. Password accounts have no self-registration or SMS sign-in.

Starting with **0.3.2**, signing in automatically opens that account’s local workspace. Choose **Switch account** in the sidebar or Platform Connections to lock the current workspace and sign in again. Canceling leaves the toolbox locked. One account is active at a time. Each has a separate SQLite database, image cache, HTML exports, platform credentials, task history, settings and cloud backups. To add a password to a Google account, ask the administrator to update the existing Logto user. A newly created user with the same email or phone number gets a separate workspace.

**Upgrading an existing installation**

- Quit older clients on all devices. Sign in with your original account to migrate the database and saved Seerfar, Dianxiaomi and Google Drive connections. If someone else signs in first, they get their own workspace. The original data stays available for the original account.
- If the old database has no owner, verify the email, username or masked phone number before selecting **Import existing data**. Choosing **Start with an empty workspace** leaves the old data unclaimed. You can import later through Platform Connections after signing in again, provided the workspace is still empty.
- The original files are retained under the owner's `upgrade_backup` directory. Keep the new workspace and that backup together. Older clients cannot open the new layout. HTML reports exported to Downloads before the upgrade remain there.

- To change a password, select **Settings → Platform Connections → Manage password** and verify the account in your browser. For a forgotten password or a new number, contact the administrator to verify your identity and update the original account.
- Sessions are restored online at startup. Brief network drops during use are tolerated until the current session expires. After closing the window, an active session continues running in the system tray.
- Click the account at the bottom of the sidebar to check the signed-in account for the local workspace under **Settings → Platform Connections**. Choosing **Sign Out** immediately pauses MCP tools, product selection tasks, Dianxiaomi sync, and cloud backups, requiring manual sign-in next time. Quitting the client preserves a recoverable session. External assistant schedules remain managed by the assistant.
- Authorize Google Drive separately in each workspace. Even on the same Drive, each workspace has its own device lock and retention policy. Use **Find legacy backups** to check older files manually. Importing an unowned backup requires confirmation and an exclusive ownership update on Drive. An active older client can keep the workspace read-only until its lock expires.
- If Google Drive authorization expires, choose **Reauthorize Google Drive** and sign in with the original backup account. Once the workspace is writable, open **Settings → Cloud Backup and Restore** and create a snapshot to verify the connection. See [Google Drive recovery](GOOGLE_DRIVE_RECOVERY.md) for other read-only states.
- After upgrading, pause the old generic tasks and run setup again under **Settings → Automated Selection Tasks** in each account. Restart the assistant to reconnect after a session ends. A task receiving `AUTH_REQUIRED` must stop. Never provide toolbox sign-in credentials to an assistant.

See [Logto Single Sign-On](LOGTO_SSO.md) and [workspace storage and migration](MULTI_ACCOUNT_WORKSPACES.md). Workspace isolation applies within the app and its interfaces. Local databases and compressed snapshots have no additional application-level encryption. Use separate OS accounts when sharing a computer with people who must not have file access. External browser sessions, exported files and information already delivered to assistants remain outside the sign-in controls.

## Selection candidates

**选品候选池** opens in list view with **全部** selected. Filter by the recommendation date using **今天**, **昨天**, **近 7 天** or **选择日期**. The scheduled selection time zone determines today's date. Dots in the calendar indicate days with recommendations. Switching between list and card views keeps the date filter.

Each product appears once per filter, using its newest recommendation in that range. Select an earlier day to see that day's metrics and score. Decisions apply to the product across all dates. The sidebar counts pending products across all dates, while the page counts pending products in the selected range.

**全览清单** shows 10 products per page. Scroll within the list or use **←** and **→** to change pages. The same keys move one product at a time in **极速筛卡**. Page size is independent of the daily recommendation target.

## Selection scoring

Open **系统设置 → 常规与推荐 → 七维评分权重**. Default mode calibrates weights from recent feedback. Custom mode keeps your saved weights fixed. Adjust a slider or type a whole percentage. The other six weights share the remaining percentage proportionally. **恢复默认比例** resets the percentages and keeps custom mode active. Select **默认** to resume automatic calibration.

Saved changes apply to the next selection run. Existing recommendations keep their scores, tiers and order. If you previously configured an assistant, use **系统设置 → 自动选品任务 → 高级选项 → 仅同步技能** to update its selection instructions.

## New user tutorial

A new, empty workspace offers a [three-step tutorial](ONBOARDING_TOUR.md) in **选品候选池**. Use an offline sample product to read the suggested purchase ceiling, make a decision and find the result in the corresponding pool or research queue. The tutorial saves no decisions and creates no research tasks. Opening it preserves eligibility for a deferred legacy import.

Skip the invitation or replay the tutorial from **Settings → General & Recommendations → New user tutorial**. The final screen and the empty queue show the next available action for the current workspace. Connecting Seerfar, configuring the assistant and importing data each require a separate user action.

## Architecture Overview

- `crates/core` (`ozon-sel-core`):
  - SQLite WAL database and forward-only migrations (17 core business and mirror tables + `VACUUM INTO` + zstd consistent snapshots)
  - Product selection economics model (500 g / 1,500 ₽ logistics tiers, reverse-calculated max procurement cost, empirical category calibration)
  - Dianxiaomi Open Platform API client (HMAC-SHA256 signing, automatic `token_expired` refresh, rate limiting, and exponential backoff)
  - Google Drive OAuth PKCE desktop authorization, `appDataFolder` snapshot backup/restore, multi-device read-only lock, and takeover
  - OS keyring secure storage (macOS Keychain / Windows Credential Manager) and audit logging
  - One-click integration for Antigravity, WorkBuddy (China), and WorkBuddy (International), including MCP config merging, syncing both bundled skills, and configuring product selection and deep research tasks
- `crates/mcp` (`ozon-sel-mcp`):
  - Standalone lightweight `rmcp` MCP stdio sidecar exposing all 16 tools (strictly aligned with `resources/skills/*/references/mcp-contract.md`)
  - Local cryptographic-token authenticated IPC bridge (macOS/Linux `0600` Unix Socket / Windows Named Pipe), plus a `127.0.0.1` HTTP fallback transport
- `crates/app` (`ozon-selection-app`):
  - Native 120 FPS cross-platform desktop client built on **GPUI + `gpui-kit`** (Windows DirectX 11 + DirectWrite + Win11 Mica / macOS Metal + Vibrancy)
  - Persistent system tray (`tray-icon` + `muda`): closing the main window releases the GPU surface while keeping background services running during a valid session
  - 6 core business views: Market Dashboard, Selection Candidates (date filters, card review, list mode, keyboard shortcuts and detail drawer), Deep Research (native GPU 24-month trend chart + Core-connected profit calculator + native Markdown renderer), History Reports, Selection Pool, and Settings (including automated selection tasks and category target quotas)
- `xtask` (`cargo xtask`):
  - Pure-Rust engineering toolchain: contract & guardrail checks, deterministic `.skill` packaging, synchronized SemVer bumping, local/CI verification harness, single-file Windows NSIS installer packaging, and macOS `.app` assembly

## Automated Selection Tasks

Choose one assistant under **Settings → Automated Selection Tasks** to handle both daily product selection and deep research. Daily selection defaults to 07:30 and can be customized. Legacy configurations default to Antigravity. Place `ozon-sel-mcp` in the same directory as the main app, and keep your computer and both clients online while tasks run.

| Assistant | User-Level MCP File | Deep Research |
| --- | --- | --- |
| Antigravity | `~/.gemini/config/mcp_config.json` | Every 10 minutes by default, 1 item per run (interval configurable) |
| WorkBuddy (China) | `~/.workbuddy/mcp.json` | Once per hour, up to 5 items sequentially per run |
| WorkBuddy (International) | `~/.workbuddy-ai/mcp.json` | Once per hour, up to 5 items sequentially per run |

One-click setup writes a separate `ozon-selection-<connection ID>` server entry per workspace and assistant, plus two shared skills under `skills/`. Configuration files contain the public connection ID. The OS keyring holds the connection secret. The old `ozon-selection` entry has no business access. Setup backs up existing configuration in place and overwritten skill files in `.ozon-skill-backups/`. Pause the previous assistant’s timers when switching assistants to avoid unnecessary runs.

- **Antigravity** generates two task files per account. After restarting, enable the two tasks ending in the connection ID shown in the toolbox.
- **WorkBuddy** opens the selected edition and copies the task instructions. Check the executable path and trust the exact connection name shown in the toolbox under **Connectors → Custom Connectors → My MCP**. Paste and send the instructions once in a new chat, then check that each local task is limited to that connector. Update the configuration and send the instructions again after a schedule change.
- The toolbox displays the latest successful call and task call status. For WorkBuddy, the enabled status of scheduled tasks is governed by the **Scheduled Tasks** page inside that client.

## Local Development & Verification

Debug builds use a separate development tenant, `development` data subdirectory, OS keyring service name, and MCP channel. Always pair the client and bridge binary from the same build profile. See [Password sign-in](LOGTO_PASSWORD_LOGIN.md) for production and development tenant settings, account provisioning and live verification.

```bash
# Run the native GPUI desktop app directly
cargo run -p ozon-selection-app

# Fast check (contracts + core/mcp lint)
cargo xtask harness fast

# Full verification (contracts + full workspace build & unit tests)
cargo xtask harness full

# Verify discovery document and loopback callback against the dev tenant (no Google account needed)
cargo test -p ozon-selection-app development_discovery_and_loopback_redirect -- --ignored

# Interactive dev-only test. Use a password account without email in the browser.
# The test uses a temporary database and an in-memory keyring.
cargo test -p ozon-selection-app development_browser_password_lifecycle -- --ignored --nocapture

# Package root *.skill archives
cargo xtask pack-skills
```

## CI & Cross-Platform Releases

Before releasing, configure production `LOGTO_ISSUER` (including `/oidc`) and `LOGTO_APP_ID` in GitHub Actions repository variables. Local release builds use the same build-time environment variables. Google is the only public registration method. The production tenant also accepts passwords for usernames and phone numbers assigned by an administrator. The Google Web client secret is configured only in Logto. `GOOGLE_OAUTH_CLIENT_ID` and `GOOGLE_OAUTH_CLIENT_SECRET` used for backup belong to the separate Drive desktop client.

Builds, tests, and packaging are automated via GitHub Actions (see `.github/workflows/ci.yml` and `.github/workflows/release.yml`):
- **Windows**: Builds `ozon-selection-app.exe` + `ozon-sel-mcp.exe` and runs `cargo xtask package-windows` to produce a single NSIS installer (`OzonSelection_<version>_x64-setup.exe`).
- **macOS**: Builds the native Metal client and sidecar, then runs `cargo xtask stage-macos-app` and `scripts/macos-sign-and-package.sh` for signing, verification, and DMG packaging.
- **Verifying installers**: Run `Get-FileHash -Algorithm SHA256` on Windows or `shasum -a 256` on macOS and compare the digest against `SHA256SUMS.txt` on the same release page. The Windows installer does not carry a publisher code signature. The macOS app is ad-hoc signed and not notarized by Apple.
