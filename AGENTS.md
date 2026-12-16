# AGENTS.md — Ozon Selection Toolbox (`selection-toolbox`)

Cross-platform Ozon smart product selection native desktop app & MCP bridge built with **100% Pure Rust: GPUI (`gpui-kit`) + `sqlx` + `rmcp` + `keyring`**.

## 1. Repository Map

| Path | Role | Key Files |
| :--- | :--- | :--- |
| `crates/core` (`ozon-sel-core`) | Domain logic, SQLite WAL & migrations, economics model, Dianxiaomi API, Google Drive OAuth/backup, OS keyring, Antigravity auto-setup, HTML export | `src/service.rs`, `src/models.rs`, `src/db.rs`, `src/economics.rs`, `src/dianxiaomi.rs`, `src/drive.rs`, `src/antigravity.rs`, `migrations/*.sql` |
| `crates/mcp` (`ozon-sel-mcp`) | Standalone lightweight `rmcp` MCP stdio sidecar exposing 15 tools (+ `stdio_compat`), authenticated local IPC (Named Pipe / Unix Socket), and `127.0.0.1` HTTP fallback | `src/server.rs`, `src/dispatcher.rs`, `src/ipc.rs`, `src/stdio_compat.rs`, `src/http.rs` |
| `crates/app` (`ozon-selection-app`) | Native GPU-accelerated GPUI (`gpui-kit`) desktop client, Mica/Vibrancy windowing, `tray-icon` system tray, Tokio bridge, background loops, 6 business views | `src/main.rs`, `src/app_shell.rs`, `src/runtime/*`, `src/state/*`, `src/components/*`, `src/views/*`, `build.rs` |
| `xtask` (`cargo xtask`) | Zero-Node pure-Rust workspace CLI: contract/guardrail checks, deterministic `.skill` packing, version bumper, verification harness, Windows NSIS & macOS `.app` staging | `src/contracts.rs`, `src/pack_skills.rs`, `src/bump_version.rs`, `src/harness.rs`, `src/package.rs` |
| `resources/` | Canonical bundled skills (`seerfar-ozon-product-selection`, `ozon-deep-research`), Ozon category tree JSON, and application icons | `skills/*/SKILL.md`, `skills/*/references/mcp-contract.md`, `data/ozon-categories.json`, `icons/*` |
| `scripts/` | File-size baseline, macOS signing/DMG packager, and thin shell wrappers around `cargo xtask` | `file-size-baseline.json`, `macos-sign-and-package.sh`, `harness-check.ps1`, `harness-check.sh` |
| Root docs | Versioning specification & release history | `VERSIONING.md`, `CHANGELOG.md` |

## 2. Verification Harness (Run Before Finishing Any Task)

Always run the deterministic pure-Rust harness instead of guessing:

- **Fast loop** (after each meaningful edit):
  - Cross-platform: `cargo xtask harness fast`
  - Windows PowerShell: `.\scripts\harness-check.ps1 -Mode fast`
  - macOS / Linux: `./scripts/harness-check.sh fast`
  - Runs: contract & guardrail checks + `cargo clippy -p ozon-sel-core -p ozon-sel-mcp` (falls back to `cargo check` locally if `clippy` component is missing; strict in CI).
- **Full loop** (before completing a task or opening a PR):
  - Cross-platform: `cargo xtask harness full`
  - Windows PowerShell: `.\scripts\harness-check.ps1 -Mode full`
  - macOS / Linux: `./scripts/harness-check.sh full`
  - Runs: everything in `fast` + `cargo test -p ozon-sel-core -p ozon-sel-mcp` + `cargo clippy/check -p ozon-selection-app -p xtask` + `cargo test -p ozon-selection-app`.
- **Contracts only** (<1s): `cargo xtask check-contracts`

## 3. Hard Runtime & Architecture Invariants

Do **not** violate these invariants:

1. **Single Persistent TokioBridge**: All SQLite (`sqlx`), HTTP (`reqwest`), MCP IPC, and background tasks in `crates/app` MUST run on the shared `TokioBridge` (`crates/app/src/runtime/tokio_bridge.rs`) and communicate back to GPUI's foreground thread via async channels — never block GPUI's foreground UI thread or spawn ad-hoc `tokio::runtime::Runtime` instances in views.
2. **System Proxy Support**: `reqwest` in root `Cargo.toml` MUST keep the `system-proxy` feature so Google Drive OAuth/sync and CDN image caching work behind local proxies.
3. **Single GPUI Dependency Facade**: Depend on `gpui-kit` as the unified GPUI/component facade — never mix direct `gpui` versions that conflict with `gpui-kit`'s pinned snapshot.
4. **MCP Stdio Compatibility**: Keep `crates/mcp/src/stdio_compat.rs` handling Antigravity `server/discover` probes gracefully during stdio handshake.
5. **Credentials & Secrets**: Never log, persist in SQLite/reports, or commit Seerfar/Dianxiaomi/Google credentials or OAuth secrets. Use `ozon_sel_core::credentials::SecretStore` (OS-native keyring).
6. **Forward-Only SQLite Migrations**: Never edit already-shipped files in `crates/core/migrations/`; add a new numbered migration (`0003_*.sql`, etc.).
7. **Synchronized SemVer Version**: Root `Cargo.toml` (`[workspace.package].version`) is the single version source of truth (see `VERSIONING.md`); all Rust workspace crates MUST inherit `version.workspace = true`, and runtime code MUST read `env!("CARGO_PKG_VERSION")` (never hardcode version strings).

## 4. Cross-Boundary Change Checklists

- **Adding/changing an MCP tool**:
  1. Update parameter struct & `#[tool(...)]` method in `crates/mcp/src/server.rs`.
  2. Wire the matching route in `crates/mcp/src/dispatcher.rs`.
  3. Update **both** `resources/skills/ozon-deep-research/references/mcp-contract.md` and `resources/skills/seerfar-ozon-product-selection/references/mcp-contract.md` identically.
  4. Verify with `cargo xtask check-contracts`.
- **Updating bundled Skills**:
  1. Treat `resources/skills/` as the canonical source of truth (compile-time embedded into `crates/app` via `crates/app/build.rs`).
  2. Keep both `mcp-contract.md` files byte-for-byte identical.
  3. Run `cargo xtask pack-skills` to regenerate the standalone root `*.skill` archives, then verify with `cargo xtask check-contracts`.
- **Bumping the application version**:
  1. Follow `VERSIONING.md` (SemVer `MAJOR.MINOR.PATCH[-alpha|beta|rc.N]`, no `+build` suffix).
  2. Run `cargo xtask bump-version <patch|minor|major|X.Y.Z>` to update `Cargo.toml` and `CHANGELOG.md` atomically.
  3. Fill in release notes under `CHANGELOG.md`, run `cargo xtask harness full`, and tag releases as `v<version>`.

## 5. File-Size & Refactoring Guardrails

Several legacy `crates/core` files are grandfathered in `scripts/file-size-baseline.json`.

- **All new/app source files** (`crates/**/*.rs`, `xtask/**/*.rs`) must stay **<= 600 lines**.
- **Existing grandfathered files** must not exceed their recorded baseline ceiling in `scripts/file-size-baseline.json`.
- When adding non-trivial features, extract a focused submodule rather than appending to mega-files.
