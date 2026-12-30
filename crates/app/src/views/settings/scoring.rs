use super::SettingsView;
use crate::state::selection::SCORE_LABELS as LABELS;
use crate::state::theme::Palette;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{h_flex, v_flex, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::scoring::{ScoreWeights, ScoringConfig, ScoringMode};

pub(super) struct ScoringEditor {
    inputs: [Entity<InputState>; 7],
    sliders: [Entity<SliderState>; 7],
    // Round once from the start of a gesture, not from each intermediate tick.
    editing: Option<(usize, ScoreWeights)>,
}

fn percent(input: &Entity<InputState>, cx: &App) -> Option<u8> {
    let text = input.read(cx).value();
    text.trim().parse::<u8>().ok().filter(|&v| v <= 100)
}

impl ScoringEditor {
    pub(super) fn new(
        config: ScoringConfig,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        subs: &mut Vec<Subscription>,
    ) -> Self {
        let weights = config.for_selection().weights.values();
        let inputs =
            weights.map(|v| cx.new(|cx| InputState::new(window, cx).default_value(v.to_string())));
        let sliders = weights.map(|v| {
            cx.new(|_| {
                SliderState::new()
                    .min(0.)
                    .max(100.)
                    .step(1.)
                    .default_value(f32::from(v))
            })
        });
        for i in 0..LABELS.len() {
            subs.push(cx.subscribe_in(
                &inputs[i],
                window,
                move |view, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        if let Some(value) = percent(input, cx) {
                            view.edit_weight(i, value, window, cx);
                        }
                        cx.notify();
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => view.scoring.editing = None,
                    _ => {}
                },
            ));
            subs.push(cx.subscribe_in(
                &sliders[i],
                window,
                move |view, _, event: &SliderEvent, window, cx| match event {
                    SliderEvent::Change(value) => {
                        view.edit_weight(i, value.end().round() as u8, window, cx)
                    }
                    SliderEvent::Release(_) => view.scoring.editing = None,
                },
            ));
        }
        Self {
            inputs,
            sliders,
            editing: None,
        }
    }

    pub(super) fn error(&self, cx: &App) -> Option<String> {
        self.inputs
            .iter()
            .position(|field| percent(field, cx).is_none())
            .map(|i| format!("{}权重请输入 0 至 100 的整数", LABELS[i]))
    }

    pub(super) fn sync(&mut self, config: ScoringConfig, window: &mut Window, cx: &mut App) {
        self.editing = None;
        self.set_values(config.for_selection().weights, window, cx);
    }

    fn set_values(&self, weights: ScoreWeights, window: &mut Window, cx: &mut App) {
        for (i, value) in weights.values().into_iter().enumerate() {
            // These setters don't emit change events. Preserve the caret in the field being typed.
            if percent(&self.inputs[i], cx) != Some(value) {
                self.inputs[i].update(cx, |input, cx| {
                    input.set_value(value.to_string(), window, cx)
                });
            }
            if self.sliders[i].read(cx).value().end() != f32::from(value) {
                self.sliders[i].update(cx, |slider, cx| {
                    slider.set_value(f32::from(value), window, cx)
                });
            }
        }
    }
}

impl SettingsView {
    fn edit_weight(&mut self, i: usize, value: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.scoring.mode != ScoringMode::Custom {
            return;
        }
        let start = match self.scoring.editing {
            Some((index, weights)) if i == index => weights,
            _ => self.draft.scoring.weights,
        };
        if let Some(next) = start.adjusted(i, value) {
            self.scoring.editing = Some((i, start));
            self.draft.scoring.weights = next;
            self.scoring.set_values(next, window, cx);
            cx.notify();
        }
    }

