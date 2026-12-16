use crate::runtime::platform::open_external_url;
use crate::state::store::AppStore;
use crate::state::theme::{format_comma, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(super) fn f64_field(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.parse::<f64>().ok()))
    })
}

pub(super) fn array_field<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub(super) fn render_top_categories_card(top_cats: &[Value], pal: &Palette) -> Div {
    pal.card()
        .w_full()
        .p_5()
        .gap_3()
        .child(
            v_flex()
                .gap_0p5()
                .child(div().text_size(px(15.)).font_semibold().child("竞争格局对照：全站营收 Top 5 大类目"))
                .child(div().text_xs().text_color(pal.text_muted).child(
                    "服饰鞋靴体量最大但退货率高达 41%–51%、跨境占比不足 6%，新跨境卖家应聚焦轻小件中小赛道",
                )),
        )
        .child(
            v_flex()
                .w_full()
                .gap_1p5()
                .child(
                    h_flex()
                        .w_full()
                        .py_2()
                        .border_b_1()
                        .border_color(pal.border_subtle)
                        .text_size(px(12.))
                        .font_medium()
                        .text_color(pal.text_muted)
                        .child(div().flex_1().min_w_0().pr_3().child("类目"))
                        .child(h_flex().w(px(108.)).flex_shrink_0().justify_end().px_2().child("近 30 天营收"))
                        .child(h_flex().w(px(84.)).flex_shrink_0().justify_end().px_2().child("营收环比"))
                        .child(h_flex().w(px(84.)).flex_shrink_0().justify_end().px_2().child("跨境占比"))
                        .child(h_flex().w(px(88.)).flex_shrink_0().justify_end().px_2().child("出单卖家"))
                        .child(h_flex().w(px(88.)).flex_shrink_0().justify_end().pl_2().child("退货/取消率")),
                )
                .children(top_cats.iter().map(|c| {
                    let rev = f64_field(c, "revenue_rub")
                        .map(|r| format!("{:.1} 亿 ₽", r / 1e8))
                        .unwrap_or_else(|| "—".into());
                    let gp = f64_field(c, "growth_pct");
                    let ret = f64_field(c, "return_rate_pct").unwrap_or(0.0);
                    let sellers = f64_field(c, "sellers")
                        .map(|s| format_comma(s as i64))
                        .unwrap_or_else(|| "—".into());
                    h_flex()
                        .w_full()
                        .py_2()
                        .border_b_1()
                        .border_color(pal.border_subtle)
                        .text_size(px(12.5))
                        .child(div().flex_1().min_w_0().pr_3().font_medium().truncate().child(str_field(c, "category_zh").to_string()))
                        .child(h_flex().w(px(108.)).flex_shrink_0().justify_end().px_2().child(rev))
                        .child(
                            h_flex()
                                .w(px(84.))
                                .flex_shrink_0()
                                .justify_end()
                                .px_2()
                                .text_color(if gp.unwrap_or(0.0) >= 0.0 {
                                    pal.accent_emerald
                                } else {
                                    pal.accent_red
                                })
                                .child(gp.map(|g| format!("{g:+.1}%")).unwrap_or_else(|| "—".into())),
                        )
                        .child(h_flex().w(px(84.)).flex_shrink_0().justify_end().px_2().child(
                            f64_field(c, "cross_border_pct")
                                .map(|v| format!("{v:.1}%"))
                                .unwrap_or_else(|| "—".into()),
                        ))
                        .child(h_flex().w(px(88.)).flex_shrink_0().justify_end().px_2().child(sellers))
                        .child(
                            h_flex()
                                .w(px(88.))
                                .flex_shrink_0()
                                .justify_end()
                                .pl_2()
                                .font_semibold()
                                .text_color(if ret >= 30.0 {
                                    pal.accent_red
                                } else {
                                    pal.text_primary
                                })
                                .child(format!("{ret:.1}%")),
                        )
                })),
        )
}

