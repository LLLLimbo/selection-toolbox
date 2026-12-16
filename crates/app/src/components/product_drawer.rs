use crate::components::product_image::{render_product_thumb, resolve_product_image};
use crate::runtime::platform::open_external_url;
use crate::state::theme::{animate_drawer_in, format_cny, format_int, format_pct, format_rub, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;
use std::rc::Rc;

pub fn tier_label(tier: &str) -> &str {
    match tier {
        "main" => "主推",
        "early" => "提前布局",
        "secondary" => "次推",
        "watch" => "观察",
        other => other,
    }
}

pub fn decision_label(decision: &str) -> &str {
    match decision {
        "candidate" => "已入候选",
        "watch" => "观察中",
        "research" => "已深度调研",
        "pass" => "已淘汰",
        other => other,
    }
}

pub type DrawerCloseFn = Rc<dyn Fn(&mut Window, &mut App)>;
pub type DrawerQuickActionFn = Rc<dyn Fn(String, &'static str, &mut Window, &mut App)>;
pub type DrawerJumpReportFn = Rc<dyn Fn(String, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct DrawerCallbacks {
    pub on_close: DrawerCloseFn,
    pub on_quick_action: Option<DrawerQuickActionFn>,
    pub on_jump_report: Option<DrawerJumpReportFn>,
}

pub fn render_product_drawer(
    item: &ExploreCardItem,
    pal: &Palette,
    cb: DrawerCallbacks,
    cx: &mut App,
) -> AnyElement {
    let img_path = resolve_product_image(
        item.cached_images.first().map(String::as_str),
        item.image_urls.first().map(String::as_str),
        cx,
    );
    let ozon_url = item
        .ozon_url
        .clone()
        .unwrap_or_else(|| format!("https://www.ozon.ru/product/{}/", item.sku));
    let title = item
        .title_zh
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&item.title_ru)
        .to_string();

    let on_close_bg = cb.on_close.clone();
    let on_close_btn = cb.on_close.clone();
    let pk = item.product_key.clone();

    deferred(
        div()
            .id("product-drawer-overlay")
            .absolute()
            .inset_0()
            .bg(hsla(222. / 360., 0.45, 0.08, 0.36))
            .flex()
            .justify_end()
            .on_click(move |_, window, cx| on_close_bg(window, cx))
            .child(animate_drawer_in(
                div()
                    .flex()
                    .flex_col()
                    .h_full()
                    .w(px(500.))
                    .bg(pal.sheet_bg)
                    .border_l_1()
                    .border_color(pal.border_glass)
                    .shadow(pal.glass_shadows())
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // Header
                    .child(
                        h_flex()
                            .px_5()
                            .py_4()
                            .justify_between()
                            .items_start()
                            .gap_3()
                            .border_b_1()
                            .border_color(pal.border_subtle)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_full()
                                                    .bg(pal.soft_tint(pal.accent_blue, 0.14))
                                                    .text_color(pal.accent_blue)
                                                    .text_xs()
                                                    .font_semibold()
                                                    .child(format!(
                                                        "{} · {:.2} 分",
                                                        tier_label(&item.tier),
                                                        item.total_score
                                                    )),
                                            )
                                            .when_some(item.current_decision.as_deref(), |el, d| {
                                                el.child(
                                                    div()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(pal.pill_bg)
                                                        .text_color(pal.text_secondary)
                                                        .text_xs()
                                                        .child(decision_label(d).to_string()),
                                                )
                                            })
                                            .when(item.has_research_report, |el| {
                                                if let (Some(lbl), Some(jump)) = (
                                                    item.latest_verdict_label.clone(),
                                                    cb.on_jump_report.clone(),
                                                ) {
                                                    let pk_j = pk.clone();
                                                    el.child(
                                                        div()
                                                            .id("drawer-jump-report")
                                                            .px_2()
                                                            .py_0p5()
                                                            .rounded_full()
                                                            .bg(pal.soft_tint(pal.accent_emerald, 0.14))
                                                            .text_color(pal.accent_emerald)
                                                            .text_xs()
                                                            .font_semibold()
                                                            .cursor_pointer()
                                                            .on_click(move |_, window, cx| {
                                                                jump(pk_j.clone(), window, cx);
                                                            })
                                                            .child(format!("深度调研：{lbl} ↗")),
                                                    )
                                                } else {
                                                    el
                                                }
                                            }),
                                    )
                                    .child(div().text_sm().font_semibold().child(title))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_muted)
                                            .child(item.title_ru.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .id("drawer-close-btn")
                                    .p_1p5()
                                    .rounded_full()
                                    .bg(pal.pill_bg)
                                    .text_color(pal.text_secondary)
                                    .cursor_pointer()
                                    .on_click(move |_, window, cx| on_close_btn(window, cx))
                                    .child(Icon::new(IconName::X).size(px(14.))),
                            ),
                    )
                    // Scrollable Body
                    .child(
                        div()
                            .id("drawer-scroll-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .px_5()
                            .py_4()
                            .child(
                                v_flex()
                                    .gap_4()
                                    // Summary Card
                                    .child(
                                        h_flex()
                                            .gap_3p5()
                                            .items_center()
                                            .p_3()
                                            .rounded_xl()
                                            .bg(pal.pill_bg)
                                            .child(render_product_thumb(
                                                img_path,
                                                px(80.),
                                                px(80.),
                                                ObjectFit::Cover,
                                                pal,
                                            ))
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .justify_between()
                                                            .child(mini_stat("售价", format_rub(item.price_rub), pal.text_primary, pal))
                                                            .child(mini_stat("30天销量", format_int(item.sales_30d), pal.text_primary, pal))
                                                            .child(mini_stat(
                                                                "采购上限",
                                                                format_cny(item.purchase_ceiling_cny),
                                                                if item.purchase_ceiling_cny.unwrap_or(0.0) > 0.0 {
                                                                    pal.accent_emerald
                                                                } else {
                                                                    pal.accent_red
                                                                },
                                                                pal,
                                                            )),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .justify_between()
                                                            .items_center()
                                                            .pt_1p5()
                                                            .border_t_1()
                                                            .border_color(pal.border_subtle)
                                                            .text_xs()
                                                            .text_color(pal.text_muted)
                                                            .child(format!(
                                                                "重量 {} · 评分 {}（{}评）· 上架 {}",
                                                                item.weight_g.map(|w| format!("{w:.0}g")).unwrap_or_else(|| "—".into()),
                                                                item.rating.map(|r| format!("{r:.1}")).unwrap_or_else(|| "—".into()),
                                                                item.reviews.unwrap_or(0),
                                                                item.launch_date.as_deref().unwrap_or("—"),
                                                            ))
                                                            .child(
                                                                h_flex()
                                                                    .id("drawer-open-ozon")
                                                                    .gap_1()
                                                                    .items_center()
                                                                    .text_color(pal.accent_blue)
                                                                    .cursor_pointer()
                                                                    .on_click(move |_, _, _| {
                                                                        let _ = open_external_url(&ozon_url);
                                                                    })
                                                                    .child("Ozon")
                                                                    .child(Icon::new(IconName::ExternalLink).size(px(11.))),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    // Tags
                                    .when(!item.tags.is_empty() || !item.warn_tags.is_empty(), |el| {
                                        el.child(
                                            h_flex()
                                                .gap_1p5()
                                                .flex_wrap()
                                                .children(item.tags.iter().map(|t| {
                                                    div()
                                                        .px_2p5()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(pal.soft_tint(pal.accent_blue, 0.12))
                                                        .text_color(pal.accent_blue)
                                                        .text_xs()
                                                        .child(t.clone())
                                                }))
                                                .children(item.warn_tags.iter().map(|t| {
                                                    div()
                                                        .px_2p5()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(pal.soft_tint(pal.accent_amber, 0.14))
                                                        .text_color(pal.accent_amber)
                                                        .text_xs()
                                                        .child(t.clone())
                                                })),
                                        )
                                    })
                                    // Reasons
                                    .when(!item.reasons.is_empty(), |el| {
                                        el.child(
                                            v_flex()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_semibold()
                                                        .child(format!("为什么推荐给你（全部 {} 条依据）", item.reasons.len())),
                                                )
                                                .children(item.reasons.iter().map(|r| {
                                                    h_flex()
                                                        .gap_2()
                                                        .items_start()
                                                        .px_3()
                                                        .py_2()
                                                        .rounded_lg()
                                                        .bg(pal.pill_bg)
                                                        .text_xs()
                                                        .child(
                                                            Icon::new(IconName::CircleCheck)
                                                                .size(px(13.))
                                                                .text_color(pal.accent_emerald),
                                                        )
                                                        .child(div().flex_1().min_w_0().child(r.clone()))
                                                })),
                                        )
                                    })
                                    // Core Keyword 6 metrics
                                    .when_some(item.core_keyword.as_ref(), |el, kw| {
                                        el.child(
                                            v_flex()
                                                .gap_2()
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .child(div().text_xs().font_semibold().child("核心词 6 项指标（近 30 天）"))
                                                        .child(div().text_xs().text_color(pal.text_muted).child(format!(
                                                            "{}{}",
                                                            kw.ru,
                                                            kw.zh.as_deref().map(|z| format!(" · {z}")).unwrap_or_default()
                                                        ))),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .flex_wrap()
                                                        .child(kw_box("月搜索量", format_int(kw.monthly_searches), pal.text_primary, pal))
                                                        .child(kw_box(
                                                            "搜索环比",
                                                            kw.search_growth_pct.map(|v| format!("{:+.1}%", v)).unwrap_or_else(|| "—".into()),
                                                            if kw.search_growth_pct.unwrap_or(0.0) >= 30.0 {
                                                                pal.accent_emerald
                                                            } else if kw.search_growth_pct.unwrap_or(0.0) < 0.0 {
                                                                pal.accent_red
                                                            } else {
                                                                pal.text_primary
                                                            },
                                                            pal,
                                                        ))
                                                        .child(kw_box(
                                                            "市场空间",
                                                            kw.market_space.map(|v| format!("{:.0}", v)).unwrap_or_else(|| "—".into()),
                                                            pal.text_primary,
                                                            pal,
                                                        ))
                                                        .child(kw_box("转化集中度", format_pct(kw.concentration_pct), pal.text_primary, pal))
                                                        .child(kw_box("退货/取消率", format_pct(kw.return_rate_pct), pal.text_primary, pal))
                                                        .child(kw_box("关键词均价", format_rub(kw.avg_price_rub), pal.text_primary, pal)),
                                                ),
                                        )
                                    })
                                    // Precedent SKUs
                                    .when(!item.precedents.is_empty(), |el| {
                                        el.child(
                                            v_flex()
                                                .gap_1p5()
                                                .child(div().text_xs().font_semibold().child("跨境同款先例（点击直达 Ozon）"))
                                                .child(
                                                    v_flex()
                                                        .rounded_xl()
                                                        .bg(pal.pill_bg)
                                                        .p_2p5()
                                                        .gap_1p5()
                                                        .children(item.precedents.iter().enumerate().map(|(i, pr)| {
                                                            let url = format!("https://www.ozon.ru/product/{}/", pr.sku);
                                                            h_flex()
                                                                .justify_between()
                                                                .text_xs()
                                                                .child(
                                                                    h_flex()
                                                                        .id(SharedString::from(format!("prec-{i}")))
                                                                        .gap_1()
                                                                        .items_center()
                                                                        .text_color(pal.accent_blue)
                                                                        .cursor_pointer()
                                                                        .on_click(move |_, _, _| {
                                                                            let _ = open_external_url(&url);
                                                                        })
                                                                        .child(pr.sku.clone())
                                                                        .child(Icon::new(IconName::ExternalLink).size(px(10.))),
                                                                )
                                                                .child(format!(
                                                                    "{} · 销 {} · {}",
                                                                    format_rub(pr.price_rub),
                                                                    format_int(pr.sales_30d),
                                                                    pr.growth_pct.map(|g| format!("{:+.0}%", g)).unwrap_or_else(|| "—".into())
                                                                ))
                                                        })),
                                                ),
                                        )
                                    })
                                    // Long-tail keywords
                                    .when(!item.long_tail.is_empty(), |el| {
                                        el.child(
                                            v_flex()
                                                .gap_1p5()
                                                .child(div().text_xs().font_semibold().child("高增细分长尾词"))
                                                .child(
                                                    v_flex()
                                                        .rounded_xl()
                                                        .bg(pal.pill_bg)
                                                        .p_2p5()
                                                        .gap_1p5()
                                                        .children(item.long_tail.iter().map(|lt| {
                                                            h_flex()
                                                                .justify_between()
                                                                .text_xs()
                                                                .child(format!(
                                                                    "{}{}",
                                                                    lt.ru,
                                                                    lt.zh.as_deref().map(|z| format!(" ({z})")).unwrap_or_default()
                                                                ))
                                                                .child(format!(
                                                                    "月搜 {} · {}",
                                                                    format_int(lt.monthly_searches),
                                                                    lt.growth_pct.map(|g| format!("{:+.1}%", g)).unwrap_or_else(|| "—".into())
                                                                ))
                                                        })),
                                                ),
                                        )
                                    })
                                    // 7-Dimension Scores
                                    .when_some(item.scores.as_ref(), |el, sc| {
                                        let dims = [
                                            ("需求规模", sc.demand),
                                            ("增长趋势", sc.trend),
                                            ("竞争空间", sc.comp),
                                            ("先例验证", sc.proof),
                                            ("售后风险", sc.after),
                                            ("时间窗口", sc.window),
                                            ("物流合规", sc.ship),
                                        ];
                                        el.child(
                                            v_flex()
                                                .gap_1p5()
                                                .child(div().text_xs().font_semibold().child("7 维综合评分拆解（满分 5.0）"))
                                                .child(
                                                    v_flex()
                                                        .p_3()
                                                        .rounded_xl()
                                                        .bg(pal.pill_bg)
                                                        .gap_2()
                                                        .children(dims.into_iter().map(|(label, val)| {
                                                            let pct = (val / 5.0).clamp(0.0, 1.0) as f32;
                                                            h_flex()
                                                                .gap_2p5()
                                                                .items_center()
                                                                .text_xs()
                                                                .child(div().w(px(64.)).text_color(pal.text_secondary).child(label))
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .h(px(7.))
                                                                        .rounded_full()
                                                                        .bg(pal.border_subtle)
                                                                        .overflow_hidden()
                                                                        .child(
                                                                            div()
                                                                                .h_full()
                                                                                .w(relative(pct))
                                                                                .rounded_full()
                                                                                .bg(if val <= 2.0 {
                                                                                    pal.accent_amber
                                                                                } else {
                                                                                    pal.accent_blue
                                                                                }),
                                                                        ),
                                                                )
                                                                .child(div().w(px(28.)).font_semibold().child(format!("{val:.1}")))
                                                        })),
                                                ),
                                        )
                                    })
                                    // Risks & Assumptions
                                    .when(
                                        !item.risks.is_empty()
                                            || item
                                                .est
                                                .as_ref()
                                                .and_then(|e| e.assumptions_note.as_ref())
                                                .is_some(),
                                        |el| {
                                            el.child(
                                                v_flex()
                                                    .gap_1p5()
                                                    .child(div().text_xs().font_semibold().child("风险提示与测算假设"))
                                                    .child(
                                                        v_flex()
                                                            .p_3()
                                                            .rounded_xl()
                                                            .bg(pal.soft_tint(pal.accent_amber, 0.10))
                                                            .border_1()
                                                            .border_color(pal.soft_tint(pal.accent_amber, 0.25))
                                                            .gap_1p5()
                                                            .text_xs()
                                                            .children(item.risks.iter().map(|rk| {
                                                                h_flex()
                                                                    .w_full()
                                                                    .gap_1p5()
                                                                    .items_start()
                                                                    .child(
                                                                        Icon::new(IconName::TriangleAlert)
                                                                            .size(px(13.))
                                                                            .text_color(pal.accent_amber),
                                                                    )
                                                                    .child(div().flex_1().min_w_0().child(rk.clone()))
                                                            }))
                                                            .when_some(
                                                                item.est.as_ref().and_then(|e| e.assumptions_note.clone()),
                                                                |el, note| {
                                                                    el.child(
                                                                        div()
                                                                            .pt_1p5()
                                                                            .border_t_1()
                                                                            .border_color(pal.soft_tint(pal.accent_amber, 0.22))
                                                                            .text_color(pal.text_secondary)
                                                                            .child(format!("测算口径：{note}")),
                                                                    )
                                                                },
                                                            ),
                                                    ),
                                            )
                                        },
                                    )
                                    // Feedback adjustments
                                    .when(!item.feedback_adjustments.is_empty(), |el| {
                                        el.child(
                                            v_flex()
                                                .gap_1p5()
                                                .child(div().text_xs().font_semibold().child("历史经营反馈校准"))
                                                .child(
                                                    v_flex()
                                                        .p_3()
                                                        .rounded_xl()
                                                        .bg(pal.pill_bg)
                                                        .gap_1()
                                                        .text_xs()
                                                        .children(item.feedback_adjustments.iter().map(|fa| {
                                                            div().child(format!("• {fa}"))
                                                        })),
                                                ),
                                        )
                                    }),
                            ),
                    )
                    // Quick Action Footer
                    .when_some(cb.on_quick_action, |el, qa| {
                        let (qa_r, qa_c, qa_w) = (qa.clone(), qa.clone(), qa);
                        let (pk_r, pk_c, pk_w) = (pk.clone(), pk.clone(), pk);
                        el.child(
                            h_flex().px_5().py_3().gap_2().border_t_1().border_color(pal.border_subtle)
                                .child(
                                    h_flex().id("drawer-act-research").flex_1().justify_center().items_center().gap_1p5().py_2()
                                        .rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff)).text_xs().font_semibold().cursor_pointer()
                                        .on_click(move |_, w, cx| qa_r(pk_r.clone(), "research", w, cx))
                                        .child(Icon::new(IconName::Microscope).size(px(14.))).child("发起深度调研"),
                                )
                                .child(
                                    h_flex().id("drawer-act-candidate").items_center().gap_1().px_3().py_2()
                                        .rounded_xl().bg(pal.soft_tint(pal.accent_emerald, 0.14)).text_color(pal.accent_emerald)
                                        .text_xs().font_semibold().cursor_pointer()
                                        .on_click(move |_, w, cx| qa_c(pk_c.clone(), "candidate", w, cx))
                                        .child(Icon::new(IconName::Sparkles).size(px(13.))).child("加候选"),
                                )
                                .child(
                                    h_flex().id("drawer-act-watch").items_center().gap_1().px_3().py_2()
                                        .rounded_xl().bg(pal.pill_bg).text_color(pal.text_secondary).text_xs().cursor_pointer()
                                        .on_click(move |_, w, cx| qa_w(pk_w.clone(), "watch", w, cx))
                                        .child(Icon::new(IconName::Eye).size(px(13.))).child("观察"),
                                ),
                        )
                    }),
                SharedString::from(format!("drawer-slide-{}", item.product_key)),
            )),
    )
    .into_any_element()
}

fn mini_stat(label: &str, val: String, color: Hsla, pal: &Palette) -> Div {
    v_flex().items_center()
        .child(div().text_xs().text_color(pal.text_muted).child(label.to_string()))
        .child(div().text_sm().font_bold().text_color(color).child(val))
}

fn kw_box(label: &str, val: String, color: Hsla, pal: &Palette) -> Div {
    v_flex().w(px(146.)).p_2p5().rounded_xl().bg(pal.pill_bg).gap_0p5()
        .child(div().text_xs().text_color(pal.text_muted).child(label.to_string()))
        .child(div().text_sm().font_bold().text_color(color).child(val))
}
