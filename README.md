# Ozon Selection Toolbox (`selection-toolbox`)

Cross-platform native GPU-accelerated desktop Ozon smart product selection client and MCP bridge built with **100% Pure Rust (GPUI / `gpui-kit` + `sqlx` + `rmcp` + `keyring`)** — zero WebView and zero Node.js runtime dependencies.

## Sign-In & Workspace

Download the official client from [GitHub Releases](https://github.com/LLLLimbo/selection-toolbox/releases/latest). Development and release builds use separate identity services and local workspaces; sign-in state from a development build does not migrate to the release build.

Choose **Sign in via browser** to open Logto in your system browser. Google sign-in and self-registration remain available. In the 0.3.1 development tenant, an administrator can also provision a lowercase username (letters a–z) or a phone number with a password. Use the correct country code. Enter the password only on the Logto page. Password accounts have no self-registration or SMS sign-in. Production still uses Google only.

Check the email address, username or masked phone number before confirming the first binding. Upgrades include your existing local database, platform connections and automated tasks. Canceling preserves the original data. Each OS user has one workspace. Only the same Logto user can reopen it. To add a password to a Google account, ask the administrator to update the existing user. A second account cannot inherit the workspace. Use separate OS accounts on shared computers.

- To change a password, select **Settings → Platform Connections → Manage password** and verify the account in your browser. For a forgotten password or a new number, contact the administrator to verify your identity and update the original account.
- Sessions are restored online at startup. Brief network drops during use are tolerated until the current session expires. After closing the window, an active session continues running in the system tray.
- Click the account at the bottom of the sidebar to check the signed-in account for the local workspace under **Settings → Platform Connections**. Choosing **Sign Out** immediately pauses MCP tools, product selection tasks, Dianxiaomi sync, and cloud backups, requiring manual sign-in next time. Quitting the client preserves a recoverable session. External assistant schedules remain managed by the assistant.
- Google Drive backup must be authorized separately under **Settings → Platform Connections**. Snapshot ownership is verified before restoration; legacy snapshots without ownership metadata must have their source confirmed and be imported manually. Signing out of the toolbox does not revoke Drive authorization.
- After upgrading, re-sync the two bundled skills for your selected assistant under **Settings → Automated Selection Tasks** to update the installed task instructions. When an assistant receives `AUTH_REQUIRED`, it ends the current run without retrying or signing in on your behalf. Never provide your toolbox sign-in credentials to an assistant.

See [Logto Single Sign-On](LOGTO_SSO.md) for detailed configuration and verification. The local SQLite database and compressed snapshots are not encrypted at the application layer—please protect your OS user account and backups.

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
  - 6 core business views: Market Dashboard, Today's Selection (card review + list mode + full keyboard shortcuts + detail drawer), Deep Research (native GPU 24-month trend chart + Core-connected profit calculator + native Markdown renderer), History Reports, Selection Pool, and Settings (including automated selection tasks and category target quotas)
- `xtask` (`cargo xtask`):
  - Pure-Rust engineering toolchain: contract & guardrail checks, deterministic `.skill` packaging, synchronized SemVer bumping, local/CI verification harness, single-file Windows NSIS installer packaging, and macOS `.app` assembly

## Automated Selection Tasks

Choose one assistant under **Settings → Automated Selection Tasks** to handle both daily product selection and deep research. Daily selection defaults to 07:30 and can be customized. Legacy configurations default to Antigravity. Place `ozon-sel-mcp` in the same directory as the main app, and keep your computer and both clients online while tasks run.

| Assistant | User-Level MCP File | Deep Research |
| --- | --- | --- |
| Antigravity | `~/.gemini/config/mcp_config.json` | Every 10 minutes by default, 1 item per run (interval configurable) |
| WorkBuddy (China) | `~/.workbuddy/mcp.json` | Once per hour, up to 5 items sequentially per run |
| WorkBuddy (International) | `~/.workbuddy-ai/mcp.json` | Once per hour, up to 5 items sequentially per run |

One-click setup only updates the `ozon-selection` server entry and the two bundled skills under `skills/` for the selected assistant. Existing MCP config files are backed up in place before modification, and overwritten skill files are backed up to `.ozon-skill-backups/` in that assistant's config directory. When switching assistants, pause the two scheduled tasks in the previous assistant so they do not keep consuming quota. The toolbox rejects calls from unselected assistants.

- **Antigravity** generates two task files. After refreshing or restarting, confirm in Automations that both tasks are enabled.
- **WorkBuddy** opens the selected edition and copies the task instructions. On first use, check the executable path of `ozon-selection` and mark it trusted under **Connectors → Custom Connectors → My MCP**. Paste and send the instructions once in a new chat, then confirm the schedule and permissions for the two local tasks. After changing the schedule, update the configuration and send the instructions again—they will instruct the assistant to update the tasks with the same names.
- The toolbox displays the latest successful call and task call status. For WorkBuddy, the enabled status of scheduled tasks is governed by the **Scheduled Tasks** page inside that client.

## Local Development & Verification

Debug builds use a separate development tenant, `development` data subdirectory, OS keyring service name, and MCP channel. Always pair the client and bridge binary from the same build profile. See [Password sign-in](LOGTO_PASSWORD_LOGIN.md) for development tenant settings, account provisioning and rollout conditions.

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

Before releasing, configure production `LOGTO_ISSUER` (including `/oidc`) and `LOGTO_APP_ID` in GitHub Actions repository variables. Local release builds use the same build-time environment variables. The production tenant must configure the Google Web connector and allow external sign-ups. The Google Web client secret is configured only in Logto. `GOOGLE_OAUTH_CLIENT_ID` and `GOOGLE_OAUTH_CLIENT_SECRET` used for backup belong to the separate Drive desktop client.

Builds, tests, and packaging are automated via GitHub Actions (see `.github/workflows/ci.yml` and `.github/workflows/release.yml`):
- **Windows**: Builds `ozon-selection-app.exe` + `ozon-sel-mcp.exe` and runs `cargo xtask package-windows` to produce a single NSIS installer (`OzonSelection_<version>_x64-setup.exe`).
- **macOS**: Builds the native Metal client and sidecar, then runs `cargo xtask stage-macos-app` and `scripts/macos-sign-and-package.sh` for signing, verification, and DMG packaging.
- **Verifying installers**: Run `Get-FileHash -Algorithm SHA256` on Windows or `shasum -a 256` on macOS and compare the digest against `SHA256SUMS.txt` on the same release page. The Windows installer does not carry a publisher code signature. The macOS app is ad-hoc signed and not notarized by Apple.
