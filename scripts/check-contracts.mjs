#!/usr/bin/env node
/**
 * Cross-platform contract & architectural guardrail checker for selection-toolbox.
 * Zero external dependencies — runs on Node 22+ across Windows, macOS, and Linux.
 *
 * Flags:
 *   --allow-skill-drift     Warn (instead of fail) when root *.skill archives drift from src-tauri/resources/skills/
 *   --expect-tag <vX.Y.Z>   Verify the unified manifest version matches the given release tag
 */

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");

const rawArgs = process.argv.slice(2);
const args = new Set(rawArgs);
const ALLOW_SKILL_DRIFT = args.has("--allow-skill-drift");

function resolveExpectTag() {
  for (let i = 0; i < rawArgs.length; i++) {
    const a = rawArgs[i];
    if (a.startsWith("--expect-tag=")) {
      return a.slice("--expect-tag=".length).trim();
    }
    if (a === "--expect-tag" && i + 1 < rawArgs.length) {
      return rawArgs[i + 1].trim();
    }
  }
  if (process.env.GITHUB_REF_TYPE === "tag" && process.env.GITHUB_REF_NAME) {
    return process.env.GITHUB_REF_NAME.trim();
  }
  if (process.env.GITHUB_REF && process.env.GITHUB_REF.startsWith("refs/tags/")) {
    return process.env.GITHUB_REF.slice("refs/tags/".length).trim();
  }
  return null;
}

const EXPECT_TAG = resolveExpectTag();
const SEMVER_RE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$/;

const failures = [];
const warnings = [];
const passes = [];

function fail(check, message) {
  failures.push({ check, message });
}

function warn(check, message) {
  warnings.push({ check, message });
}

function pass(check, message) {
  passes.push({ check, message });
}

function readText(relPath) {
  const full = path.join(ROOT, relPath);
  if (!fs.existsSync(full)) {
    throw new Error(`Required file not found: ${relPath}`);
  }
  return fs.readFileSync(full, "utf8");
}

function walkFiles(dirRel, predicate) {
  const results = [];
  const start = path.join(ROOT, dirRel);
  if (!fs.existsSync(start)) return results;

  function recurse(current) {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      const rel = path.relative(ROOT, full).replace(/\\/g, "/");
      if (entry.isDirectory()) {
        if (entry.name === "node_modules" || entry.name === "target" || entry.name === ".git") {
          continue;
        }
        recurse(full);
      } else if (predicate(rel)) {
        results.push(rel);
      }
    }
  }
  recurse(start);
  return results.sort();
}

function setDiff(a, b) {
  return [...a].filter((x) => !b.has(x)).sort();
}

