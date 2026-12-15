use crate::antigravity::{SkillExportResult, SKILL_NAMES};
use crate::error::{CoreError, CoreResult};
use std::fs;
use std::path::{Path, PathBuf};

/// A single skill file embedded into the binary at compile time.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedSkillFile {
    /// Forward-slash relative path inside the skills root, e.g.
    /// `"seerfar-ozon-product-selection/SKILL.md"` or
    /// `"ozon-deep-research/references/mcp-contract.md"`.
    pub relative_path: &'static str,
    pub contents: &'static [u8],
}

/// Strategy for resolving canonical bundled skills from disk and/or embedded assets.
#[derive(Debug, Clone, Copy)]
pub enum BundledSkillsSource<'a> {
    /// Read directly from a directory on disk.
    Directory(&'a Path),
    /// Read from compile-time embedded skill files.
    Embedded(&'a [EmbeddedSkillFile]),
    /// Prefer disk directory when all expected skills exist on disk; otherwise fall back to embedded.
    DirectoryOrEmbedded {
        dir: &'a Path,
        embedded: &'a [EmbeddedSkillFile],
    },
    /// Prefer embedded skill files when present; otherwise fall back to disk directory.
    EmbeddedOrDirectory {
        embedded: &'a [EmbeddedSkillFile],
        dir: &'a Path,
    },
}

#[derive(Debug, Clone, Copy)]
enum ResolvedSource<'a> {
    Directory(&'a Path),
    Embedded(&'a [EmbeddedSkillFile]),
}

fn has_all_skills_on_disk(root: &Path) -> bool {
    SKILL_NAMES
        .iter()
        .all(|name| root.join(name).join("SKILL.md").is_file())
}

fn has_embedded_skills(files: &[EmbeddedSkillFile]) -> bool {
    SKILL_NAMES.iter().any(|name| {
        let expected = format!("{name}/SKILL.md");
        files.iter().any(|f| f.relative_path == expected)
    })
}

fn resolve_source<'a>(source: BundledSkillsSource<'a>) -> ResolvedSource<'a> {
    match source {
        BundledSkillsSource::Directory(dir) => ResolvedSource::Directory(dir),
        BundledSkillsSource::Embedded(files) => ResolvedSource::Embedded(files),
        BundledSkillsSource::DirectoryOrEmbedded { dir, embedded } => {
            if has_all_skills_on_disk(dir) {
                ResolvedSource::Directory(dir)
            } else if has_embedded_skills(embedded) {
                ResolvedSource::Embedded(embedded)
            } else {
                ResolvedSource::Directory(dir)
            }
        }
        BundledSkillsSource::EmbeddedOrDirectory { embedded, dir } => {
            if has_embedded_skills(embedded) {
                ResolvedSource::Embedded(embedded)
            } else {
                ResolvedSource::Directory(dir)
            }
        }
    }
}

fn safe_join_rel_path(base: &Path, relative_path: &str) -> CoreResult<PathBuf> {
    let mut dst = base.to_path_buf();
    let mut segment_count = 0usize;
    for part in relative_path.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains('\\') || part.contains(':')
        {
            return Err(CoreError::Validation(format!(
                "Invalid embedded skill relative path: {relative_path}"
            )));
        }
        dst.push(part);
        segment_count += 1;
    }
    if segment_count < 2 {
        return Err(CoreError::Validation(format!(
            "Embedded skill path must include skill directory and filename: {relative_path}"
        )));
    }
    Ok(dst)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> CoreResult<usize> {
    fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if file_type.is_dir() {
            count += copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dst_path)?;
            count += 1;
        }
    }
    Ok(count)
}

fn export_from_directory(
    bundled_skills_root: &Path,
    target_skills_dir: &Path,
) -> CoreResult<SkillExportResult> {
    if !bundled_skills_root.exists() {
        return Err(CoreError::NotFound(format!(
            "Bundled skills directory not found: {}",
            bundled_skills_root.display()
        )));
    }
    fs::create_dir_all(target_skills_dir)?;

    let mut exported = Vec::new();
    let mut files_copied = 0usize;

    for name in SKILL_NAMES {
        let src = bundled_skills_root.join(name);
        if !src.exists() {
            continue;
        }
        let dst = target_skills_dir.join(name);
        files_copied += copy_dir_recursive(&src, &dst)?;
        exported.push(name.to_string());
    }

    if exported.is_empty() {
        return Err(CoreError::NotFound(
            "No bundled Ozon skills found to export".to_string(),
        ));
    }

    Ok(SkillExportResult {
        target_dir: target_skills_dir.to_string_lossy().to_string(),
        exported_skills: exported,
        files_copied,
    })
}

