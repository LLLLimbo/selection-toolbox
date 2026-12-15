# AGENTS.md — Ozon Selection Toolbox (`selection-toolbox`)

Cross-platform Ozon smart product selection desktop app & MCP bridge built with **Tauri 2 + Rust (`sqlx`, `rmcp`, `keyring`) + React 19 + Tailwind CSS v4**.

## 1. Repository Map

| Path | Role | Key Files |
| :--- | :--- | :--- |
| `crates/core` (`ozon-sel-core`) | Domain logic, SQLite WAL & migrations, economics model, Dianxiaomi API, Google Drive OAuth/backup, OS keyring, Antigravity auto-setup, HTML export | `src/service.rs`, `src/models.rs`, `src/db.rs`, `src/economics.rs`, `src/dianxiaomi.rs`, `src/drive.rs`, `src/antigravity.rs`, `migrations/*.sql` |
| `crates/mcp` (`ozon-sel-mcp`) | `rmcp` MCP server exposing 15 tools over stdio (+ `stdio_compat`), authenticated local IPC (Named Pipe / Unix Socket), and `127.0.0.1` HTTP fallback | `src/server.rs`, `src/dispatcher.rs`, `src/ipc.rs`, `src/stdio_compat.rs`, `src/http.rs` |
| `src-tauri` (`ozon-selection-app`) | Tauri 2 desktop shell, system tray, vibrancy/Mica, background loops, IPC commands, bundled sidecar & skills | `src/lib.rs`, `src/commands.rs`, `src/background.rs`, `tauri.conf.json` |
| `src/` | React 19 + TypeScript UI, single IPC facade, Vitest unit tests | `lib/tauri.ts`, `types/api.ts`, `views/*.tsx`, `components/*.tsx`, `test/*.test.tsx` |
| `src-tauri/resources/skills/` | Canonical source for bundled v2.1 skills (`seerfar-ozon-product-selection`, `ozon-deep-research`) | `*/SKILL.md`, `*/references/mcp-contract.md`, `*/references/report-schema.md` |
| `scripts/` | Harness verification, version sync & contract guardrail scripts (shared by local dev and CI) | `check-contracts.mjs`, `bump-version.mjs`, `harness.mjs`, `harness-check.ps1`, `harness-check.sh`, `file-size-baseline.json` |
| Root docs | Versioning specification & release history | `VERSIONING.md`, `CHANGELOG.md` |

## 2. Verification Harness (Run Before Finishing Any Task)

Always run the deterministic harness instead of guessing:

- **Fast loop** (after each meaningful edit, ~15–30s):
  - Cross-platform: `npm run harness:fast`
  - Windows PowerShell: `.\scripts\harness-check.ps1 -Mode fast`
  - macOS / Linux: `./scripts/harness-check.sh fast`
  - Runs: contract & guardrail checks, `tsc --noEmit`, `vitest run`, `cargo fmt --check` (if installed), `cargo clippy -p ozon-sel-core -p ozon-sel-mcp` (falls back to `cargo check` locally if `clippy` component is missing; strict in CI).
- **Full loop** (before completing a task or opening a PR):
  - Cross-platform: `npm run harness:full`
  - Windows PowerShell: `.\scripts\harness-check.ps1 -Mode full`
  - macOS / Linux: `./scripts/harness-check.sh full`
  - Runs: everything in `fast` + `cargo test -p ozon-sel-core -p ozon-sel-mcp` + `cargo clippy/check -p ozon-selection-app` + `npm run build`.
- **Contracts only** (<1s): `npm run check:contracts`

## 3. Hard Runtime & Architecture Invariants

Do **not** violate these invariants (each comes from real production regressions):

