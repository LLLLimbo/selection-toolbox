use super::{guidance, widgets::Ui, Request, Target};
use crate::state::{store::AppStore, theme::Palette};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, Icon, StyledExt as _},
    prelude::FluentBuilder as _,
    *,
};

pub fn replay(store: &Entity<AppStore>, focus: &FocusHandle, pal: &Palette) -> impl IntoElement {
    Ui { store, pal }
        .secondary("tutorial-replay", "新手教程", Request::Start)
        .track_focus(focus)
}

pub fn empty(store: &Entity<AppStore>, focus: &FocusHandle, pal: &Palette, cx: &App) -> Div {
    let ui = Ui { store, pal };
    let state = store.read(cx);
    let next = guidance(state);
    let body = if state.show_invitation() {
        let direct = match next.target {
            Some(Target::Seerfar | Target::Configure) | None => "直接配置",
            Some(target) => target.label(),
        };
        pal.focal_card()
            .flex_row()
            .items_center()
            .w_full()
            .max_w(px(814.))
            .p_5()
            .gap_6()
            .child(ui.illustration(false).w(relative(0.36)).h(px(268.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .text_color(ui.blue())
                            .font_semibold()
                            .text_sm()
                            .child(Icon::new(IconName::Sparkles).size(px(16.)))
                            .child("新手教程"),
                    )
                    .child(
                        div()
                            .text_size(px(25.))
                            .font_bold()
                            .line_height(px(35.))
                            .child("拿货价 35 元，\n这款收纳箱值得跟进吗？"),
                    )
                    .child(
                        div()
                            .max_w(px(340.))
                            .text_sm()
                            .line_height(px(22.))
                            .text_color(pal.text_secondary)
                            .child("3 步学会筛选和跟进商品。\n示例操作不会影响你的选品记录。"),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .flex_wrap()
                            .child(
                                ui.primary("tutorial-start", "开始教程", Request::Start)
                                    .track_focus(focus),
                            )
                            .when_some(next.target, |row, target| {
                                row.child(ui.secondary(
                                    "tutorial-direct",
                                    direct,
                                    Request::Navigate(target),
                                ))
                            })
                            .child(ui.link("tutorial-skip", "跳过", Request::Skip)),
                    ),
            )
    } else {
        v_flex()
            .w_full()
            .max_w(px(504.))
            .gap_3()
            .items_center()
            .text_center()
            .child(
                Icon::new(IconName::Sparkles)
                    .size(px(32.))
                    .text_color(pal.accent_blue),
            )
            .child(div().text_size(px(19.)).font_semibold().child(next.title))
            .child(
                div()
                    .text_sm()
                    .line_height(px(23.))
                    .text_color(pal.text_secondary)
                    .child(next.message),
            )
            .child(
                h_flex()
                    .mt_2()
                    .gap_2()
                    .items_center()
                    .when_some(next.target, |row, target| {
                        row.child(ui.primary(
                            "tutorial-next",
                            target.label(),
                            Request::Navigate(target),
                        ))
                    })
                    .when(state.drive.confirmation.is_none(), |row| {
                        row.child(replay(store, focus, pal))
                    }),
            )
    };
    v_flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .child(body)
}
