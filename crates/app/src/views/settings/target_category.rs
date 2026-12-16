use crate::runtime::categories::{ozon_category_tree, OzonCategoryChild, OzonCategoryRoot};
use crate::state::theme::Palette;
use crate::views::settings::SettingsView;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::TargetCategoryRule;
use std::collections::{HashMap, HashSet};

pub const MAX_CATEGORIES: usize = 30;
pub const MIN_QUOTA: i64 = 1;
pub const MAX_QUOTA: i64 = 50;
pub const MAX_TOTAL_QUOTA: i64 = 100;
pub const DEFAULT_QUOTA: i64 = 5;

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
    let full_id = format!("{}/{}", root.id, child.id);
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
        id: full_id,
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
pub fn render_target_category_panel(
    enabled: bool,
    categories: &[TargetCategoryRule],
    default_rec_count: i64,
    expanded: bool,
    expanded_roots: &HashMap<String, bool>,
    search_input: &Entity<InputState>,
    limit_hint: Option<&str>,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let total_quota: i64 = categories.iter().map(|c| c.quota.max(MIN_QUOTA)).sum();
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

    let active_scope = enabled && !categories.is_empty();
    pal.card()
        .overflow_hidden()
        .child(
            h_flex()
                .id("cat-panel-expand")
                .px_5()
                .py_3p5()
                .justify_between()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cat_expanded = !this.cat_expanded;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Icon::new(IconName::Funnel).size(px(15.)).text_color(pal.accent_blue))
                        .child(div().text_size(px(13.5)).font_semibold().child("高级选品模式 · 限定 Ozon 类目")),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .px_2p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(if active_scope { pal.soft_tint(pal.accent_emerald, 0.14) } else { pal.pill_bg })
                                .text_color(if active_scope { pal.accent_emerald } else { pal.text_secondary })
                                .text_size(px(11.5))
                                .font_medium()
                                .child(if active_scope {
                                    format!("已限定 {} 个类目 · 目标共 {} 款", categories.len(), total_quota)
                                } else {
                                    format!("未开启 · 全类目自动选品（默认每日 {default_rec_count} 款）")
                                }),
                        )
                        .child(Icon::new(if expanded { IconName::ChevronDown } else { IconName::ChevronRight }).size(px(15.)).text_color(pal.text_secondary)),
                ),
        )
        .when(expanded, |el| {
            el.child(
                v_flex()
                    .px_5()
                    .pb_5()
                    .pt_4()
                    .border_t_1()
                    .border_color(pal.border_subtle)
                    .gap_4()
                    .child(
                        h_flex()
                            .id("cat-scope-toggle")
                            .justify_between()
                            .items_start()
                            .gap_3()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft.category_scope_enabled = !this.draft.category_scope_enabled;
                                cx.notify();
                            }))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap_0p5()
                                    .child(div().text_size(px(13.)).font_semibold().child("启用限定类目选品（白名单）"))
                                    .child(div().text_xs().text_color(pal.text_secondary).child(format!(
                                        "开启后仅在下方勾选的 Ozon 官方类目中选品，当日目标为各类目配额之和（上限 {MAX_TOTAL_QUOTA} 款）；候选不足时有多少选多少，不跨类凑数。关闭时保留已选清单。"
                                    ))),
                            )
                            .child(
                                div().mt_1().w(px(16.)).h(px(16.)).rounded_sm().border_1()
                                    .border_color(if enabled { pal.accent_blue } else { pal.border_subtle })
                                    .bg(if enabled { pal.accent_blue } else { gpui_kit::transparent_black() })
                                    .flex().items_center().justify_center()
                                    .when(enabled, |el| el.child(Icon::new(IconName::Check).size(px(11.)).text_color(rgb(0xffffff)))),
                            ),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(div().text_size(px(12.5)).font_semibold().text_color(pal.text_secondary).child("Ozon 官方中文类目树（点击勾选一级或二级类目）"))
                            .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(format!("共 {} 个一级类目", tree.len()))),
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
                                .child(div().font_medium().child(rule.path_zh.clone()))
                                .child(
                                    h_flex()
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
                                                    this.draft.target_categories.retain(|c| c.id != id_rm);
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
                                                    .px_2().py_0p5().rounded_md().cursor_pointer()
                                                    .bg(if root_sel { pal.accent_blue } else { pal.card_bg })
                                                    .text_color(if root_sel { rgb(0xffffff).into() } else { pal.text_secondary })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        match toggle_root_rule(&this.draft.target_categories, &root_clone) {
                                                            Ok(next) => { this.draft.target_categories = next; this.cat_limit_hint = None; }
                                                            Err(msg) => this.cat_limit_hint = Some(msg),
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(if root_sel { "✓ 已选一级" } else { "选整个一级" }),
                                            ),
                                    )
                                    .when(root_open, |el| {
                                        el.child(h_flex().pl_5().pb_1().gap_1p5().flex_wrap().children(children.into_iter().enumerate().map(|(ci, ch)| {
                                            let full_id = format!("{}/{}", root.id, ch.id);
                                            let sel = selected_ids.contains(full_id.as_str());
                                            let r_cl = root.clone();
                                            let c_cl = ch.clone();
                                            div()
                                                .id(SharedString::from(format!("ch-{ri}-{ci}")))
                                                .px_2().py_0p5().rounded_md().text_xs().cursor_pointer()
                                                .bg(if sel { pal.soft_tint(pal.accent_blue, 0.16) } else { pal.card_bg })
                                                .text_color(if sel { pal.accent_blue } else { pal.text_secondary })
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    match toggle_child_rule(&this.draft.target_categories, &r_cl, &c_cl) {
                                                        Ok(next) => { this.draft.target_categories = next; this.cat_limit_hint = None; }
                                                        Err(msg) => this.cat_limit_hint = Some(msg),
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(ch.name_zh.clone())
                                        })))
                                    })
                            }))),
                            ),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .pt_1()
                            .gap_3()
                            .flex_wrap()
                            .child(
                                div()
                                    .id("cat-save-btn")
                                    .px_4().py_2().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                                    .text_size(px(12.5)).font_semibold().cursor_pointer()
                                    .hover(|s| s.opacity(0.88))
                                    .on_click(cx.listener(|this, _, _, cx| this.save_draft_settings(cx)))
                                    .child("保存类目配置"),
                            )
                            .child(div().text_size(px(11.5)).text_color(pal.text_muted).child("保存后下次自动选品立即生效，无需重启 Antigravity。")),
                    ),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{adjust_rule_quota, toggle_child_rule, toggle_root_rule};
    use crate::runtime::categories::{OzonCategoryChild, OzonCategoryRoot};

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
