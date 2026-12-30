use ozon_sel_core::integrations::BundledSkillsSource;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/embedded_skills.rs"));

/// Resolves the canonical bundled skills source for runtime export & health inspection.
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
    #[test]
    fn disk_and_embedded_bundles_both_replace_an_outdated_daily_skill() {
        use ozon_sel_core::integrations::{
            export_skills_from_source, inspect_skills_against_source,
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/skills");
        let disk = BundledSkillsSource::Directory(&root);
        let embedded = BundledSkillsSource::Embedded(EMBEDDED_SKILL_FILES);
        for source in [disk, embedded, skills_source(&root)] {
            let tmp = tempfile::tempdir().unwrap();
            let installed = tmp.path().join("skills");
            export_skills_from_source(source, &installed).unwrap();
            let daily = installed.join("seerfar-ozon-product-selection/SKILL.md");
            std::fs::write(&daily, "# 每日 Ozon 选品（v2.3）").unwrap();
            assert!(!inspect_skills_against_source(&installed, source).2);
            export_skills_from_source(source, &installed).unwrap();
            assert!(inspect_skills_against_source(&installed, disk).2);
            assert!(inspect_skills_against_source(&installed, embedded).2);
            let instructions = std::fs::read_to_string(&daily).unwrap();
            for field in [
                "v2.4",
                "dedup_version",
                "attempt_id",
                "batch_id",
                "remaining_by_category",
                "item_results",
            ] {
                assert!(instructions.contains(field), "{field}");
            }
            let contract = std::fs::read(
                installed.join("seerfar-ozon-product-selection/references/mcp-contract.md"),
            )
            .unwrap();
            assert_eq!(
                contract,
                std::fs::read(installed.join("ozon-deep-research/references/mcp-contract.md"))
                    .unwrap()
            );
        }
    }
}
