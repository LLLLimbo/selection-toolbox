use super::ExploreQueueView;
use crate::components::product_drawer::{decision_label, tier_label};
use crate::runtime::background::GlobalRuntime;
use crate::runtime::platform::open_local_path;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::theme::format_cny;
use gpui_kit::*;

impl ExploreQueueView {
    pub fn copy_candidate_list(&mut self, cx: &mut Context<Self>) {
        let run_date = self.date_filter.label(self.displayed_today);
        let selection = self.selection(cx);
        let lines: Vec<String> = selection
            .all
            .iter()
            .filter(|x| {
                matches!(
                    x.current_decision.as_deref(),
                    Some("candidate" | "research" | "watch")
                )
            })
            .map(|p| {
                let tag = p
                    .current_decision
                    .as_deref()
                    .map(decision_label)
                    .unwrap_or("关注");
                let title = p
                    .title_zh
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&p.title_ru);
                let price = p
                    .price_rub
                    .map(|r| format!("{}₽", r.round() as i64))
                    .unwrap_or_else(|| "—".into());
                let sales = p.sales_30d.map(|s| s.to_string()).unwrap_or_else(|| "—".into());
                let date = p.run_date.map(|d| format!("选品日期 {d}｜")).unwrap_or_default();
                format!(
                    "[{tag}] {title}｜{date}{} {:.1}分｜售价 {price}｜30 天销量 {sales}｜采购上限 {}｜{}",
                    tier_label(&p.tier),
                    p.total_score,
                    format_cny(p.purchase_ceiling_cny),
                    p.ozon_url.as_deref().unwrap_or("")
                )
            })
            .collect();
        let message = if lines.is_empty() {
            "所选日期内暂无已加入候选、深调或观察的商品".to_string()
        } else {
            let text = format!("Ozon 选品清单（{run_date}）\n{}", lines.join("\n"));
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            format!("已复制 {} 件商品的候选清单", lines.len())
        };
        self.store.update(cx, |s, cx| {
            s.show_toast(message, false, false);
            cx.notify();
        });
    }

    pub fn export_html(&mut self, run_date: String, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        let Some(rt) = GlobalRuntime::active(cx) else {
            return;
        };
        self.exporting = true;
        cx.notify();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move {
            let output_dir = rt.data_dir.join("exports");
            rt.service.export_run_html_report(&run_date, &output_dir).await
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.exporting = false;
                    match res {
                        Ok(r) => {
                            let _ = open_local_path(&r.file_path);
                            store.update(cx, |s, cx| {
                                s.show_toast(
                                    format!("已将「{}」导出到当前工作区", r.file_name),
                                    false,
                                    false,
                                );
                                cx.notify();
                            });
                        }
                        Err(e) => store.update(cx, |s, cx| {
                            s.show_toast(format!("导出失败：{e}"), true, false);
                            cx.notify();
                        }),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
