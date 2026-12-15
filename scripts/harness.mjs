#!/usr/bin/env node
/**
 * Unified local & CI verification harness for selection-toolbox.
 *
 * Usage:
 *   node scripts/harness.mjs [fast|full] [--strict] [--allow-skill-drift] [--skip-rust] [--skip-frontend]
 *
 * Modes:
 *   fast (default): contracts + frontend typecheck & vitest + Rust core/mcp clippy (or check fallback locally)
 *   full:           fast + Rust core/mcp tests + Tauri app clippy/check + frontend production build
 */

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");

const rawArgs = process.argv.slice(2);
const modeArg = rawArgs.find((a) => !a.startsWith("-")) ?? "fast";
const flags = new Set(rawArgs.filter((a) => a.startsWith("-")));

if (modeArg !== "fast" && modeArg !== "full") {
  console.error(`Unknown mode "${modeArg}". Expected "fast" or "full".`);
  process.exit(2);
}

const STRICT = flags.has("--strict") || process.env.CI === "true";
const ALLOW_SKILL_DRIFT = flags.has("--allow-skill-drift");
const SKIP_RUST = flags.has("--skip-rust");
const SKIP_FRONTEND = flags.has("--skip-frontend");

const IS_WIN = process.platform === "win32";
const NPM_CMD = IS_WIN ? "npm.cmd" : "npm";
const NODE_CMD = process.execPath;

function probeCommand(cmd, args) {
  const res = spawnSync(cmd, args, {
    cwd: ROOT,
    stdio: "ignore",
    shell: IS_WIN && cmd.endsWith(".cmd"),
  });
  return res.status === 0;
}

function runStep(name, cmd, args, { optional = false } = {}) {
  const started = Date.now();
  console.log(`\n==> [${name}] ${cmd} ${args.join(" ")}`);
  const res = spawnSync(cmd, args, {
    cwd: ROOT,
    stdio: "inherit",
    shell: IS_WIN && cmd.endsWith(".cmd"),
  });
  const elapsedSec = ((Date.now() - started) / 1000).toFixed(1);
  const ok = res.status === 0;
  if (ok) {
    console.log(`<== [PASS] ${name} (${elapsedSec}s)`);
    return { name, status: "PASS", elapsedSec };
  }
  if (optional) {
    console.warn(`<== [WARN] ${name} exited with code ${res.status} (${elapsedSec}s)`);
    return { name, status: "WARN", elapsedSec };
  }
  console.error(`<== [FAIL] ${name} exited with code ${res.status ?? 1} (${elapsedSec}s)`);
  return { name, status: "FAIL", elapsedSec };
}

function ensureTauriSidecarStaged() {
  const tripleRes = spawnSync("rustc", ["-vV"], {
    cwd: ROOT,
    encoding: "utf8",
  });
  if (tripleRes.status !== 0) {
    return { ok: false, reason: "Failed to query host target triple via `rustc -vV`" };
  }
  const hostLine = (tripleRes.stdout || "")
    .split(/\r?\n/)
    .find((l) => l.startsWith("host:"));
  const triple = hostLine ? hostLine.replace("host:", "").trim() : "";
  if (!triple) {
    return { ok: false, reason: "Could not parse host triple from `rustc -vV`" };
  }

  const ext = IS_WIN ? ".exe" : "";
  const binariesDir = path.join(ROOT, "src-tauri", "binaries");
  const stagedPath = path.join(binariesDir, `ozon-sel-mcp-${triple}${ext}`);
  if (fs.existsSync(stagedPath)) {
    return { ok: true, stagedPath };
  }

  const buildStep = runStep("rust:stage-sidecar", "cargo", [
    "build",
    "-p",
    "ozon-sel-mcp",
  ]);
  if (buildStep.status !== "PASS") {
    return { ok: false, step: buildStep };
  }

  const builtBin = path.join(ROOT, "target", "debug", `ozon-sel-mcp${ext}`);
  if (!fs.existsSync(builtBin)) {
    return { ok: false, reason: `Expected sidecar binary at ${builtBin}` };
  }
  fs.mkdirSync(binariesDir, { recursive: true });
  fs.copyFileSync(builtBin, stagedPath);
  console.log(`[INFO] Staged Tauri sidecar -> ${path.relative(ROOT, stagedPath)}`);
  return { ok: true, stagedPath, step: buildStep };
}

