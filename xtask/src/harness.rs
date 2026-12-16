use crate::contracts;
use anyhow::{bail, Result};
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn probe_cargo_subcommand(root: &Path, sub: &str) -> bool {
    Command::new("cargo")
        .args([sub, "--version"])
        .current_dir(root)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_step(root: &Path, name: &str, args: &[&str]) -> Result<()> {
    let started = Instant::now();
    println!("\n==> [{name}] cargo {}", args.join(" "));
    let status = Command::new("cargo")
        .args(args)
        .current_dir(root)
        .status()?;
    let elapsed = started.elapsed().as_secs_f32();
    if status.success() {
        println!("<== [PASS] {name} ({elapsed:.1}s)");
        Ok(())
    } else {
        bail!("[FAIL] {name} exited with {:?} ({elapsed:.1}s)", status.code());
    }
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let mode = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(String::as_str)
        .unwrap_or("fast");
    if mode != "fast" && mode != "full" {
        bail!("Unknown harness mode \"{mode}\". Expected `fast` or `full`.");
    }
    let strict = args.iter().any(|a| a == "--strict")
        || std::env::var("CI").ok().as_deref() == Some("true");
    let allow_drift = args.iter().any(|a| a == "--allow-skill-drift");

    let started = Instant::now();
    println!("=== Ozon Selection Toolbox Pure-Rust Harness (mode={mode}, strict={strict}) ===");

    // 1. Contract & guardrail checks
    let mut c_args = Vec::new();
    if allow_drift {
        c_args.push("--allow-skill-drift".to_string());
    }
    contracts::run(root, &c_args)?;

    // 2. Rust formatting check (if rustfmt installed)
    if probe_cargo_subcommand(root, "fmt") && strict {
        run_step(root, "rust:fmt", &["fmt", "--all", "--", "--check"])?;
    }

    // 3. Clippy or check fallback
    let has_clippy = probe_cargo_subcommand(root, "clippy");
    if has_clippy {
        run_step(
            root,
            "rust:clippy(core+mcp)",
            &[
                "clippy",
                "-p",
                "ozon-sel-core",
                "-p",
                "ozon-sel-mcp",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        )?;
    } else if strict {
        bail!("cargo clippy is required in strict/CI mode. Run: rustup component add clippy");
    } else {
        eprintln!("[WARN] cargo clippy not installed locally; falling back to `cargo check`.");
        run_step(
            root,
            "rust:check(core+mcp)",
            &["check", "-p", "ozon-sel-core", "-p", "ozon-sel-mcp", "--all-targets"],
        )?;
    }

    if mode == "full" {
        run_step(
            root,
            "rust:test(core+mcp)",
            &["test", "-p", "ozon-sel-core", "-p", "ozon-sel-mcp"],
        )?;

        if has_clippy {
            run_step(
                root,
                "rust:clippy(app+xtask)",
                &[
                    "clippy",
                    "-p",
                    "ozon-selection-app",
                    "-p",
                    "xtask",
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ],
            )?;
        } else {
            run_step(
                root,
                "rust:check(app+xtask)",
                &["check", "-p", "ozon-selection-app", "-p", "xtask", "--all-targets"],
            )?;
        }

        run_step(root, "rust:test(app)", &["test", "-p", "ozon-selection-app"])?;
    }

    println!(
        "\n=== Harness PASSED ({mode}, {:.1}s) ===",
        started.elapsed().as_secs_f32()
    );
    Ok(())
}
