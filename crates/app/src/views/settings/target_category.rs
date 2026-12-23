use crate::runtime::categories::{ozon_category_tree, OzonCategoryChild, OzonCategoryRoot};
use crate::state::theme::Palette;
use crate::views::settings::SettingsView;
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::category_scope::{
    MAX_CATEGORY_QUOTA as MAX_QUOTA, MAX_TARGET_CATEGORIES as MAX_CATEGORIES,
    MAX_TOTAL_CATEGORY_QUOTA as MAX_TOTAL_QUOTA, MIN_CATEGORY_QUOTA as MIN_QUOTA,
};
use ozon_sel_core::models::{AppSettings, TargetCategoryRule};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub const DEFAULT_QUOTA: i64 = 5;

fn child_id<'a>(root: &OzonCategoryRoot, child: &'a OzonCategoryChild) -> Cow<'a, str> {
    if child.id.contains('/') {
        Cow::Borrowed(&child.id)
    } else {
        Cow::Owned(format!("{}/{}", root.id, child.id))
    }
}

// Editing a saved list is distinct from loading it or explicitly switching it off.
fn apply_category_edit(draft: &mut AppSettings, next: Vec<TargetCategoryRule>) {
    let added = next.iter().any(|rule| {
        !draft.target_categories.iter().any(|old| old.id == rule.id)
    });
    draft.category_scope_enabled = !next.is_empty() && (draft.category_scope_enabled || added);
    draft.target_categories = next;
}

impl SettingsView {
    fn edit_categories(&mut self, result: Result<Vec<TargetCategoryRule>, String>) {
        self.cat_limit_hint = match result {
            Ok(next) => {
                apply_category_edit(&mut self.draft, next);
                None
            }
            Err(msg) => Some(msg),
        };
    }
}

pub fn toggle_root_rule(
    current: &[TargetCategoryRule],
    root: &OzonCategoryRoot,
) -> Result<Vec<TargetCategoryRule>, String> {
    if current.iter().any(|c| c.id == root.id) {
        return Ok(current.iter().filter(|c| c.id != root.id).cloned().collect());
    }
    let child_prefix = format!("{}/", root.id);
    let mut next: Vec<TargetCategoryRule> = current
        .iter()
        .filter(|c| !c.id.starts_with(&child_prefix))
        .cloned()
        .collect();
    if next.len() >= MAX_CATEGORIES {
        return Err(format!("最多支持同时限定 {MAX_CATEGORIES} 个类目。"));
    }
    let base_total: i64 = next.iter().map(|c| c.quota).sum();
    let remaining = MAX_TOTAL_QUOTA - base_total;
    if remaining <= 0 {
        return Err(format!("单日合计配额已达上限 {MAX_TOTAL_QUOTA} 款，请先调低已有类目数量。"));
    }
    next.push(TargetCategoryRule {
        id: root.id.clone(),
        name_zh: root.name_zh.clone(),
        path_zh: root.name_zh.clone(),
        name_en: root.name_en.clone(),
        name_ru: root.name_ru.clone(),
        quota: DEFAULT_QUOTA.min(remaining),
    });
    Ok(next)
}

pub fn toggle_child_rule(
    current: &[TargetCategoryRule],
    root: &OzonCategoryRoot,
    child: &OzonCategoryChild,
) -> Result<Vec<TargetCategoryRule>, String> {
    let full_id = child_id(root, child);
    if current.iter().any(|c| c.id == full_id) {
        return Ok(current.iter().filter(|c| c.id != full_id).cloned().collect());
    }
    let mut next: Vec<TargetCategoryRule> = current
        .iter()
        .filter(|c| c.id != root.id)
        .cloned()
        .collect();
    if next.len() >= MAX_CATEGORIES {
        return Err(format!("最多支持同时限定 {MAX_CATEGORIES} 个类目。"));
    }
    let base_total: i64 = next.iter().map(|c| c.quota).sum();
    let remaining = MAX_TOTAL_QUOTA - base_total;
    if remaining <= 0 {
        return Err(format!("单日合计配额已达上限 {MAX_TOTAL_QUOTA} 款，请先调低已有类目数量。"));
    }
    next.push(TargetCategoryRule {
        id: full_id.into_owned(),
        name_zh: child.name_zh.clone(),
        path_zh: format!("{} / {}", root.name_zh, child.name_zh),
        name_en: child.name_en.clone(),
        name_ru: child.name_ru.clone(),
        quota: DEFAULT_QUOTA.min(remaining),
    });
    Ok(next)
}

