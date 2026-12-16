use crate::state::theme::{format_comma, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::EconomicsConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpeedMode {
    Eco,
    Std,
}

pub struct EconomicsCalculator {
    price_input: Entity<InputState>,
    packed_weight_input: Entity<InputState>,
    ref_cost_input: Entity<InputState>,
    ads_input: Entity<InputState>,
    return_input: Entity<InputState>,
    margin_input: Entity<InputState>,
    fx_input: Entity<InputState>,
    speed: SpeedMode,
    ref_cost_source: Option<String>,
    line_scenario: Option<(f64, f64)>,
    initial_defaults: (f64, f64, f64, f64, f64, f64, f64, f64), // p, packed_w, ref_c, ret, ads, payout_fx, margin, fx
    _subs: Vec<Subscription>,
}

impl EconomicsCalculator {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: EconomicsConfig,
        price_rub: f64,
        raw_weight_g: f64,
        return_rate_pct: f64,
        ref_cost_cny: Option<f64>,
        ref_cost_source: Option<String>,
        line_scenario: Option<(f64, f64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let p = if price_rub > 0.0 { price_rub } else { 1290.0 };
        let rw = if raw_weight_g > 0.0 { raw_weight_g } else { 400.0 };
        let packed_w = (rw + (rw * 0.1).max(30.0)).round();
        let ret = if return_rate_pct > 0.0 { return_rate_pct } else { 12.0 };
        let ref_c = ref_cost_cny.unwrap_or(0.0);

        let mk = |val: String, ph: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(val))
        };

        let price_input = mk(format!("{p:.0}"), "1290", window, cx);
        let packed_weight_input = mk(format!("{packed_w:.0}"), "420", window, cx);
        let ref_cost_input = mk(
            if ref_c > 0.0 { format!("{ref_c:.1}") } else { "0".into() },
            "0",
            window,
            cx,
        );
        let ads_input = mk(format!("{:.1}", config.ads_pct), "8", window, cx);
        let return_input = mk(format!("{ret:.1}"), "12", window, cx);
        let margin_input = mk(format!("{:.1}", config.target_margin_pct), "15", window, cx);
        let fx_input = mk(format!("{:.2}", config.fx_rub_per_cny), "12.44", window, cx);

        let mut subs = Vec::new();
        for inp in [
            &price_input,
            &packed_weight_input,
            &ref_cost_input,
            &ads_input,
            &return_input,
            &margin_input,
            &fx_input,
        ] {
            subs.push(cx.subscribe(inp, |_, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }));
        }

        Self {
            price_input,
            packed_weight_input,
            ref_cost_input,
            ads_input,
            return_input,
            margin_input,
            fx_input,
            speed: SpeedMode::Eco,
            ref_cost_source,
            line_scenario,
            initial_defaults: (
                p,
                packed_w,
                ref_c,
                ret,
                config.ads_pct,
                config.payout_fx_pct,
                config.target_margin_pct,
                config.fx_rub_per_cny,
            ),
            _subs: subs,
        }
    }

    fn set_inputs(&mut self, p: f64, pw: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.price_input.update(cx, |s, cx| s.set_value(format!("{p:.0}"), window, cx));
        self.packed_weight_input.update(cx, |s, cx| s.set_value(format!("{pw:.0}"), window, cx));
        cx.notify();
    }

    fn reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, pw, rc, ret, ads, _, margin, fx) = self.initial_defaults;
        self.price_input.update(cx, |s, cx| s.set_value(format!("{p:.0}"), window, cx));
        self.packed_weight_input.update(cx, |s, cx| s.set_value(format!("{pw:.0}"), window, cx));
        self.ref_cost_input.update(cx, |s, cx| {
            s.set_value(if rc > 0.0 { format!("{rc:.1}") } else { "0".into() }, window, cx);
        });
        self.ads_input.update(cx, |s, cx| s.set_value(format!("{ads:.1}"), window, cx));
        self.return_input.update(cx, |s, cx| s.set_value(format!("{ret:.1}"), window, cx));
        self.margin_input.update(cx, |s, cx| s.set_value(format!("{margin:.1}"), window, cx));
        self.fx_input.update(cx, |s, cx| s.set_value(format!("{fx:.2}"), window, cx));
        self.speed = SpeedMode::Eco;
        cx.notify();
    }

    fn parse_f64(inp: &Entity<InputState>, fallback: f64, cx: &App) -> f64 {
        inp.read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(fallback)
    }
}

