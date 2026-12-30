use super::*;
use crate::state::store::{GlobalAppStore, PASSED_PAGE_SIZE};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::{Input, InputEvent};
use ozon_sel_core::service::PassedPage;

pub(super) struct PassedBrowser {
    pub input: Entity<InputState>,
    _sub: Subscription,
    result: Option<PassedPage>,
    revision: u64,
    request: u64,
    pub page: i64,
    loading: bool,
    error: bool,
}

impl PassedBrowser {
    pub fn new(window: &mut Window, cx: &mut Context<SelectionPoolsView>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("按 Ozon SKU 搜索"));
        let sub = cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.load_passed(0, cx);
            }
        });
        Self {
            input,
            _sub: sub,
            result: None,
            revision: 0,
            request: 0,
            page: 0,
            loading: false,
            error: false,
        }
    }
}

impl SelectionPoolsView {
    pub(super) fn sync_passed(&mut self, cx: &mut Context<Self>) {
        let version = self.store.read(cx).snapshot_revision;
        if version != self.passed.revision {
            self.passed.revision = version;
            self.load_passed(self.passed.page, cx);
        }
    }

    fn load_passed(&mut self, page: i64, cx: &mut Context<Self>) {
        let Some(rt) = GlobalRuntime::active(cx) else {
            return;
        };
        let search = self.passed.input.read(cx).value().trim().to_owned();
        self.passed.request = self.passed.request.wrapping_add(1);
        self.passed.page = page;
        self.passed.error = false;
        self.passed.loading = page > 0 || !search.is_empty();
        self.passed.result = None;
        cx.notify();
        if !self.passed.loading {
            return;
        }
        let request = self.passed.request;
        let session = rt.service.session().clone();
        let rx = cx.global::<TokioBridge>().spawn_for_ui(async move {
            rt.service
                .passed_page(&search, page, PASSED_PAGE_SIZE)
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |this, cx| {
                if !session.active()
                    || request != this.passed.request
                    || cx
                        .try_global::<GlobalAppStore>()
                        .is_none_or(|s| s.0 != this.store)
                {
                    return;
                }
                this.passed.loading = false;
                if let Ok(Ok(result)) = result {
                    this.passed.page = result.page;
                    this.passed.result = Some(result);
                } else {
                    this.passed.error = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn passed_toolbar(
        &self,
        state: &AppStore,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let page = self.passed.page;
        let total = self
            .passed
            .result
            .as_ref()
            .map_or(state.passed_total, |r| r.total);
        let pages = (total + PASSED_PAGE_SIZE - 1) / PASSED_PAGE_SIZE;
        let busy = self.passed.loading || self.passed.error;
        h_flex()
            .gap_3()
            .mb_3()
            .items_center()
            .flex_shrink_0()
            .flex_wrap()
            .child(
                div()
                    .id("passed-search")
                    .test_support()
                    .aria_label("按 Ozon SKU 搜索")
                    .w(px(216.))
                    .child(Input::new(&self.passed.input)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(pal.text_secondary)
                    .child("恢复前不再推荐"),
            )
            .child(div().flex_1())
            .when(!busy, |el| {
                let label = format!("共 {total} 款 · 第 {} / {} 页", page + 1, pages.max(1));
                el.child(
                    div()
                        .id("passed-page")
                        .test_support()
                        .aria_label(label.clone())
                        .text_xs()
                        .text_color(pal.text_secondary)
                        .child(label),
                )
            })
            .when(!busy && page > 0, |el| {
                el.child(
                    div()
                        .id("passed-prev")
                        .test_support()
                        .aria_label("上一页")
                        .text_sm()
                        .cursor_pointer()
                        .text_color(pal.accent_blue)
                        .child("上一页")
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.load_passed(page - 1, cx)),
                        ),
                )
            })
            .when(!busy && page + 1 < pages, |el| {
                el.child(
                    div()
                        .id("passed-next")
                        .test_support()
                        .aria_label("下一页")
                        .text_sm()
                        .cursor_pointer()
                        .text_color(pal.accent_blue)
                        .child("下一页")
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.load_passed(page + 1, cx)),
                        ),
                )
            })
            .when(self.passed.error, |el| {
                el.child(
                    div()
                        .id("passed-retry")
                        .text_sm()
                        .cursor_pointer()
                        .text_color(pal.accent_blue)
                        .child("重试")
                        .on_click(cx.listener(move |this, _, _, cx| this.load_passed(page, cx))),
                )
            })
    }

    pub(super) fn passed_rows(
        &self,
        state: &AppStore,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let rows = self
            .passed
            .result
            .as_ref()
            .map_or(&state.passed_pool, |page| &page.items);
        v_flex()
            .child(table_hdr(
                ["已淘汰商品", "淘汰理由", "决策日期", "操作"],
                [180., 110., 110.],
                pal,
            ))
            .children(if self.passed.loading {
                vec![empty_row("正在查询已淘汰商品…", pal)]
            } else if self.passed.error {
                vec![empty_row("查询失败，请重试。", pal)]
            } else if rows.is_empty() {
                vec![empty_row(
                    if self.passed.input.read(cx).value().trim().is_empty() {
                        "暂无已淘汰商品"
                    } else {
                        "没有匹配的 SKU"
                    },
                    pal,
                )]
            } else {
                rows.iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let title = p
                            .title_zh
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&p.title_ru)
                            .to_string();
                        let pk = p.product_key.clone();
                        h_flex()
                            .id(SharedString::from(format!("ppass-{i}")))
                            .min_h(px(64.))
                            .py_2()
                            .px_3()
                            .rounded(px(10.))
                            .items_center()
                            .border_b_1()
                            .border_color(pal.border_subtle)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .pr_3()
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_medium()
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(
                                        div().text_size(px(11.5)).text_color(pal.text_muted).child(
                                            format!(
                                                "Ozon SKU {}{}{}",
                                                p.sku,
                                                p.price_rub
                                                    .map(|r| format!(" · {} ₽", r.round() as i64))
                                                    .unwrap_or_default(),
                                                p.sales_30d
                                                    .map(|s| format!(" · 月销 {s}"))
                                                    .unwrap_or_default(),
                                            ),
                                        ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .w(px(180.))
                                    .flex_shrink_0()
                                    .pr_2()
                                    .child(
                                        div()
                                            .self_start()
                                            .px_2p5()
                                            .py_0p5()
                                            .rounded_full()
                                            .bg(pal.pill_bg)
                                            .text_color(pal.text_secondary)
                                            .text_size(px(11.5))
                                            .font_medium()
                                            .child(p.reason_label.clone()),
                                    )
                                    .when_some(p.reason_note.clone(), |el, note| {
                                        el.child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(pal.text_muted)
                                                .mt_0p5()
                                                .truncate()
                                                .child(note),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(110.))
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child(p.decided_at.chars().take(10).collect::<String>()),
                            )
                            .child(
                                h_flex().w(px(110.)).flex_shrink_0().justify_end().child(
                                    h_flex()
                                        .id(SharedString::from(format!("restore-{i}")))
                                        .test_support()
                                        .aria_label(format!("恢复选品 · SKU {}", p.sku))
                                        .gap_1()
                                        .items_center()
                                        .px_2p5()
                                        .py_1()
                                        .rounded_lg()
                                        .bg(pal.soft_tint(pal.accent_blue, 0.12))
                                        .text_color(pal.accent_blue)
                                        .text_size(px(11.5))
                                        .font_medium()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.restore_passed(pk.clone(), cx)
                                        }))
                                        .child(Icon::new(IconName::RotateCcw).size(px(12.)))
                                        .child("恢复选品"),
                                ),
                            )
                            .into_any_element()
                    })
                    .collect()
            })
    }
}