pub fn adjust_rule_quota(
    current: &[TargetCategoryRule],
    id: &str,
    delta: i64,
) -> Vec<TargetCategoryRule> {
    let total: i64 = current.iter().map(|c| c.quota).sum();
    current
        .iter()
        .map(|c| {
            if c.id == id {
                let mut next_q = (c.quota + delta).clamp(MIN_QUOTA, MAX_QUOTA);
                if delta > 0 && total - c.quota + next_q > MAX_TOTAL_QUOTA {
                    next_q = (MAX_TOTAL_QUOTA - (total - c.quota)).max(MIN_QUOTA);
                }
                let mut cloned = c.clone();
                cloned.quota = next_q;
                cloned
            } else {
                c.clone()
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn render_target_category_body(
    enabled: bool,
    categories: &[TargetCategoryRule],
    expanded_roots: &HashMap<String, bool>,
    search_input: &Entity<InputState>,
    limit_hint: Option<&str>,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let selected_ids: HashSet<&str> = categories.iter().map(|c| c.id.as_str()).collect();
    let query = search_input.read(cx).value().trim().to_lowercase();

    let tree = ozon_category_tree();
    let filtered: Vec<(&OzonCategoryRoot, Vec<&OzonCategoryChild>)> = tree
        .iter()
        .filter_map(|root| {
            if query.is_empty() {
                return Some((root, root.children.iter().collect()));
            }
            let root_hit = root.name_zh.to_lowercase().contains(&query)
                || root.name_en.to_lowercase().contains(&query)
                || root.name_ru.to_lowercase().contains(&query);
            let child_hits: Vec<&OzonCategoryChild> = root
                .children
                .iter()
                .filter(|c| {
                    c.name_zh.to_lowercase().contains(&query)
                        || c.name_en.to_lowercase().contains(&query)
                        || c.name_ru.to_lowercase().contains(&query)
                })
                .collect();
            if root_hit {
                Some((root, root.children.iter().collect()))
            } else if !child_hits.is_empty() {
                Some((root, child_hits))
            } else {
                None
            }
        })
        .collect();

    let hint = match (enabled, categories.is_empty()) {
        (false, false) => "已保留清单。当前按全类目选品，点击上方开关或新增类目可恢复限制。",
        (true, true) => "请勾选至少一个类目。清单为空时仍按全类目选品。",
        (false, true) => "勾选类目后会自动开启限制。关闭限制会保留清单。",
        (true, false) => "仅在所选类目内按配额选品。候选不足时按实际数量推荐，不跨类补足。",
    };
    v_flex()
        .min_w_0()
        .gap_4()
        .child(
            v_flex()
                .gap_1p5()
                .child(
                    gpui_kit::base::Button::new("cat-scope-toggle")
                        .accessibility_label(if enabled { "关闭类目限制" } else { "开启类目限制" })
                        .w_full()
                        .justify_between()
                        .gap_2()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.draft.category_scope_enabled = !this.draft.category_scope_enabled;
                            cx.notify();
                        }))
                        .child(div().min_w_0().text_size(px(13.)).font_semibold().child("限定 Ozon 类目（白名单）"))
                        .child(
                            h_flex().id("cat-scope-state").test_support().flex_shrink_0().gap_1p5()
                                .rounded_lg().px_2().py_1().text_xs().font_medium()
                                .bg(if enabled { pal.soft_tint(pal.accent_blue, 0.14) } else { pal.pill_bg })
                                .text_color(if enabled { pal.accent_blue } else { pal.text_secondary })
                                .child(div().w(px(15.)).h(px(15.)).rounded_sm().border_1()
                                    .border_color(if enabled { pal.accent_blue } else { pal.text_muted })
                                    .bg(if enabled { pal.accent_blue } else { gpui_kit::transparent_black() })
                                    .flex().items_center().justify_center()
                                    .when(enabled, |el| el.child(Icon::new(IconName::Check).size(px(11.)).text_color(rgb(0xffffff)))))
                                .child(if enabled { "已开启" } else { "已关闭" }),
                        ),
                )
                .child(div().w_full().text_xs().text_color(pal.text_secondary).child(hint)),
        )
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(12.5)).font_semibold().text_color(pal.text_secondary).child("选择 Ozon 一级或二级类目"))
                .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(format!("共 {} 个一级类目 · 每日最多 {MAX_TOTAL_QUOTA} 款", tree.len()))),
        )
        .when_some(limit_hint, |el, hint| {
            el.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(pal.soft_tint(pal.accent_amber, 0.14))
                    .text_color(pal.accent_amber)
                    .text_xs()
                    .child(hint.to_string()),
            )
        })
        .when(!categories.is_empty(), |el| {
            el.child(v_flex().gap_1p5().children(categories.iter().enumerate().map(|(i, rule)| {
                let id_dec = rule.id.clone();
                let id_inc = rule.id.clone();
                let id_rm = rule.id.clone();
                h_flex()
                    .justify_between()
                    .items_center()
                    .px_3()
                    .py_1p5()
                    .rounded_lg()
                    .bg(pal.pill_bg)
                    .text_xs()
                    .child(div().flex_1().min_w_0().font_medium().child(rule.path_zh.clone()))
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1p5()
                            .items_center()
                            .child(
                                div().id(SharedString::from(format!("qdec-{i}"))).px_1p5().rounded_md().bg(pal.card_bg).cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.draft.target_categories = adjust_rule_quota(&this.draft.target_categories, &id_dec, -1);
                                        cx.notify();
                                    }))
                                    .child("-"),
                            )
                            .child(div().w(px(36.)).font_semibold().child(format!("{} 款", rule.quota)))
                            .child(
                                div().id(SharedString::from(format!("qinc-{i}"))).px_1p5().rounded_md().bg(pal.card_bg).cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.draft.target_categories = adjust_rule_quota(&this.draft.target_categories, &id_inc, 1);
                                        cx.notify();
                                    }))
                                    .child("+"),
                            )
                            .child(
                                div().id(SharedString::from(format!("qrm-{i}"))).p_1().cursor_pointer().text_color(pal.accent_red)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = this.draft.target_categories.clone();
                                        next.retain(|c| c.id != id_rm);
                                        this.edit_categories(Ok(next));
                                        cx.notify();
                                    }))
                                    .child(Icon::new(IconName::X).size(px(12.))),
                            ),
                    )
            })))
        })
        .child(Input::new(search_input))
        .child(
            div()
                .w_full()
                .h(px(240.))
                .flex_shrink_0()
                .rounded_xl()
                .bg(pal.pill_bg)
                .border_1()
                .border_color(pal.border_subtle)
                .overflow_hidden()
                .child(
                    div()
                        .id("cat-tree-scroll")
                        .size_full()
                        .overflow_y_scrollbar()
                        .p_2()
                        .child(v_flex().gap_1().children(filtered.into_iter().take(40).enumerate().map(|(ri, (root, children))| {
                    let root_sel = selected_ids.contains(root.id.as_str());
                    let root_open = !query.is_empty() || expanded_roots.get(&root.id).copied().unwrap_or(false);
                    let root_id_exp = root.id.clone();
                    let root_clone = root.clone();

                    v_flex()
                        .gap_0p5()
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .px_2()
                                .py_1()
                                .rounded_lg()
                                .text_xs()
                                .child(
                                    h_flex()
                                        .id(SharedString::from(format!("root-exp-{ri}")))
                                        .gap_1p5()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let cur = this.cat_expanded_roots.get(&root_id_exp).copied().unwrap_or(false);
                                            this.cat_expanded_roots.insert(root_id_exp.clone(), !cur);
                                            cx.notify();
                                        }))
                                        .child(if root_open { "▾" } else { "▸" })
                                        .child(div().font_semibold().child(root.name_zh.clone()))
                                        .child(div().text_color(pal.text_muted).child(format!("({})", root.children.len()))),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("root-pick-{ri}")))
                                        .test_support()
                                        .px_2().py_0p5().rounded_md().cursor_pointer()
                                        .bg(if root_sel { pal.accent_blue } else { pal.card_bg })
                                        .text_color(if root_sel { rgb(0xffffff).into() } else { pal.text_secondary })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.edit_categories(toggle_root_rule(&this.draft.target_categories, &root_clone));
                                            cx.notify();
                                        }))
                                        .child(if root_sel { "✓ 已选一级" } else { "选整个一级" }),
                                ),
                        )
                        .when(root_open, |el| {
                            el.child(h_flex().pl_5().pb_1().gap_1p5().flex_wrap().children(children.into_iter().enumerate().map(|(ci, ch)| {
                                let sel = selected_ids.contains(child_id(root, ch).as_ref());
                                let r_cl = root.clone();
                                let c_cl = ch.clone();
                                div()
                                    .id(SharedString::from(format!("ch-{ri}-{ci}")))
                                    .test_support()
                                    .px_2().py_0p5().rounded_md().text_xs().cursor_pointer()
                                    .bg(if sel { pal.soft_tint(pal.accent_blue, 0.16) } else { pal.card_bg })
                                    .text_color(if sel { pal.accent_blue } else { pal.text_secondary })
                                    .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.edit_categories(toggle_child_rule(&this.draft.target_categories, &r_cl, &c_cl));
                                        cx.notify();
                                    }))
                                    .child(ch.name_zh.clone())
                            })))
                        })
                }))),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::{adjust_rule_quota, apply_category_edit, toggle_child_rule, toggle_root_rule};
    use crate::runtime::categories::{ozon_category_tree, OzonCategoryChild, OzonCategoryRoot};
    use crate::state::selection::scope_label;
    use ozon_sel_core::models::AppSettings;

    #[::core::prelude::v1::test]
    fn choosing_a_child_and_a_root_enables_their_quotas_and_remembers_an_opt_out() {
        let tree = ozon_category_tree();
        let construction = tree.iter().find(|r| r.id == "construction-and-renovation").unwrap();
        let child = construction.children.iter().find(|c| c.name_zh == "家用照明").unwrap();
        let pets = tree.iter().find(|r| r.id == "pet-products").unwrap();
        let mut draft = AppSettings::default();
        apply_category_edit(&mut draft, toggle_child_rule(&[], construction, child).unwrap());
        assert!(draft.category_scope_enabled);
        assert_eq!(draft.target_categories[0].id, "construction-and-renovation/household-lighting");
        let both = toggle_root_rule(&draft.target_categories, pets).unwrap();
        apply_category_edit(&mut draft, both);
        assert_eq!(scope_label(&draft), "已限定 2 个类目 · 目标共 10 款");
        assert_eq!(draft.rec_count, 30);

        draft.category_scope_enabled = false;
        assert_eq!(scope_label(&draft), "全类目 30 款 · 2 个类目未启用");
        let remaining = toggle_child_rule(&draft.target_categories, construction, child).unwrap();
        apply_category_edit(&mut draft, remaining);
        assert!(!draft.category_scope_enabled);
        assert_eq!(draft.target_categories[0].id, pets.id);
        let replacement = toggle_child_rule(&draft.target_categories, pets, &pets.children[0]).unwrap();
        apply_category_edit(&mut draft, replacement);
        assert!(draft.category_scope_enabled);
        assert_eq!(draft.target_categories.len(), 1);
        apply_category_edit(&mut draft, Vec::new());
        assert!(!draft.category_scope_enabled);
        assert_eq!(scope_label(&draft), "全类目 · 每日 30 款");
    }

    #[::core::prelude::v1::test]
    fn root_and_child_selection_are_mutually_exclusive() {
        let root = OzonCategoryRoot {
            id: "home".into(),
            name_zh: "家居".into(),
            name_en: "Home".into(),
            name_ru: "Дом".into(),
            children: vec![OzonCategoryChild {
                id: "kitchen".into(),
                name_zh: "厨房".into(),
                name_en: "Kitchen".into(),
                name_ru: "Кухня".into(),
            }],
        };
        let r1 = toggle_child_rule(&[], &root, &root.children[0]).unwrap();
        assert_eq!(r1.len(), 1);
        assert_eq!(r1[0].id, "home/kitchen");

        let r2 = toggle_root_rule(&r1, &root).unwrap();
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].id, "home");

        let r3 = adjust_rule_quota(&r2, "home", 3);
        assert_eq!(r3[0].quota, 8);
    }
}
