pub mod credentials_cloud;
pub mod general_econ;
pub mod selection_prefs;
pub mod target_category;
pub mod wizard_audit;

use crate::runtime::background::{
    list_drive_snapshots, restore_drive_snapshot, test_dxm_connection, GlobalRuntime,
};
use crate::runtime::bundled_skills::skills_source;
use crate::runtime::oauth::connect_google_drive;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::navigation::SettingsSection;
use crate::state::store::{dispatch_save_settings, refresh_store, AppStore};
use crate::state::theme::{animate_card_in, Palette};
use crate::views::settings::credentials_cloud::{render_cloud_section, render_credentials_section};
use crate::views::settings::general_econ::{render_economics_section, render_general_section};
use crate::views::settings::selection_prefs::toggle_preference_preset;
use crate::views::settings::wizard_audit::{render_audit_section, render_wizard_section};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::antigravity::{
    build_templates, default_mcp_config_path, default_skills_target_dir,
    export_skills_from_source, inspect_antigravity_setup_from_source,
    run_one_click_setup_from_source, write_antigravity_automations, write_mcp_config,
    AntigravitySetupStatus, AntigravityTemplates, AutomationScheduleConfig,
};
use ozon_sel_core::credentials::{DianxiaomiCredential, SeerfarCredential};
use ozon_sel_core::drive::DriveSnapshotEntry;
use ozon_sel_core::models::{AppSettings, AuditLogEntry, LogisticsGroup};
use std::collections::HashMap;

pub struct SettingsView {
    pub store: Entity<AppStore>,
    pub draft: AppSettings,
    pub cat_expanded: bool,
    pub cat_expanded_roots: HashMap<String, bool>,
    pub cat_limit_hint: Option<String>,
    pub cat_search_in: Entity<InputState>,
    pub custom_prefs_in: Entity<TextareaState>,
    settings_hydrated: bool,

    // General numeric inputs
    pub rec_count_in: Entity<InputState>,
    pub pass_cooldown_in: Entity<InputState>,
    pub resurface_pct_in: Entity<InputState>,
    pub watch_remind_in: Entity<InputState>,
    pub insight_interval_in: Entity<InputState>,

    // Economics numeric inputs
    pub fx_in: Entity<InputState>,
    pub ads_pct_in: Entity<InputState>,
    pub payout_fx_in: Entity<InputState>,
    pub target_margin_in: Entity<InputState>,

    // Credentials inputs
    pub sf_user_in: Entity<InputState>,
    pub sf_pass_in: Entity<InputState>,
    pub dxm_appid_in: Entity<InputState>,
    pub dxm_secret_in: Entity<InputState>,
    pub dxm_access_in: Entity<InputState>,
    pub dxm_refresh_in: Entity<InputState>,

    // Wizard inputs & status
    pub daily_hour_in: Entity<InputState>,
    pub daily_min_in: Entity<InputState>,
    pub research_interval_in: Entity<InputState>,
    pub ag_status: Option<AntigravitySetupStatus>,
    pub ag_templates: Option<AntigravityTemplates>,
    pub wizard_busy: bool,
    pub setup_just_completed: bool,
    pub show_advanced_details: bool,

