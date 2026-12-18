use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_skill_files(root: &Path, current: &Path, out: &mut Vec<String>) {
    println!("cargo:rerun-if-changed={}", current.display());

    let mut entries: Vec<PathBuf> = fs::read_dir(current)
        .unwrap_or_else(|e| panic!("Failed to read skills directory {}: {e}", current.display()))
        .map(|entry| entry.expect("Failed to read directory entry").path())
        .collect();
    entries.sort();

    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name == ".DS_Store" || name == "Thumbs.db" {
            continue;
        }
        if path.is_dir() {
            collect_skill_files(root, &path, out);
        } else if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
            let rel = path
                .strip_prefix(root)
                .expect("Skill file must live under resources/skills");
            let rel_unix = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push(rel_unix);
        }
    }
}

fn generate_embedded_skills() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("crates/app must reside two levels below workspace root");
    let skills_root = workspace_root.join("resources").join("skills");
    assert!(
        skills_root.is_dir(),
        "Canonical bundled skills directory missing at {}",
        skills_root.display()
    );

    let mut rel_files = Vec::new();
    collect_skill_files(&skills_root, &skills_root, &mut rel_files);

    for required in [
        "seerfar-ozon-product-selection/SKILL.md",
        "ozon-deep-research/SKILL.md",
    ] {
        assert!(
            rel_files.iter().any(|p| p == required),
            "Required canonical skill file missing: {required}"
        );
    }

    let mut generated = String::from(
        "pub const EMBEDDED_SKILL_FILES: &[ozon_sel_core::integrations::EmbeddedSkillFile] = &[\n",
    );
    for rel in &rel_files {
        generated.push_str(&format!(
            "    ozon_sel_core::integrations::EmbeddedSkillFile {{\n        relative_path: {rel:?},\n        contents: include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../resources/skills/\", {rel:?})),\n    }},\n"
        ));
    }
    generated.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("embedded_skills.rs"), generated)
        .expect("Failed to write generated embedded_skills.rs");
}

#[cfg(windows)]
fn embed_windows_icon() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir
        .join("..")
        .join("..")
        .join("resources")
        .join("icons")
        .join("icon.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    if ico_path.exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().expect("UTF-8 icon path"));
        res.set("ProductName", "OzonSelection");
        res.set("FileDescription", "Ozon Smart Product Selection Desktop Client");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows icon resource: {e}");
        }
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=LOGTO_ISSUER");
    println!("cargo:rerun-if-env-changed=LOGTO_APP_ID");
    generate_embedded_skills();
    #[cfg(windows)]
    embed_windows_icon();
}
