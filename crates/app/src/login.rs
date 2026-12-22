use crate::app_shell::AppShell;
use crate::runtime::auth::{Account, AuthError, Command, Login, LoginState};
use crate::state::{
    navigation::{NavTab, SettingsSection},
    store::GlobalAppStore,
    theme::Palette,
};
use gpui_kit::component::theme::{ActiveTheme as _, Theme};
use gpui_kit::component::{h_flex, v_flex, StyledExt as _, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::session::Session;

pub struct Screen(pub LoginState);
impl Global for Screen {}

pub struct LoginScreen {
    business: Option<(Session, Entity<AppShell>)>,
    _subscriptions: Vec<Subscription>,
}

impl LoginScreen {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe_global::<Screen>(|this, cx| {
            if !matches!(cx.global::<Screen>().0, LoginState::Ready { .. }) {
                this.business = None;
            }
            cx.notify();
        });
        let appearance = window.observe_window_appearance(|window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
        });
        Self {
            business: None,
            _subscriptions: vec![changes, appearance],
        }
    }
}

impl Render for LoginScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = cx.global::<Screen>().0.clone();
        if let LoginState::Ready { ref runtime, .. } = state {
            let session = runtime.service.session();
            if session.active() {
                if self
                    .business
                    .as_ref()
                    .is_none_or(|(old, _)| !old.same(session))
                {
                    let store = cx.global::<GlobalAppStore>().0.clone();
                    self.business = Some((
                        session.clone(),
                        cx.new(|cx| AppShell::new(store, window, cx)),
                    ));
                }
                if let Some((_, shell)) = &self.business {
                    return shell.clone().into_any_element();
                }
            }
        }
        self.business = None;
        panel(&state, cx.theme().is_dark()).into_any_element()
    }
}

fn brand() -> Div {
    div()
        .size(px(66.))
        .rounded_full()
        .flex()
        .justify_center()
        .items_center()
        .bg(linear_gradient(
            137.,
            linear_color_stop(rgb(0x3689ed), 0.),
            linear_color_stop(rgb(0x14b39b), 1.),
        ))
        .child(
            div()
                .size(px(40.))
                .rounded_full()
                .border(px(7.))
                .border_color(rgb(0xffffff)),
        )
}

fn panel(state: &LoginState, dark: bool) -> Div {
    let (sky, wash, mint, edge, paper, ink, muted, accent, lines) = if dark {
        (
            0x0f1e2a, 0x143956, 0x103939, 0x294053, 0x172b3a, 0xecf6fb, 0xb4c8d5, 0x61cee3,
            0x8de7e014,
        )
    } else {
        (
            0xf4f9fd, 0xd1ebff, 0xc1f1e7, 0xdbe9ef, 0xffffff, 0x142f45, 0x526878, 0x076f93,
            0x1d7dab15,
        )
    };
    let mut title = "Ozon 智能选品";
    let (intro, details) = match state {
        LoginState::Checking => ("正在验证登录状态…", ""),
        LoginState::Opening => ("正在打开工作区…", ""),
        LoginState::Closing | LoginState::Stopped | LoginState::Ready { .. } => {
            ("正在关闭工作区…", "")
        }
        LoginState::Browser => ("请在系统浏览器中完成登录", "完成后将在这里自动继续。"),
        LoginState::Confirm { .. } => {
            title = "发现旧版选品数据";
            (
                "请核对接收数据的账号",
                "导入后，已有选品数据和平台连接将归此账号所有。请确认你是这些数据的使用者。",
            )
        }
        LoginState::SignedOut(None) => (
            "登录你的选品工作区",
            "可用 Google 注册或登录，也可用已开通的密码账号。",
        ),
        LoginState::SignedOut(Some(_)) => ("登录你的选品工作区", ""),
    };
    let mut actions = v_flex().w_full().gap_2().items_center();
    match state {
        LoginState::SignedOut(error) => {
            if let Some(err) = error {
                actions = actions.child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(21.))
                        .text_color(rgb(if dark { 0xffb391 } else { 0xaa421e }))
                        .child(err.to_string()),
                );
            }
            if matches!(error, Some(AuthError::Cleanup)) {
                actions = actions.child(action("重试清理", Command::SignOut, accent, dark));
            } else if !matches!(error, Some(AuthError::Config)) {
                actions = actions.child(action("在浏览器中登录", Command::SignIn, accent, dark));
                if matches!(
                    error,
                    Some(
                        AuthError::Network
                            | AuthError::Keyring
                            | AuthError::Expired
                            | AuthError::Workspace
                    )
                ) {
                    actions = actions.child(link("重试恢复登录", Command::Retry, accent));
                }
            }
        }
        LoginState::Browser => {
            actions = actions.child(link("取消登录", Command::Cancel, accent));
        }
        LoginState::Confirm { label, can_skip } => {
            actions = actions
                .child(
                    div()
                        .w_full()
                        .text_size(px(16.))
                        .font_semibold()
                        .child(label.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .mb_3()
                        .text_size(px(14.))
                        .line_height(px(23.))
                        .text_color(rgb(muted))
                        .child(details),
                )
                .when(*can_skip, |el| {
                    el.child(action(
                        "使用空白工作区，暂不导入",
                        Command::StartEmpty,
                        accent,
                        dark,
                    ))
                    .child(link("导入已有数据", Command::Confirm, accent))
                })
                .when(!*can_skip, |el| {
                    el.child(action("导入已有数据", Command::Confirm, accent, dark))
                })
                .child(
                    h_flex()
                        .gap_5()
                        .child(link("换个账号", Command::SignIn, accent))
                        .child(link("取消", Command::Cancel, muted)),
                );
        }
        _ => {}
    }
    let content = v_flex()
        .w(px(468.))
        .items_center()
        .px(px(52.))
        .py(px(44.))
        .bg(rgb(paper))
        .border_1()
        .border_color(rgb(edge))
        .rounded(px(26.))
        .shadow_lg()
        .text_center()
        .text_color(rgb(ink))
        .child(brand())
        .child(
            div()
                .mt_5()
                .text_size(px(26.))
                .line_height(px(36.))
                .font_semibold()
                .child(title),
        )
        .child(
            div()
                .mt_2()
                .text_size(px(15.))
                .line_height(px(24.))
                .text_color(rgb(muted))
                .child(intro),
        )
        .when(
            !details.is_empty() && !matches!(state, LoginState::Confirm { .. }),
            |el| {
                el.child(
                    div()
                        .mt_1()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(rgb(muted))
                        .child(details),
                )
            },
        )
        .child(actions.mt_7())
        .when(matches!(state, LoginState::SignedOut(None)), |el| {
            el.child(
                div()
                    .mt_6()
                    .text_size(px(12.))
                    .text_color(rgb(muted))
                    .line_height(px(20.))
                    .child("手机号和英文小写用户名由管理员开通。")
                    .child(div().child("Google Drive 备份需单独授权。")),
            )
        });
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(rgb(sky))
        .child(div().absolute().inset_0().bg(linear_gradient(
            45.,
            linear_color_stop(rgb(mint), 0.),
            linear_color_stop(rgba(0x00000000), 0.55),
        )))
        .child(div().absolute().inset_0().bg(linear_gradient(
            225.,
            linear_color_stop(rgb(wash), 0.),
            linear_color_stop(rgba(0x00000000), 0.69),
        )))
        .children((0..11).map(|i| {
            let radius = 190. + i as f32 * 58.;
            div()
                .absolute()
                .rounded_full()
                .left(px(-radius - 100.))
                .bottom(px(-radius - 125.))
                .size(px(radius * 2.))
                .border_1()
                .border_color(rgba(lines))
        }))
        .child(TitleBar::new().bg(transparent_black()).border_b_0())
        .child(
            div()
                .relative()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .pb(px(32.))
                .child(content),
        )
}

