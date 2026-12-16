use crate::runtime::platform::open_external_url;
use crate::state::theme::{format_comma, format_rub, Palette};
use crate::views::research::report_body::{jarr, jf64, jstr};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ResearchReportView;
use serde_json::Value;

pub fn render_why_it_sells_section(data: &Value, pal: &Palette) -> Div {
    let compare_rows = jarr(data, &["why_it_sells", "compare"]);
    let title_words = jarr(data, &["why_it_sells", "title_words"]);
    let common_pts = jarr(data, &["why_it_sells", "common_points"]);
    let diffs = jarr(data, &["why_it_sells", "differences"]);
    let cb_examples = jarr(data, &["why_it_sells", "cross_border", "examples"]);
    let seg_def = jstr(data, &["segment", "definition"]);
    let seg_links = jf64(data, &["segment", "links"]).map(|v| v as i64).unwrap_or(0);
    let seg_share = jf64(data, &["segment", "share_of_keyword_sales_pct"]).unwrap_or(0.0);
    let cb_sellers = jf64(data, &["why_it_sells", "cross_border", "sellers"]).map(|v| v as i64).unwrap_or(0);
    let cb_share = jf64(data, &["why_it_sells", "cross_border", "sales_share_pct"]).unwrap_or(0.0);

    pal.card()
        .p_5()
        .gap_4()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_size(px(15.)).font_semibold().child("为什么卖得好（标杆 Top 10 vs 普通款深度拆解）"))
                .when(!seg_def.is_empty(), |el| {
                    el.child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(format!(
                        "统计口径：{seg_def}（共 {seg_links} 条细分链接，占该词前 100 总销量的 {seg_share:.0}%）"
                    )))
                }),
        )
        .when(!compare_rows.is_empty() || !title_words.is_empty(), |el| {
            el.child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .items_start()
                    .when(!compare_rows.is_empty(), |row| {
                        row.child(
                            v_flex()
                                .flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg).gap_1()
                                .child(div().text_size(px(13.)).font_semibold().mb_1().child("标杆前 10 vs 普通款核心指标对比"))
                                .child(
                                    h_flex().w_full().py_1p5().border_b_1().border_color(pal.border_subtle).text_xs().text_color(pal.text_muted)
                                        .child(div().flex_1().min_w_0().child("指标"))
                                        .child(div().w(px(90.)).flex_shrink_0().child("标杆前 10"))
                                        .child(div().w(px(90.)).flex_shrink_0().child("普通款")),
                                )
                                .children(compare_rows.iter().filter_map(|r| r.as_array()).map(|arr| {
                                    let val_s = |idx: usize| arr.get(idx).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
                                    h_flex().w_full().py_1p5().border_b_1().border_color(pal.border_subtle).text_xs()
                                        .child(div().flex_1().min_w_0().text_color(pal.text_secondary).child(val_s(0)))
                                        .child(div().w(px(90.)).flex_shrink_0().font_bold().child(val_s(1)))
                                        .child(div().w(px(90.)).flex_shrink_0().text_color(pal.text_muted).child(val_s(2)))
                                })),
                        )
                    })
                    .when(!title_words.is_empty(), |row| {
                        row.child(
                            v_flex()
                                .flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg).gap_1()
                                .child(div().text_size(px(13.)).font_semibold().mb_1().child("标题高频卖点词（标杆出现率 vs 普通款）"))
                                .child(
                                    h_flex().w_full().py_1p5().border_b_1().border_color(pal.border_subtle).text_xs().text_color(pal.text_muted)
                                        .child(div().flex_1().min_w_0().child("俄语卖点词"))
                                        .child(div().w(px(74.)).flex_shrink_0().child("标杆占比"))
                                        .child(div().w(px(74.)).flex_shrink_0().child("普通款占比")),
                                )
                                .children(title_words.iter().filter_map(|r| r.as_array()).map(|arr| {
                                    let val_s = |idx: usize| arr.get(idx).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
                                    h_flex().w_full().py_1p5().border_b_1().border_color(pal.border_subtle).text_xs()
                                        .child(div().flex_1().min_w_0().font_medium().child(val_s(0)))
                                        .child(div().w(px(74.)).flex_shrink_0().font_bold().text_color(pal.accent_emerald).child(format!("{}%", val_s(1))))
                                        .child(div().w(px(74.)).flex_shrink_0().text_color(pal.text_muted).child(format!("{}%", val_s(2))))
                                })),
                        )
                    }),
            )
        })
        .child(
            h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(
                    v_flex().flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg).gap_1p5()
                        .child(div().text_size(px(13.)).font_semibold().child("标杆共同做法"))
                        .children(common_pts.iter().map(|pt| div().text_size(px(12.5)).child(format!("• {}", pt.as_str().unwrap_or(""))))),
                )
                .child(
                    v_flex().flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg).gap_1p5()
                        .child(div().text_size(px(13.)).font_semibold().child("与普通款的核心差异"))
                        .children(diffs.iter().map(|pt| div().text_size(px(12.5)).child(format!("• {}", pt.as_str().unwrap_or(""))))),
                ),
        )
        .child(
            v_flex()
                .rounded_xl().p_3p5().bg(pal.pill_bg).gap_2()
                .child(div().text_size(px(13.)).font_semibold().child(format!(
                    "细分中的跨境同行明细（共 {cb_sellers} 家，占销量 {cb_share:.0}%）"
                )))
                .child(if cb_examples.is_empty() {
                    div().text_xs().text_color(pal.accent_amber).child("该细分前 100 中暂无跨境卖家成功先例，需警惕本土 FBO 垄断风险。").into_any_element()
                } else {
                    v_flex()
                        .child(
                            h_flex().py_1p5().border_b_1().border_color(pal.border_subtle).text_xs().text_color(pal.text_muted)
                                .child(div().flex_1().child("同行 SKU（点跳 Ozon）"))
                                .child(div().w(px(86.)).child("售价"))
                                .child(div().w(px(86.)).child("30天销量"))
                                .child(div().w(px(76.)).child("评价数")),
                        )
                        .children(cb_examples.iter().enumerate().map(|(i, ex)| {
                            let sku = jstr(ex, &["sku"]).to_string();
                            let url = format!("https://www.ozon.ru/product/{sku}/");
                            h_flex().py_1p5().border_b_1().border_color(pal.border_subtle).text_xs().items_center()
                                .child(
                                    h_flex().id(SharedString::from(format!("cb-ex-{i}"))).flex_1().gap_1().items_center().text_color(pal.accent_blue).font_medium().cursor_pointer()
                                        .on_click(move |_, _, _| { let _ = open_external_url(&url); })
                                        .child(sku)
                                        .child(Icon::new(IconName::ExternalLink).size(px(10.))),
                                )
                                .child(div().w(px(86.)).child(format_rub(jf64(ex, &["price_rub"]))))
                                .child(div().w(px(86.)).font_semibold().child(jf64(ex, &["sales_30d"]).map(|v| format_comma(v as i64)).unwrap_or_else(|| "—".into())))
                                .child(div().w(px(76.)).child(jf64(ex, &["reviews"]).map(|v| format_comma(v as i64)).unwrap_or_else(|| "—".into())))
                        }))
                        .into_any_element()
                }),
        )
}

