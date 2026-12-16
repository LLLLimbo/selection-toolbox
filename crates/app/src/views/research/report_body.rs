use crate::components::economics_calc::EconomicsCalculator;
use crate::components::product_image::resolve_product_image;
use crate::runtime::platform::open_external_url;
use crate::state::theme::{format_cny, format_rub, Palette};
use crate::views::research::report_sections::{render_pricing_stocking_risks, render_why_it_sells_section};
use crate::views::research::trend_chart::render_trend_chart;
use gpui_kit::assets::IconName;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{ResearchReportView, ResearchTaskView};
use serde_json::Value;

pub fn jstr<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    let mut cur = v;
    for k in path {
        let Some(next) = cur.get(*k) else {
            return "";
        };
        cur = next;
    }
    cur.as_str().unwrap_or("")
}

pub fn jf64(v: &Value, path: &[&str]) -> Option<f64> {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k)?;
    }
    cur.as_f64()
        .or_else(|| cur.as_str().and_then(|s| s.parse::<f64>().ok()))
}

pub fn jarr<'a>(v: &'a Value, path: &[&str]) -> &'a [Value] {
    let mut cur = v;
    for k in path {
        let Some(next) = cur.get(*k) else {
            return &[];
        };
        cur = next;
    }
    cur.as_array().map(Vec::as_slice).unwrap_or(&[])
}

pub fn verdict_color(verdict: &str, pal: &Palette) -> Hsla {
    match verdict {
        "go" => pal.accent_emerald,
        "try" => pal.accent_blue,
        "no" => pal.accent_red,
        _ => pal.accent_amber,
    }
}

pub fn extract_trend_points(report: &Value) -> Vec<(String, f64)> {
    jarr(report, &["lifecycle", "trend_24m"])
        .iter()
        .filter_map(|row| {
            let arr = row.as_array()?;
            let month = arr.first()?.as_str()?.to_string();
            let val = arr.get(1)?.as_f64().unwrap_or(0.0);
            Some((month, val))
        })
        .collect()
}

pub fn build_handoff_brief(task: &ResearchTaskView, rep: &ResearchReportView) -> String {
    let r = &rep.report;
    let title = task.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&task.title_ru);
    let advice = jstr(r, &["pricing", "advice"]);
    let price = if !advice.is_empty() {
        advice.to_string()
    } else {
        format_rub(jf64(r, &["economics", "price_rub"]))
    };
    let ceil = format_cny(jf64(r, &["economics", "purchase_ceiling_cny"]));
    let line_ceil = format_cny(jf64(r, &["economics", "line_scenario", "purchase_ceiling_cny"]));
    let first_b = jstr(r, &["stocking", "first_batch"]);
    let reorder = jstr(r, &["stocking", "reorder_cycle"]);
    let must: Vec<&str> = jarr(r, &["listing", "must_have_points"]).iter().filter_map(|v| v.as_str()).collect();
    let imgs: Vec<&str> = jarr(r, &["listing", "main_image_points"]).iter().filter_map(|v| v.as_str()).collect();

    let mut lines = vec![
        format!("【Ozon 采购 + 美工上架交接单】{title}"),
        format!("结论：{}｜{}", rep.verdict_label, rep.one_liner),
        format!("建议售价：{price}"),
        format!("采购价上限：现款 {ceil} / 卡线方案 {line_ceil}"),
        format!("首批备货：{}（补货周期：{}）", if first_b.is_empty() { "—" } else { first_b }, if reorder.is_empty() { "—" } else { reorder }),
    ];
    let stop = jstr(r, &["stocking", "stop_date"]);
    if !stop.is_empty() {
        lines.push(format!("季节停补日期：{stop}"));
    }
    let bat = jstr(r, &["stocking", "battery_note"]);
    if !bat.is_empty() {
        lines.push(format!("带电物流提醒：{bat}"));
    }
    lines.push(format!("俄语标题：{}", jstr(r, &["listing", "title_ru"])));
    lines.push(format!("中文对照：{}", jstr(r, &["listing", "title_zh"])));
    lines.push(format!("必写卖点：{}", must.join("；")));
    lines.push(format!("主图拍摄要点：{}", imgs.join("；")));
    lines.join("\n")
}