1. **Tauri Async Runtime**: Startup DB initialization and background tasks in `src-tauri` MUST use `tauri::async_runtime` (`block_on` / `spawn`), never an ad-hoc Tokio runtime that drops after startup.
2. **System Proxy Support**: `reqwest` in root `Cargo.toml` MUST keep the `system-proxy` feature so Google Drive OAuth/sync and CDN image downloads work behind local proxies.
3. **Asset Protocol Scope**: Cached product images are served via Tauri `assetProtocol`. Whenever image cache paths change, update `app.security.assetProtocol.scope` in `src-tauri/tauri.conf.json`.
4. **MCP Stdio Compatibility**: Keep `crates/mcp/src/stdio_compat.rs` handling Antigravity `server/discover` probes gracefully during stdio handshake.
5. **Single Frontend IPC Facade**: All frontend Tauri calls MUST go through `src/lib/tauri.ts`. Do not import `invoke` from `@tauri-apps/api/core` inside `src/views/**` or `src/components/**`.
6. **Credentials & Secrets**: Never log, persist in SQLite/reports, or commit Seerfar/Dianxiaomi/Google credentials or OAuth secrets. Use `ozon_sel_core::credentials::SecretStore` (OS-native keyring).
7. **Forward-Only SQLite Migrations**: Never edit already-shipped files in `crates/core/migrations/`; add a new numbered migration (`0003_*.sql`, etc.).
8. **Synchronized SemVer Version**: `package.json`, root `Cargo.toml` (`[workspace.package].version`), and `src-tauri/tauri.conf.json` MUST always share the exact same valid SemVer version (see `VERSIONING.md`); all Rust workspace crates MUST inherit `version.workspace = true`, and the frontend MUST read `__APP_VERSION__` (never hardcode version strings).

## 4. Cross-Boundary Change Checklists

- **Adding/renaming a Tauri command**:
  1. Implement `#[tauri::command]` in `src-tauri/src/commands.rs`.
  2. Register it in `tauri::generate_handler![...]` inside `src-tauri/src/lib.rs`.
  3. Expose the typed wrapper in `src/lib/tauri.ts` and types in `src/types/api.ts`.
  4. Verify with `npm run check:contracts` and `npm run typecheck`.
- **Adding/changing an MCP tool**:
  1. Update parameter struct & `#[tool(...)]` method in `crates/mcp/src/server.rs`.
  2. Wire the matching route in `crates/mcp/src/dispatcher.rs`.
  3. Update **both** `src-tauri/resources/skills/ozon-deep-research/references/mcp-contract.md` and `src-tauri/resources/skills/seerfar-ozon-product-selection/references/mcp-contract.md` identically.
  4. Verify with `npm run check:contracts`.
- **Updating bundled Skills**:
  1. Treat `src-tauri/resources/skills/` as the source of truth bundled into the Tauri desktop app.
  2. Keep both `mcp-contract.md` files byte-for-byte identical.
  3. Run `npm run pack:skills` to regenerate the standalone root `*.skill` archives, then verify with `npm run check:contracts`.
- **Bumping the application version**:
  1. Follow `VERSIONING.md` (SemVer `MAJOR.MINOR.PATCH[-alpha|beta|rc.N]`, no `+build` suffix).
  2. Run `npm run version:bump -- <patch|minor|major|X.Y.Z>` to update `package.json`, `Cargo.toml`, `src-tauri/tauri.conf.json`, and `CHANGELOG.md` atomically.
  3. Fill in release notes under `CHANGELOG.md`, run `npm run harness:full`, and tag releases as `v<version>`.

## 5. File-Size & Refactoring Guardrails

Several legacy files (`crates/core/src/service.rs`, `src/views/ExploreQueueView.tsx`, `src/views/DeepResearchView.tsx`, `src/views/SettingsView.tsx`, `crates/core/src/dianxiaomi.rs`, `src-tauri/src/commands.rs`) are already large and grandfathered in `scripts/file-size-baseline.json`.

- **New source files** (`*.rs`, `*.ts`, `*.tsx`) must stay **<= 600 lines**.
- **Existing grandfathered files** must not exceed their recorded baseline ceiling in `scripts/file-size-baseline.json`.
- When adding non-trivial new features, extract a focused submodule or child component/hook rather than appending to mega-files.
