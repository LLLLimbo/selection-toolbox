pub use crate::antigravity_skills::{
    export_skills_from_source, inspect_skills_against_source, BundledSkillsSource,
    EmbeddedSkillFile,
};
use crate::error::{CoreError, CoreResult};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const DAILY_CRON_SCHEDULE: &str = "30 7 * * *";
pub const RESEARCH_CRON_SCHEDULE: &str = "*/10 * * * *";
pub const DEFAULT_AUTOMATION_MODEL: &str = "gemini-4-neon-high";
pub const DEFAULT_AUTOMATION_MODEL_LABEL: &str = "Gemini 4 neon HIGH";
pub const DEFAULT_TIMEZONE: &str = "Asia/Shanghai";

pub const DAILY_SIDECAR_ID: &str = "ozon-daily-selection";
pub const RESEARCH_SIDECAR_ID: &str = "ozon-deep-research-poll";
pub const DAILY_DISPLAY_NAME: &str = "Ozon 每日选品";
pub const RESEARCH_DISPLAY_NAME: &str = "Ozon 深度调研轮询";
pub const SKILL_NAMES: [&str; 2] = ["seerfar-ozon-product-selection", "ozon-deep-research"];

pub const DAILY_PROMPT_TEMPLATE: &str = r#"使用 seerfar-ozon-product-selection Skill，按其中的步骤完成今天的 Ozon 每日选品。
要点：
- 先调用 ozon-selection 的 ping 和 get_run_context；
- 调用 get_selection_preferences 获取用户的选品偏好：若启用了限定类目（category_scope_enabled 为 true 且 target_categories 非空），严格仅在指定的 Ozon 类目白名单内按各自 quota 选品，候选不足时有多少选多少，不跨类凑数且正常报 ok；若填写了其他选品偏好（custom_preferences 非空），在筛选、评分与排序时严格遵循；
- 登录 Seerfar 前取得会话锁，结束前一定释放；
- 结果用 save_snapshots 和 save_recommendations 写回，最后调用 report_run_status。
不要向人提问，遇到问题按 Skill 里的规则处理。"#;

pub const RESEARCH_PROMPT_TEMPLATE: &str = r#"使用 ozon-deep-research Skill，按其中的步骤处理一个深度调研任务。
要点：
- 先取得 Seerfar 会话锁，拿不到就立即结束；
- 拿到锁后调用 claim_research_task，返回为空就释放锁并结束；
- 每完成一步调用 heartbeat_research_task，被拒绝就立即停止；
- 完成后调用 submit_research_report，出错时调用 fail_research_task；
- 结束前一定释放会话锁。
不要向人提问。"#;

const DAILY_MCP_ACCESS_GRANTS: &[&str] = &[
    "mcp(ozon-selection/ping)",
    "mcp(ozon-selection/get_run_context)",
    "mcp(ozon-selection/get_selection_preferences)",
    "mcp(ozon-selection/get_feedback_summary)",
    "mcp(ozon-selection/acquire_session_lock)",
    "mcp(ozon-selection/release_session_lock)",
    "mcp(ozon-selection/get_credential)",
    "mcp(ozon-selection/save_snapshots)",
    "mcp(ozon-selection/save_recommendations)",
    "mcp(ozon-selection/report_run_status)",
];

