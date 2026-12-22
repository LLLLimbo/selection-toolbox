use super::{guidance, widgets::Ui, Choice, Request, Step, Tutorial};
use crate::components::sidebar::{sidebar_width, tab_label, BUSINESS_TABS};
use crate::state::{navigation::NavTab, store::AppStore, theme::Palette};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, Icon, StyledExt as _},
    prelude::FluentBuilder as _,
    *,
};

impl Tutorial {
    pub fn render(
        &self,
        store: &Entity<AppStore>,
        collapsed: bool,
        pal: &Palette,
        cx: &App,
    ) -> Div {
        let ui = Ui { store, pal };
        let active = match self.step {
            Step::Complete(choice) => choice.tab(),
            _ => NavTab::Explore,
        };
        let handle = store.clone();
        let escape = if self.step == Step::Reason {
            Request::Show(Step::Choose)
        } else {
            Request::Exit
        };
        let body = match self.step {
            Step::Complete(choice) => self.result(choice, &ui, cx),
            _ => self.product_card(&ui),
        };

        div().flex_1().min_h_0().child(
            h_flex()
                .id("onboarding")
                .size_full()
                .items_stretch()
                .key_context("Onboarding")
                .on_key_down(move |event, _, cx| {
                    if event.keystroke.key == "escape" {
                        escape.send(&handle, cx);
                        cx.stop_propagation();
                    }
                })
                .child(self.sidebar(active, collapsed, &ui))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .px_6()
                        .py_4()
                        .gap_3()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .font_semibold()
                                        .text_size(px(17.))
                                        .child(active.label()),
                                )
                                .when(active == NavTab::Explore, |el| {
                                    el.child(pal.badge(pal.text_secondary, "极速筛卡"))
                                })
                                .child(div().flex_1())
                                .child(pal.badge(ui.blue(), "示例商品 · 不会保存"))
                                .child(ui.secondary("tour-exit", "退出教程", Request::Exit)),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_h_0()
                                .justify_center()
                                .items_center()
                                .child(body),
                        ),
                ),
        )
    }

    fn sidebar(&self, active: NavTab, collapsed: bool, ui: &Ui) -> Div {
        let p = ui.pal;
        let faded = if matches!(self.step, Step::Complete(_)) {
            0.85
        } else {
            0.56
        };
        v_flex()
            .h_full()
            .flex_shrink_0()
            .w(px(sidebar_width(collapsed)))
            .px(if collapsed { px(8.) } else { px(12.) })
            .py_3p5()
            .bg(p.sidebar_bg)
            .border_r_1()
            .border_color(p.border_subtle)
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .h(px(30.))
                    .mb_5()
                    .opacity(faded)
                    .when(!collapsed, |row| {
                        row.child(div().text_xs().font_bold().child("OZON 智能选品"))
                    })
                    .child(
                        Icon::new(if collapsed {
                            IconName::PanelLeftOpen
                        } else {
                            IconName::PanelLeftClose
                        })
                        .size(px(15.)),
                    ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .children(BUSINESS_TABS.into_iter().map(|tab| {
                        if let Step::Find(choice) = self.step {
                            if tab == choice.tab() {
                                return self.destination(choice, collapsed, ui);
                            }
                        }
                        h_flex()
                            .h(px(42.))
                            .px_2p5()
                            .rounded(px(10.))
                            .items_center()
                            .when(active == tab, |row| {
                                row.bg(p.pill_active).shadow(p.pill_shadow())
                            })
                            .text_size(px(13.5))
                            .font_medium()
                            .opacity(faded)
                            .child(tab_label(tab, collapsed))
                    })),
            )
            .child(div().flex_1())
            .child(
                div()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .p_2p5()
                    .text_sm()
                    .opacity(faded)
                    .child(tab_label(NavTab::Settings, collapsed)),
            )
    }

    fn destination(&self, choice: Choice, collapsed: bool, ui: &Ui) -> Div {
        let tab = choice.tab();
        let next = Request::Show(Step::Complete(choice));
        let text = if choice == Choice::Research {
            "点左侧「深度调研」，找到正在排队的收纳箱。".to_string()
        } else {
            format!(
                "点左侧「选品池」，在「{}」里找到刚才的收纳箱。",
                choice.destination()
            )
        };
        let hint = ui
            .pal
            .sheet()
            .bg(ui.pal.solid_bg)
            .w(px(318.))
            .p_4()
            .gap_3()
            .child(self.heading(ui, "3 / 3", "找回这件商品"))
            .child(
                div()
                    .text_sm()
                    .line_height(px(22.))
                    .text_color(ui.pal.text_secondary)
                    .child(text),
            )
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(ui.link("tour-back", "上一步", Request::Show(Step::Choose)))
                    .when(collapsed, |row| {
                        row.child(ui.primary("tour-open", tab.label(), next))
                    }),
            );
        // Anchor the coach to the target row so it follows the sidebar at every scale.
        h_flex()
            .relative()
            .h(px(46.))
            .child(
                ui.control("tour-destination", tab.label(), next)
                    .track_focus(&self.primary)
                    .size_full()
                    .justify_start()
                    .px_2p5()
                    .border_2()
                    .border_color(ui.pal.accent_blue)
                    .bg(ui.pal.solid_bg)
                    .text_color(ui.blue())
                    .font_bold()
                    .child(tab_label(tab, collapsed)),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(1.))
                    .top(px(-56.))
                    .ml_2()
                    .child(deferred(
                        h_flex()
                            .items_center()
                            .child(
                                Icon::new(IconName::ChevronLeft)
                                    .size(px(20.))
                                    .text_color(ui.blue()),
                            )
                            .child(hint),
                    )),
            )
    }

    pub(super) fn heading(&self, ui: &Ui, step: &'static str, title: &'static str) -> Div {
        h_flex()
            .gap_2()
            .items_center()
            .text_sm()
            .font_semibold()
            .child(ui.pal.badge(ui.blue(), step))
            .child(title)
    }

    fn result(&self, choice: Choice, ui: &Ui, cx: &App) -> Div {
        let p = ui.pal;
        let (title, info) = choice.explanation();
        let next = guidance(ui.store.read(cx));
        let column = if choice == Choice::Research {
            h_flex()
                .text_size(px(15.))
                .font_semibold()
                .child("调研队列")
        } else {
            h_flex().items_center().gap_2().children(
                ["候选池", "观察池", "已开发", "已淘汰"]
                    .into_iter()
                    .map(|name| {
                        let active = name == choice.destination();
                        div()
                            .px_3()
                            .py_1p5()
                            .rounded_lg()
                            .text_sm()
                            .text_color(p.text_secondary)
                            .when(active, |el| {
                                el.bg(p.soft_tint(p.accent_blue, 0.13))
                                    .text_color(ui.blue())
                                    .font_semibold()
                            })
                            .child(name)
                    }),
            )
        };
        v_flex()
            .gap_4()
            .w_full()
            .max_w(px(820.))
            .child(column)
            .child(
                h_flex()
                    .items_center()
                    .gap_4()
                    .p_3()
                    .bg(p.solid_bg)
                    .rounded_2xl()
                    .border_2()
                    .border_color(p.accent_blue)
                    .child(ui.illustration(false).w(px(74.)).h(px(66.)))
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_semibold()
                                    .child("带盖折叠收纳箱"),
                            )
                            .child(div().text_size(px(13.)).text_color(p.text_secondary).child(
                                if let Choice::Passed(reason) = choice {
                                    format!("淘汰理由  ·  {reason}")
                                } else {
                                    "1,290 ₽   ·   近 30 天销量 328 件".into()
                                },
                            )),
                    )
                    .child(p.badge(ui.blue(), choice.destination())),
            )
            .child(
                p.sheet()
                    .p_5()
                    .gap_3()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .text_color(ui.green())
                            .text_sm()
                            .font_semibold()
                            .child(Icon::new(IconName::CircleCheck).size(px(16.)))
                            .child("教程完成"),
                    )
                    .child(div().text_size(px(20.)).font_bold().child(title))
                    .child(div().text_sm().text_color(p.text_secondary).child(info))
                    .when(ui.store.read(cx).writable(), |card| {
                        card.child(
                            div()
                                .border_t_1()
                                .border_color(p.border_subtle)
                                .pt_3()
                                .text_sm()
                                .line_height(px(22.))
                                .text_color(p.text_secondary)
                                .child(next.message),
                        )
                    })
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .flex_wrap()
                            .when_some(next.target, |row, target| {
                                row.child(
                                    ui.primary(
                                        "tour-next",
                                        target.label(),
                                        Request::Navigate(target),
                                    )
                                    .track_focus(&self.primary),
                                )
                            })
                            .when(ui.store.read(cx).writable(), |row| {
                                row.child(ui.secondary(
                                    "tour-again",
                                    "换个选择",
                                    Request::Show(Step::Choose),
                                ))
                            })
                            .child(
                                ui.link("tour-finish", "结束教程", Request::Exit)
                                    .when(next.target.is_none(), |button| {
                                        button.track_focus(&self.primary)
                                    }),
                            ),
                    ),
            )
    }
}
