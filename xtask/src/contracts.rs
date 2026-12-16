use crate::pack_skills::{crc32, read_normalized_skill_file, SKILLS};
use anyhow::{bail, Result};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

const SEMVER_PATTERN: &str =
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$";

struct Report {
    passes: Vec<(String, String)>,
    warnings: Vec<(String, String)>,
    failures: Vec<(String, String)>,
}

impl Report {
    fn new() -> Self {
        Self {
            passes: Vec::new(),
            warnings: Vec::new(),
            failures: Vec::new(),
        }
    }
    fn pass(&mut self, check: &str, msg: impl Into<String>) {
        self.passes.push((check.into(), msg.into()));
    }
    fn warn(&mut self, check: &str, msg: impl Into<String>) {
        self.warnings.push((check.into(), msg.into()));
    }
    fn fail(&mut self, check: &str, msg: impl Into<String>) {
        self.failures.push((check.into(), msg.into()));
    }
}

fn read_text(root: &Path, rel: &str) -> Result<String> {
    let full = root.join(rel);
    fs::read_to_string(&full).map_err(|e| anyhow::anyhow!("Required file not found ({rel}): {e}"))
}

fn resolve_expect_tag(args: &[String]) -> Option<String> {
    for (i, a) in args.iter().enumerate() {
        if let Some(v) = a.strip_prefix("--expect-tag=") {
            return Some(v.trim().to_string());
        }
        if a == "--expect-tag" {
            if let Some(next) = args.get(i + 1) {
                return Some(next.trim().to_string());
            }
        }
    }
    if std::env::var("GITHUB_REF_TYPE").ok().as_deref() == Some("tag") {
        if let Ok(name) = std::env::var("GITHUB_REF_NAME") {
            return Some(name.trim().to_string());
        }
    }
    if let Ok(gref) = std::env::var("GITHUB_REF") {
        if let Some(tag) = gref.strip_prefix("refs/tags/") {
            return Some(tag.trim().to_string());
        }
    }
    None
}

fn set_diff(a: &BTreeSet<String>, b: &BTreeSet<String>) -> Vec<String> {
    a.difference(b).cloned().collect()
}