pub fn render_pricing_stocking_risks(data: &Value, report: &ResearchReportView, pal: &Palette) -> Vec<Div> {
    let price_bands = jarr(data, &["pricing", "bands"]);
    let band_w = jf64(data, &["pricing", "band_width"]).unwrap_or(500.0) as i64;
    let pricing_advice = jstr(data, &["pricing", "advice"]);
    let first_disc = jf64(data, &["pricing", "first_order_discount_rub"]);

    let first_batch = jstr(data, &["stocking", "first_batch"]);
    let reorder_cycle = {
        let s = jstr(data, &["stocking", "reorder_cycle"]);
        if s.is_empty() { "每 2 周" } else { s }
    };
    let stop_date = jstr(data, &["stocking", "stop_date"]);
    let battery_note = jstr(data, &["stocking", "battery_note"]);
    let title_ru = jstr(data, &["listing", "title_ru"]);
    let title_zh = jstr(data, &["listing", "title_zh"]);
    let must_have = jarr(data, &["listing", "must_have_points"]);
    let main_img_pts = jarr(data, &["listing", "main_image_points"]);

    let risks = jarr(data, &["risks"]);
    let sources = jarr(data, &["sources"]);
    let as_of = {
        let s = jstr(data, &["data_as_of"]);
        if s.is_empty() { report.created_at.chars().take(10).collect::<String>() } else { s.to_string() }
    };

    let s6 = pal.card().p_5().gap_3()
        .child(div().text_size(px(15.)).font_semibold().child("定价策略与价格带销量分布"))
        .when(!price_bands.is_empty(), |el| {
            el.child(v_flex().gap_2().children(price_bands.iter().filter_map(|b| b.as_array()).map(|arr| {
                let start = arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
                let pct = arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let ratio = (pct / 100.0).clamp(0.03, 1.0) as f32;
                h_flex().gap_3().items_center().text_size(px(12.5))
                    .child(div().w(px(130.)).text_color(pal.text_secondary).child(format!("{}–{} ₽", format_comma(start), format_comma(start + band_w))))
                    .child(div().flex_1().h(px(12.)).rounded_full().bg(pal.bar_track).overflow_hidden().child(div().h_full().w(relative(ratio)).rounded_full().bg(pal.accent_blue)))
                    .child(div().w(px(48.)).font_semibold().child(format!("{pct:.0}%")))
            })))
        })
        .child(
            v_flex().rounded_xl().p_3p5().bg(pal.pill_bg).gap_1().text_size(px(13.))
                .child(format!("定价建议：{}", if pricing_advice.is_empty() { "—" } else { pricing_advice }))
                .when_some(first_disc, |el, disc| {
                    el.child(div().text_xs().text_color(pal.text_secondary).child(format!("首单立减促销空间：约 {disc:.0} ₽")))
                }),
        );

    let s7 = pal.card().p_5().gap_4()
        .child(div().text_size(px(15.)).font_semibold().child("备货计划与上架交接包（运营 / 美工直接可用）"))
        .child(
            h_flex().w_full().gap_3()
                .child(v_flex().flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg)
                    .child(div().text_size(px(11.)).text_color(pal.text_muted).child("首批备货量（国内仓）"))
                    .child(div().text_size(px(13.5)).font_semibold().mt_0p5().child(if first_batch.is_empty() { "—".to_string() } else { first_batch.to_string() })))
                .child(v_flex().flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg)
                    .child(div().text_size(px(11.)).text_color(pal.text_muted).child("补货节奏"))
                    .child(div().text_size(px(13.5)).font_semibold().mt_0p5().child(reorder_cycle.to_string()))),
        )
        .when(!stop_date.is_empty(), |el| {
            el.child(
                h_flex().w_full().rounded_xl().p_3().gap_2().items_start().text_size(px(12.5))
                    .bg(pal.soft_tint(pal.accent_amber, 0.14)).border_1().border_color(pal.soft_tint(pal.accent_amber, 0.30))
                    .child(Icon::new(IconName::CalendarClock).size(px(15.)).text_color(pal.accent_amber))
                    .child(div().flex_1().min_w_0().child(format!("季节停补预警：请在 {stop_date} 前停止补货，防止过季压库。"))),
            )
        })
        .when(!battery_note.is_empty(), |el| {
            el.child(
                h_flex().w_full().rounded_xl().p_3().gap_2().items_start().text_size(px(12.5))
                    .bg(pal.soft_tint(pal.accent_blue, 0.10)).border_1().border_color(pal.soft_tint(pal.accent_blue, 0.24))
                    .child(Icon::new(IconName::BatteryCharging).size(px(15.)).text_color(pal.accent_blue))
                    .child(div().flex_1().min_w_0().child(format!("带电物流提醒：{battery_note}"))),
            )
        })
        .when(!title_ru.is_empty() || !must_have.is_empty() || !main_img_pts.is_empty(), |el| {
            let ru_copy = title_ru.to_string();
            el.child(
                v_flex().rounded_xl().p_4().bg(pal.pill_bg).gap_3()
                    .when(!title_ru.is_empty(), |el| {
                        el.child(
                            v_flex().gap_1()
                                .child(
                                    h_flex().justify_between().items_center()
                                        .child(div().text_xs().font_semibold().child("建议俄语商品标题"))
                                        .child(
                                            h_flex().id("copy-ru-title").gap_1().items_center().px_2p5().py_1().rounded_lg()
                                                .bg(pal.card_bg).text_color(pal.accent_blue).text_size(px(11.5)).font_medium().cursor_pointer()
                                                .on_click(move |_, _, cx| { cx.write_to_clipboard(ClipboardItem::new_string(ru_copy.clone())); })
                                                .child(Icon::new(IconName::Copy).size(px(11.)))
                                                .child("复制俄语标题"),
                                        ),
                                )
                                .child(div().rounded_lg().p_2p5().bg(pal.card_bg).border_1().border_color(pal.border_subtle).text_size(px(13.5)).font_medium().child(title_ru.to_string()))
                                .when(!title_zh.is_empty(), |el| el.child(div().text_xs().text_color(pal.text_muted).child(format!("中文对照：{title_zh}")))),
                        )
                    })
                    .child(
                        h_flex().w_full().gap_3p5().items_start()
                            .child(v_flex().flex_1().min_w_0().gap_1().child(div().text_xs().font_semibold().child("详情页必写卖点清单")).children(must_have.iter().map(|pt| div().text_size(px(12.5)).child(format!("• {}", pt.as_str().unwrap_or(""))))))
                            .child(v_flex().flex_1().min_w_0().gap_1().child(div().text_xs().font_semibold().child("美工主图拍摄要点")).children(main_img_pts.iter().map(|pt| div().text_size(px(12.5)).child(format!("• {}", pt.as_str().unwrap_or("")))))),
                    ),
            )
        });

    let s8 = pal.card().p_5().gap_3()
        .child(div().text_size(px(15.)).font_semibold().child("风险提示"))
        .child(
            v_flex().rounded_xl().p_3p5().gap_2().text_size(px(12.5))
                .bg(pal.soft_tint(pal.accent_amber, 0.10)).border_1().border_color(pal.soft_tint(pal.accent_amber, 0.25))
                .children(risks.iter().map(|rk| {
                    h_flex().w_full().gap_2().items_start()
                        .child(Icon::new(IconName::TriangleAlert).size(px(14.)).text_color(pal.accent_amber))
                        .child(div().flex_1().min_w_0().child(rk.as_str().unwrap_or("").to_string()))
                })),
        )
        .when(!sources.is_empty(), |el| {
            el.child(
                v_flex().gap_1p5()
                    .child(div().text_size(px(11.5)).font_semibold().text_color(pal.text_muted).child(format!("数据来源与核查日期（截至 {as_of}）")))
                    .child(h_flex().gap_2().flex_wrap().children(sources.iter().enumerate().map(|(i, s)| {
                        let lbl = format!("{} ({})", jstr(s, &["label"]), jstr(s, &["date"]));
                        let url = jstr(s, &["url"]).to_string();
                        if url.starts_with("http") {
                            h_flex().id(SharedString::from(format!("rep-src-{i}"))).gap_1().items_center().px_2p5().py_1().rounded_lg()
                                .bg(pal.pill_bg).border_1().border_color(pal.border_subtle).text_size(px(11.5)).text_color(pal.accent_blue).cursor_pointer()
                                .on_click(move |_, _, _| { let _ = open_external_url(&url); })
                                .child(lbl).child(Icon::new(IconName::ExternalLink).size(px(10.))).into_any_element()
                        } else {
                            div().px_2p5().py_1().rounded_lg().bg(pal.pill_bg).text_size(px(11.5)).text_color(pal.text_secondary).child(lbl).into_any_element()
                        }
                    }))),
            )
        });

    vec![s6, s7, s8]
}