// ============================================================
// 1. Tauri IPC Contract Sync (commands.rs <-> lib.rs <-> tauri.ts)
// ============================================================
function checkTauriIpcContracts() {
  const check = "tauri-ipc";
  const commandsRs = readText("src-tauri/src/commands.rs");
  const libRs = readText("src-tauri/src/lib.rs");
  const tauriTs = readText("src/lib/tauri.ts");

  // Extract #[tauri::command] fn names
  const cmdRegex = /#\[tauri::command(?:\([^)]*\))?\](?:\s*(?:\/\/[^\n]*|#\[[^\]]*\]))*\s*pub\s+(?:async\s+)?fn\s+([a-zA-Z0-9_]+)/g;
  const declaredCommands = new Set();
  for (const m of commandsRs.matchAll(cmdRegex)) {
    declaredCommands.add(m[1]);
  }

  // Extract commands inside tauri::generate_handler![ ... ]
  const handlerMatch = libRs.match(/tauri::generate_handler!\s*\[([\s\S]*?)\]/);
  const registeredCommands = new Set();
  if (!handlerMatch) {
    fail(check, "Could not locate tauri::generate_handler![...] in src-tauri/src/lib.rs");
    return;
  }
  for (const m of handlerMatch[1].matchAll(/(?:commands::)?([a-zA-Z0-9_]+)\s*,?/g)) {
    const name = m[1].trim();
    if (name && name !== "commands") {
      registeredCommands.add(name);
    }
  }

  // Extract invoke("...") calls in src/lib/tauri.ts
  const invokedCommands = new Set();
  const invokeRegex = /\binvoke(?:<[\s\S]*?>)?\s*\(\s*["']([a-zA-Z0-9_]+)["']/g;
  for (const m of tauriTs.matchAll(invokeRegex)) {
    invokedCommands.add(m[1]);
  }

  const undeclaredInHandler = setDiff(registeredCommands, declaredCommands);
  const unregisteredCommands = setDiff(declaredCommands, registeredCommands);
  const phantomFrontendInvokes = setDiff(invokedCommands, registeredCommands);
  const unusedRegisteredCommands = setDiff(registeredCommands, invokedCommands);

  let ok = true;
  if (undeclaredInHandler.length > 0) {
    ok = false;
    fail(check, `Registered in lib.rs but missing #[tauri::command] in commands.rs: ${undeclaredInHandler.join(", ")}`);
  }
  if (unregisteredCommands.length > 0) {
    ok = false;
    fail(check, `Declared in commands.rs but not registered in lib.rs generate_handler!: ${unregisteredCommands.join(", ")}`);
  }
  if (phantomFrontendInvokes.length > 0) {
    ok = false;
    fail(check, `Invoked in src/lib/tauri.ts but not registered in Rust backend: ${phantomFrontendInvokes.join(", ")}`);
  }
  if (unusedRegisteredCommands.length > 0) {
    ok = false;
    fail(check, `Registered in Rust backend but not exposed in src/lib/tauri.ts: ${unusedRegisteredCommands.join(", ")}`);
  }

  if (ok) {
    pass(check, `All ${registeredCommands.size} Tauri commands are synchronized across commands.rs, lib.rs, and src/lib/tauri.ts.`);
  }
}

// ============================================================
// 2. Frontend Single IPC Facade (no raw invoke outside src/lib/tauri.ts)
// ============================================================
function checkFrontendIpcFacade() {
  const check = "frontend-ipc-facade";
  const tsFiles = walkFiles("src", (rel) => {
    if (!/\.(ts|tsx)$/.test(rel)) return false;
    if (rel === "src/lib/tauri.ts") return false;
    if (rel.startsWith("src/test/")) return false;
    return true;
  });

  const violations = [];
  for (const rel of tsFiles) {
    const content = readText(rel);
    if (/from\s+["']@tauri-apps\/api\/core["']/.test(content) && /\binvoke\b/.test(content)) {
      violations.push(`${rel} imports invoke directly from @tauri-apps/api/core`);
    }
  }

  if (violations.length > 0) {
    fail(check, `Bypassed src/lib/tauri.ts facade:\n  - ${violations.join("\n  - ")}`);
  } else {
    pass(check, `All ${tsFiles.length} frontend source files respect the src/lib/tauri.ts IPC facade.`);
  }
}

// ============================================================
// 3. MCP Tool Contract Sync (server.rs <-> dispatcher.rs <-> mcp-contract.md)
// ============================================================
function checkMcpContracts() {
  const check = "mcp-contract";
  const serverRs = readText("crates/mcp/src/server.rs");
  const dispatcherRs = readText("crates/mcp/src/dispatcher.rs");

  const contractPathA = "src-tauri/resources/skills/ozon-deep-research/references/mcp-contract.md";
  const contractPathB = "src-tauri/resources/skills/seerfar-ozon-product-selection/references/mcp-contract.md";
  const contractA = readText(contractPathA);
  const contractB = readText(contractPathB);

  // Byte-for-byte identity between the two skill copies of mcp-contract.md
  const hashA = crypto.createHash("sha256").update(contractA).digest("hex");
  const hashB = crypto.createHash("sha256").update(contractB).digest("hex");
  let ok = true;

  if (hashA !== hashB) {
    ok = false;
    fail(check, `mcp-contract.md diverged between ozon-deep-research (${hashA.slice(0, 8)}) and seerfar-ozon-product-selection (${hashB.slice(0, 8)}). Keep both files identical.`);
  }

  // Extract #[tool(...)] async fn <name> in server.rs
  const serverTools = new Set();
  const toolFnRegex = /#\[tool\([\s\S]*?\)\]\s*(?:\/\/[^\n]*\s*)*async\s+fn\s+([a-z0-9_]+)/g;
  for (const m of serverRs.matchAll(toolFnRegex)) {
    serverTools.add(m[1]);
  }

  // Extract "<name>" => in dispatcher.rs
  const dispatcherTools = new Set();
  const matchBlock = dispatcherRs.match(/match\s+tool_name\s*\{([\s\S]*)\}/);
  if (!matchBlock) {
    fail(check, "Could not locate `match tool_name { ... }` in crates/mcp/src/dispatcher.rs");
    return;
  }
  for (const m of matchBlock[1].matchAll(/^\s*"([a-z0-9_]+)"\s*=>/gm)) {
    dispatcherTools.add(m[1]);
  }

  // Extract documented tools from `### ` headings in mcp-contract.md
  const docTools = new Set();
  for (const line of contractA.split(/\r?\n/)) {
    if (!line.startsWith("### ")) continue;
    for (const m of line.matchAll(/`([a-z][a-z0-9_]+)\(/g)) {
      docTools.add(m[1]);
    }
  }

  const serverNotDispatcher = setDiff(serverTools, dispatcherTools);
  const dispatcherNotServer = setDiff(dispatcherTools, serverTools);
  const serverNotDocs = setDiff(serverTools, docTools);
  const docsNotServer = setDiff(docTools, serverTools);

  if (serverNotDispatcher.length > 0) {
    ok = false;
    fail(check, `Exposed in server.rs but missing in dispatcher.rs: ${serverNotDispatcher.join(", ")}`);
  }
  if (dispatcherNotServer.length > 0) {
    ok = false;
    fail(check, `Handled in dispatcher.rs but not exposed in server.rs: ${dispatcherNotServer.join(", ")}`);
  }
  if (serverNotDocs.length > 0) {
    ok = false;
    fail(check, `Exposed in server.rs but missing from references/mcp-contract.md: ${serverNotDocs.join(", ")}`);
  }
  if (docsNotServer.length > 0) {
    ok = false;
    fail(check, `Documented in references/mcp-contract.md but missing in server.rs: ${docsNotServer.join(", ")}`);
  }

  if (ok) {
    pass(check, `All ${serverTools.size} MCP tools match across server.rs, dispatcher.rs, and both skill mcp-contract.md files.`);
  }
}

// ============================================================
// 4. Skill Archive Drift Check (root *.skill vs src-tauri/resources/skills/*)
// ============================================================
const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC32_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function readZipCentralDirectory(zipPath) {
  const buf = fs.readFileSync(zipPath);
  // Locate End of Central Directory signature (0x06054b50)
  let eocdOffset = -1;
  const minOffset = Math.max(0, buf.length - 65557);
  for (let i = buf.length - 22; i >= minOffset; i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) {
      eocdOffset = i;
      break;
    }
  }
  if (eocdOffset < 0) {
    throw new Error(`Invalid ZIP archive (missing EOCD): ${zipPath}`);
  }

  const totalEntries = buf.readUInt16LE(eocdOffset + 10);
  const cdOffset = buf.readUInt32LE(eocdOffset + 16);
  const entries = new Map();

  let pos = cdOffset;
  for (let i = 0; i < totalEntries; i++) {
    if (buf.readUInt32LE(pos) !== 0x02014b50) {
      throw new Error(`Invalid ZIP central directory entry in ${zipPath}`);
    }
    const entryCrc = buf.readUInt32LE(pos + 16);
    const uncompressedSize = buf.readUInt32LE(pos + 24);
    const nameLen = buf.readUInt16LE(pos + 28);
    const extraLen = buf.readUInt16LE(pos + 30);
    const commentLen = buf.readUInt16LE(pos + 32);
    const name = buf.subarray(pos + 46, pos + 46 + nameLen).toString("utf8").replace(/\\/g, "/");
    if (!name.endsWith("/")) {
      entries.set(name, { crc: entryCrc, size: uncompressedSize });
    }
    pos += 46 + nameLen + extraLen + commentLen;
  }
  return entries;
}

function checkSkillArchiveSync() {
  const check = "skill-archives";
  const skills = ["ozon-deep-research", "seerfar-ozon-product-selection"];
  const drifted = [];

  for (const skill of skills) {
    const zipRel = `${skill}.skill`;
    const zipFull = path.join(ROOT, zipRel);
    const srcDirRel = `src-tauri/resources/skills/${skill}`;
    if (!fs.existsSync(zipFull)) continue;

    const zipEntries = readZipCentralDirectory(zipFull);
    const diskFiles = walkFiles(srcDirRel, () => true);
    const diskMap = new Map();

    for (const rel of diskFiles) {
      const key = rel.replace(/^src-tauri\/resources\/skills\//, "");
      const content = fs.readFileSync(path.join(ROOT, rel));
      diskMap.set(key, { crc: crc32(content), size: content.length });
    }

    for (const [key, meta] of diskMap) {
      const z = zipEntries.get(key);
      if (!z) {
        drifted.push(`${zipRel}: missing ${key}`);
      } else if (z.size !== meta.size || z.crc !== meta.crc) {
        drifted.push(`${zipRel}: stale ${key} (archive=${z.size}B, resources=${meta.size}B)`);
      }
    }
    for (const key of zipEntries.keys()) {
      if (!diskMap.has(key)) {
        drifted.push(`${zipRel}: extra file ${key} not in src-tauri/resources/skills/`);
      }
    }
  }

  if (drifted.length > 0) {
    const msg =
      `Root *.skill archives are out of sync with canonical src-tauri/resources/skills/:\n  - ` +
      drifted.join("\n  - ") +
      `\n  Run \`npm run pack:skills\` to regenerate *.skill archives from src-tauri/resources/skills/.`;
    if (ALLOW_SKILL_DRIFT) {
      warn(check, msg);
    } else {
      fail(check, msg);
    }
  } else {
    pass(check, "Bundled skills and root *.skill archives are in sync.");
  }
}

// ============================================================
// 5. Runtime & Configuration Invariants
// ============================================================
function checkInvariants() {
  const check = "invariants";
  let ok = true;

  // 5a. reqwest system-proxy feature in root Cargo.toml
  const cargoToml = readText("Cargo.toml");
  const reqwestLine = cargoToml.split(/\r?\n/).find((l) => /^\s*reqwest\s*=/.test(l));
  if (!reqwestLine || !reqwestLine.includes('"system-proxy"')) {
    ok = false;
    fail(check, 'Root Cargo.toml `reqwest` dependency must include the "system-proxy" feature.');
  }

  // 5b. Tauri assetProtocol enabled with non-empty scope
  const tauriConf = JSON.parse(readText("src-tauri/tauri.conf.json"));
  const assetProtocol = tauriConf?.app?.security?.assetProtocol;
  if (!assetProtocol || assetProtocol.enable !== true || !Array.isArray(assetProtocol.scope) || assetProtocol.scope.length === 0) {
    ok = false;
    fail(check, "src-tauri/tauri.conf.json must keep app.security.assetProtocol.enable=true with non-empty scope.");
  }

  // 5c. Startup DB init must use tauri::async_runtime, not ad-hoc tokio::runtime::Runtime
  const libRs = readText("src-tauri/src/lib.rs");
  if (/tokio::runtime::(?:Runtime|Builder)/.test(libRs)) {
    ok = false;
    fail(check, "src-tauri/src/lib.rs must use tauri::async_runtime instead of creating an ad-hoc tokio::runtime.");
  }

  // 5d. MCP stdio_compat must handle Antigravity server/discover probe
  const stdioCompat = readText("crates/mcp/src/stdio_compat.rs");
  if (!stdioCompat.includes("server/discover")) {
    ok = false;
    fail(check, "crates/mcp/src/stdio_compat.rs must preserve Antigravity `server/discover` handshake handling.");
  }

  if (ok) {
    pass(check, "All 4 critical runtime/config invariants (system-proxy, assetProtocol, tauri::async_runtime, server/discover) hold.");
  }
}

// ============================================================
// 6. File-Size Guardrail (Anti-Bloat Baseline)
// ============================================================
function checkFileSizes() {
  const check = "file-size-guardrail";
  const baseline = JSON.parse(readText("scripts/file-size-baseline.json"));
  const defaultLimit = baseline.maxLinesDefault ?? 600;
  const overrides = baseline.overrides ?? {};

  const sourceFiles = [
    ...walkFiles("crates", (rel) => rel.endsWith(".rs")),
    ...walkFiles("src-tauri/src", (rel) => rel.endsWith(".rs")),
    ...walkFiles("src", (rel) => /\.(ts|tsx)$/.test(rel) && !rel.startsWith("src/test/")),
  ];

  const violations = [];
  const shrinkHints = [];

  for (const rel of sourceFiles) {
    const content = readText(rel);
    const lines = content === "" ? 0 : content.split(/\r?\n/).length;
    const limit = Object.prototype.hasOwnProperty.call(overrides, rel) ? overrides[rel] : defaultLimit;

    if (lines > limit) {
      violations.push(`${rel}: ${lines} lines (limit ${limit})`);
    } else if (Object.prototype.hasOwnProperty.call(overrides, rel) && lines <= limit - 120) {
      shrinkHints.push(`${rel}: ${lines} lines (baseline cap ${limit} can be lowered)`);
    }
  }

  if (violations.length > 0) {
    fail(
      check,
      `Source files exceeded line-count guardrail (default=${defaultLimit}, baseline=scripts/file-size-baseline.json):\n  - ` +
        violations.join("\n  - ")
    );
  } else {
    pass(check, `All ${sourceFiles.length} production source files are within file-size limits.`);
    if (shrinkHints.length > 0) {
      warn(check, `Baseline caps can be tightened:\n  - ${shrinkHints.join("\n  - ")}`);
    }
  }
}

// ============================================================
// 7. Version Policy & Cross-Manifest Synchronization
// ============================================================
function extractTomlSection(tomlText, sectionHeader) {
  const lines = tomlText.split(/\r?\n/);
  const captured = [];
  let inSection = false;
  for (const line of lines) {
    const trimmed = line.trim();
    if (/^\[[^\]]+\]$/.test(trimmed)) {
      if (inSection) break;
      if (trimmed === sectionHeader) {
        inSection = true;
      }
      continue;
    }
    if (inSection) {
      captured.push(line);
    }
  }
  return inSection ? captured.join("\n") : null;
}

function escapeRegex(str) {
  return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function checkVersionSync() {
  const check = "version-sync";
  let ok = true;

  const pkg = JSON.parse(readText("package.json"));
  const tauriConf = JSON.parse(readText("src-tauri/tauri.conf.json"));
  const rootCargo = readText("Cargo.toml");

  const pkgVersion = typeof pkg.version === "string" ? pkg.version.trim() : "";
  const tauriVersion = typeof tauriConf.version === "string" ? tauriConf.version.trim() : "";

  const wsPkgSection = extractTomlSection(rootCargo, "[workspace.package]");
  const cargoVersionMatch = wsPkgSection?.match(/^\s*version\s*=\s*"([^"]+)"/m);
  const cargoVersion = cargoVersionMatch ? cargoVersionMatch[1].trim() : "";

  const manifests = [
    ["package.json", pkgVersion],
    ["Cargo.toml ([workspace.package])", cargoVersion],
    ["src-tauri/tauri.conf.json", tauriVersion],
  ];

  for (const [label, ver] of manifests) {
    if (!ver) {
      ok = false;
      fail(check, `Missing version in ${label}.`);
    } else if (!SEMVER_RE.test(ver)) {
      ok = false;
      fail(
        check,
        `Invalid SemVer "${ver}" in ${label}. Expected MAJOR.MINOR.PATCH[-alpha|beta|rc.N] (see VERSIONING.md).`
      );
    }
  }

  const distinct = new Set(manifests.map(([, v]) => v).filter(Boolean));
  if (distinct.size > 1) {
    ok = false;
    fail(
      check,
      `Version mismatch across manifests: package.json=${pkgVersion || "(missing)"}, Cargo.toml=${cargoVersion || "(missing)"}, src-tauri/tauri.conf.json=${tauriVersion || "(missing)"}. Run \`npm run version:bump -- <version>\` to keep them in sync.`
    );
  }

  // Ensure every Rust workspace member inherits version.workspace = true
  const workspaceMembers = ["crates/core", "crates/mcp", "src-tauri"];
  for (const member of workspaceMembers) {
    const memberCargoPath = `${member}/Cargo.toml`;
    const memberPkg = extractTomlSection(readText(memberCargoPath), "[package]");
    if (!memberPkg) {
      ok = false;
      fail(check, `Could not locate [package] section in ${memberCargoPath}.`);
      continue;
    }
    if (!/^\s*version\.workspace\s*=\s*true\b/m.test(memberPkg)) {
      ok = false;
      fail(check, `${memberCargoPath} must inherit workspace version via \`version.workspace = true\`.`);
    }
    if (/^\s*version\s*=\s*"[^"]+"/m.test(memberPkg)) {
      ok = false;
      fail(check, `${memberCargoPath} must not hardcode \`version = "..."\`; inherit from root Cargo.toml.`);
    }
  }

  // Ensure Vite injects __APP_VERSION__ so frontend never hardcodes version strings
  const viteConfig = readText("vite.config.ts");
  if (!viteConfig.includes("__APP_VERSION__")) {
    ok = false;
    fail(check, "vite.config.ts must define `__APP_VERSION__` from package.json so the UI displays the canonical version.");
  }

  // Ensure CHANGELOG.md documents [Unreleased] and the current version
  const changelogFull = path.join(ROOT, "CHANGELOG.md");
  if (!fs.existsSync(changelogFull)) {
    ok = false;
    fail(check, "CHANGELOG.md is missing at repository root (required by VERSIONING.md).");
  } else {
    const changelog = readText("CHANGELOG.md");
    if (!/^## \[Unreleased\]\s*$/m.test(changelog)) {
      ok = false;
      fail(check, "CHANGELOG.md must include a `## [Unreleased]` section.");
    }
    if (pkgVersion && SEMVER_RE.test(pkgVersion)) {
      const versionHeadingRe = new RegExp(
        `^## \\[${escapeRegex(pkgVersion)}\\](?:\\s*-\\s*\\d{4}-\\d{2}-\\d{2})?\\s*$`,
        "m"
      );
      if (!versionHeadingRe.test(changelog)) {
        ok = false;
        fail(
          check,
          `CHANGELOG.md is missing a section heading for current version \`## [${pkgVersion}] - YYYY-MM-DD\`.`
        );
      }
    }
  }

  // When building a release tag (or --expect-tag), require exact v<version> match
  if (EXPECT_TAG) {
    const expected = `v${pkgVersion}`;
    if (EXPECT_TAG !== expected) {
      ok = false;
      fail(
        check,
        `Git release tag "${EXPECT_TAG}" does not match synchronized manifest version "${expected}".`
      );
    }
  }

  if (ok) {
    const tagNote = EXPECT_TAG ? ` and matches release tag ${EXPECT_TAG}` : "";
    pass(
      check,
      `Version v${pkgVersion} is valid SemVer, synchronized across package.json/Cargo.toml/tauri.conf.json, inherited by all 3 crates, injected into Vite, and documented in CHANGELOG.md${tagNote}.`
    );
  }
}

// ============================================================
// Main
// ============================================================
try {
  checkTauriIpcContracts();
  checkFrontendIpcFacade();
  checkMcpContracts();
  checkSkillArchiveSync();
  checkInvariants();
  checkFileSizes();
  checkVersionSync();
} catch (err) {
  fail("runtime", err instanceof Error ? err.message : String(err));
}

console.log("=== Ozon Selection Toolbox — Contract & Guardrail Check ===");
for (const p of passes) {
  console.log(`[PASS] (${p.check}) ${p.message}`);
}
for (const w of warnings) {
  console.warn(`[WARN] (${w.check}) ${w.message}`);
}
for (const f of failures) {
  console.error(`[FAIL] (${f.check}) ${f.message}`);
}

console.log(
  `\nSummary: ${passes.length} passed, ${warnings.length} warnings, ${failures.length} failed.`
);

if (failures.length > 0) {
  process.exit(1);
}