pub(super) fn render_environment_section(env_cards: &[Value], pal: &Palette) -> Div {
    v_flex()
        .w_full()
        .gap_2p5()
        .child(div().text_size(px(15.)).font_semibold().child("外部经营环境：直接影响利润的四件事"))
        .children(env_cards.chunks(2).enumerate().map(|(row_i, chunk)| {
            h_flex()
                .w_full()
                .gap_3p5()
                .items_stretch()
                .children(chunk.iter().enumerate().map(|(col_i, ev)| {
                    let i = row_i * 2 + col_i;
                    let is_good = str_field(ev, "tone") == "good";
                    let accent = if is_good { pal.accent_emerald } else { pal.accent_amber };
                    let url = str_field(ev, "source_url").to_string();
                    let date = str_field(ev, "source_date").to_string();
                    // Keep neutral glass border on card and paint left accent stripe cleanly.
                    pal.card()
                        .flex_row()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(div().w(px(3.5)).flex_shrink_0().bg(accent))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .p_4()
                                .justify_between()
                                .gap_2()
                                .text_size(px(12.5))
                                .child(
                                    v_flex()
                                        .w_full()
                                        .gap_1p5()
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .justify_between()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    h_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .gap_1p5()
                                                        .items_center()
                                                        .text_size(px(13.5))
                                                        .font_semibold()
                                                        .child(
                                                            Icon::new(if is_good {
                                                                IconName::CircleCheck
                                                            } else {
                                                                IconName::TriangleAlert
                                                            })
                                                            .size(px(14.))
                                                            .text_color(accent),
                                                        )
                                                        .child(div().flex_1().min_w_0().child(str_field(ev, "topic").to_string())),
                                                )
                                                .when(!str_field(ev, "stage").is_empty(), |el| {
                                                    el.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .px_2()
                                                            .py_0p5()
                                                            .rounded_full()
                                                            .text_size(px(11.))
                                                            .bg(pal.soft_tint(accent, 0.14))
                                                            .text_color(accent)
                                                            .child(str_field(ev, "stage").to_string()),
                                                    )
                                                }),
                                        )
                                        .child(div().text_color(pal.text_secondary).child(str_field(ev, "fact").to_string()))
                                        .child(div().font_medium().child(format!("对利润影响：{}", str_field(ev, "impact")))),
                                )
                                .when(!url.is_empty() || !date.is_empty(), |el| {
                                    el.child(
                                        div().pt_2().border_t_1().border_color(pal.border_subtle).child(
                                            if !url.is_empty() {
                                                h_flex()
                                                    .id(SharedString::from(format!("env-src-{i}")))
                                                    .self_start()
                                                    .gap_1()
                                                    .items_center()
                                                    .text_size(px(11.))
                                                    .text_color(pal.accent_blue)
                                                    .cursor_pointer()
                                                    .on_click(move |_, _, _| {
                                                        let _ = open_external_url(&url);
                                                    })
                                                    .child(format!("查看依据（{}）", if date.is_empty() { "最新" } else { &date }))
                                                    .child(Icon::new(IconName::ExternalLink).size(px(10.)))
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(pal.text_muted)
                                                    .child(format!("日期：{date}"))
                                                    .into_any_element()
                                            },
                                        ),
                                    )
                                }),
                        )
                }))
                .when(chunk.len() == 1, |row| row.child(div().flex_1().min_w_0()))
        }))
}