fn export_from_embedded(
    embedded_files: &[EmbeddedSkillFile],
    target_skills_dir: &Path,
) -> CoreResult<SkillExportResult> {
    fs::create_dir_all(target_skills_dir)?;

    let mut exported = Vec::new();
    let mut files_copied = 0usize;

    for name in SKILL_NAMES {
        let prefix = format!("{name}/");
        let mut skill_files = 0usize;
        for file in embedded_files {
            if !file.relative_path.starts_with(&prefix) {
                continue;
            }
            let dst = safe_join_rel_path(target_skills_dir, file.relative_path)?;
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&dst, file.contents)?;
            skill_files += 1;
        }
        if skill_files > 0 {
            exported.push(name.to_string());
            files_copied += skill_files;
        }
    }

    if exported.is_empty() {
        return Err(CoreError::NotFound(
            "No bundled Ozon skills found to export".to_string(),
        ));
    }

    Ok(SkillExportResult {
        target_dir: target_skills_dir.to_string_lossy().to_string(),
        exported_skills: exported,
        files_copied,
    })
}

/// Exports bundled skills into `target_skills_dir` from disk or compile-time embedded assets.
pub fn export_skills_from_source(
    source: BundledSkillsSource<'_>,
    target_skills_dir: &Path,
) -> CoreResult<SkillExportResult> {
    match resolve_source(source) {
        ResolvedSource::Directory(dir) => export_from_directory(dir, target_skills_dir),
        ResolvedSource::Embedded(files) => export_from_embedded(files, target_skills_dir),
    }
}

fn contents_equal_normalized(actual: &[u8], expected: &[u8]) -> bool {
    match (std::str::from_utf8(actual), std::str::from_utf8(expected)) {
        (Ok(a), Ok(b)) => a.replace("\r\n", "\n") == b.replace("\r\n", "\n"),
        _ => actual == expected,
    }
}

fn dir_matches_installed(bundled_dir: &Path, installed_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(bundled_dir) else {
        return true;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let src_path = entry.path();
        let dst_path = installed_dir.join(entry.file_name());
        if ft.is_dir() {
            if !dst_path.is_dir() || !dir_matches_installed(&src_path, &dst_path) {
                return false;
            }
        } else if ft.is_file() {
            let Ok(actual) = fs::read(&dst_path) else {
                return false;
            };
            let Ok(expected) = fs::read(&src_path) else {
                return false;
            };
            if !contents_equal_normalized(&actual, &expected) {
                return false;
            }
        }
    }
    true
}

