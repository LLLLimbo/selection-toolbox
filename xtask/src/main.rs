mod bump_version;
mod contracts;
mod harness;
mod pack_skills;
mod package;

use anyhow::{bail, Result};
use std::path::PathBuf;

pub fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .expect("xtask crate must live directly under workspace root")
        .to_path_buf()
}

fn print_usage() {
    eprintln!(
        "Ozon Selection Toolbox — Pure-Rust xtask CLI

Usage:
  cargo xtask check-contracts [--allow-skill-drift] [--expect-tag <vX.Y.Z>]
  cargo xtask pack-skills
  cargo xtask bump-version <patch|minor|major|X.Y.Z[-alpha|beta|rc.N]> [--dry-run] [--no-changelog]
  cargo xtask harness [fast|full] [--strict] [--allow-skill-drift]
  cargo xtask package-windows
  cargo xtask stage-macos-app
"
    );
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        bail!("Missing xtask subcommand");
    };
    let rest = &args[1..];
    let root = workspace_root();

    match cmd {
        "check-contracts" => contracts::run(&root, rest),
        "pack-skills" => pack_skills::run(&root),
        "bump-version" => bump_version::run(&root, rest),
        "harness" => harness::run(&root, rest),
        "package-windows" => package::package_windows(&root),
        "stage-macos-app" => package::stage_macos_app(&root),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => {
            print_usage();
            bail!("Unknown xtask subcommand: {other}");
        }
    }
}
