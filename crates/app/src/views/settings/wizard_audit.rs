use crate::state::theme::Palette;
use crate::views::settings::SettingsView;
use gpui_kit::component::{h_flex, v_flex, StyledExt as _};
use gpui_kit::*;

const AUDIT_FILTERS: [(&str, &str); 6] = [
    ("", "全部工具"),
    ("get_credential", "get_credential"),
    ("save_recommendations", "save_recommendations"),
    ("claim_research_task", "claim_research_task"),
    ("submit_research_report", "submit_research_report"),
    ("ping", "ping"),
];

pub fn render_audit_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    v_flex()
        .w_full()
        .max_w(px(740.))
        .mx_auto()
        .gap_4()
        .child(
            h_flex().justify_between().items_center().flex_wrap().gap_2()
                .child(div().text_size(px(18.)).font_semibold().child("高级 · 自动化调用记录"))
                .child(h_flex().gap_1p5().flex_wrap().children(AUDIT_FILTERS.into_iter().map(|(val, lbl)| {
                    let active = view.audit_filter == val;
                    let val_s = val.to_string();
                    div()
                        .id(SharedString::from(format!("aud-f-{val}")))
                        .px_2p5().py_1().rounded_lg().text_xs().cursor_pointer()
                        .bg(if active { pal.pill_active } else { pal.pill_bg })
                        .text_color(if active { pal.text_primary } else { pal.text_secondary })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.audit_filter = val_s.clone();
                            this.load_audit_logs(cx);
                        }))
                        .child(lbl)
                }))),
        )
        .child(
            pal.card().p_3().gap_1p5().children(if view.audit_logs.is_empty() {
                vec![div().py_8().flex().justify_center().text_size(px(13.)).text_color(pal.text_muted).child("暂无审计记录。").into_any_element()]
            } else {
                view.audit_logs.iter().take(100).map(|a| {
                    let res_col = match a.result.as_str() {
                        "ok" => pal.accent_emerald,
                        "denied" => pal.accent_red,
                        _ => pal.accent_amber,
                    };
                    let assistant = ozon_sel_core::integrations::Assistant::from_caller(&a.caller)
                        .map(|a| a.label()).unwrap_or(&a.caller);
                    let detail = format!(
                        "{assistant}  {}{}",
                        a.target.as_deref().map(|t| format!("[{t}] ")).unwrap_or_default(),
                        a.detail.as_deref().unwrap_or_default()
                    );
                    h_flex().gap_2().items_center().px_3().py_2().rounded_lg().bg(pal.pill_bg).text_xs()
                        .child(div().w(px(136.)).text_color(pal.text_muted).child(a.ts.chars().take(19).collect::<String>().replace('T', " ")))
                        .child(div().w(px(145.)).font_medium().truncate().child(a.tool_name.clone()))
                        .child(div().w(px(64.)).font_medium().text_color(res_col).child(a.result.clone()))
                        .child(div().flex_1().min_w_0().text_color(pal.text_secondary).truncate().child(detail))
                        .into_any_element()
                }).collect()
            }),
        )
}
