use crate::state::theme::Palette;
use crate::views::explore::ExploreQueueView;
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, Disableable as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const PASS_PRESETS: [(&str, &str); 7] = [
    ("low_margin", "利润不够"),
    ("logistics", "物流不划算"),
    ("ip_risk", "侵权 / 品牌风险"),
    ("certification", "需要认证资质"),
    ("competition", "竞争太激烈"),
    ("season", "季节不对"),
    ("duplicate", "与货盘/在售重复"),
];

pub fn render_pass_reason_popover(
    show_other: bool,
    other_input: &Entity<InputState>,
    pal: &Palette,
    cx: &mut Context<ExploreQueueView>,
) -> Div {
    let note_non_empty = !other_input.read(cx).value().trim().is_empty();

    pal.sheet()
        .w(px(360.))
        .p_3p5()
        .gap_2p5()
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(div().text_xs().font_semibold().child("选择淘汰理由（按 1–7 快捷键直选）"))
                .child(
                    div()
                        .id("pass-close")
                        .test_support()
                        .p_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(pal.text_muted)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_pass_popover(cx);
                            window.focus(&this.focus_handle, cx);
                        }))
                        .child(Icon::new(IconName::X).size(px(13.))),
                ),
        )
        .child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .children(PASS_PRESETS.iter().enumerate().map(|(idx, (code, label))| {
                    let code_s = (*code).to_string();
                    let label_s = (*label).to_string();
                    h_flex()
                        .id(SharedString::from(format!("pass-reason-{code}")))
                        .gap_1p5()
                        .items_center()
                        .px_3()
                        .py_1p5()
                        .rounded_xl()
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.border_subtle)
                        .text_xs()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.submit_pass_preset(&code_s, &label_s, cx);
                        }))
                        .child(
                            div()
                                .px_1()
                                .rounded_sm()
                                .bg(pal.card_bg)
                                .text_color(pal.text_muted)
                                .child(format!("{}", idx + 1)),
                        )
                        .child(*label)
                }))
                .child(
                    div()
                        .id("pass-reason-other")
                        .test_support()
                        .px_3()
                        .py_1p5()
                        .rounded_xl()
                        .bg(if show_other {
                            pal.soft_tint(pal.accent_red, 0.14)
                        } else {
                            pal.pill_bg
                        })
                        .border_1()
                        .border_color(if show_other {
                            pal.soft_tint(pal.accent_red, 0.35)
                        } else {
                            pal.border_subtle
                        })
                        .text_xs()
                        .text_color(if show_other {
                            pal.accent_red
                        } else {
                            pal.text_primary
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_other_reason_input(window, cx);
                        }))
                        .child("其他"),
                ),
        )
        .when(show_other, |el| {
            el.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(other_input)))
                    .child(
                        Button::new("pass-other-submit")
                            .danger()
                            .label("提交")
                            .disabled(!note_non_empty)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.submit_pass_other(cx);
                            })),
                    ),
            )
        })
}