function main() {
  const results = [];
  const totalStart = Date.now();

  console.log(
    `=== Ozon Selection Toolbox Harness (mode=${modeArg}, strict=${STRICT}) ===`
  );

  // 1. Contract & guardrail checks (always runs first, <1s)
  const contractArgs = ["scripts/check-contracts.mjs"];
  if (ALLOW_SKILL_DRIFT) contractArgs.push("--allow-skill-drift");
  results.push(runStep("contracts", NODE_CMD, contractArgs));

  // 2. Frontend checks (+ production build in full mode so Tauri `dist/` exists)
  if (!SKIP_FRONTEND) {
    const hasNodeModules = fs.existsSync(path.join(ROOT, "node_modules"));
    if (!hasNodeModules) {
      results.push({
        name: "frontend-deps",
        status: "FAIL",
        elapsedSec: "0.0",
        note: "node_modules missing — run `npm install` first",
      });
      console.error("\n[FAIL] node_modules not found. Run `npm install` first.");
    } else {
      results.push(runStep("frontend:typecheck", NPM_CMD, ["run", "typecheck"]));
      results.push(runStep("frontend:test", NPM_CMD, ["run", "test"]));
      if (modeArg === "full") {
        results.push(runStep("frontend:build", NPM_CMD, ["run", "build"]));
      }
    }
  }

  // 3. Rust checks (core + mcp)
  if (!SKIP_RUST) {
    const hasCargo = probeCommand("cargo", ["--version"]);
    if (!hasCargo) {
      const msg = "cargo not found in PATH";
      if (STRICT) {
        console.error(`\n[FAIL] ${msg}`);
        results.push({ name: "rust:toolchain", status: "FAIL", elapsedSec: "0.0" });
      } else {
        console.warn(`\n[WARN] ${msg} — skipping Rust checks locally.`);
        results.push({ name: "rust:toolchain", status: "WARN", elapsedSec: "0.0" });
      }
    } else {
      const hasClippy = probeCommand("cargo", ["clippy", "--version"]);
      if (hasClippy) {
        results.push(
          runStep("rust:clippy(core+mcp)", "cargo", [
            "clippy",
            "-p",
            "ozon-sel-core",
            "-p",
            "ozon-sel-mcp",
            "--all-targets",
            "--",
            "-D",
            "warnings",
          ])
        );
      } else if (STRICT) {
        console.error(
          "\n[FAIL] cargo clippy is required in strict/CI mode. Run: rustup component add clippy"
        );
        results.push({ name: "rust:clippy(core+mcp)", status: "FAIL", elapsedSec: "0.0" });
      } else {
        console.warn(
          "\n[WARN] cargo clippy not installed locally (install via `rustup component add clippy`). Falling back to `cargo check`."
        );
        results.push(
          runStep("rust:check(core+mcp)", "cargo", [
            "check",
            "-p",
            "ozon-sel-core",
            "-p",
            "ozon-sel-mcp",
            "--all-targets",
          ])
        );
      }

      if (modeArg === "full") {
        results.push(
          runStep("rust:test(core+mcp)", "cargo", [
            "test",
            "-p",
            "ozon-sel-core",
            "-p",
            "ozon-sel-mcp",
          ])
        );

        const staged = ensureTauriSidecarStaged();
        if (staged.step) {
          results.push(staged.step);
        }
        if (!staged.ok) {
          if (!staged.step) {
            console.error(`\n[FAIL] ${staged.reason}`);
            results.push({ name: "rust:stage-sidecar", status: "FAIL", elapsedSec: "0.0" });
          }
        } else if (hasClippy) {
          results.push(
            runStep("rust:clippy(tauri)", "cargo", [
              "clippy",
              "-p",
              "ozon-selection-app",
              "--all-targets",
              "--",
              "-D",
              "warnings",
            ])
          );
        } else {
          results.push(
            runStep("rust:check(tauri)", "cargo", [
              "check",
              "-p",
              "ozon-selection-app",
              "--all-targets",
            ])
          );
        }
      }
    }
  }

  const totalSec = ((Date.now() - totalStart) / 1000).toFixed(1);
  console.log(`\n=== Harness Summary (${modeArg}, ${totalSec}s) ===`);
  for (const r of results) {
    console.log(`  [${r.status.padEnd(4)}] ${r.name} (${r.elapsedSec}s)`);
  }

  const failedCount = results.filter((r) => r.status === "FAIL").length;
  if (failedCount > 0) {
    console.error(`\nHarness FAILED (${failedCount} failing step(s)).`);
    process.exit(1);
  }
  console.log("\nHarness PASSED.");
}

main();
