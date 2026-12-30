use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OzonCategoryChild {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    pub name_ru: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OzonCategoryRoot {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    pub name_ru: String,
    #[serde(default)]
    pub children: Vec<OzonCategoryChild>,
}

const RAW_CATEGORIES_JSON: &str = include_str!("../../../resources/data/ozon-categories.json");
static CATEGORY_TREE: OnceLock<Vec<OzonCategoryRoot>> = OnceLock::new();

pub fn ozon_category_tree() -> &'static [OzonCategoryRoot] {
    CATEGORY_TREE
        .get_or_init(|| {
            serde_json::from_str(RAW_CATEGORIES_JSON).unwrap_or_else(|e| {
                tracing::error!("Failed to parse embedded ozon-categories.json: {e}");
                Vec::new()
            })
        })
        .as_slice()
}

/// An exact localized category or path can be used when the caller lacks an ID.
/// A standalone child name has to identify a unique branch. An explicit root
/// is never expanded to one of its children.
pub fn category_id(raw: &str) -> Option<&'static str> {
    static INDEX: OnceLock<CategoryIndex> = OnceLock::new();
    let index = INDEX.get_or_init(CategoryIndex::new);
    let key = normalized(raw);
    let id = crate::category_scope::canonical_category_id(&key);
    index
        .ids
        .get(id)
        .copied()
        .or_else(|| index.roots.get(&key).copied())
        .or_else(|| index.names.get(&key).copied().flatten())
}

fn normalized(raw: &str) -> String {
    raw.split(['/', '>', '›', '＞', '／'])
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase()
}

#[derive(Default)]
struct CategoryIndex {
    ids: std::collections::HashSet<&'static str>,
    roots: std::collections::HashMap<String, &'static str>,
    names: std::collections::HashMap<String, Option<&'static str>>,
}

impl CategoryIndex {
    fn new() -> Self {
        let mut index = Self::default();
        for root in ozon_category_tree() {
            index.ids.insert(&root.id);
            let labels = [&root.name_zh, &root.name_en, &root.name_ru];
            for name in labels.iter().filter(|name| !name.is_empty()) {
                index.roots.insert(normalized(name), &root.id);
            }
            for child in &root.children {
                index.ids.insert(&child.id);
                for name in [&child.name_zh, &child.name_en, &child.name_ru]
                    .into_iter()
                    .filter(|n| !n.is_empty())
                {
                    index.add_name(normalized(name), &child.id);
                    for parent in labels.iter().filter(|n| !n.is_empty()) {
                        index.add_name(normalized(&format!("{parent}/{name}")), &child.id);
                    }
                }
            }
        }
        index
    }

    fn add_name(&mut self, name: String, id: &'static str) {
        self.names
            .entry(name)
            .and_modify(|existing| {
                if *existing != Some(id) {
                    *existing = None;
                }
            })
            .or_insert(Some(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ozon_categories_loads_non_empty() {
        let tree = ozon_category_tree();
        assert!(!tree.is_empty(), "category tree should not be empty");
        assert!(tree.iter().any(|r| !r.children.is_empty()));
        let mut ids = std::collections::HashSet::new();
        for root in tree {
            for child in &root.children {
                assert_eq!(child.id.split_once('/').unwrap().0, root.id);
                assert_eq!(child.id.matches('/').count(), 1);
                assert!(ids.insert(&child.id));
            }
        }
    }
}
