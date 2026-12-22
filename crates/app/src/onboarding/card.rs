use super::{widgets::Ui, Choice, Request, Step, Tutorial};
use crate::views::explore::{card_mode::kpi_box, pass_modal::PASS_PRESETS};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, Icon, StyledExt as _},
    prelude::FluentBuilder as _,
    *,
};

impl Tutorial {
    pub(super) fn product_card(&self, ui: &Ui) -> Div {
        let p = ui.pal;
        let metrics = self.step == Step::Metrics;
        let choosing = self.step == Step::Choose;
        let row = h_flex()
            .gap_2()
            .w_full()
            .items_center()
            .p_1()
            .rounded_2xl()
            .border_2()
            .border_color(transparent_black())
            .opacity(0.56);
        let highlight = |el: Div| el.bg(p.solid_bg).border_color(p.accent_blue).opacity(1.);
        let kpis = row
            .when(metrics, highlight)
            .child(kpi_box(
                "当前售价",
                "1,290 ₽".into(),
                String::new(),
                p.text_primary,
                p.text_muted,
                p,
            ))
            .child(kpi_box(
                "近 30 天销量",
                "328".into(),
                String::new(),
                p.text_primary,
                p.text_muted,
                p,
            ))
            .child(kpi_box(
                "初算采购上限",
                "¥44.4".into(),
                String::new(),
                ui.green(),
                p.text_muted,
                p,
            ));
        let actions = h_flex()
            .gap_1p5()
            .w_full()
            .p_1()
            .border_2()
            .rounded_2xl()
            .border_color(transparent_black())
            .opacity(0.56)
            .when(choosing, highlight)
            .children(
                [
                    (
                        "tour-pass",
                        "不感兴趣",
                        IconName::X,
                        Step::Reason,
                        p.soft_tint(p.accent_red, 0.12),
                        if p.is_dark {
                            rgb(0xff9b9b).into()
                        } else {
                            rgb(0xb42329).into()
                        },
                    ),
                    (
                        "tour-watch",
                        "观察",
                        IconName::Eye,
                        Step::Find(Choice::Watch),
                        p.pill_bg,
                        p.text_primary,
                    ),
                    (
                        "tour-research",
                        "深度调研",
                        IconName::Microscope,
                        Step::Find(Choice::Research),
                        rgb(0x2563cf).into(),
                        white(),
                    ),
                    (
                        "tour-candidate",
                        "加入候选",
                        IconName::Sparkles,
                        Step::Find(Choice::Candidate),
                        rgb(0x067766).into(),
                        white(),
                    ),
                ]
                .into_iter()
                .map(|(id, label, icon, next, bg, fg)| {
                    ui.control(id, label, Request::Show(next))
                        .disabled(!choosing)
                        .flex_1()
                        .px_1()
                        .h(px(40.))
                        .text_size(px(12.5))
                        .font_semibold()
                        .bg(bg)
                        .text_color(fg)
                        .hover(|el| el.bg(bg).opacity(0.84))
                        .when(choosing && next == Step::Find(Choice::Candidate), |el| {
                            el.track_focus(&self.primary)
                        })
                        .when(!choosing, |el| el.cursor_default())
                        .child(Icon::new(icon).size(px(14.)))
                        .child(label)
                }),
            );

        let (middle, bottom) = if metrics {
            (v_flex().gap_4().child(kpis).child(self.coach(ui)), actions)
        } else {
            (kpis, v_flex().gap_4().child(self.coach(ui)).child(actions))
        };
        p.focal_card()
            .flex_row()
            .w_full()
            .max_w(px(966.))
            .max_h(px(446.))
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .items_stretch()
            .child(
                ui.illustration(true)
                    .w(relative(0.34))
                    .rounded_none()
                    .rounded_l_3xl()
                    .opacity(0.79),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .p_4()
                    .gap_2()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap_1()
                            .px_1()
                            .opacity(0.78)
                            .child(div().font_bold().text_size(px(21.)).child("带盖折叠收纳箱"))
                            .child(
                                div()
                                    .text_color(p.text_secondary)
                                    .text_size(px(13.))
                                    .child("Складной короб с крышкой"),
                            ),
                    )
                    .child(middle)
                    .child(bottom),
            )
    }

    fn coach(&self, ui: &Ui) -> Div {
        let p = ui.pal;
        let text = |message: &'static str| {
            div()
                .text_color(p.text_secondary)
                .text_size(px(13.5))
                .line_height(px(22.))
                .child(message)
        };
        let panel = p
            .sheet()
            .bg(p.solid_bg)
            .relative()
            .mx_1()
            .px_4()
            .py_3()
            .gap_2();
        let back = |step| {
            ui.link("tour-back", "上一步", Request::Show(step))
                .h(px(26.))
                .px_2()
        };
        match self.step {
            Step::Metrics => panel
                .child(div().absolute().right(relative(0.14)).top(px(-14.)).text_color(ui.blue()).child(Icon::new(IconName::ChevronUp).size(px(18.))))
                .child(self.heading(ui, "1 / 3", "看懂商品卡"))
                .child(text("按目标利润估算，每件最多花 44.4 元拿货。报价 35 元在范围内，还要核对包装重量和运费。"))
                .child(h_flex().justify_end().child(ui.primary("tour-try", "试试怎么选", Request::Show(Step::Choose))
                    .track_focus(&self.primary).child(Icon::new(IconName::ArrowRight).size(px(15.))))),
            Step::Choose => panel
                .child(h_flex().items_center().justify_between()
                    .child(self.heading(ui, "2 / 3", "做一次选择")).child(back(Step::Metrics)))
                .child(text("想拿样，点「加入候选」。想先查竞争和利润，点「深度调研」。"))
                .child(div().absolute().right(relative(0.1)).bottom(px(-16.)).text_color(ui.blue()).child(Icon::new(IconName::ChevronDown).size(px(18.)))),
            Step::Reason => panel
                .child(h_flex().items_center().justify_between()
                    .child(self.heading(ui, "2 / 3", "选择不感兴趣的理由")).child(back(Step::Choose)))
                .child(h_flex().gap_2().flex_wrap().children([0, 1, 4].into_iter().map(|idx| {
                    let reason = PASS_PRESETS[idx].1;
                    ui.secondary(reason, reason, Request::Show(Step::Find(Choice::Passed(reason))))
                        .when(idx == 0, |el| el.track_focus(&self.primary))
                }))),
            Step::Find(choice) => h_flex().items_center().gap_2().justify_center().text_color(ui.green()).text_sm().font_semibold()
                .child(Icon::new(IconName::CircleCheck).size(px(16.))).child(match choice {
                    Choice::Candidate => "已选择「加入候选」",
                    Choice::Research => "已选择「深度调研」",
                    Choice::Watch => "已选择「观察」",
                    Choice::Passed(_) => "已选择「不感兴趣」",
                }),
            Step::Complete(_) => unreachable!(),
        }
    }
}