const RESEARCH_MCP_ACCESS_GRANTS: &[&str] = &[
    "mcp(ozon-selection/ping)",
    "mcp(ozon-selection/get_selection_preferences)",
    "mcp(ozon-selection/acquire_session_lock)",
    "mcp(ozon-selection/release_session_lock)",
    "mcp(ozon-selection/claim_research_task)",
    "mcp(ozon-selection/heartbeat_research_task)",
    "mcp(ozon-selection/get_credential)",
    "mcp(ozon-selection/get_product_history)",
    "mcp(ozon-selection/search_inventory)",
    "mcp(ozon-selection/save_snapshots)",
    "mcp(ozon-selection/submit_research_report)",
    "mcp(ozon-selection/fail_research_task)",
    "mcp(ozon-selection/report_run_status)",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConfigWriteResult {
    pub config_path: String,
    pub backup_path: Option<String>,
    pub generated_snippet: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillExportResult {
    pub target_dir: String,
    pub exported_skills: Vec<String>,
    pub files_copied: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationScheduleConfig {
    pub daily_hour: u8,
    pub daily_minute: u8,
    pub research_interval_minutes: u8,
    pub timezone: String,
}

impl Default for AutomationScheduleConfig {
    fn default() -> Self {
        Self {
            daily_hour: 7,
            daily_minute: 30,
            research_interval_minutes: 10,
            timezone: DEFAULT_TIMEZONE.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationFileWriteResult {
    pub sidecar_id: String,
    pub display_name: String,
    pub config_path: String,
    pub backup_path: Option<String>,
    pub schedule: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationsWriteResult {
    pub sidecars_dir: String,
    pub automations: Vec<AutomationFileWriteResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntigravitySetupStatus {
    pub config_dir: String,
    pub config_dir_exists: bool,
    pub mcp_configured: bool,
    pub mcp_path_matches: bool,
    pub mcp_configured_command: Option<String>,
    pub expected_bridge_path: String,
    pub skills_installed: bool,
    pub skills_up_to_date: bool,
    pub installed_skills: Vec<String>,
    pub daily_automation_installed: bool,
    pub daily_automation_schedule: Option<String>,
    pub daily_hour: u8,
    pub daily_minute: u8,
    pub research_automation_installed: bool,
    pub research_automation_schedule: Option<String>,
    pub research_interval_minutes: u8,
    pub timezone: String,
    pub all_ready: bool,
    pub needs_attention_reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OneClickSetupResult {
    pub mcp: McpConfigWriteResult,
    pub skills: SkillExportResult,
    pub automations: AutomationsWriteResult,
    pub status: AntigravitySetupStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntigravityTemplates {
    pub mcp_config_path: String,
    pub mcp_snippet: Value,
    pub skills_target_dir: String,
    pub sidecars_target_dir: String,
    pub daily_schedule: String,
    pub daily_prompt: String,
    pub research_schedule: String,
    pub research_prompt: String,
    pub model: String,
    pub model_label: String,
}

pub fn default_antigravity_config_dir() -> PathBuf {
    if let Some(base) = directories::UserDirs::new() {
        return base.home_dir().join(".gemini").join("config");
    }
    PathBuf::from(".gemini").join("config")
}

pub fn default_mcp_config_path() -> PathBuf {
    default_antigravity_config_dir().join("mcp_config.json")
}

pub fn default_skills_target_dir() -> PathBuf {
    default_antigravity_config_dir().join("skills")
}

pub fn default_sidecars_dir() -> PathBuf {
    default_antigravity_config_dir().join("sidecars")
}

pub fn build_mcp_server_entry(bridge_binary_path: &Path) -> Value {
    json!({
        "command": bridge_binary_path.to_string_lossy().to_string(),
        "args": ["--stdio"]
    })
}

pub fn build_templates(bridge_binary_path: &Path) -> AntigravityTemplates {
    let snippet = json!({
        "mcpServers": {
            "ozon-selection": build_mcp_server_entry(bridge_binary_path)
        }
    });
    AntigravityTemplates {
        mcp_config_path: default_mcp_config_path().to_string_lossy().to_string(),
        mcp_snippet: snippet,
        skills_target_dir: default_skills_target_dir().to_string_lossy().to_string(),
        sidecars_target_dir: default_sidecars_dir().to_string_lossy().to_string(),
        daily_schedule: DAILY_CRON_SCHEDULE.to_string(),
        daily_prompt: DAILY_PROMPT_TEMPLATE.to_string(),
        research_schedule: RESEARCH_CRON_SCHEDULE.to_string(),
        research_prompt: RESEARCH_PROMPT_TEMPLATE.to_string(),
        model: DEFAULT_AUTOMATION_MODEL.to_string(),
        model_label: DEFAULT_AUTOMATION_MODEL_LABEL.to_string(),
    }
}

/// Safely merges `ozon-selection` into `~/.gemini/config/mcp_config.json` (or custom path),
/// creating a timestamped backup of the existing file and preserving all other MCP servers.
pub fn write_mcp_config(
    config_path: &Path,
    bridge_binary_path: &Path,
) -> CoreResult<McpConfigWriteResult> {
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut backup_path: Option<String> = None;
    let mut root: Value = if config_path.exists() {
        let raw = fs::read_to_string(config_path)?;
        let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
        let bak = config_path.with_extension(format!("json.{stamp}.bak"));
        fs::copy(config_path, &bak)?;
        backup_path = Some(bak.to_string_lossy().to_string());

        let raw_trimmed = raw.trim_start_matches('\u{feff}').trim();
        if raw_trimmed.is_empty() {
            json!({})
        } else {
            serde_json::from_str(raw_trimmed).map_err(|e| {
                CoreError::Validation(format!(
                    "Existing mcp_config.json is invalid JSON (backed up to {}): {e}",
                    bak.display()
                ))
            })?
        }
    } else {
        json!({})
    };

    if !root.is_object() {
        return Err(CoreError::Validation(
            "mcp_config.json root must be a JSON object".to_string(),
        ));
    }

    let obj = root.as_object_mut().unwrap();
    if !obj.contains_key("mcpServers") || !obj["mcpServers"].is_object() {
        obj.insert("mcpServers".to_string(), json!({}));
    }

    let entry = build_mcp_server_entry(bridge_binary_path);
    obj["mcpServers"]
        .as_object_mut()
        .unwrap()
        .insert("ozon-selection".to_string(), entry.clone());

    let pretty = serde_json::to_string_pretty(&root)?;
    fs::write(config_path, pretty)?;

    Ok(McpConfigWriteResult {
        config_path: config_path.to_string_lossy().to_string(),
        backup_path,
        generated_snippet: json!({
            "mcpServers": {
                "ozon-selection": entry
            }
        }),
    })
}

/// Recursively copies bundled skill directories into `target_skills_dir`.
pub fn export_bundled_skills(
    bundled_skills_root: &Path,
    target_skills_dir: &Path,
) -> CoreResult<SkillExportResult> {
    export_skills_from_source(
        BundledSkillsSource::Directory(bundled_skills_root),
        target_skills_dir,
    )
}

fn validate_schedule_config(cfg: &AutomationScheduleConfig) -> CoreResult<AutomationScheduleConfig> {
    if cfg.daily_hour > 23 {
        return Err(CoreError::Validation(
            "每日选品小时数必须在 0–23 之间".to_string(),
        ));
    }
    if cfg.daily_minute > 59 {
        return Err(CoreError::Validation(
            "每日选品分钟数必须在 0–59 之间".to_string(),
        ));
    }
    if !matches!(cfg.research_interval_minutes, 5 | 10 | 15 | 20 | 30 | 60) {
        return Err(CoreError::Validation(
            "深度调研轮询间隔仅支持 5 / 10 / 15 / 20 / 30 / 60 分钟".to_string(),
        ));
    }
    let tz = cfg.timezone.trim();
    if tz.is_empty() || tz.chars().any(|c| c.is_whitespace()) {
        return Err(CoreError::Validation(
            "时区格式无效，请使用标准 IANA 时区（例如 Asia/Shanghai）".to_string(),
        ));
    }
    Ok(AutomationScheduleConfig {
        daily_hour: cfg.daily_hour,
        daily_minute: cfg.daily_minute,
        research_interval_minutes: cfg.research_interval_minutes,
        timezone: tz.to_string(),
    })
}

pub fn build_daily_cron_expr(cfg: &AutomationScheduleConfig) -> String {
    format!(
        "CRON_TZ={} {} {} * * *",
        cfg.timezone.trim(),
        cfg.daily_minute,
        cfg.daily_hour
    )
}

pub fn build_research_cron_expr(cfg: &AutomationScheduleConfig) -> String {
    if cfg.research_interval_minutes == 60 {
        format!("CRON_TZ={} 0 * * * *", cfg.timezone.trim())
    } else {
        format!(
            "CRON_TZ={} */{} * * * *",
            cfg.timezone.trim(),
            cfg.research_interval_minutes
        )
    }
}

fn write_single_sidecar_json(
    sidecars_dir: &Path,
    sidecar_id: &str,
    display_name: &str,
    description: &str,
    schedule: &str,
    prompt: &str,
    access_grants: &[&str],
) -> CoreResult<AutomationFileWriteResult> {
    let dir = sidecars_dir.join(sidecar_id);
    fs::create_dir_all(&dir)?;
    let path = dir.join("sidecar.json");

    let mut backup_path: Option<String> = None;
    if path.exists() {
        let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
        let bak = dir.join(format!("sidecar.json.{stamp}.bak"));
        fs::copy(&path, &bak)?;
        backup_path = Some(bak.to_string_lossy().to_string());
    }

    let payload = json!({
        "builtin": "schedule",
        "args": [
            schedule,
            "agentapi",
            "new-conversation",
            format!("--model={}", DEFAULT_AUTOMATION_MODEL),
            "--",
            prompt
        ],
        "restart_policy": "always",
        "display_name": display_name,
        "description": description,
        "agent_permissions": {
            "access_grants": access_grants
        }
    });

    let pretty = serde_json::to_string_pretty(&payload)?;
    fs::write(&path, pretty)?;

    Ok(AutomationFileWriteResult {
        sidecar_id: sidecar_id.to_string(),
        display_name: display_name.to_string(),
        config_path: path.to_string_lossy().to_string(),
        backup_path,
        schedule: schedule.to_string(),
        model: DEFAULT_AUTOMATION_MODEL.to_string(),
    })
}

/// Writes both Antigravity scheduled automation definitions (`sidecar.json`) under `sidecars_dir`.
/// Note: Intentionally does NOT modify Antigravity's internal enablement state; the user enables
/// the created automations from the Antigravity Automations dashboard.
pub fn write_antigravity_automations_in(
    sidecars_dir: &Path,
    cfg: &AutomationScheduleConfig,
) -> CoreResult<AutomationsWriteResult> {
    let cfg = validate_schedule_config(cfg)?;
    fs::create_dir_all(sidecars_dir)?;

    let daily_schedule = build_daily_cron_expr(&cfg);
    let daily_desc = format!(
        "每天 {:02}:{:02}（{}）自动运行 Ozon 每日选品，刷新观察池并将当日标杆推荐写回客户端。",
        cfg.daily_hour, cfg.daily_minute, cfg.timezone
    );
    let daily = write_single_sidecar_json(
        sidecars_dir,
        DAILY_SIDECAR_ID,
        DAILY_DISPLAY_NAME,
        &daily_desc,
        &daily_schedule,
        DAILY_PROMPT_TEMPLATE,
        DAILY_MCP_ACCESS_GRANTS,
    )?;

    let research_schedule = build_research_cron_expr(&cfg);
    let research_desc = if cfg.research_interval_minutes == 60 {
        format!(
            "每小时（{}）自动检查一次深度调研队列，领取待调研商品并生成结构化报告回写客户端。",
            cfg.timezone
        )
    } else {
        format!(
            "每 {} 分钟（{}）自动检查一次深度调研队列，领取待调研商品并生成结构化报告回写客户端。",
            cfg.research_interval_minutes, cfg.timezone
        )
    };
    let research = write_single_sidecar_json(
        sidecars_dir,
        RESEARCH_SIDECAR_ID,
        RESEARCH_DISPLAY_NAME,
        &research_desc,
        &research_schedule,
        RESEARCH_PROMPT_TEMPLATE,
        RESEARCH_MCP_ACCESS_GRANTS,
    )?;

    Ok(AutomationsWriteResult {
        sidecars_dir: sidecars_dir.to_string_lossy().to_string(),
        automations: vec![daily, research],
    })
}

pub fn write_antigravity_automations(
    cfg: &AutomationScheduleConfig,
) -> CoreResult<AutomationsWriteResult> {
    write_antigravity_automations_in(&default_sidecars_dir(), cfg)
}

fn normalize_path_for_compare(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').replace('\\', "/");
    #[cfg(windows)]
    {
        trimmed.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed
    }
}

fn extract_sidecar_schedule(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    val.get("args")?
        .as_array()?
        .first()?
        .as_str()
        .map(|s| s.to_string())
}

fn parse_tz_and_cron(schedule: &str) -> (Option<String>, Vec<&str>) {
    let parts: Vec<&str> = schedule.split_whitespace().collect();
    if let Some(first) = parts.first() {
        if let Some(tz) = first.strip_prefix("CRON_TZ=").or_else(|| first.strip_prefix("TZ=")) {
            return (Some(tz.to_string()), parts[1..].to_vec());
        }
    }
    (None, parts)
}

fn parse_daily_time_from_schedule(schedule: &str) -> (Option<String>, Option<(u8, u8)>) {
    let (tz, fields) = parse_tz_and_cron(schedule);
    if fields.len() >= 2 {
        if let (Ok(min), Ok(hour)) = (fields[0].parse::<u8>(), fields[1].parse::<u8>()) {
            if min <= 59 && hour <= 23 {
                return (tz, Some((hour, min)));
            }
        }
    }
    (tz, None)
}

fn parse_research_interval_from_schedule(schedule: &str) -> (Option<String>, Option<u8>) {
    let (tz, fields) = parse_tz_and_cron(schedule);
    if fields.len() >= 2 {
        if let Some(step) = fields[0].strip_prefix("*/") {
            if let Ok(mins) = step.parse::<u8>() {
                if matches!(mins, 5 | 10 | 15 | 20 | 30) {
                    return (tz, Some(mins));
                }
            }
        } else if fields[0] == "0" && fields[1] == "*" {
            return (tz, Some(60));
        }
    }
    (tz, None)
}

/// Inspects local Antigravity configuration (`mcp_config.json`, `skills/`, and `sidecars/`)
/// without modifying any files, returning plain-language health status for the UI.
pub fn inspect_antigravity_setup_with_source(
    config_dir: &Path,
    bridge_binary_path: &Path,
    skills_source: BundledSkillsSource<'_>,
) -> AntigravitySetupStatus {
    let expected_bridge = bridge_binary_path.to_string_lossy().to_string();
    let config_dir_exists = config_dir.exists()
        || config_dir
            .parent()
            .map(|p| p.exists())
            .unwrap_or(false);

    // 1. Inspect MCP config
    let mcp_path = config_dir.join("mcp_config.json");
    let mcp_configured_command = fs::read_to_string(&mcp_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| {
            v.get("mcpServers")?
                .get("ozon-selection")?
                .get("command")?
                .as_str()
                .map(|s| s.to_string())
        });
    let mcp_configured = mcp_configured_command.is_some();
    let mcp_path_matches = mcp_configured_command
        .as_deref()
        .map(|cmd| normalize_path_for_compare(cmd) == normalize_path_for_compare(&expected_bridge))
        .unwrap_or(false);

    // 2. Inspect installed skills vs bundled skills
    let skills_dir = config_dir.join("skills");
    let (installed_skills, skills_installed, skills_up_to_date) =
        inspect_skills_against_source(&skills_dir, skills_source);

    // 3. Inspect scheduled automations (sidecars)
    let sidecars_dir = config_dir.join("sidecars");
    let daily_path = sidecars_dir.join(DAILY_SIDECAR_ID).join("sidecar.json");
    let research_path = sidecars_dir.join(RESEARCH_SIDECAR_ID).join("sidecar.json");

    let daily_automation_schedule = extract_sidecar_schedule(&daily_path);
    let daily_automation_installed = daily_automation_schedule.is_some();

    let research_automation_schedule = extract_sidecar_schedule(&research_path);
    let research_automation_installed = research_automation_schedule.is_some();

    let mut daily_hour = 7u8;
    let mut daily_minute = 30u8;
    let mut research_interval_minutes = 10u8;
    let mut timezone = DEFAULT_TIMEZONE.to_string();

    if let Some(sched) = daily_automation_schedule.as_deref() {
        let (tz, hm) = parse_daily_time_from_schedule(sched);
        if let Some(z) = tz {
            timezone = z;
        }
        if let Some((h, m)) = hm {
            daily_hour = h;
            daily_minute = m;
        }
    }
    if let Some(sched) = research_automation_schedule.as_deref() {
        let (tz, interval) = parse_research_interval_from_schedule(sched);
        if timezone == DEFAULT_TIMEZONE {
            if let Some(z) = tz {
                timezone = z;
            }
        }
        if let Some(mins) = interval {
            research_interval_minutes = mins;
        }
    }

    let mut needs_attention_reasons = Vec::new();
    if !mcp_configured {
        needs_attention_reasons.push("尚未配置 AI 助手数据连接".to_string());
    } else if !mcp_path_matches {
        needs_attention_reasons
            .push("客户端安装位置已变动，建议一键更新 AI 助手连接路径".to_string());
    }
    if !skills_installed {
        needs_attention_reasons.push("尚未安装选品与深度调研执行方案".to_string());
    } else if !skills_up_to_date {
        needs_attention_reasons.push("内置选品方案有新版本，点击一键同步即可升级".to_string());
    }
    if !daily_automation_installed || !research_automation_installed {
        needs_attention_reasons.push("自动定时任务尚未创建，点击一键配置自动生成".to_string());
    }

    let all_ready = mcp_configured
        && mcp_path_matches
        && skills_installed
        && skills_up_to_date
        && daily_automation_installed
        && research_automation_installed;

    AntigravitySetupStatus {
        config_dir: config_dir.to_string_lossy().to_string(),
        config_dir_exists,
        mcp_configured,
        mcp_path_matches,
        mcp_configured_command,
        expected_bridge_path: expected_bridge,
        skills_installed,
        skills_up_to_date,
        installed_skills,
        daily_automation_installed,
        daily_automation_schedule,
        daily_hour,
        daily_minute,
        research_automation_installed,
        research_automation_schedule,
        research_interval_minutes,
        timezone,
        all_ready,
        needs_attention_reasons,
    }
}

pub fn inspect_antigravity_setup_in(
    config_dir: &Path,
    bridge_binary_path: &Path,
    bundled_skills_root: &Path,
) -> AntigravitySetupStatus {
    inspect_antigravity_setup_with_source(
        config_dir,
        bridge_binary_path,
        BundledSkillsSource::Directory(bundled_skills_root),
    )
}

pub fn inspect_antigravity_setup(
    bridge_binary_path: &Path,
    bundled_skills_root: &Path,
) -> AntigravitySetupStatus {
    inspect_antigravity_setup_in(
        &default_antigravity_config_dir(),
        bridge_binary_path,
        bundled_skills_root,
    )
}

pub fn inspect_antigravity_setup_from_source(
    bridge_binary_path: &Path,
    skills_source: BundledSkillsSource<'_>,
) -> AntigravitySetupStatus {
    inspect_antigravity_setup_with_source(
        &default_antigravity_config_dir(),
        bridge_binary_path,
        skills_source,
    )
}

/// Runs the complete one-click setup: writes MCP config, exports bundled skills, writes
/// both scheduled automations, and returns a refreshed live inspection status.
pub fn run_one_click_setup_with_source(
    config_dir: &Path,
    bridge_binary_path: &Path,
    skills_source: BundledSkillsSource<'_>,
    cfg: &AutomationScheduleConfig,
) -> CoreResult<OneClickSetupResult> {
    let mcp = write_mcp_config(&config_dir.join("mcp_config.json"), bridge_binary_path)?;
    let skills = export_skills_from_source(skills_source, &config_dir.join("skills"))?;
    let automations = write_antigravity_automations_in(&config_dir.join("sidecars"), cfg)?;
    let status = inspect_antigravity_setup_with_source(config_dir, bridge_binary_path, skills_source);

    Ok(OneClickSetupResult {
        mcp,
        skills,
        automations,
        status,
    })
}

pub fn run_one_click_setup_in(
    config_dir: &Path,
    bridge_binary_path: &Path,
    bundled_skills_root: &Path,
    cfg: &AutomationScheduleConfig,
) -> CoreResult<OneClickSetupResult> {
    run_one_click_setup_with_source(
        config_dir,
        bridge_binary_path,
        BundledSkillsSource::Directory(bundled_skills_root),
        cfg,
    )
}

pub fn run_one_click_setup(
    bridge_binary_path: &Path,
    bundled_skills_root: &Path,
    cfg: &AutomationScheduleConfig,
) -> CoreResult<OneClickSetupResult> {
    run_one_click_setup_in(
        &default_antigravity_config_dir(),
        bridge_binary_path,
        bundled_skills_root,
        cfg,
    )
}

pub fn run_one_click_setup_from_source(
    bridge_binary_path: &Path,
    skills_source: BundledSkillsSource<'_>,
    cfg: &AutomationScheduleConfig,
) -> CoreResult<OneClickSetupResult> {
    run_one_click_setup_with_source(
        &default_antigravity_config_dir(),
        bridge_binary_path,
        skills_source,
        cfg,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_merge_mcp_config_preserves_existing_and_backs_up() {
        let dir = tempdir().unwrap();
        let cfg = dir.path().join("mcp_config.json");
        fs::write(
            &cfg,
            r#"{"mcpServers":{"existing-tool":{"command":"node","args":["a.js"]}}}"#,
        )
        .unwrap();

        let bin = PathBuf::from("/Applications/Ozon.app/Contents/MacOS/ozon-sel-mcp");
        let res = write_mcp_config(&cfg, &bin).unwrap();
        assert!(res.backup_path.is_some());
        assert!(Path::new(res.backup_path.as_ref().unwrap()).exists());

        let parsed: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(parsed["mcpServers"]["existing-tool"].is_object());
        assert_eq!(
            parsed["mcpServers"]["ozon-selection"]["args"][0],
            "--stdio"
        );
    }

    #[test]
    fn test_export_bundled_skills() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src_skills");
        fs::create_dir_all(src.join("seerfar-ozon-product-selection/references")).unwrap();
        fs::create_dir_all(src.join("ozon-deep-research/scripts")).unwrap();
        fs::write(src.join("seerfar-ozon-product-selection/SKILL.md"), "daily").unwrap();
        fs::write(src.join("ozon-deep-research/SKILL.md"), "research").unwrap();

        let dst = dir.path().join("dst_skills");
        let res = export_bundled_skills(&src, &dst).unwrap();
        assert_eq!(res.exported_skills.len(), 2);
        assert_eq!(res.files_copied, 2);
        assert!(dst.join("ozon-deep-research/SKILL.md").exists());
    }

    #[test]
    fn test_one_click_setup_writes_all_and_inspects_green() {
        let dir = tempdir().unwrap();
        let config_dir = dir.path().join("config");
        let bundled = dir.path().join("bundled_skills");
        fs::create_dir_all(bundled.join("seerfar-ozon-product-selection")).unwrap();
        fs::create_dir_all(bundled.join("ozon-deep-research")).unwrap();
        fs::write(
            bundled.join("seerfar-ozon-product-selection/SKILL.md"),
            "# daily v2.1\n",
        )
        .unwrap();
        fs::write(
            bundled.join("ozon-deep-research/SKILL.md"),
            "# research v2.1\n",
        )
        .unwrap();

        let bridge = PathBuf::from("/opt/ozon/ozon-sel-mcp");
        let schedule = AutomationScheduleConfig {
            daily_hour: 8,
            daily_minute: 15,
            research_interval_minutes: 30,
            timezone: "Asia/Shanghai".to_string(),
        };

        let result = run_one_click_setup_in(&config_dir, &bridge, &bundled, &schedule).unwrap();
        assert!(result.status.all_ready);
        assert!(result.status.needs_attention_reasons.is_empty());
        assert_eq!(result.status.daily_hour, 8);
        assert_eq!(result.status.daily_minute, 15);
        assert_eq!(result.status.research_interval_minutes, 30);
        assert_eq!(result.status.timezone, "Asia/Shanghai");
        assert_eq!(result.automations.automations.len(), 2);

        let daily_json: Value = serde_json::from_str(
            &fs::read_to_string(
                config_dir
                    .join("sidecars")
                    .join(DAILY_SIDECAR_ID)
                    .join("sidecar.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(daily_json["builtin"], "schedule");
        assert_eq!(daily_json["restart_policy"], "always");
        assert_eq!(daily_json["args"][0], "CRON_TZ=Asia/Shanghai 15 8 * * *");
        assert_eq!(daily_json["args"][3], "--model=gemini-4-neon-high");
        assert_eq!(daily_json["args"][4], "--");
        assert!(daily_json["args"][5]
            .as_str()
            .unwrap_or_default()
            .contains("get_selection_preferences"));
        assert!(daily_json["args"][5]
            .as_str()
            .unwrap_or_default()
            .contains("选品偏好"));
        let grants = daily_json["agent_permissions"]["access_grants"]
            .as_array()
            .unwrap();
        assert!(grants
            .iter()
            .any(|v| v == "mcp(ozon-selection/save_recommendations)"));
        assert!(grants
            .iter()
            .any(|v| v == "mcp(ozon-selection/get_selection_preferences)"));

        // Re-running creates backup of existing sidecar.json
        let second =
            write_antigravity_automations_in(&config_dir.join("sidecars"), &schedule).unwrap();
        assert!(second.automations[0].backup_path.is_some());
    }

    #[test]
    fn test_inspect_detects_path_drift_and_outdated_skills() {
        let dir = tempdir().unwrap();
        let config_dir = dir.path().join("config");
        let bundled = dir.path().join("bundled_skills");
        fs::create_dir_all(bundled.join("seerfar-ozon-product-selection")).unwrap();
        fs::create_dir_all(bundled.join("ozon-deep-research")).unwrap();
        fs::write(
            bundled.join("seerfar-ozon-product-selection/SKILL.md"),
            "# daily v2.1\n",
        )
        .unwrap();
        fs::write(
            bundled.join("ozon-deep-research/SKILL.md"),
            "# research v2.1\n",
        )
        .unwrap();

        let old_bridge = PathBuf::from("/old/path/ozon-sel-mcp");
        run_one_click_setup_in(
            &config_dir,
            &old_bridge,
            &bundled,
            &AutomationScheduleConfig::default(),
        )
        .unwrap();

        // Simulate app upgrade (newer skill text) + app moved to new install path
        fs::write(
            bundled.join("seerfar-ozon-product-selection/SKILL.md"),
            "# daily v2.2\n",
        )
        .unwrap();
        let new_bridge = PathBuf::from("/new/path/ozon-sel-mcp");
        let status = inspect_antigravity_setup_in(&config_dir, &new_bridge, &bundled);
        assert!(status.mcp_configured);
        assert!(!status.mcp_path_matches);
        assert!(status.skills_installed);
        assert!(!status.skills_up_to_date);
        assert!(!status.all_ready);
        assert_eq!(status.needs_attention_reasons.len(), 2);
    }
}
