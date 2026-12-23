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

const RAW_CATEGORIES_JSON: &str = include_str!("../../../../resources/data/ozon-categories.json");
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