    pub(super) fn scoring_panel(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let config = self.draft.scoring;
        let custom = config.mode == ScoringMode::Custom;
        let error = self.scoring.error(cx);
        let weights = config.for_selection().weights.values();
        let defaults = ScoreWeights::default().values();
        let modes = [
            ("scoring-default", "默认", ScoringMode::Default),
            ("scoring-custom", "自定义", ScoringMode::Custom),
        ];
        let selector = h_flex()
            .gap_0p5()
            .rounded_lg()
            .p_0p5()
            .bg(pal.pill_bg)
            .children(modes.map(|(id, label, mode)| {
                let selected = mode == config.mode;
                div()
                    .id(id)
                    .test_support()
                    .aria_label(label)
                    .rounded_md()
                    .px_3()
                    .py_1p5()
                    .text_xs()
                    .font_medium()
                    .text_color(pal.text_secondary)
                    .when(selected, |el| {
                        el.bg(pal.pill_active).text_color(pal.accent_blue)
                    })
                    .when(!selected, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(pal.pill_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.draft.scoring.mode = mode;
                                this.scoring.sync(this.draft.scoring, window, cx);
                                cx.notify();
                            }))
                    })
                    .child(label)
            }));
        let rows = LABELS.iter().enumerate().map(|(i, &name)| {
            let delta = i16::from(weights[i]) - i16::from(defaults[i]);
            let invalid = percent(&self.scoring.inputs[i], cx).is_none();
            h_flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .w(px(62.))
                        .text_size(px(12.5))
                        .text_color(if invalid {
                            pal.accent_red
                        } else if delta != 0 {
                            pal.accent_blue
                        } else {
                            pal.text_secondary
                        })
                        .child(name),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("weight-slider-{i}")))
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .px_1()
                        .child(
                            Slider::new(&self.scoring.sliders[i])
                                .disabled(!custom)
                                .accessibility_label(format!("{name}权重"))
                                .bg(if custom {
                                    pal.accent_blue
                                } else {
                                    pal.text_muted
                                }),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("weight-input-{i}")))
                        .test_support()
                        .w(px(78.))
                        .flex_shrink_0()
                        .child(
                            Input::new(&self.scoring.inputs[i])
                                .aria_label(format!("{name}权重百分比"))
                                .disabled(!custom)
                                .suffix(div().text_xs().text_color(pal.text_muted).child("%")),
                        ),
                )
                .child(
                    div()
                        .w(px(34.))
                        .text_right()
                        .text_xs()
                        .text_color(if delta == 0 {
                            pal.text_muted
                        } else {
                            pal.accent_blue
                        })
                        .child(if delta == 0 {
                            "—".into()
                        } else {
                            format!("{delta:+}")
                        }),
                )
        });
        let total = if error.is_some() {
            "合计 —".to_string()
        } else {
            format!("合计 {}%", weights.iter().sum::<u8>())
        };
        pal.card()
            .p_5()
            .gap_3()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div()
                            .font_semibold()
                            .text_size(px(15.))
                            .child("七维评分权重"),
                    )
                    .child(selector),
            )
            .child(div().text_xs().text_color(pal.text_muted).child(if custom {
                "调整一项，其他六项按比例联动。右侧显示与默认值相差的百分点。"
            } else {
                "选品时可根据反馈自动校准。切换至自定义可固定各项权重。"
            }))
            .child(v_flex().gap_2().children(rows))
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .pt_3()
                    .border_t_1()
                    .border_color(pal.border_subtle)
                    .child(
                        div()
                            .id("scoring-total")
                            .test_support()
                            .text_sm()
                            .font_semibold()
                            .text_color(if error.is_some() {
                                pal.accent_red
                            } else {
                                pal.accent_emerald
                            })
                            .aria_label(total.clone())
                            .child(total),
                    )
                    .child(div().flex_1())
                    .when(custom, |el| {
                        el.child(
                            div()
                                .id("scoring-reset")
                                .test_support()
                                .cursor_pointer()
                                .text_xs()
                                .text_color(pal.accent_blue)
                                .py_2()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.draft.scoring.weights = ScoreWeights::default();
                                    this.scoring.sync(this.draft.scoring, window, cx);
                                    cx.notify();
                                }))
                                .child("恢复默认比例"),
                        )
                    })
                    .child(
                        div()
                            .id("scoring-save")
                            .test_support()
                            .px_4()
                            .py_2()
                            .rounded_xl()
                            .bg(pal.accent_blue)
                            .text_color(rgb(0xffffff))
                            .text_size(px(12.5))
                            .font_semibold()
                            .when(error.is_some(), |el| el.opacity(0.45))
                            .when(error.is_none(), |el| {
                                el.cursor_pointer().hover(|s| s.opacity(0.88)).on_click(
                                    cx.listener(|this, _, _, cx| this.save_draft_settings(cx)),
                                )
                            })
                            .child("保存设置"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if error.is_some() {
                        pal.accent_red
                    } else {
                        pal.text_muted
                    })
                    .child(error.unwrap_or_else(|| {
                        "保存后从下次选品生效，已有候选和历史评分保持不变。".into()
                    })),
            )
    }
}
