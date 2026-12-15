use ozon_sel_core::antigravity::BundledSkillsSource;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/embedded_skills.rs"));

/// Resolves the canonical bundled skills source for runtime export & health inspection.
///
/// - In release builds, prefer compile-time embedded skills so one-click setup works even when
///   external `resources/skills/` is absent (portable exe, moved binary, stripped folder, or
///   leftover stale files from an older installation).
/// - In debug builds, prefer the local workspace directory when present so skill edits can be
///   verified immediately, while still falling back to embedded skills if missing.
pub fn skills_source(disk_dir: &Path) -> BundledSkillsSource<'_> {
    #[cfg(debug_assertions)]
    {
        BundledSkillsSource::DirectoryOrEmbedded {
            dir: disk_dir,
            embedded: EMBEDDED_SKILL_FILES,
        }
    }
    #[cfg(not(debug_assertions))]
    {
        BundledSkillsSource::EmbeddedOrDirectory {
            embedded: EMBEDDED_SKILL_FILES,
            dir: disk_dir,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_skills_include_both_canonical_skills_and_contracts() {
        let paths: Vec<&str> = EMBEDDED_SKILL_FILES
            .iter()
            .map(|f| f.relative_path)
            .collect();
        assert!(paths.contains(&"seerfar-ozon-product-selection/SKILL.md"));
        assert!(paths.contains(&"seerfar-ozon-product-selection/references/mcp-contract.md"));
        assert!(paths.contains(&"ozon-deep-research/SKILL.md"));
        assert!(paths.contains(&"ozon-deep-research/references/mcp-contract.md"));
        assert!(EMBEDDED_SKILL_FILES.iter().all(|f| !f.contents.is_empty()));
    }
}