pub fn render_report_content(
    task: &ResearchTaskView,
    report: &ResearchReportView,
    show_markdown: bool,
    calculator: Option<&Entity<EconomicsCalculator>>,
    pal: &Palette,
    cx: &mut App,
) -> Div {
    if show_markdown {
        return pal.card().p_6().child(
            TextView::markdown(
                SharedString::from(format!("rep-md-{}", report.report_id)),
                report.markdown.clone(),
            )
            .selectable(true),
        );
    }

    let data = &report.report;
    let v_col = verdict_color(&report.verdict, pal);
    let title = task.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&task.title_ru).to_string();
    let ozon_url = format!("https://www.ozon.ru/product/{}/", task.sku);

    let inv_matches = {
        let a = jarr(data, &["inventory_match"]);
        if a.is_empty() { jarr(data, &["inventory", "matches"]) } else { a }
    };
    let trend_pts = extract_trend_points(data);
    let lc_evidence = jarr(data, &["lifecycle", "evidence"]);
    let fc_low = jf64(data, &["lifecycle", "forecast_3m", "low_k"]);
    let fc_high = jf64(data, &["lifecycle", "forecast_3m", "high_k"]);

    v_flex()
        .w_full()
        .gap_5()
        // ① Verdict & Core KPIs
        .child(
            pal.card()
                .w_full()
                .p_6()
                .gap_3p5()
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
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(pal.badge(v_col, format!("结论：{}", report.verdict_label)))
                                        .when(!jstr(data, &["lifecycle", "stage_label"]).is_empty(), |el| {
                                            el.child(
                                                div().px_2p5().py_1().rounded_full().bg(pal.pill_bg)
                                                    .text_color(pal.text_secondary).text_size(px(11.5)).font_medium()
                                                    .child(format!(
                                                        "{} · 把握度：{}",
                                                        jstr(data, &["lifecycle", "stage_label"]),
                                                        match jstr(data, &["lifecycle", "confidence"]) {
                                                            "high" => "高",
                                                            "low" => "低",
                                                            _ => "中",
                                                        }
                                                    )),
                                            )
                                        }),
                                )
                                .child(div().text_size(px(20.)).font_bold().child(title)),
                        )
                        .child({
                            let hover_bg = pal.pill_hover;
                            h_flex()
                                .id("res-open-ozon")
                                .gap_1().items_center().px_3().py_1p5().rounded_xl()
                                .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                .text_xs().text_color(pal.accent_blue).flex_shrink_0().cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(move |_, _, _| { let _ = open_external_url(&ozon_url); })
                                .child("打开标杆 Ozon 商品页")
                                .child(Icon::new(IconName::ExternalLink).size(px(12.)))
                        }),
                )
                .child(div().text_size(px(14.)).font_medium().child(report.one_liner.clone()))
                .child(
                    h_flex()
                        .gap_3()
                        .flex_wrap()
                        .child(rep_kpi("测算基准售价", format_rub(jf64(data, &["economics", "price_rub"])), pal.text_primary, pal))
                        .child(rep_kpi(
                            "现款采购上限",
                            format_cny(jf64(data, &["economics", "purchase_ceiling_cny"])),
                            if jf64(data, &["economics", "purchase_ceiling_cny"]).unwrap_or(0.0) > 0.0 { pal.accent_emerald } else { pal.accent_red },
                            pal,
                        ))
                        .child(rep_kpi("卡线后采购上限", format_cny(jf64(data, &["economics", "line_scenario", "purchase_ceiling_cny"])), pal.accent_emerald, pal))
                        .child(rep_kpi(
                            "按参考拿货价预估净利",
                            jf64(data, &["economics", "est_margin_pct_at_reference"]).map(|m| format!("{m:.1}%")).unwrap_or_else(|| "—".into()),
                            pal.text_primary,
                            pal,
                        )),
                ),
        )
        // ② Dianxiaomi Inventory Match
        .child(
            pal.card()
                .p_5()
                .gap_3()
                .child(
                    h_flex().gap_2().items_center()
                        .child(Icon::new(IconName::Package).size(px(16.)).text_color(pal.accent_emerald))
                        .child(div().text_size(px(15.)).font_semibold().child(format!("店小秘自有货盘匹配（共 {} 条）", inv_matches.len()))),
                )
                .child(if inv_matches.is_empty() {
                    div().px_4().py_3().rounded_xl().bg(pal.pill_bg).text_size(px(12.5)).text_color(pal.text_secondary)
                        .child("自有货盘暂无同款，需外部采购开发（已在店小秘商品库中按中文/俄语/英文多语核查）。")
                        .into_any_element()
                } else {
                    v_flex()
                        .w_full()
                        .gap_2p5()
                        .children(inv_matches.iter().map(|m| {
                            let img_url = jstr(m, &["image_url"]);
                            let img_path = if !img_url.is_empty() {
                                resolve_product_image(Some(img_url), Some(img_url), cx)
                            } else {
                                None
                            };
                            h_flex()
                                .w_full()
                                .items_start()
                                .gap_3p5()
                                .p_3p5()
                                .rounded_xl()
                                .bg(pal.soft_tint(pal.accent_emerald, 0.08))
                                .border_1()
                                .border_color(pal.soft_tint(pal.accent_emerald, 0.24))
                                .when(!img_url.is_empty(), |row| {
                                    let thumb = div()
                                        .w(px(64.))
                                        .h(px(64.))
                                        .rounded_lg()
                                        .overflow_hidden()
                                        .bg(rgb(0xffffff))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center();
                                    row.child(if let Some(p) = img_path {
                                        thumb.child(img(p).size_full().object_fit(ObjectFit::Cover))
                                    } else {
                                        thumb.child(
                                            Icon::new(IconName::Package)
                                                .size(px(22.))
                                                .text_color(pal.text_muted),
                                        )
                                    })
                                })
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .text_xs()
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .items_center()
                                                .flex_wrap()
                                                .child(div().text_size(px(13.)).font_bold().child(jstr(m, &["sku_code"]).to_string()))
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(pal.accent_emerald)
                                                        .text_color(rgb(0xffffff))
                                                        .text_size(px(11.))
                                                        .font_semibold()
                                                        .child(jstr(m, &["suggestion"]).to_string()),
                                                )
                                                .child(div().text_size(px(11.5)).text_color(pal.text_secondary).child(format!(
                                                    "可用库存 {} · 参考价 {} · 重量 {} g",
                                                    jf64(m, &["available_stock"]).map(|v| format!("{v:.0}")).unwrap_or_else(|| "0".into()),
                                                    format_cny(jf64(m, &["reference_price_cny"])),
                                                    jf64(m, &["weight_g"]).map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into())
                                                ))),
                                        )
                                        .child(div().w_full().text_size(px(12.5)).font_medium().child(jstr(m, &["name_cn"]).to_string()))
                                        .child(div().w_full().text_xs().text_color(pal.text_secondary).child(jstr(m, &["reason"]).to_string())),
                                )
                        }))
                        .into_any_element()
                }),
        )
        // ③ 24-Month Search Trend + Lifecycle
        .child(
            pal.card()
                .p_5()
                .gap_3()
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(div().text_size(px(15.)).font_semibold().child("生命周期判断与近 24 个月需求曲线"))
                        .child(
                            h_flex().gap_2().items_center()
                                .when_some(jf64(data, &["lifecycle", "yoy_pct"]), |el, yoy| {
                                    let c = if yoy >= 0.0 { pal.accent_emerald } else { pal.accent_red };
                                    el.child(pal.badge(c, format!("完整月同比 {yoy:+.1}%")))
                                })
                                .when(fc_low.is_some() && fc_high.is_some(), |el| {
                                    el.child(div().px_2p5().py_0p5().rounded_full().bg(pal.pill_bg).text_color(pal.text_secondary).text_xs().child(format!(
                                        "未来 3 个月预估 {:.1}k–{:.1}k / 月",
                                        fc_low.unwrap_or(0.0),
                                        fc_high.unwrap_or(0.0)
                                    )))
                                }),
                        ),
                )
                .child(render_trend_chart(&trend_pts, pal))
                .when(!lc_evidence.is_empty(), |el| {
                    el.child(v_flex().gap_1p5().text_size(px(12.5)).text_color(pal.text_secondary).children(
                        lc_evidence.iter().map(|e| div().child(format!("• {}", e.as_str().unwrap_or("")))),
                    ))
                }),
        )
        // ④ Interactive Economics Calculator
        .when_some(calculator, |el, calc| el.child(calc.clone()))
        // ⑤ Why It Sells
        .child(render_why_it_sells_section(data, pal))
        // ⑥ Pricing, ⑦ Stocking & Listing, ⑧ Risks & Sources
        .children(render_pricing_stocking_risks(data, report, pal))
}

fn rep_kpi(label: &str, val: String, color: Hsla, pal: &Palette) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .p_3()
        .rounded_xl()
        .bg(pal.pill_bg)
        .gap_0p5()
        .child(div().text_size(px(11.)).text_color(pal.text_muted).child(label.to_string()))
        .child(div().text_size(px(18.)).font_bold().text_color(color).child(val))
}