fn check_mcp_contracts(root: &Path, rep: &mut Report) -> Result<()> {
    let check = "mcp-contract";
    let server_rs = read_text(root, "crates/mcp/src/server.rs")?;
    let dispatcher_rs = read_text(root, "crates/mcp/src/dispatcher.rs")?;
    let contract_a = read_text(
        root,
        "resources/skills/ozon-deep-research/references/mcp-contract.md",
    )?;
    let contract_b = read_text(
        root,
        "resources/skills/seerfar-ozon-product-selection/references/mcp-contract.md",
    )?;

    let hash_a = hex::encode(Sha256::digest(contract_a.as_bytes()));
    let hash_b = hex::encode(Sha256::digest(contract_b.as_bytes()));
    let mut ok = true;
    if hash_a != hash_b {
        ok = false;
        rep.fail(
            check,
            format!(
                "mcp-contract.md diverged between ozon-deep-research ({}) and seerfar-ozon-product-selection ({}).",
                &hash_a[..8],
                &hash_b[..8]
            ),
        );
    }

    let tool_re = Regex::new(r"(?s)#\[tool\(.*?\)\]\s*(?://[^\n]*\s*)*async\s+fn\s+([a-z0-9_]+)")?;
    let server_tools: BTreeSet<String> = tool_re
        .captures_iter(&server_rs)
        .map(|c| c[1].to_string())
        .collect();

    let disp_re = Regex::new(r#"(?m)^\s*"([a-z0-9_]+)"\s*=>"#)?;
    let disp_tools: BTreeSet<String> = disp_re
        .captures_iter(&dispatcher_rs)
        .map(|c| c[1].to_string())
        .collect();

    let doc_re = Regex::new(r"`([a-z][a-z0-9_]+)\(")?;
    let mut doc_tools = BTreeSet::new();
    for line in contract_a.lines() {
        if !line.starts_with("### ") {
            continue;
        }
        for c in doc_re.captures_iter(line) {
            doc_tools.insert(c[1].to_string());
        }
    }

    for (label, diff) in [
        ("Exposed in server.rs but missing in dispatcher.rs", set_diff(&server_tools, &disp_tools)),
        ("Handled in dispatcher.rs but missing in server.rs", set_diff(&disp_tools, &server_tools)),
        ("Exposed in server.rs but missing from mcp-contract.md", set_diff(&server_tools, &doc_tools)),
        ("Documented in mcp-contract.md but missing in server.rs", set_diff(&doc_tools, &server_tools)),
    ] {
        if !diff.is_empty() {
            ok = false;
            rep.fail(check, format!("{label}: {}", diff.join(", ")));
        }
    }

    if ok {
        rep.pass(
            check,
            format!(
                "All {} MCP tools match across server.rs, dispatcher.rs, and both skill mcp-contract.md files.",
                server_tools.len()
            ),
        );
    }
    Ok(())
}

fn read_zip_entries(zip_path: &Path) -> Result<BTreeMap<String, (u32, u32)>> {
    let buf = fs::read(zip_path)?;
    if buf.len() < 22 {
        bail!("ZIP archive too small: {}", zip_path.display());
    }
    let min_off = buf.len().saturating_sub(65557);
    let mut eocd = None;
    for i in (min_off..=buf.len() - 22).rev() {
        if u32::from_le_bytes(buf[i..i + 4].try_into()?) == 0x0605_4b50 {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or_else(|| anyhow::anyhow!("Missing EOCD in {}", zip_path.display()))?;
    let total = u16::from_le_bytes(buf[eocd + 10..eocd + 12].try_into()?) as usize;
    let mut pos = u32::from_le_bytes(buf[eocd + 16..eocd + 20].try_into()?) as usize;

    let mut map = BTreeMap::new();
    for _ in 0..total {
        if u32::from_le_bytes(buf[pos..pos + 4].try_into()?) != 0x0201_4b50 {
            bail!("Invalid central directory entry in {}", zip_path.display());
        }
        let crc = u32::from_le_bytes(buf[pos + 16..pos + 20].try_into()?);
        let size = u32::from_le_bytes(buf[pos + 24..pos + 28].try_into()?);
        let nlen = u16::from_le_bytes(buf[pos + 28..pos + 30].try_into()?) as usize;
        let elen = u16::from_le_bytes(buf[pos + 30..pos + 32].try_into()?) as usize;
        let clen = u16::from_le_bytes(buf[pos + 32..pos + 34].try_into()?) as usize;
        let name = String::from_utf8_lossy(&buf[pos + 46..pos + 46 + nlen]).replace('\\', "/");
        if !name.ends_with('/') {
            map.insert(name, (crc, size));
        }
        pos += 46 + nlen + elen + clen;
    }
    Ok(map)
}

fn check_skill_archives(root: &Path, allow_drift: bool, rep: &mut Report) -> Result<()> {
    let check = "skill-archives";
    let mut drifted = Vec::new();

    for skill in SKILLS {
        let zip_path = root.join(format!("{skill}.skill"));
        if !zip_path.exists() {
            continue;
        }
        let zip_entries = read_zip_entries(&zip_path)?;
        let skill_dir = root.join("resources").join("skills").join(skill);
        let mut disk_map = BTreeMap::new();

        for entry in WalkDir::new(&skill_dir).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root.join("resources").join("skills"))?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = read_normalized_skill_file(entry.path())?;
            disk_map.insert(rel, (crc32(&bytes), bytes.len() as u32));
        }

        for (k, &(dcrc, dsize)) in &disk_map {
            match zip_entries.get(k) {
                None => drifted.push(format!("{skill}.skill: missing {k}")),
                Some(&(zcrc, zsize)) if zcrc != dcrc || zsize != dsize => {
                    drifted.push(format!("{skill}.skill: stale {k} (archive={zsize}B, disk={dsize}B)"));
                }
                _ => {}
            }
        }
        for k in zip_entries.keys() {
            if !disk_map.contains_key(k) {
                drifted.push(format!("{skill}.skill: extra {k}"));
            }
        }
    }

    if drifted.is_empty() {
        rep.pass(check, "Bundled resources/skills/ and root *.skill archives are in sync.");
    } else {
        let msg = format!(
            "Root *.skill archives are out of sync with resources/skills/:\n  - {}\n  Run `cargo xtask pack-skills` to regenerate.",
            drifted.join("\n  - ")
        );
        if allow_drift {
            rep.warn(check, msg);
        } else {
            rep.fail(check, msg);
        }
    }
    Ok(())
}

fn check_invariants(root: &Path, rep: &mut Report) -> Result<()> {
    let check = "invariants";
    let mut ok = true;

    let cargo_toml = read_text(root, "Cargo.toml")?;
    let reqwest_ok = cargo_toml
        .lines()
        .find(|l| l.trim_start().starts_with("reqwest"))
        .map(|l| l.contains("\"system-proxy\""))
        .unwrap_or(false);
    if !reqwest_ok {
        ok = false;
        rep.fail(check, "Root Cargo.toml `reqwest` must include the \"system-proxy\" feature.");
    }

    let stdio_compat = read_text(root, "crates/mcp/src/stdio_compat.rs")?;
    if !stdio_compat.contains("server/discover") {
        ok = false;
        rep.fail(check, "crates/mcp/src/stdio_compat.rs must preserve Antigravity `server/discover` handling.");
    }

    // Ensure no ad-hoc tokio::runtime::Runtime is created in GPUI UI views outside tokio_bridge.rs
    for entry in WalkDir::new(root.join("crates/app/src"))
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() || entry.path().extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        let rel = entry.path().strip_prefix(root)?.to_string_lossy().replace('\\', "/");
        if rel.ends_with("tokio_bridge.rs") {
            continue;
        }
        let content = fs::read_to_string(entry.path())?;
        if content.contains("tokio::runtime::Runtime") || content.contains("tokio::runtime::Builder") {
            ok = false;
            rep.fail(check, format!("{rel} must use TokioBridge instead of creating an ad-hoc tokio::runtime."));
        }
    }

    if ok {
        rep.pass(
            check,
            "All runtime/architecture invariants (system-proxy, server/discover, single TokioBridge) hold.",
        );
    }
    Ok(())
}

