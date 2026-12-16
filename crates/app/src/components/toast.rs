use crate::state::store::{dispatch_undo, AppStore};
use crate::state::theme::{animate_toast_in, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub fn render_toast_overlay(
    store: &Entity<AppStore>,
    pal: &Palette,
    cx: &App,
) -> Option<AnyElement> {
    let notice = store.read(cx).toast.clone()?;
    let store_undo = store.clone();
    let store_close = store.clone();

    let border_col = if notice.is_error {
        pal.soft_tint(pal.accent_red, 0.40)
    } else {
        pal.border_subtle
    };

    let pill = pal
        .sheet()
        .flex_row()
        .gap_3()
        .items_center()
        .px_4()
        .py_2p5()
        .rounded_full()
        .border_color(border_col)
        .text_size(px(12.5))
        .text_color(if notice.is_error {
            pal.accent_red
        } else {
            pal.text_primary
        })
        .child(
            Icon::new(IconName::CircleAlert)
                .size(px(14.))
                .text_color(if notice.is_error {
                    pal.accent_red
                } else {
                    pal.accent_blue
                }),
        )
        .child(notice.message.clone())
        .when(notice.allow_undo, |el| {
            el.child(
                h_flex()
                    .id("toast-undo-btn")
                    .gap_1()
                    .items_center()
                    .text_color(pal.accent_blue)
                    .font_semibold()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        dispatch_undo(store_undo.clone(), cx);
                    })
                    .child(Icon::new(IconName::RotateCcw).size(px(12.)))
                    .child("撤销"),
            )
        })
        .child(
            div()
                .id("toast-close-btn")
                .p_0p5()
                .rounded_full()
                .cursor_pointer()
                .text_color(pal.text_muted)
                .on_click(move |_, _, cx| {
                    store_close.update(cx, |s, cx| {
                        s.clear_toast();
                        cx.notify();
                    });
                })
                .child(Icon::new(IconName::X).size(px(12.))),
        );

    Some(
        div()
            .absolute()
            .bottom_6()
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(animate_toast_in(
                pill,
                SharedString::from(format!("toast-{}", notice.message)),
            ))
            .into_any_element(),
    )
}
