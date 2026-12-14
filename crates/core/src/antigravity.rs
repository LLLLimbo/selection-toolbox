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

pub const DAILY_PROMPT_TEMPLATE: &str = r#"使用 seerfar-ozon-product-selection Skill，按其中的步骤完成今天的 Ozon 每日选品。
要点：
- 先调用 ozon-selection 的 ping 和 get_run_context；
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
pub struct AntigravityTemplates {
    pub mcp_config_path: String,
    pub mcp_snippet: Value,
    pub skills_target_dir: String,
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

        if raw.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&raw).map_err(|e| {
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
    if !bundled_skills_root.exists() {
        return Err(CoreError::NotFound(format!(
            "Bundled skills directory not found: {}",
            bundled_skills_root.display()
        )));
    }
    fs::create_dir_all(target_skills_dir)?;

    let skill_names = ["seerfar-ozon-product-selection", "ozon-deep-research"];
    let mut exported = Vec::new();
    let mut files_copied = 0usize;

    for name in skill_names {
        let src = bundled_skills_root.join(name);
        if !src.exists() {
            continue;
        }
        let dst = target_skills_dir.join(name);
        files_copied += copy_dir_recursive(&src, &dst)?;
        exported.push(name.to_string());
    }

    if exported.is_empty() {
        return Err(CoreError::NotFound(
            "No bundled Ozon skills found to export".to_string(),
        ));
    }

    Ok(SkillExportResult {
        target_dir: target_skills_dir.to_string_lossy().to_string(),
        exported_skills: exported,
        files_copied,
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> CoreResult<usize> {
    fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if file_type.is_dir() {
            count += copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dst_path)?;
            count += 1;
        }
    }
    Ok(count)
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
}