    // Cloud & Audit data
    pub snapshots: Vec<DriveSnapshotEntry>,
    pub audit_logs: Vec<AuditLogEntry>,
    pub audit_filter: String,
    _subs: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(store: Entity<AppStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = store.read(cx).settings.clone();
        let hydrated = store.read(cx).health.is_some();
        let mk = |val: String, ph: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(val))
        };

        let cat_search_in = mk(String::new(), "搜索 Ozon 中文类目（如：家用照明、汽车电子、宠物、炊具）...", window, cx);
        let custom_prefs_in = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("输入其他选品偏好（例如：优先轻小件、避开服装鞋靴、聚焦 1,500–4,000 ₽ 价格带）...")
                .default_value(s.custom_preferences.clone())
                .auto_grow(3, 6)
        });
        let rec_count_in = mk(s.rec_count.to_string(), "30", window, cx);
        let pass_cooldown_in = mk(s.pass_cooldown_days.to_string(), "90", window, cx);
        let resurface_pct_in = mk(format!("{:.0}", s.resurface_sales_growth_pct), "50", window, cx);
        let watch_remind_in = mk(s.watch_remind_days.to_string(), "14", window, cx);
        let insight_interval_in = mk(s.insight_interval_days.to_string(), "7", window, cx);

        let fx_in = mk(format!("{:.2}", s.economics.fx_rub_per_cny), "12.44", window, cx);
        let ads_pct_in = mk(format!("{:.1}", s.economics.ads_pct), "8", window, cx);
        let payout_fx_in = mk(format!("{:.1}", s.economics.payout_fx_pct), "2", window, cx);
        let target_margin_in = mk(format!("{:.1}", s.economics.target_margin_pct), "15", window, cx);

        let sf_user_in = mk(String::new(), "Seerfar 账号", window, cx);
        let sf_pass_in = mk(String::new(), "Seerfar 密码", window, cx);
        let dxm_appid_in = mk(String::new(), "APP ID (clientId)", window, cx);
        let dxm_secret_in = mk(String::new(), "APP Secret", window, cx);
        let dxm_access_in = mk(String::new(), "ACCESS_TOKEN", window, cx);
        let dxm_refresh_in = mk(String::new(), "REFRESH_TOKEN", window, cx);

        let daily_hour_in = mk("7".into(), "7", window, cx);
        let daily_min_in = mk("30".into(), "30", window, cx);
        let research_interval_in = mk("10".into(), "10", window, cx);

        let mut subs = Vec::new();
        subs.push(cx.observe(&store, |_, _, cx| cx.notify()));
        subs.push(cx.subscribe(&cat_search_in, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&custom_prefs_in, |this, state, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.draft.custom_preferences = state.read(cx).value().to_string();
                cx.notify();
            }
        }));

        let mut view = Self {
            store,
            draft: s,
            cat_expanded: false,
            cat_expanded_roots: HashMap::new(),
            cat_limit_hint: None,
            cat_search_in,
            custom_prefs_in,
            settings_hydrated: hydrated,
            rec_count_in,
            pass_cooldown_in,
            resurface_pct_in,
            watch_remind_in,
            insight_interval_in,
            fx_in,
            ads_pct_in,
            payout_fx_in,
            target_margin_in,
            sf_user_in,
            sf_pass_in,
            dxm_appid_in,
            dxm_secret_in,
            dxm_access_in,
            dxm_refresh_in,
            daily_hour_in,
            daily_min_in,
            research_interval_in,
            ag_status: None,
            ag_templates: None,
            wizard_busy: false,
            setup_just_completed: false,
            show_advanced_details: false,
            snapshots: Vec::new(),
            audit_logs: Vec::new(),
            audit_filter: String::new(),
            _subs: subs,
        };
        view.refresh_wizard_status(cx);
        view.load_audit_logs(cx);
        view
    }

    pub fn set_insight_interval_preset(&mut self, days: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.insight_interval_days = days;
        self.insight_interval_in.update(cx, |s, cx| s.set_value(days.to_string(), window, cx));
        cx.notify();
    }

    pub fn toggle_preference_preset(&mut self, preset: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.custom_prefs_in.read(cx).value().to_string();
        let next = toggle_preference_preset(&current, preset);
        self.draft.custom_preferences = next.clone();
        self.custom_prefs_in.update(cx, |s, cx| s.set_value(next, window, cx));
        cx.notify();
    }

    pub fn clear_custom_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.custom_preferences.clear();
        self.custom_prefs_in.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        cx.notify();
    }

    fn sync_hydrated_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_hydrated || self.store.read(cx).health.is_none() {
            return;
        }
        let s = self.store.read(cx).settings.clone();
        self.settings_hydrated = true;
        self.draft = s.clone();
        self.rec_count_in.update(cx, |i, cx| i.set_value(s.rec_count.to_string(), window, cx));
        self.pass_cooldown_in.update(cx, |i, cx| i.set_value(s.pass_cooldown_days.to_string(), window, cx));
        self.resurface_pct_in.update(cx, |i, cx| i.set_value(format!("{:.0}", s.resurface_sales_growth_pct), window, cx));
        self.watch_remind_in.update(cx, |i, cx| i.set_value(s.watch_remind_days.to_string(), window, cx));
        self.insight_interval_in.update(cx, |i, cx| i.set_value(s.insight_interval_days.to_string(), window, cx));
        self.fx_in.update(cx, |i, cx| i.set_value(format!("{:.2}", s.economics.fx_rub_per_cny), window, cx));
        self.ads_pct_in.update(cx, |i, cx| i.set_value(format!("{:.1}", s.economics.ads_pct), window, cx));
        self.payout_fx_in.update(cx, |i, cx| i.set_value(format!("{:.1}", s.economics.payout_fx_pct), window, cx));
        self.target_margin_in.update(cx, |i, cx| i.set_value(format!("{:.1}", s.economics.target_margin_pct), window, cx));
        self.custom_prefs_in.update(cx, |i, cx| i.set_value(s.custom_preferences, window, cx));
    }

    pub fn restore_default_logistics(&mut self, cx: &mut Context<Self>) {
        self.draft.economics.logistics_groups = vec![
            LogisticsGroup { name: "Extra Small".into(), max_weight_g: 500.0, max_price_rub: Some(1500.0), base_cny: 3.37, per_g_cny: 0.0281 },
            LogisticsGroup { name: "Budget".into(), max_weight_g: 2000.0, max_price_rub: Some(1500.0), base_cny: 25.83, per_g_cny: 0.0191 },
            LogisticsGroup { name: "Small".into(), max_weight_g: 2000.0, max_price_rub: Some(7000.0), base_cny: 17.97, per_g_cny: 0.0281 },
            LogisticsGroup { name: "Big".into(), max_weight_g: 25000.0, max_price_rub: None, base_cny: 40.44, per_g_cny: 0.0191 },
        ];
        cx.notify();
    }

    pub fn save_draft_settings(&mut self, cx: &mut Context<Self>) {
        let p_i64 = |i: &Entity<InputState>, fb: i64| i.read(cx).value().trim().parse::<i64>().unwrap_or(fb);
        let p_f64 = |i: &Entity<InputState>, fb: f64| i.read(cx).value().trim().parse::<f64>().unwrap_or(fb);

        let mut next = self.draft.clone();
        next.rec_count = p_i64(&self.rec_count_in, next.rec_count).clamp(5, 100);
        next.pass_cooldown_days = p_i64(&self.pass_cooldown_in, next.pass_cooldown_days).clamp(1, 365);
        next.resurface_sales_growth_pct = p_f64(&self.resurface_pct_in, next.resurface_sales_growth_pct).clamp(10.0, 500.0);
        next.watch_remind_days = p_i64(&self.watch_remind_in, next.watch_remind_days).clamp(1, 90);
        next.insight_interval_days = p_i64(&self.insight_interval_in, next.insight_interval_days).clamp(1, 90);

        next.economics.fx_rub_per_cny = p_f64(&self.fx_in, next.economics.fx_rub_per_cny).max(1.0);
        next.economics.ads_pct = p_f64(&self.ads_pct_in, next.economics.ads_pct).clamp(0.0, 60.0);
        next.economics.payout_fx_pct = p_f64(&self.payout_fx_in, next.economics.payout_fx_pct).clamp(0.0, 20.0);
        next.economics.target_margin_pct = p_f64(&self.target_margin_in, next.economics.target_margin_pct).clamp(0.0, 60.0);
        next.custom_preferences = ozon_sel_core::category_scope::sanitize_custom_preferences(
            self.custom_prefs_in.read(cx).value().as_ref(),
        );

        self.settings_hydrated = true;
        self.draft = next.clone();
        dispatch_save_settings(self.store.clone(), next, cx);
    }

    pub fn save_seerfar(&mut self, cx: &mut Context<Self>) {
        let username = self.sf_user_in.read(cx).value().trim().to_string();
        let password = self.sf_pass_in.read(cx).value().trim().to_string();
        if username.is_empty() || password.is_empty() {
            return;
        }
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move {
            rt.service.save_seerfar_credential(SeerfarCredential { username, password }).await
        });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| {
                    let msg = res.map(|_| "Seerfar 凭证已安全存入系统钥匙串。".to_string()).unwrap_or_else(|e| format!("保存失败：{e}"));
                    store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
                    refresh_store(store, cx);
                });
            }
        }).detach();
    }

    pub fn save_dxm(&mut self, cx: &mut Context<Self>) {
        let cred = DianxiaomiCredential {
            app_id: self.dxm_appid_in.read(cx).value().trim().to_string(),
            app_secret: self.dxm_secret_in.read(cx).value().trim().to_string(),
            access_token: self.dxm_access_in.read(cx).value().trim().to_string(),
            refresh_token: self.dxm_refresh_in.read(cx).value().trim().to_string(),
            access_token_expires_at: None,
            refresh_token_expires_at: None,
        };
        if cred.app_id.is_empty() || cred.app_secret.is_empty() {
            return;
        }
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { rt.service.save_dianxiaomi_credential(cred).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| {
                    let msg = res.map(|_| "店小秘开放平台密钥已存入系统钥匙串。".to_string()).unwrap_or_else(|e| format!("保存失败：{e}"));
                    store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
                    refresh_store(store, cx);
                });
            }
        }).detach();
    }

    pub fn test_dxm(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { test_dxm_connection(&rt).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(n) => store.update(cx, |s, cx| { s.show_toast(format!("店小秘连通成功！检测到 {n} 个已授权 Ozon 店铺。"), false, false); cx.notify(); }),
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("连通测试失败：{e}"), true, false); cx.notify(); }),
                });
            }
        }).detach();
    }

    pub fn delete_cred(&mut self, system: &'static str, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { rt.service.delete_credential(system).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| {
                    let msg = res.map(|_| if system == "google_drive" { "已断开 Google Drive 授权。".into() } else { format!("已清除 {system} 凭证") }).unwrap_or_else(|e| format!("操作失败：{e}"));
                    store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
                    refresh_store(store, cx);
                });
            }
        }).detach();
    }

    pub fn connect_google_drive(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { connect_google_drive(rt).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(_) => store.update(cx, |s, cx| { s.show_toast("已打开浏览器进入 Google 授权页，完成登录后客户端将自动保存授权。", false, false); cx.notify(); }),
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("发起授权失败：{e}"), true, false); cx.notify(); }),
                });
            }
        }).detach();
    }

    pub fn load_drive_snapshots(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let rx = tokio.spawn_for_ui(async move { list_drive_snapshots(&rt).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(list)) = rx.await {
                let _ = this.update(cx, |v, cx| { v.snapshots = list; cx.notify(); });
            }
        }).detach();
    }

    pub fn restore_snapshot(&mut self, file_id: String, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { restore_drive_snapshot(&rt, &file_id).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(msg) => store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); }),
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("恢复失败：{e}"), true, false); cx.notify(); }),
                });
            }
        }).detach();
    }

    fn schedule_cfg(&self, cx: &App) -> AutomationScheduleConfig {
        AutomationScheduleConfig {
            daily_hour: self.daily_hour_in.read(cx).value().trim().parse::<u8>().unwrap_or(7).min(23),
            daily_minute: self.daily_min_in.read(cx).value().trim().parse::<u8>().unwrap_or(30).min(59),
            research_interval_minutes: self.research_interval_in.read(cx).value().trim().parse::<u8>().unwrap_or(10).clamp(5, 60),
            timezone: self.draft.timezone.clone(),
        }
    }

    pub fn refresh_wizard_status(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        self.ag_status = Some(inspect_antigravity_setup_from_source(
            &rt.bridge_binary_path,
            skills_source(&rt.bundled_skills_dir),
        ));
        self.ag_templates = Some(build_templates(&rt.bridge_binary_path));
        cx.notify();
    }

    pub fn run_one_click_setup(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let cfg = self.schedule_cfg(cx);
        self.wizard_busy = true;
        let res = run_one_click_setup_from_source(&rt.bridge_binary_path, skills_source(&rt.bundled_skills_dir), &cfg);
        self.wizard_busy = false;
        match res {
            Ok(r) => {
                self.setup_just_completed = true;
                self.store.update(cx, |s, cx| {
                    s.show_toast(format!("一键配置完成！已同步连接、{} 套选品方案与 {} 个定时任务。", r.skills.exported_skills.len(), r.automations.automations.len()), false, false);
                    cx.notify();
                });
                self.refresh_wizard_status(cx);
                refresh_store(self.store.clone(), cx);
            }
            Err(e) => self.store.update(cx, |s, cx| { s.show_toast(format!("一键配置失败：{e}"), true, false); cx.notify(); }),
        }
    }

    pub fn apply_mcp_only(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let res = write_mcp_config(&default_mcp_config_path(), &rt.bridge_binary_path);
        let msg = res.map(|r| format!("已单独写入连接配置：{}", r.config_path)).unwrap_or_else(|e| format!("写入失败：{e}"));
        self.store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
        self.refresh_wizard_status(cx);
    }

    pub fn export_skills_only(&mut self, cx: &mut Context<Self>) {
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let res = export_skills_from_source(skills_source(&rt.bundled_skills_dir), &default_skills_target_dir());
        let msg = res.map(|r| format!("已同步 {}（共 {} 个文件）", r.exported_skills.join("、"), r.files_copied)).unwrap_or_else(|e| format!("同步失败：{e}"));
        self.store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
        self.refresh_wizard_status(cx);
    }

    pub fn write_automations_only(&mut self, cx: &mut Context<Self>) {
        let cfg = self.schedule_cfg(cx);
        let res = write_antigravity_automations(&cfg);
        let msg = res.map(|r| format!("已重新生成 {} 个定时任务文件。", r.automations.len())).unwrap_or_else(|e| format!("写入失败：{e}"));
        self.store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
        self.refresh_wizard_status(cx);
    }

    pub fn load_audit_logs(&mut self, cx: &mut Context<Self>) {
        let filter = self.audit_filter.clone();
        let rt = cx.global::<GlobalRuntime>().0.clone();
        let tokio = cx.global::<TokioBridge>().clone();
        let rx = tokio.spawn_for_ui(async move {
            let f = (!filter.is_empty()).then_some(filter);
            rt.service.list_audit_log(f.as_deref(), 150).await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(logs)) = rx.await {
                let _ = this.update(cx, |v, cx| { v.audit_logs = logs; cx.notify(); });
            }
        }).detach();
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_hydrated_settings(window, cx);
        let pal = Palette::for_mode(cx.theme().is_dark());
        let section = self.store.read(cx).settings_section;

        h_flex()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            // Lightweight Secondary Left Sub-Nav (200px)
            .child(
                v_flex()
                    .w(px(200.))
                    .h_full()
                    .min_h_0()
                    .flex_shrink_0()
                    .bg(pal.sidebar_bg)
                    .border_r_1()
                    .border_color(pal.border_subtle)
                    .p_3p5()
                    .gap_1()
                    .child(div().px_2p5().py_1p5().mb_1().text_size(px(11.)).font_semibold().text_color(pal.text_muted).child("设置与系统管理"))
                    .children(SettingsSection::ALL.into_iter().map(|sec| {
                        let active = section == sec;
                        h_flex()
                            .id(SharedString::from(format!("set-sec-{sec:?}")))
                            .gap_2p5()
                            .items_center()
                            .px_2p5()
                            .py_2()
                            .rounded(px(10.))
                            .text_size(px(13.))
                            .font_medium()
                            .cursor_pointer()
                            .bg(if active { pal.pill_active } else { gpui_kit::transparent_black() })
                            .text_color(if active { pal.text_primary } else { pal.text_secondary })
                            .when(active, |el| el.shadow(pal.pill_shadow()))
                            .when(!active, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.store.update(cx, |s, cx| { s.settings_section = sec; cx.notify(); });
                                match sec {
                                    SettingsSection::Wizard => this.refresh_wizard_status(cx),
                                    SettingsSection::Cloud => this.load_drive_snapshots(cx),
                                    SettingsSection::Audit => this.load_audit_logs(cx),
                                    _ => {}
                                }
                            }))
                            .child(Icon::new(sec.icon()).size(px(15.)))
                            .child(sec.label())
                    })),
            )
            // Single-Column Generous Whitespace Content
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("settings-scroll")
                            .size_full()
                            .overflow_y_scrollbar()
                            .px_8()
                            .py_6()
                            .child(animate_card_in(
                                div().w_full().pb_8().child(match section {
                                    SettingsSection::General => render_general_section(self, &pal, cx),
                                    SettingsSection::Economics => render_economics_section(self, &pal, cx),
                                    SettingsSection::Credentials => render_credentials_section(self, &pal, cx),
                                    SettingsSection::Wizard => render_wizard_section(self, &pal, cx),
                                    SettingsSection::Cloud => render_cloud_section(self, &pal, cx),
                                    SettingsSection::Audit => render_audit_section(self, &pal, cx),
                                }),
                                SharedString::from(format!("set-body-{section:?}")),
                            )),
                    ),
            )
    }
}