pub(super) fn render_directions_section(
    directions: &[Value],
    title_map: &HashMap<String, String>,
    store_for_jump: Option<Entity<AppStore>>,
    pal: &Palette,
) -> Div {
    pal.card()
        .w_full()
        .p_5()
        .gap_3()
        .child(
            h_flex()
                .gap_1p5()
                .items_center()
                .child(Icon::new(IconName::Compass).size(px(15.)).text_color(pal.accent_blue))
                .child(div().text_size(px(15.)).font_semibold().child("本轮实战选品方向")),
        )
        .children(directions.chunks(2).enumerate().map(|(row_i, chunk)| {
            h_flex()
                .w_full()
                .gap_3()
                .items_stretch()
                .children(chunk.iter().enumerate().map(|(col_i, dir)| {
                    let di = row_i * 2 + col_i;
                    let keys = array_field(dir, "product_keys");
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .p_4()
                        .rounded_xl()
                        .bg(pal.pill_bg)
                        .gap_2()
                        .child(div().text_size(px(13.5)).font_semibold().child(str_field(dir, "theme").to_string()))
                        .child(h_flex().w_full().gap_1p5().flex_wrap().children(keys.iter().enumerate().map(|(ki, k)| {
                            let pk = k.as_str().unwrap_or("").to_string();
                            let raw_sku = pk.strip_prefix("ozon:").unwrap_or(&pk);
                            let label = title_map
                                .get(&pk)
                                .or_else(|| title_map.get(raw_sku))
                                .map(|t| {
                                    let mut s: String = t.chars().take(18).collect();
                                    if t.chars().count() > 18 {
                                        s.push('…');
                                    }
                                    s
                                })
                                .unwrap_or_else(|| pk.replacen("ozon:", "SKU ", 1));
                            let st_opt = store_for_jump.clone();
                            h_flex()
                                .id(SharedString::from(format!("dir-{di}-{ki}")))
                                .gap_1()
                                .items_center()
                                .px_2p5()
                                .py_1()
                                .rounded_lg()
                                .bg(pal.card_bg)
                                .border_1()
                                .border_color(pal.border_subtle)
                                .text_xs()
                                .text_color(pal.accent_blue)
                                .cursor_pointer()
                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                .on_click(move |_, _, cx| {
                                    if let Some(st) = &st_opt {
                                        st.update(cx, |s, cx| {
                                            s.jump_to_product(pk.clone());
                                            cx.notify();
                                        });
                                    }
                                })
                                .child(div().max_w(px(180.)).truncate().child(label))
                                .child(Icon::new(IconName::ArrowRight).size(px(11.)))
                        })))
                }))
                .when(chunk.len() == 1, |row| row.child(div().flex_1().min_w_0()))
        }))
}

pub(super) fn render_watch_and_background_row(
    watch_signals: &[Value],
    platform_bg: &[Value],
    pal: &Palette,
) -> Div {
    let bg_lines: Vec<String> = if !platform_bg.is_empty() {
        platform_bg
            .iter()
            .map(|s| format!("• {}", s.as_str().unwrap_or("")))
            .collect()
    } else {
        vec![
            "• Ozon 订单增速持续快于 GMV 增速，买家趋向高频购入高性价比轻小日用品。".into(),
            "• 跨境直发（realFBS）库存留在国内仓，资金周转灵活且可规避海外仓滞销与仓损风险。".into(),
            "• 严守 500 g 包装重量线与 1,500 ₽ 售价线，是决定跨境单件利润最关键的两大杠杆。".into(),
        ]
    };

    h_flex()
        .w_full()
        .gap_4()
        .items_stretch()
        .when(!watch_signals.is_empty(), |row| {
            row.child(
                pal.card()
                    .flex_1()
                    .min_w_0()
                    .p_5()
                    .gap_2p5()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(Icon::new(IconName::Eye).size(px(15.)).text_color(pal.accent_amber))
                            .child(div().text_size(px(14.5)).font_semibold().child("观察清单（出现以下信号立即调整）")),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .gap_2()
                            .children(watch_signals.iter().map(|s| {
                                div()
                                    .w_full()
                                    .text_size(px(12.5))
                                    .text_color(pal.text_secondary)
                                    .child(format!("• {}", s.as_str().unwrap_or("")))
                            })),
                    ),
            )
        })
        .child(
            pal.card()
                .flex_1()
                .min_w_0()
                .p_5()
                .gap_2p5()
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(Icon::new(IconName::Building2).size(px(15.)).text_color(pal.accent_blue))
                        .child(div().text_size(px(14.5)).font_semibold().child("Ozon 平台背景参考")),
                )
                .child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .children(bg_lines.into_iter().map(|l| {
                            div()
                                .w_full()
                                .text_size(px(12.5))
                                .text_color(pal.text_secondary)
                                .child(l)
                        })),
                ),
        )
}