/// Inspects installed skills in `skills_dir` against a `BundledSkillsSource`.
/// Returns `(installed_skills, skills_installed, skills_up_to_date)`.
pub fn inspect_skills_against_source(
    skills_dir: &Path,
    source: BundledSkillsSource<'_>,
) -> (Vec<String>, bool, bool) {
    let resolved = resolve_source(source);
    let mut installed_skills = Vec::new();
    let mut all_skills_match_bundled = true;

    for name in SKILL_NAMES {
        let installed_md = skills_dir.join(name).join("SKILL.md");
        if installed_md.exists() {
            installed_skills.push(name.to_string());
            match resolved {
                ResolvedSource::Directory(root) => {
                    let bundled_skill_dir = root.join(name);
                    if bundled_skill_dir.is_dir()
                        && !dir_matches_installed(&bundled_skill_dir, &skills_dir.join(name))
                    {
                        all_skills_match_bundled = false;
                    }
                }
                ResolvedSource::Embedded(files) => {
                    let prefix = format!("{name}/");
                    for file in files {
                        if !file.relative_path.starts_with(&prefix) {
                            continue;
                        }
                        let Ok(dst) = safe_join_rel_path(skills_dir, file.relative_path) else {
                            all_skills_match_bundled = false;
                            continue;
                        };
                        let Ok(actual) = fs::read(&dst) else {
                            all_skills_match_bundled = false;
                            continue;
                        };
                        if !contents_equal_normalized(&actual, file.contents) {
                            all_skills_match_bundled = false;
                        }
                    }
                }
            }
        } else {
            all_skills_match_bundled = false;
        }
    }

    let skills_installed = installed_skills.len() == SKILL_NAMES.len();
    let skills_up_to_date = skills_installed && all_skills_match_bundled;
    (installed_skills, skills_installed, skills_up_to_date)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::antigravity::{
        inspect_antigravity_setup_with_source, run_one_click_setup_with_source,
        AutomationScheduleConfig,
    };
    use tempfile::tempdir;

    const SAMPLE_EMBEDDED: &[EmbeddedSkillFile] = &[
        EmbeddedSkillFile {
            relative_path: "seerfar-ozon-product-selection/SKILL.md",
            contents: b"# daily embedded v2.1\n",
        },
        EmbeddedSkillFile {
            relative_path: "seerfar-ozon-product-selection/references/mcp-contract.md",
            contents: b"# contract\n",
        },
        EmbeddedSkillFile {
            relative_path: "ozon-deep-research/SKILL.md",
            contents: b"# research embedded v2.1\n",
        },
        EmbeddedSkillFile {
            relative_path: "ozon-deep-research/scripts/keyword_trend_hook.js",
            contents: b"console.log('ok');\n",
        },
    ];

    #[test]
    fn test_directory_or_embedded_falls_back_when_disk_dir_missing() {
        let dir = tempdir().unwrap();
        let missing_disk_dir = dir.path().join("src-tauri/resources/skills");
        let target_dir = dir.path().join("skills");

        let source = BundledSkillsSource::DirectoryOrEmbedded {
            dir: &missing_disk_dir,
            embedded: SAMPLE_EMBEDDED,
        };
        let res = export_skills_from_source(source, &target_dir).unwrap();
        assert_eq!(res.exported_skills.len(), 2);
        assert_eq!(res.files_copied, 4);
        assert!(target_dir
            .join("seerfar-ozon-product-selection/references/mcp-contract.md")
            .is_file());
        assert!(target_dir
            .join("ozon-deep-research/scripts/keyword_trend_hook.js")
            .is_file());

        let (installed, all_installed, up_to_date) =
            inspect_skills_against_source(&target_dir, source);
        assert_eq!(installed.len(), 2);
        assert!(all_installed);
        assert!(up_to_date);
    }

    #[test]
    fn test_embedded_or_directory_prefers_embedded_over_stale_disk_dir() {
        let dir = tempdir().unwrap();
        let stale_disk_dir = dir.path().join("stale_resources");
        fs::create_dir_all(stale_disk_dir.join("seerfar-ozon-product-selection")).unwrap();
        fs::create_dir_all(stale_disk_dir.join("ozon-deep-research")).unwrap();
        fs::write(
            stale_disk_dir.join("seerfar-ozon-product-selection/SKILL.md"),
            "# old v1.0\n",
        )
        .unwrap();
        fs::write(
            stale_disk_dir.join("ozon-deep-research/SKILL.md"),
            "# old v1.0\n",
        )
        .unwrap();

        let target_dir = dir.path().join("skills");
        let source = BundledSkillsSource::EmbeddedOrDirectory {
            embedded: SAMPLE_EMBEDDED,
            dir: &stale_disk_dir,
        };

        let res = export_skills_from_source(source, &target_dir).unwrap();
        assert_eq!(res.files_copied, 4);
        let written =
            fs::read_to_string(target_dir.join("seerfar-ozon-product-selection/SKILL.md")).unwrap();
        assert_eq!(written, "# daily embedded v2.1\n");
    }

    #[test]
    fn test_one_click_setup_succeeds_with_missing_disk_dir_via_embedded_skills() {
        let dir = tempdir().unwrap();
        let config_dir = dir.path().join("antigravity_config");
        let missing_disk_dir = dir.path().join("nonexistent/resources/skills");
        let bridge = PathBuf::from(r"C:\Program Files\OzonSelection\ozon-sel-mcp.exe");
        let source = BundledSkillsSource::EmbeddedOrDirectory {
            embedded: SAMPLE_EMBEDDED,
            dir: &missing_disk_dir,
        };

        let res = run_one_click_setup_with_source(
            &config_dir,
            &bridge,
            source,
            &AutomationScheduleConfig::default(),
        )
        .unwrap();

        assert!(res.status.all_ready);
        assert!(res.status.skills_installed);
        assert!(res.status.skills_up_to_date);
        assert_eq!(res.skills.files_copied, 4);

        // Removing a nested reference file marks skills as outdated
        fs::remove_file(
            config_dir.join("skills/seerfar-ozon-product-selection/references/mcp-contract.md"),
        )
        .unwrap();
        let after_delete = inspect_antigravity_setup_with_source(&config_dir, &bridge, source);
        assert!(after_delete.skills_installed);
        assert!(!after_delete.skills_up_to_date);
        assert!(!after_delete.all_ready);
    }
}
