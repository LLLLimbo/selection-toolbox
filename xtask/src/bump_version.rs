use crate::contracts::read_workspace_version;
use anyhow::{bail, Result};
use chrono::Utc;
use regex::Regex;
use std::fs;
use std::path::Path;

const SEMVER_PATTERN: &str =
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$";

fn compute_next(current: &str, spec: &str) -> Result<String> {
    let re = Regex::new(SEMVER_PATTERN)?;
    let cap = re
        .captures(current)
        .ok_or_else(|| anyhow::anyhow!("Current version \"{current}\" is not valid SemVer"))?;
    let major: u64 = cap[1].parse()?;
    let minor: u64 = cap[2].parse()?;
    let patch: u64 = cap[3].parse()?;

    match spec {
        "major" => Ok(format!("{}.0.0", major + 1)),
        "minor" => Ok(format!("{major}.{}.0", minor + 1)),
        "patch" => Ok(format!("{major}.{minor}.{}", patch + 1)),
        other => {
            let cleaned = other.strip_prefix('v').unwrap_or(other);
            if !re.is_match(cleaned) {
                bail!("Invalid target version \"{other}\". Expected patch|minor|major|MAJOR.MINOR.PATCH[-alpha|beta|rc.N].");
            }
            Ok(cleaned.to_string())
        }
    }
}

fn replace_workspace_version(content: &str, next: &str) -> Result<String> {
    let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let mut in_sec = false;
    let mut replaced = false;
    let ver_re = Regex::new(r#"^(\s*version\s*=\s*)"[^"]+""#)?;

    let out: Vec<String> = content
        .lines()
        .map(|line| {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                in_sec = t == "[workspace.package]";
                return line.to_string();
            }
            if in_sec && !replaced && ver_re.is_match(line) {
                replaced = true;
                return ver_re.replace(line, format!("${{1}}\"{next}\"")).into_owned();
            }
            line.to_string()
        })
        .collect();

    if !replaced {
        bail!("Could not locate version inside [workspace.package] in Cargo.toml");
    }
    Ok(format!("{}{eol}", out.join(eol)))
}

fn update_changelog(content: &str, next: &str) -> Result<(String, bool)> {
    let existing = Regex::new(&format!(
        r"(?m)^## \[{}\](?:\s*-\s*\d{{4}}-\d{{2}}-\d{{2}})?\s*$",
        regex::escape(next)
    ))?;
    if existing.is_match(content) {
        return Ok((content.to_string(), false));
    }
    let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let unrel = Regex::new(r"(?m)^## \[Unreleased\]\s*$")?;
    if !unrel.is_match(content) {
        bail!("CHANGELOG.md missing `## [Unreleased]` heading.");
    }
    let repl = format!("## [Unreleased]{eol}{eol}## [{next}] - {today}");
    Ok((unrel.replace(content, repl.as_str()).into_owned(), true))
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let Some(spec) = args.iter().find(|a| !a.starts_with('-')) else {
        bail!("Usage: cargo xtask bump-version <patch|minor|major|X.Y.Z> [--dry-run] [--no-changelog]");
    };
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let no_changelog = args.iter().any(|a| a == "--no-changelog");

    let current = read_workspace_version(root)?;
    let next = compute_next(&current, spec)?;

    let cargo_path = root.join("Cargo.toml");
    let cargo_next = replace_workspace_version(&fs::read_to_string(&cargo_path)?, &next)?;

    let changelog_path = root.join("CHANGELOG.md");
    let (cl_next, cl_changed) = if !no_changelog && changelog_path.exists() {
        update_changelog(&fs::read_to_string(&changelog_path)?, &next)?
    } else {
        (String::new(), false)
    };

    if dry_run {
        println!("[DRY-RUN] Would bump version: {current} -> {next}");
        println!("  - Cargo.toml ([workspace.package])");
        if cl_changed {
            println!("  - CHANGELOG.md (insert ## [{next}])");
        }
        return Ok(());
    }

    fs::write(&cargo_path, cargo_next)?;
    if cl_changed {
        fs::write(&changelog_path, cl_next)?;
    }

    println!("Bumped workspace version: v{current} -> v{next}");
    println!("Next: fill in CHANGELOG.md, run `cargo xtask harness full`, and tag `v{next}`.");
    Ok(())
}