impl Render for EconomicsCalculator {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let (def_p, def_pw, _, def_ret, def_ads, payout_fx_pct, def_margin, def_fx) = self.initial_defaults;

        let p = Self::parse_f64(&self.price_input, def_p, cx).max(1.0);
        let w = Self::parse_f64(&self.packed_weight_input, def_pw, cx).max(10.0);
        let ref_c = Self::parse_f64(&self.ref_cost_input, 0.0, cx).max(0.0);
        let ads_pct = Self::parse_f64(&self.ads_input, def_ads, cx).clamp(0.0, 50.0);
        let ret_pct = Self::parse_f64(&self.return_input, def_ret, cx).clamp(0.0, 60.0);
        let target_margin_pct = Self::parse_f64(&self.margin_input, def_margin, cx).clamp(0.0, 60.0);
        let fx = Self::parse_f64(&self.fx_input, def_fx, cx).max(1.0);

        let ret = (ret_pct / 100.0).clamp(0.0, 0.9);
        let comm_pct = if p <= 1500.0 { 12.0 } else { 15.0 };
        let (xs, bu, sm, bg) = match self.speed {
            SpeedMode::Eco => ((3.37, 0.0281), (25.83, 0.0191), (17.97, 0.0281), (40.44, 0.0191)),
            SpeedMode::Std => ((3.37, 0.0393), (25.83, 0.0281), (17.97, 0.0393), (40.44, 0.0281)),
        };

        let (group, base, per_g) = if p <= 1500.0 && w <= 500.0 {
            ("Extra Small", xs.0, xs.1)
        } else if p <= 1500.0 && w <= 2000.0 {
            ("Budget", bu.0, bu.1)
        } else if p <= 7000.0 && w <= 2000.0 {
            ("Small", sm.0, sm.1)
        } else {
            ("Big", bg.0, bg.1)
        };

        let logistics_cny = base + per_g * w;
        let logistics_rub = logistics_cny * fx;
        let platform_fee_rub = (p * 0.02).clamp(15.0, 200.0);
        let comm_rub = p * (comm_pct / 100.0);
        let ads_rub = p * (ads_pct / 100.0);
        let payout_rub = p * (payout_fx_pct / 100.0);
        let target_margin_rub = p * (target_margin_pct / 100.0);
        let return_loss_rub = ret * (logistics_rub + 0.1 * p);

        let total_cost_excl_target =
            comm_rub + ads_rub + payout_rub + logistics_rub + platform_fee_rub + return_loss_rub;
        let ceiling_cny = (p - total_cost_excl_target - target_margin_rub) / fx;
        let actual_profit_cny = if ref_c > 0.0 { Some((p - total_cost_excl_target) / fx - ref_c) } else { None };
        let actual_margin_pct = actual_profit_cny.map(|prof| ((prof * fx) / p) * 100.0);

        let mut warnings = Vec::new();
        if w > 500.0 && w <= 700.0 {
            let save = logistics_cny - (xs.0 + xs.1 * 490.0);
            warnings.push(format!(
                "当前包装重 {w:.0} g 已跨过 500 g 红线（落入 {group} 档，运费 ¥{logistics_cny:.1}），若压缩包装至 ≤500 g 可立省约 ¥{save:.1}/单！"
            ));
        }
        if p > 1500.0 && p <= 1800.0 {
            warnings.push(format!(
                "当前售价 {p:.0} ₽ 已跨过 1,500 ₽ 临界线（佣金从 12% 升至 15%，且物流从 Extra Small/Budget 跳入 {group} 档），建议试算 1,490 ₽ 卡线方案！"
            ));
        }

