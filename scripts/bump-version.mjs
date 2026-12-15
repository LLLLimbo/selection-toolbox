#!/usr/bin/env node
/**
 * Synchronized SemVer version bumper for selection-toolbox.
 * Updates package.json, root Cargo.toml ([workspace.package]), src-tauri/tauri.conf.json,
 * and CHANGELOG.md atomically, keeping all manifests aligned with VERSIONING.md.
 *
 * Usage:
 *   node scripts/bump-version.mjs <patch|minor|major|X.Y.Z[-alpha|beta|rc.N]> [--dry-run] [--no-changelog]
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");

const SEMVER_RE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$/;

function usage() {
  console.error(
    "Usage: npm run version:bump -- <patch|minor|major|X.Y.Z[-alpha|beta|rc.N]> [--dry-run] [--no-changelog]"
  );
  process.exit(2);
}

const rawArgs = process.argv.slice(2);
const targetArg = rawArgs.find((a) => !a.startsWith("-"));
const flags = new Set(rawArgs.filter((a) => a.startsWith("-")));
const DRY_RUN =
  flags.has("--dry-run") ||
  flags.has("--preview") ||
  process.env.npm_config_dry_run === "true";
const NO_CHANGELOG = flags.has("--no-changelog");

if (!targetArg) {
  usage();
}

function readUtf8(relPath) {
  return fs.readFileSync(path.join(ROOT, relPath), "utf8");
}

function writeUtf8(relPath, content) {
  fs.writeFileSync(path.join(ROOT, relPath), content, "utf8");
}

function computeNextVersion(current, spec) {
  const m = current.match(SEMVER_RE);
  if (!m) {
    throw new Error(`Current package.json version "${current}" is not valid SemVer.`);
  }
  const major = Number(m[1]);
  const minor = Number(m[2]);
  const patch = Number(m[3]);

  if (spec === "major") return `${major + 1}.0.0`;
  if (spec === "minor") return `${major}.${minor + 1}.0`;
  if (spec === "patch") return `${major}.${minor}.${patch + 1}`;

  const cleaned = spec.startsWith("v") ? spec.slice(1) : spec;
  if (!SEMVER_RE.test(cleaned)) {
    throw new Error(
      `Invalid target version "${spec}". Expected patch, minor, major, or MAJOR.MINOR.PATCH[-alpha|beta|rc.N].`
    );
  }
  return cleaned;
}

function replaceJsonVersion(content, nextVersion, label) {
  const re = /("version"\s*:\s*)"([^"]+)"/;
  if (!re.test(content)) {
    throw new Error(`Could not locate "version" field in ${label}`);
  }
  return content.replace(re, `$1"${nextVersion}"`);
}

function replaceCargoWorkspaceVersion(content, nextVersion) {
  const lines = content.split(/\r?\n/);
  const eol = content.includes("\r\n") ? "\r\n" : "\n";
  let inWsPkg = false;
  let replaced = false;

  const updated = lines.map((line) => {
    const trimmed = line.trim();
    if (/^\[[^\]]+\]$/.test(trimmed)) {
      inWsPkg = trimmed === "[workspace.package]";
      return line;
    }
    if (inWsPkg && !replaced && /^\s*version\s*=\s*"[^"]+"/.test(line)) {
      replaced = true;
      return line.replace(/(version\s*=\s*)"[^"]+"/, `$1"${nextVersion}"`);
    }
    return line;
  });

  if (!replaced) {
    throw new Error("Could not locate `version = \"...\"` inside [workspace.package] in Cargo.toml");
  }
  return updated.join(eol);
}

function updateChangelog(content, nextVersion) {
  const escaped = nextVersion.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const existingRe = new RegExp(`^## \\[${escaped}\\](?:\\s*-\\s*\\d{4}-\\d{2}-\\d{2})?\\s*$`, "m");
  if (existingRe.test(content)) {
    return { updated: content, changed: false };
  }

  const eol = content.includes("\r\n") ? "\r\n" : "\n";
  const today = new Date().toISOString().slice(0, 10);
  const unreleasedRe = /^## \[Unreleased\]\s*$/m;
  if (!unreleasedRe.test(content)) {
    throw new Error("CHANGELOG.md is missing a `## [Unreleased]` heading.");
  }

  const replacement = `## [Unreleased]${eol}${eol}## [${nextVersion}] - ${today}`;
  return {
    updated: content.replace(unreleasedRe, replacement),
    changed: true,
  };
}

function main() {
  const pkgRaw = readUtf8("package.json");
  const pkg = JSON.parse(pkgRaw);
  const currentVersion = String(pkg.version || "").trim();
  const nextVersion = computeNextVersion(currentVersion, targetArg);

  if (nextVersion === currentVersion) {
    console.log(`Version is already ${currentVersion}; nothing to change.`);
    return;
  }

  const nextPkg = replaceJsonVersion(pkgRaw, nextVersion, "package.json");
  const nextCargo = replaceCargoWorkspaceVersion(readUtf8("Cargo.toml"), nextVersion);
  const nextTauri = replaceJsonVersion(
    readUtf8("src-tauri/tauri.conf.json"),
    nextVersion,
    "src-tauri/tauri.conf.json"
  );

  let changelogResult = { updated: "", changed: false };
  if (!NO_CHANGELOG && fs.existsSync(path.join(ROOT, "CHANGELOG.md"))) {
    changelogResult = updateChangelog(readUtf8("CHANGELOG.md"), nextVersion);
  }

  console.log(`Version bump: v${currentVersion} -> v${nextVersion}${DRY_RUN ? " (dry-run)" : ""}`);
  console.log("  - package.json");
  console.log("  - Cargo.toml ([workspace.package])");
  console.log("  - src-tauri/tauri.conf.json");
  if (changelogResult.changed) {
    console.log("  - CHANGELOG.md (inserted new version section)");
  }

  if (DRY_RUN) {
    return;
  }

  writeUtf8("package.json", nextPkg);
  writeUtf8("Cargo.toml", nextCargo);
  writeUtf8("src-tauri/tauri.conf.json", nextTauri);
  if (changelogResult.changed) {
    writeUtf8("CHANGELOG.md", changelogResult.updated);
  }

  console.log("\nNext steps:");
  console.log("  1. Review and fill in release notes in CHANGELOG.md");
  console.log("  2. Run `npm run harness:full`");
  console.log(`  3. Commit & tag: git tag -a v${nextVersion} -m "Release v${nextVersion}"`);
}

try {
  main();
} catch (err) {
  console.error(`[FAIL] ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}
