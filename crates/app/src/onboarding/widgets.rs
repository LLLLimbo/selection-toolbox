use super::Request;
use crate::state::{store::AppStore, theme::Palette};
use gpui_kit::{
    base::Button,
    component::{h_flex, StyledExt as _},
    prelude::FluentBuilder as _,
    *,
};
use std::sync::{Arc, OnceLock};

pub(super) struct Ui<'a> {
    pub store: &'a Entity<AppStore>,
    pub pal: &'a Palette,
}

impl Ui<'_> {
    pub fn control(&self, id: &'static str, label: &'static str, request: Request) -> Button {
        let store = self.store.clone();
        let ring = self.pal.text_primary;
        Button::new(id)
            .accessibility_label(label)
            .h(px(36.))
            .px_3()
            .gap_1p5()
            .rounded(px(10.))
            .border_1()
            .border_color(transparent_black())
            .text_size(px(13.))
            .font_medium()
            .text_color(self.pal.text_secondary)
            .cursor_pointer()
            .whitespace_nowrap()
            .hover(|el| el.bg(self.pal.pill_hover))
            .focus_visible(move |el| el.border_2().border_color(ring))
            .on_click(move |_, _, cx| request.send(&store, cx))
    }

    pub fn link(&self, id: &'static str, label: &'static str, request: Request) -> Button {
        self.control(id, label, request).child(label)
    }

    pub fn secondary(&self, id: &'static str, label: &'static str, request: Request) -> Button {
        self.link(id, label, request)
            .bg(self.pal.pill_bg)
            .border_color(self.pal.border_subtle)
            .text_color(self.pal.text_primary)
    }

    pub fn primary(&self, id: &'static str, label: &'static str, request: Request) -> Button {
        self.link(id, label, request)
            .font_semibold()
            .bg(rgb(0x2563cf))
            .text_color(white())
            .hover(|el| el.bg(rgb(0x1d55ba)))
    }

    pub fn blue(&self) -> Hsla {
        if self.pal.is_dark {
            rgb(0x93c5fd).into()
        } else {
            rgb(0x225cc4).into()
        }
    }

    pub fn green(&self) -> Hsla {
        if self.pal.is_dark {
            rgb(0x5eead4).into()
        } else {
            rgb(0x047564).into()
        }
    }

    pub fn illustration(&self, quote: bool) -> Div {
        static BOX: OnceLock<Arc<Image>> = OnceLock::new();
        let image = BOX.get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../../../resources/tutorial/folding-box.png").to_vec(),
            ))
        });
        h_flex()
            .relative()
            .items_center()
            .justify_center()
            .rounded_xl()
            .bg(if self.pal.is_dark {
                rgb(0x22354a)
            } else {
                rgb(0xe8f3fd)
            })
            .child(
                img(image.clone())
                    .w(relative(0.92))
                    .h(relative(0.92))
                    .object_fit(ObjectFit::Contain),
            )
            .when(quote, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom_2()
                        .rounded_full()
                        .bg(self.pal.sheet_bg)
                        .border_1()
                        .border_color(self.pal.border_glass)
                        .shadow(self.pal.pill_shadow())
                        .text_size(px(12.))
                        .font_semibold()
                        .px_3()
                        .py_1()
                        .child("供应商报价  ¥35"),
                )
            })
    }
}