        let speed_lbl = if self.speed == SpeedMode::Eco { "经济型" } else { "标准型" };
        let rows = [
            (format!("平台佣金（{comm_pct:.0}%）"), comm_rub, comm_rub / fx),
            (format!("广告推广（{ads_pct:.1}%）"), ads_rub, ads_rub / fx),
            (format!("收款与换汇（{payout_fx_pct:.1}%）"), payout_rub, payout_rub / fx),
            (format!("跨境运费（{group} · {speed_lbl}）"), logistics_rub, logistics_cny),
            ("平台物流服务费（2%，15–200 ₽）".to_string(), platform_fee_rub, platform_fee_rub / fx),
            (format!("退货损耗（退货率 {ret_pct:.1}%）"), return_loss_rub, return_loss_rub / fx),
            (format!("预留目标净利（{target_margin_pct:.1}%）"), target_margin_rub, target_margin_rub / fx),
        ];

        let line_sc = self.line_scenario;
        let grp_color = if group == "Extra Small" { pal.accent_emerald } else { pal.accent_amber };

        pal.card()
            .p_5()
            .gap_3p5()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(IconName::Calculator).size(px(16.)).text_color(pal.accent_blue))
                            .child(div().text_size(px(14.5)).font_semibold().child("实时采购价上限与单件利润试算器"))
                            .child(pal.badge(grp_color, format!("当前物流档：{group}"))),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .id("calc-line-scenario")
                                    .gap_1().items_center().px_2p5().py_1().rounded_lg()
                                    .bg(pal.soft_tint(pal.accent_blue, 0.12)).text_color(pal.accent_blue)
                                    .text_size(px(11.5)).font_medium().cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let tp = line_sc.map(|(lp, _)| lp).unwrap_or(1490.0);
                                        let trw = line_sc.map(|(_, lw)| lw).unwrap_or(450.0);
                                        let tpw = (trw + (trw * 0.1).max(30.0)).round().min(500.0);
                                        this.set_inputs(tp, tpw, window, cx);
                                    }))
                                    .child(Icon::new(IconName::Sparkles).size(px(12.)))
                                    .child("一键试算卡线（≤500g / ≤1500₽）"),
                            )
                            .child(
                                h_flex()
                                    .id("calc-reset")
                                    .gap_1().items_center().px_2p5().py_1().rounded_lg()
                                    .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                    .text_size(px(11.5)).text_color(pal.text_secondary).cursor_pointer()
                                    .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                    .on_click(cx.listener(|this, _, window, cx| this.reset_all(window, cx)))
                                    .child(Icon::new(IconName::RotateCcw).size(px(11.)))
                                    .child("重置"),
                            ),
                    ),
            )
            // Primary 4 Inputs
            .child(
                h_flex()
                    .gap_2p5()
                    .flex_wrap()
                    .child(field_box("计划售价（₽）", &self.price_input, &pal))
                    .child(field_box("含包材重量（g）", &self.packed_weight_input, &pal))
                    .child(field_box("实际 1688 拿货价（¥）", &self.ref_cost_input, &pal))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(170.))
                            .gap_1()
                            .child(div().text_size(px(11.5)).text_color(pal.text_muted).child("跨境物流线路"))
                            .child(
                                h_flex()
                                    .p_0p5().rounded_lg().bg(pal.pill_bg).border_1().border_color(pal.border_subtle).gap_0p5()
                                    .child(
                                        div().id("speed-eco").flex_1().px_2().py_1().rounded_md().text_size(px(11.5)).font_medium().cursor_pointer()
                                            .bg(if self.speed == SpeedMode::Eco { pal.pill_active } else { gpui_kit::transparent_black() })
                                            .on_click(cx.listener(|this, _, _, cx| { this.speed = SpeedMode::Eco; cx.notify(); }))
                                            .child("经济型（24–29 天）"),
                                    )
                                    .child(
                                        div().id("speed-std").flex_1().px_2().py_1().rounded_md().text_size(px(11.5)).font_medium().cursor_pointer()
                                            .bg(if self.speed == SpeedMode::Std { pal.pill_active } else { gpui_kit::transparent_black() })
                                            .on_click(cx.listener(|this, _, _, cx| { this.speed = SpeedMode::Std; cx.notify(); }))
                                            .child("标准型（约 19 天）"),
                                    ),
                            ),
                    ),
            )
            // Secondary 4 Inputs
            .child(
                h_flex()
                    .gap_2p5()
                    .flex_wrap()
                    .child(field_box("广告推广 %", &self.ads_input, &pal))
                    .child(field_box("预估退货率 %", &self.return_input, &pal))
                    .child(field_box("目标净利率 %", &self.margin_input, &pal))
                    .child(field_box("汇率（₽ / ¥）", &self.fx_input, &pal)),
            )
            // Threshold Jump Alerts
            .when(!warnings.is_empty(), |el| {
                el.child(
                    v_flex()
                        .rounded_xl().p_3().gap_1p5().text_size(px(12.5))
                        .bg(pal.soft_tint(pal.accent_amber, 0.14))
                        .border_1().border_color(pal.soft_tint(pal.accent_amber, 0.35))
                        .children(warnings.into_iter().map(|msg| {
                            h_flex().w_full().gap_2().items_start()
                                .child(Icon::new(IconName::TriangleAlert).size(px(15.)).text_color(pal.accent_amber))
                                .child(div().flex_1().min_w_0().child(msg))
                        })),
                )
            })
            // Key Summary 2 KPI Boxes
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(
                        v_flex()
                            .flex_1().min_w_0().rounded_xl().p_3p5()
                            .bg(pal.soft_tint(if ceiling_cny > 0.0 { pal.accent_emerald } else { pal.accent_red }, 0.10))
                            .border_1().border_color(pal.soft_tint(if ceiling_cny > 0.0 { pal.accent_emerald } else { pal.accent_red }, 0.28))
                            .child(div().text_size(px(11.5)).text_color(pal.text_secondary).child(format!("保底 {target_margin_pct:.0}% 净利时的采购价上限")))
                            .child(div().text_size(px(24.)).font_bold().mt_0p5().text_color(if ceiling_cny > 0.0 { pal.accent_emerald } else { pal.accent_red }).child(
                                if ceiling_cny > 0.0 { format!("≤ ¥{ceiling_cny:.1}") } else { format!("无法盈利（¥{ceiling_cny:.1}）") }
                            ))
                            .child(div().text_size(px(11.)).text_color(pal.text_muted).mt_0p5().child("拿货价低于此线即可达成目标净利润")),
                    )
                    .child(
                        v_flex()
                            .flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg)
                            .child(div().text_size(px(11.5)).text_color(pal.text_secondary).child(
                                if ref_c > 0.0 { format!("按拿货价 ¥{ref_c:.1} 实算单件净利") } else { "输入上方「1688 拿货价」立即算出单件净利".into() }
                            ))
                            .child(div().text_size(px(24.)).font_bold().mt_0p5().text_color(match actual_profit_cny {
                                None => pal.text_muted,
                                Some(v) if v >= 0.0 => pal.accent_emerald,
                                Some(_) => pal.accent_red,
                            }).child(match (actual_profit_cny, actual_margin_pct) {
                                (Some(prof), Some(m)) => format!("¥{prof:.1}（{m:.1}%）"),
                                _ => "—".into(),
                            }))
                            .when_some(self.ref_cost_source.clone(), |el, src| {
                                el.child(div().text_size(px(11.)).text_color(pal.text_muted).mt_0p5().truncate().child(format!("参考来源：{src}")))
                            }),
                    ),
            )
            // 7-Line Itemized Breakdown
            .child(
                v_flex()
                    .rounded_xl().p_3p5().bg(pal.pill_bg)
                    .child(
                        h_flex().justify_between().mb_2().text_size(px(11.5)).font_semibold().text_color(pal.text_muted)
                            .child(format!("7 项费用逐行拆解（售价 {} ₽ ≈ ¥{:.1}）", format_comma(p.round() as i64), p / fx))
                            .child("卢布 / 人民币"),
                    )
                    .children(rows.into_iter().map(|(lbl, rub, cny)| {
                        h_flex()
                            .justify_between().py_1p5().border_t_1().border_color(pal.border_subtle).text_size(px(12.5))
                            .child(div().text_color(pal.text_secondary).child(format!("− {lbl}")))
                            .child(
                                h_flex().gap_1().font_medium()
                                    .child(format!("{} ₽", format_comma(rub.round() as i64)))
                                    .child(div().text_color(pal.text_muted).child(format!("(¥{cny:.1})"))),
                            )
                    })),
            )
    }
}

fn field_box(label: &str, state: &Entity<InputState>, pal: &Palette) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(130.))
        .gap_1()
        .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(label.to_string()))
        .child(Input::new(state))
}
