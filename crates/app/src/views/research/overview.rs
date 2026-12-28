use crate::state::theme::{animate_card_in, format_cny, format_rub, Palette};
use crate::views::research::report_body::{jf64, jstr, verdict_color};
use crate::views::research::DeepResearchView;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{ExploreCardItem, ResearchReportView, ResearchTaskView};
use std::collections::HashMap;

pub fn render_research_overview(
    latest_reports: &[ResearchReportView],
    tasks: &[ResearchTaskView],
    products: &[ExploreCardItem],
    pal: &Palette,
    cx: &mut Context<DeepResearchView>,
) -> AnimationElement<Div> {
    let mut name_map: HashMap<&str, String> = HashMap::new();
    for p in products {
        let t = p.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&p.title_ru);
        name_map.insert(p.product_key.as_str(), t.to_string());
    }
    for t in tasks {
        name_map.entry(t.product_key.as_str()).or_insert_with(|| {
            t.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&t.title_ru).to_string()
        });
    }

    let verdicts = [
        ("go", "建议做"),
        ("try", "小批量试"),
        ("watch", "继续观察"),
        ("no", "不建议直发"),
    ];

    let body = v_flex()
        .w_full()
        .max_w(px(1120.))
        .mx_auto()
        .gap_5()
        .pb_8()
        .child(
            pal.card()
                .p_6()
                .gap_3()
                .child(div().text_size(px(19.)).font_bold().child(format!(
                    "深度调研多品横评总览（共 {} 个已完成）",
                    latest_reports.len()
                )))
                .child(div().text_size(px(13.)).text_color(pal.text_secondary).child(
                    "按「做 → 小批量试 → 观察 → 不建议」排列，一屏横向对比售价、现款/卡线采购上限、店小秘货盘匹配与首批建议；点击任意商品行进入完整单品报告与实时拿货试算器。",
                ))
                .child(
                    h_flex()
                        .gap_3()
                        .pt_1()
                        .children(verdicts.into_iter().map(|(v, lbl)| {
                            let cnt = latest_reports.iter().filter(|r| r.verdict == v).count();
                            let col = verdict_color(v, pal);
                            v_flex()
                                .flex_1()
                                .px_4()
                                .py_3()
                                .rounded_xl()
                                .bg(pal.soft_tint(col, 0.14))
                                .child(div().text_size(px(11.5)).text_color(col).child(lbl))
                                .child(div().text_size(px(22.)).font_bold().text_color(col).mt_0p5().child(format!("{cnt} 品")))
                        })),
                ),
        )
        .child(if latest_reports.is_empty() {
            pal.card()
                .p_10()
                .items_center()
                .gap_2p5()
                .child(Icon::new(IconName::Microscope).size(px(30.)).text_color(pal.text_muted))
                .child(div().text_size(px(13.5)).text_color(pal.text_secondary).child(
                    "尚无已完成的深度调研报告，请从「选品候选池」挑选意向商品发起深度调研。",
                ))
                .into_any_element()
        } else {
            pal.card()
                .w_full()
                .overflow_hidden()
                .child(
                    h_flex()
                        .w_full()
                        .px_3p5()
                        .py_2p5()
                        .bg(pal.pill_bg)
                        .border_b_1()
                        .border_color(pal.border_subtle)
                        .text_size(px(12.))
                        .font_medium()
                        .text_color(pal.text_muted)
                        .child(div().w(px(176.)).flex_shrink_0().pr_2p5().child("商品"))
                        .child(div().w(px(82.)).flex_shrink_0().pr_2().child("结论"))
                        .child(div().w(px(108.)).flex_shrink_0().pr_2().child("生命周期"))
                        .child(h_flex().w(px(88.)).flex_shrink_0().justify_end().pr_3().child("标杆价 / 重量"))
                        .child(h_flex().w(px(148.)).flex_shrink_0().justify_end().pr_3().child("采购上限（现款 → 卡线）"))
                        .child(div().w(px(86.)).flex_shrink_0().pr_2().child("店小秘货盘"))
                        .child(div().w(px(110.)).flex_shrink_0().pr_2p5().child("首批建议"))
                        .child(div().flex_1().min_w_0().child("最关键判断")),
                )
                .children(latest_reports.iter().enumerate().map(|(i, r)| {
                    let d = &r.report;
                    let col = verdict_color(&r.verdict, pal);
                    let name = name_map
                        .get(r.product_key.as_str())
                        .cloned()
                        .unwrap_or_else(|| {
                            let kw = jstr(d, &["segment", "keyword_zh"]);
                            if kw.is_empty() { r.product_key.clone() } else { kw.to_string() }
                        });
                    let inv_n = d.get("inventory_match").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                    let cur_ceil = jf64(d, &["economics", "purchase_ceiling_cny"]);
                    let line_ceil = jf64(d, &["economics", "line_scenario", "purchase_ceiling_cny"]);
                    let pk_click = r.product_key.clone();

                    h_flex()
                        .id(SharedString::from(format!("res-ov-{i}")))
                        .w_full()
                        .px_3p5()
                        .py_3()
                        .border_b_1()
                        .border_color(pal.border_subtle)
                        .items_center()
                        .text_size(px(12.5))
                        .cursor_pointer()
                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_product(pk_click.clone(), cx);
                        }))
                        .child(
                            v_flex().w(px(176.)).flex_shrink_0().pr_2p5().min_w_0()
                                .child(div().font_semibold().truncate().child(name))
                                .child(div().text_size(px(11.)).text_color(pal.text_muted).truncate().child(jstr(d, &["segment", "keyword_ru"]).to_string())),
                        )
                        .child(
                            h_flex()
                                .w(px(82.))
                                .flex_shrink_0()
                                .items_center()
                                .pr_2()
                                .child(pal.badge(col, r.verdict_label.clone())),
                        )
                        .child(
                            h_flex().w(px(108.)).flex_shrink_0().gap_1().items_center().pr_2()
                                .child(div().child({
                                    let s = jstr(d, &["lifecycle", "stage_label"]);
                                    if s.is_empty() { "—".to_string() } else { s.to_string() }
                                }))
                                .when_some(jf64(d, &["lifecycle", "yoy_pct"]), |el, yoy| {
                                    el.child(div().text_size(px(11.)).text_color(if yoy >= 0.0 { pal.accent_emerald } else { pal.accent_red }).child(format!("({yoy:+.0}%)")))
                                }),
                        )
                        .child(
                            v_flex().w(px(88.)).flex_shrink_0().items_end().pr_3()
                                .child(format_rub(jf64(d, &["economics", "price_rub"])))
                                .child(div().text_size(px(11.)).text_color(pal.text_muted).child(
                                    jf64(d, &["economics", "weight_g"]).map(|w| format!("{w:.0} g")).unwrap_or_else(|| "—".into())
                                )),
                        )
                        .child(
                            h_flex().w(px(148.)).flex_shrink_0().justify_end().gap_1().pr_3().font_semibold()
                                .child(div().text_color(if cur_ceil.unwrap_or(0.0) > 0.0 { pal.text_primary } else { pal.accent_red }).child(format_cny(cur_ceil)))
                                .when_some(line_ceil, |el, lc| {
                                    el.child(div().text_color(pal.accent_emerald).child(format!("→ ¥{lc:.1}")))
                                }),
                        )
                        .child(
                            h_flex()
                                .w(px(86.))
                                .flex_shrink_0()
                                .items_center()
                                .pr_2()
                                .child(if inv_n > 0 {
                                    pal.badge(pal.accent_emerald, format!("命中 {inv_n} 款")).into_any_element()
                                } else {
                                    div().text_size(px(11.5)).text_color(pal.text_muted).child("暂无同款").into_any_element()
                                }),
                        )
                        .child(div().w(px(110.)).flex_shrink_0().pr_2p5().truncate().child({
                            let fb = jstr(d, &["stocking", "first_batch"]);
                            if fb.is_empty() { "—".to_string() } else { fb.to_string() }
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .max_h(px(34.))
                                .overflow_hidden()
                                .text_xs()
                                .line_height(px(17.))
                                .text_color(pal.text_secondary)
                                .child(r.one_liner.clone()),
                        )
                }))
                .into_any_element()
        });

    animate_card_in(body, "research-overview-anim")
}