fn check_file_sizes(root: &Path, rep: &mut Report) -> Result<()> {
    let check = "file-size-guardrail";
    let baseline: Value = serde_json::from_str(&read_text(root, "scripts/file-size-baseline.json")?)?;
    let default_limit = baseline["maxLinesDefault"].as_u64().unwrap_or(600) as usize;
    let overrides = baseline["overrides"].as_object();

    let mut violations = Vec::new();
    let mut total_files = 0usize;

    for dir in ["crates", "xtask"] {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        for entry in WalkDir::new(&base).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() || entry.path().extension().and_then(|s| s.to_str()) != Some("rs") {
                continue;
            }
            let rel = entry.path().strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            let content = fs::read_to_string(entry.path())?;
            let lines = if content.is_empty() { 0 } else { content.lines().count() };
            let limit = overrides
                .and_then(|o| o.get(&rel))
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(default_limit);
            total_files += 1;
            if lines > limit {
                violations.push(format!("{rel}: {lines} lines (limit {limit})"));
            }
        }
    }

    if violations.is_empty() {
        rep.pass(
            check,
            format!("All {total_files} Rust source files are within file-size limits."),
        );
    } else {
        rep.fail(
            check,
            format!(
                "Source files exceeded line-count guardrail (default={default_limit}):\n  - {}",
                violations.join("\n  - ")
            ),
        );
    }
    Ok(())
}

pub fn extract_toml_section(content: &str, header: &str) -> Option<String> {
    let mut in_sec = false;
    let mut buf = Vec::new();
    for line in content.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_sec {
                break;
            }
            if t == header {
                in_sec = true;
            }
            continue;
        }
        if in_sec {
            buf.push(line);
        }
    }
    in_sec.then(|| buf.join("\n"))
}