fn action(label: &'static str, cmd: Command, color: u32, dark: bool) -> impl IntoElement {
    h_flex()
        .id(label)
        .w_full()
        .h(px(46.))
        .rounded(px(10.))
        .justify_center()
        .bg(rgb(color))
        .text_color(rgb(if dark { 0x102330 } else { 0xffffff }))
        .text_size(px(15.))
        .font_semibold()
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .on_click(move |_, _, cx| cx.global::<Login>().send(cmd))
        .child(label)
}

fn link(label: &'static str, cmd: Command, color: u32) -> impl IntoElement {
    div()
        .id(label)
        .py_2()
        .text_size(px(14.))
        .font_medium()
        .text_color(rgb(color))
        .cursor_pointer()
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| cx.global::<Login>().send(cmd))
        .child(label)
}

pub fn current_account(cx: &App) -> Option<Account> {
    match &cx.global::<Screen>().0 {
        LoginState::Ready { account, runtime, .. } if runtime.service.session().active() => {
            Some(account.clone())
        }
        _ => None,
    }
}

pub fn account(collapsed: bool, pal: &Palette, cx: &App) -> Div {
    let Some(account) = current_account(cx) else {
        return div();
    };
    let hover = pal.pill_hover;
    let accent = pal.accent_blue;
    h_flex()
        .when(collapsed, |row| row.flex_col())
        .items_center()
        .justify_center()
        .gap_1()
        .text_size(px(12.))
        .text_color(pal.text_secondary)
        .when(!collapsed, |el| {
            el.child(
                div()
                    .id("workspace-account")
                    .flex_1()
                    .min_w_0()
                    .pl_2p5()
                    .py_1p5()
                    .truncate()
                    .cursor_pointer()
                    .hover(move |s| s.text_color(accent).underline())
                    .on_click(|_, _, cx| {
                        if let Some(store) = cx.try_global::<GlobalAppStore>().cloned() {
                            store.0.update(cx, |s, cx| {
                                s.set_tab(NavTab::Settings);
                                s.settings_section = SettingsSection::Credentials;
                                cx.notify();
                            });
                        }
                    })
                    .child(account.label),
            )
        })
        .child(
            div()
                .id("switch-account")
                .flex_shrink_0()
                .px_2()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(|_, _, cx| cx.global::<Login>().send(Command::Switch))
                .child(if collapsed { "切换" } else { "切换账号" }),
        )
        .child(
            div()
                .id("sign-out")
                .flex_shrink_0()
                .px_2()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(|_, _, cx| cx.global::<Login>().send(Command::SignOut))
                .child("退出"),
        )
}
