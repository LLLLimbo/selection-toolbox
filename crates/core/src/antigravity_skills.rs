use crate::error::{CoreError, CoreResult};
use crate::integrations::files::{read_file, FilePlan};
use crate::integrations::{SkillExportResult, SKILL_NAMES};
use chrono::Utc;
use std::collections::BTreeMap;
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
    SKILL_NAMES.iter().all(|name| {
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
        if part.is_empty() || part == "." || part == ".." || part.contains('\\') || part.contains(':') {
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

type SkillFiles = BTreeMap<PathBuf, Vec<u8>>;

fn collect_directory(root: &Path, relative: &Path, files: &mut SkillFiles) -> CoreResult<()> {
    let dir = root.join(relative);
    if dir.is_symlink() {
        return Err(CoreError::Conflict(format!(
            "技能目录不能是符号链接 {}",
            dir.display()
        )));
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let path = relative.join(entry.file_name());
        if ty.is_dir() {
            collect_directory(root, &path, files)?;
        } else if ty.is_file() {
            files.insert(path, fs::read(entry.path())?);
        }
    }
    Ok(())
}

/// Inspection and installation must agree on the complete set of managed files.
fn bundled_files(source: BundledSkillsSource<'_>) -> CoreResult<SkillFiles> {
    let mut files = BTreeMap::new();
    match resolve_source(source) {
        ResolvedSource::Directory(root) if has_all_skills_on_disk(root) => {
            for name in SKILL_NAMES {
                collect_directory(root, Path::new(name), &mut files)?;
            }
        }
        ResolvedSource::Embedded(embedded) if has_embedded_skills(embedded) => {
            for file in embedded {
                let relative = safe_join_rel_path(Path::new(""), file.relative_path)?;
                if SKILL_NAMES.iter().any(|name| relative.starts_with(name)) {
                    files.insert(relative, file.contents.to_vec());
                }
            }
        }
        _ => return Err(CoreError::NotFound("选品与深度调研技能不完整".into())),
    }
    for name in SKILL_NAMES {
        if files
            .get(&Path::new(name).join("SKILL.md"))
            .is_none_or(Vec::is_empty)
        {
            return Err(CoreError::NotFound(format!("缺少 {name}/SKILL.md")));
        }
    }
    Ok(files)
}

fn target_path(dir: &Path, relative: &Path) -> CoreResult<PathBuf> {
    let path = dir.join(relative);
    for parent in path.ancestors().take_while(|p| p.starts_with(dir)) {
        if parent.is_symlink() {
            return Err(CoreError::Conflict(format!(
                "{} 是符号链接，请手动同步技能",
                parent.display()
            )));
        }
    }
    Ok(path)
}

pub(crate) fn prepare_skills(
    plan: &mut FilePlan,
    source: BundledSkillsSource<'_>,
    target: &Path,
) -> CoreResult<SkillExportResult> {
    let mut files_copied = 0;
    let stamp = Utc::now().format("%Y%m%dT%H%M%S%fZ").to_string();
    let backup_root = target.parent().unwrap_or(target).join(".ozon-skill-backups");
    for (relative, bytes) in bundled_files(source)? {
        let path = target_path(target, &relative)?;
        let before = read_file(&path)?;
        if before
            .as_deref()
            .is_some_and(|old| contents_equal_normalized(old, &bytes))
        {
            continue;
        }
        let backup = if before.is_some() {
            Some(target_path(&backup_root, &Path::new(&stamp).join(&relative))?)
        } else {
            None
        };
        plan.add(path, before, bytes, backup);
        files_copied += 1;
    }
    Ok(SkillExportResult {
        target_dir: target.to_string_lossy().to_string(),
        exported_skills: SKILL_NAMES.iter().map(|s| s.to_string()).collect(),
        files_copied,
    })
}

/// Export only canonical files. Preserve unrelated files and back up replaced content.
pub fn export_skills_from_source(
    source: BundledSkillsSource<'_>,
    target: &Path,
) -> CoreResult<SkillExportResult> {
    let mut plan = FilePlan::default();
    let result = prepare_skills(&mut plan, source, target)?;
    plan.commit()?;
    Ok(result)
}

fn contents_equal_normalized(actual: &[u8], expected: &[u8]) -> bool {
    match (std::str::from_utf8(actual), std::str::from_utf8(expected)) {
        (Ok(a), Ok(b)) => a.replace("\r\n", "\n") == b.replace("\r\n", "\n"),
        _ => actual == expected,
    }
}

/// Returns the installed names, completeness and compatibility with the bundled files.
pub fn inspect_skills_against_source(
    skills_dir: &Path,
    source: BundledSkillsSource<'_>,
) -> (Vec<String>, bool, bool) {
    let installed: Vec<_> = SKILL_NAMES
        .iter()
        .filter(|name| skills_dir.join(name).join("SKILL.md").is_file())
        .map(|name| name.to_string())
        .collect();
    let complete = installed.len() == SKILL_NAMES.len();
    let up_to_date = complete
        && bundled_files(source).is_ok_and(|files| {
            files.into_iter().all(|(relative, expected)| {
                target_path(skills_dir, &relative)
                    .and_then(|p| read_file(&p))
                    .is_ok_and(|actual| {
                        actual.is_some_and(|bytes| contents_equal_normalized(&bytes, &expected))
                    })
            })
        });
    (installed, complete, up_to_date)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::antigravity::{
        inspect_antigravity_setup_with_source, run_one_click_setup_with_source, AutomationScheduleConfig,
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

        let (installed, all_installed, up_to_date) = inspect_skills_against_source(&target_dir, source);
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
        fs::write(stale_disk_dir.join("ozon-deep-research/SKILL.md"), "# old v1.0\n").unwrap();

        let target_dir = dir.path().join("skills");
        let source = BundledSkillsSource::EmbeddedOrDirectory {
            embedded: SAMPLE_EMBEDDED,
            dir: &stale_disk_dir,
        };

        let res = export_skills_from_source(source, &target_dir).unwrap();
        assert_eq!(res.files_copied, 4);
        let written = fs::read_to_string(target_dir.join("seerfar-ozon-product-selection/SKILL.md")).unwrap();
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
        fs::remove_file(config_dir.join("skills/seerfar-ozon-product-selection/references/mcp-contract.md"))
            .unwrap();
        let after_delete = inspect_antigravity_setup_with_source(&config_dir, &bridge, source);
        assert!(after_delete.skills_installed);
        assert!(!after_delete.skills_up_to_date);
        assert!(!after_delete.all_ready);
    }
}
