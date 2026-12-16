use crate::runtime::platform::open_external_url;
use crate::state::store::AppStore;
use crate::state::theme::{format_insight_cycle_label, Palette};
use crate::views::market::insight_sections::{
    array_field, f64_field, render_directions_section, render_environment_section,
    render_top_categories_card, render_watch_and_background_row, str_field,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;
use serde_json::Value;
use std::collections::HashMap;

pub fn render_market_insight_panel(
    insight: Option<&Value>,
    run_date: Option<&str>,
    products: &[ExploreCardItem],
    extra_titles: Option<&HashMap<String, String>>,
    insight_interval_days: i64,
    store_for_jump: Option<Entity<AppStore>>,
    pal: &Palette,
) -> Div {
    let Some(ins) = insight else {
        return pal
            .card()
            .max_w(px(540.))
            .mx_auto()
            .my_8()
            .p_10()
            .items_center()
            .gap_2p5()
            .child(
                Icon::new(IconName::TrendingUp)
                    .size(px(30.))
                    .text_color(pal.text_muted),
            )
            .child(div().text_size(px(16.)).font_semibold().child("暂无市场大盘洞察"))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(pal.text_secondary)
                    .child(format!(
                        "自动选品将按设定周期（当前：{}）生成最新一期完整俄语区市场大盘（含高增跨境类目、未来 4 个月消费日历、税费与汇率预警）。",
                        format_insight_cycle_label(insight_interval_days)
                    )),
            );
    };

    let kpis = array_field(ins, "kpis");
    let growth = array_field(ins, "growth");
    let calendar = array_field(ins, "calendar");
    let top_cats = array_field(ins, "top_categories");
    let env_cards = array_field(ins, "environment");
    let directions = array_field(ins, "directions");
    let watch_signals = array_field(ins, "watch_signals");
    let platform_bg = array_field(ins, "platform_background");

    let max_growth = growth
        .iter()
        .filter_map(|g| f64_field(g, "sales_growth_pct"))
        .fold(100.0_f64, f64::max);

    let mut title_map: HashMap<String, String> = extra_titles.cloned().unwrap_or_default();
    for p in products {
        let t = p
            .title_zh
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&p.title_ru)
            .trim()
            .to_string();
        if !t.is_empty() {
            title_map.insert(p.product_key.clone(), t.clone());
            if !p.sku.is_empty() {
                title_map.insert(p.sku.clone(), t.clone());
                title_map.insert(format!("ozon:{}", p.sku), t);
            }
        }
    }

    let headline = {
        let s = str_field(ins, "headline");
        if s.is_empty() {
            "最新 Ozon 跨境市场洞察"
        } else {
            s
        }
    };
    let subline = str_field(ins, "subline");

    v_flex()
        .w_full()
        .gap_5()
        // 1. Headline + KPIs
        .child(
            pal.card()
                .w_full()
                .p_6()
                .gap_5()
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_start()
                        .gap_4()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2()
                                .when_some(run_date, |el, d| {
                                    el.child(
                                        h_flex()
                                            .self_start()
                                            .gap_1p5()
                                            .items_center()
                                            .px_2p5()
                                            .py_0p5()
                                            .rounded_full()
                                            .bg(pal.soft_tint(pal.accent_blue, 0.12))
                                            .text_color(pal.accent_blue)
                                            .text_size(px(11.5))
                                            .font_medium()
                                            .child(Icon::new(IconName::TrendingUp).size(px(12.)))
                                            .child(format!("市场大盘 · {d}")),
                                    )
                                })
                                .child(
                                    div()
                                        .w_full()
                                        .text_size(px(21.))
                                        .font_bold()
                                        .child(headline.to_string()),
                                )
                                .when(!subline.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .w_full()
                                            .text_size(px(13.5))
                                            .text_color(pal.text_secondary)
                                            .child(subline.to_string()),
                                    )
                                }),
                        )
                        .when_some(store_for_jump.clone(), |el, st| {
                            el.child(
                                h_flex()
                                    .id("market-start-explore")
                                    .flex_shrink_0()
                                    .gap_1p5()
                                    .items_center()
                                    .px_4()
                                    .py_2()
                                    .rounded_xl()
                                    .bg(pal.accent_blue)
                                    .text_color(rgb(0xffffff))
                                    .text_size(px(13.))
                                    .font_semibold()
                                    .cursor_pointer()
                                    .shadow_sm()
                                    .hover({
                                        let c = pal.soft_tint(pal.accent_blue, 0.88);
                                        move |s| s.bg(c)
                                    })
                                    .on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.set_tab(crate::state::navigation::NavTab::Explore);
                                            cx.notify();
                                        });
                                    })
                                    .child("开始今日选品")
                                    .child(Icon::new(IconName::ArrowRight).size(px(14.))),
                            )
                        }),
                )
                .when(!kpis.is_empty(), |el| {
                    el.child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .items_stretch()
                            .children(kpis.iter().enumerate().map(|(idx, k)| {
                                let url = str_field(k, "source_url").to_string();
                                let date = str_field(k, "source_date").to_string();
                                let accent = if idx == 3 {
                                    pal.accent_amber
                                } else {
                                    pal.accent_blue
                                };
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .p_4()
                                    .rounded_xl()
                                    .bg(pal.pill_bg)
                                    .border_t_2()
                                    .border_color(accent)
                                    .justify_between()
                                    .gap_2p5()
                                    .child(
                                        v_flex()
                                            .w_full()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_size(px(24.))
                                                    .font_bold()
                                                    .child(str_field(k, "value").to_string()),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_size(px(12.5))
                                                    .text_color(pal.text_secondary)
                                                    .child(str_field(k, "label").to_string()),
                                            ),
                                    )
                                    .when(!url.is_empty() || !date.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .pt_2()
                                                .border_t_1()
                                                .border_color(pal.border_subtle)
                                                .child(if !url.is_empty() {
                                                    let lbl = if date.is_empty() {
                                                        "数据来源".into()
                                                    } else {
                                                        format!("数据来源 · {date}")
                                                    };
                                                    h_flex()
                                                        .id(SharedString::from(format!("kpi-src-{idx}")))
                                                        .self_start()
                                                        .gap_1()
                                                        .items_center()
                                                        .text_size(px(11.))
                                                        .text_color(pal.accent_blue)
                                                        .cursor_pointer()
                                                        .on_click(move |_, _, _| {
                                                            let _ = open_external_url(&url);
                                                        })
                                                        .child(lbl)
                                                        .child(Icon::new(IconName::ExternalLink).size(px(10.)))
                                                        .into_any_element()
                                                } else {
                                                    div()
                                                        .text_size(px(11.))
                                                        .text_color(pal.text_muted)
                                                        .child(format!("更新于 {date}"))
                                                        .into_any_element()
                                                }),
                                        )
                                    })
                            })),
                    )
                }),
        )
        // 2. High-growth categories + 4-month calendar
        .when(!growth.is_empty() || !calendar.is_empty(), |el| {
            el.child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .items_start()
                    .when(!growth.is_empty(), |row| {
                        row.child(
                            pal.card()
                                .flex_1()
                                .min_w_0()
                                .p_5()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .child(div().text_size(px(15.)).font_semibold().child("增长最快的跨境友好类目"))
                                        .child(div().text_xs().text_color(pal.text_muted).child(
                                            "近 30 天销量环比与跨境商品占比（仅列均价 500–5,000 ₽、均重 ≤ 1 kg 类目）",
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .pb_1()
                                        .border_b_1()
                                        .border_color(pal.border_subtle)
                                        .text_size(px(11.5))
                                        .font_medium()
                                        .text_color(pal.text_muted)
                                        .child(div().w(px(110.)).flex_shrink_0().child("类目"))
                                        .child(div().flex_1().min_w_0().child("销量增速"))
                                        .child(h_flex().w(px(56.)).flex_shrink_0().justify_end().child("环比"))
                                        .child(h_flex().w(px(64.)).flex_shrink_0().justify_end().child("跨境占比")),
                                )
                                .child(v_flex().w_full().gap_2p5().children(growth.iter().map(|g| {
                                    let pct = f64_field(g, "sales_growth_pct").unwrap_or(0.0);
                                    let ratio = (pct / max_growth).clamp(0.06, 1.0) as f32;
                                    let cb_str = f64_field(g, "cross_border_pct")
                                        .map(|v| format!("{v:.1}%"))
                                        .unwrap_or_else(|| "—".into());
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .items_center()
                                        .text_size(px(12.5))
                                        .child(div().w(px(110.)).flex_shrink_0().font_medium().truncate().child(str_field(g, "category_zh").to_string()))
                                        .child(
                                            div().flex_1().min_w_0().h(px(10.)).rounded_full().bg(pal.bar_track).overflow_hidden()
                                                .child(div().h_full().w(relative(ratio)).rounded_full().bg(pal.accent_emerald)),
                                        )
                                        .child(h_flex().w(px(56.)).flex_shrink_0().justify_end().font_semibold().text_color(pal.accent_emerald).child(format!("+{pct:.0}%")))
                                        .child(h_flex().w(px(64.)).flex_shrink_0().justify_end().text_color(pal.text_secondary).child(cb_str))
                                }))),
                        )
                    })
                    .when(!calendar.is_empty(), |row| {
                        row.child(
                            pal.card()
                                .w(px(370.))
                                .flex_shrink_0()
                                .p_5()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .child(
                                            h_flex().gap_1p5().items_center()
                                                .child(Icon::new(IconName::Calendar).size(px(15.)).text_color(pal.accent_blue))
                                                .child(div().text_size(px(15.)).font_semibold().child("未来 4 个月俄语区消费日历")),
                                        )
                                        .child(div().text_xs().text_color(pal.text_muted).child(
                                            "按跨境新品 3–6 周起量周期倒推，围绕以下节点备货选品",
                                        )),
                                )
                                .child(v_flex().w_full().gap_2().children(calendar.iter().enumerate().map(
                                    |(idx, c)| {
                                        v_flex()
                                            .w_full()
                                            .px_3p5()
                                            .py_2p5()
                                            .rounded_xl()
                                            .bg(pal.pill_bg)
                                            .border_l_2()
                                            .border_color(if idx == 0 {
                                                pal.accent_amber
                                            } else {
                                                pal.accent_blue
                                            })
                                            .gap_1()
                                            .text_size(px(12.5))
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .justify_between()
                                                    .items_start()
                                                    .gap_2()
                                                    .child(div().flex_1().min_w_0().font_semibold().child(str_field(c, "event").to_string()))
                                                    .child(div().flex_shrink_0().text_size(px(11.)).text_color(pal.text_muted).child(str_field(c, "date").to_string())),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_xs()
                                                    .text_color(pal.text_secondary)
                                                    .child(str_field(c, "implication").to_string()),
                                            )
                                    },
                                ))),
                        )
                    }),
            )
        })
        // 3. Top 5 Competition Table
        .when(!top_cats.is_empty(), |el| {
            el.child(render_top_categories_card(top_cats, pal))
        })
        // 4. External Environment Cards
        .when(!env_cards.is_empty(), |el| {
            el.child(render_environment_section(env_cards, pal))
        })
        // 5. Practical Directions
        .when(!directions.is_empty(), |el| {
            el.child(render_directions_section(
                directions,
                &title_map,
                store_for_jump,
                pal,
            ))
        })
        // 6. Watch Signals + Platform Background
        .when(!watch_signals.is_empty() || !platform_bg.is_empty(), |el| {
            el.child(render_watch_and_background_row(
                watch_signals,
                platform_bg,
                pal,
            ))
        })
}