pub fn read_workspace_version(root: &Path) -> Result<String> {
    let cargo = read_text(root, "Cargo.toml")?;
    let sec = extract_toml_section(&cargo, "[workspace.package]")
        .ok_or_else(|| anyhow::anyhow!("Missing [workspace.package] in Cargo.toml"))?;
    let re = Regex::new(r#"(?m)^\s*version\s*=\s*"([^"]+)""#)?;
    let cap = re
        .captures(&sec)
        .ok_or_else(|| anyhow::anyhow!("Missing version in [workspace.package]"))?;
    Ok(cap[1].trim().to_string())
}

fn check_version_sync(root: &Path, expect_tag: Option<&str>, rep: &mut Report) -> Result<()> {
    let check = "version-sync";
    let mut ok = true;
    let semver_re = Regex::new(SEMVER_PATTERN)?;
    let version = read_workspace_version(root)?;

    if !semver_re.is_match(&version) {
        ok = false;
        rep.fail(
            check,
            format!("Invalid SemVer \"{version}\" in Cargo.toml [workspace.package]."),
        );
    }

    let members = ["crates/core", "crates/mcp", "crates/app", "xtask"];
    let inherit_re = Regex::new(r"(?m)^\s*version\.workspace\s*=\s*true\b")?;
    let hardcode_re = Regex::new(r#"(?m)^\s*version\s*=\s*"[^"]+""#)?;
    for member in members {
        let rel = format!("{member}/Cargo.toml");
        if !root.join(&rel).exists() {
            continue;
        }
        let sec = extract_toml_section(&read_text(root, &rel)?, "[package]").unwrap_or_default();
        if !inherit_re.is_match(&sec) {
            ok = false;
            rep.fail(check, format!("{rel} must declare `version.workspace = true`."));
        }
        if hardcode_re.is_match(&sec) {
            ok = false;
            rep.fail(check, format!("{rel} must not hardcode `version = \"...\"`."));
        }
    }

    let changelog = read_text(root, "CHANGELOG.md")?;
    if !Regex::new(r"(?m)^## \[Unreleased\]\s*$")?.is_match(&changelog) {
        ok = false;
        rep.fail(check, "CHANGELOG.md must include `## [Unreleased]`.");
    }
    let ver_heading = Regex::new(&format!(
        r"(?m)^## \[{}\](?:\s*-\s*\d{{4}}-\d{{2}}-\d{{2}})?\s*$",
        regex::escape(&version)
    ))?;
    if !ver_heading.is_match(&changelog) {
        ok = false;
        rep.fail(
            check,
            format!("CHANGELOG.md missing heading for current version `## [{version}]`."),
        );
    }

    if let Some(tag) = expect_tag {
        let expected = format!("v{version}");
        if tag != expected {
            ok = false;
            rep.fail(
                check,
                format!("Git release tag \"{tag}\" does not match Cargo.toml version \"{expected}\"."),
            );
        }
    }

    if ok {
        let tag_note = expect_tag
            .map(|t| format!(" and matches release tag {t}"))
            .unwrap_or_default();
        rep.pass(
            check,
            format!("Version v{version} is valid SemVer, inherited across workspace crates, and documented in CHANGELOG.md{tag_note}."),
        );
    }
    Ok(())
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let allow_drift = args.iter().any(|a| a == "--allow-skill-drift");
    let expect_tag = resolve_expect_tag(args);
    let mut rep = Report::new();

    check_mcp_contracts(root, &mut rep)?;
    check_skill_archives(root, allow_drift, &mut rep)?;
    check_invariants(root, &mut rep)?;
    check_file_sizes(root, &mut rep)?;
    check_version_sync(root, expect_tag.as_deref(), &mut rep)?;

    println!("=== Ozon Selection Toolbox — Pure-Rust Contract & Guardrail Check ===");
    for (c, m) in &rep.passes {
        println!("[PASS] ({c}) {m}");
    }
    for (c, m) in &rep.warnings {
        eprintln!("[WARN] ({c}) {m}");
    }
    for (c, m) in &rep.failures {
        eprintln!("[FAIL] ({c}) {m}");
    }
    println!(
        "\nSummary: {} passed, {} warnings, {} failed.",
        rep.passes.len(),
        rep.warnings.len(),
        rep.failures.len()
    );

    if !rep.failures.is_empty() {
        bail!("{} contract check(s) failed.", rep.failures.len());
    }
    Ok(())
}
