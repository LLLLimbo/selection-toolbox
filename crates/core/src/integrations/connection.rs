use super::files::{read_file, FilePlan};
use super::{Assistant, ConnectorId, McpConfigWriteResult};
use crate::error::{CoreError, CoreResult};
use chrono::Utc;
use serde_json::{json, Value};
use std::path::Path;

pub fn server_entry(assistant: Assistant, bridge: &Path) -> Value {
    if assistant.is_workbuddy() {
        json!({
            "type": "stdio",
            "command": bridge.to_string_lossy(),
            "args": ["--stdio", "--assistant", assistant.id()]
        })
    } else {
        // Preserve the command line used by pre-existing Antigravity installations.
        json!({ "command": bridge.to_string_lossy(), "args": ["--stdio"] })
    }
}

pub fn bound_entry(assistant: Assistant, bridge: &Path, connection: &ConnectorId) -> Value {
    let mut entry = server_entry(assistant, bridge);
    entry["args"] = json!([
        "--stdio",
        "--assistant",
        assistant.id(),
        "--connection",
        connection.as_str()
    ]);
    entry
}

pub(super) fn managed_entry(
    assistant: Assistant,
    bridge: &Path,
    link: Option<&ConnectorId>,
) -> (String, Value) {
    match link {
        Some(link) => (link.name(), bound_entry(assistant, bridge, link)),
        None => ("ozon-selection".into(), server_entry(assistant, bridge)),
    }
}

fn parse_config(path: &Path, contents: &[u8]) -> CoreResult<Value> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("MCP 配置文件");
    let raw = std::str::from_utf8(contents).map_err(|_| {
        CoreError::Validation(format!("{name} 需要使用 UTF-8 编码，已保留原文件。"))
    })?;
    let raw = raw.trim_start_matches('\u{feff}');
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    let root: Value = serde_json::from_str(raw).map_err(|err| {
        CoreError::Validation(format!(
            "{name} 第 {} 行第 {} 列的 JSON 格式有误。已保留原文件，请修复后重试。",
            err.line(),
            err.column()
        ))
    })?;
    if !root.is_object() || root.get("mcpServers").is_some_and(|v| !v.is_object()) {
        return Err(CoreError::Validation(format!(
            "{name} 的根节点和 mcpServers 必须是 JSON 对象。已保留原文件，请修复后重试。"
        )));
    }
    Ok(root)
}

fn normalized(command: &str) -> String {
    let path = command.trim().trim_matches('"').replace('\\', "/");
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path
    }
}

pub(crate) fn inspect_connection(
    path: &Path,
    assistant: Assistant,
    bridge: &Path,
    link: Option<&ConnectorId>,
) -> (Option<String>, bool) {
    let Ok(Some(bytes)) = read_file(path) else {
        return (None, false);
    };
    let Ok(root) = parse_config(path, &bytes) else {
        return (None, false);
    };
    let (name, expected) = managed_entry(assistant, bridge, link);
    let entry = &root["mcpServers"][name];
    let command = entry["command"].as_str().map(str::to_owned);
    (command, matches_entry(entry, &expected, bridge))
}

fn matches_entry(entry: &Value, expected: &Value, bridge: &Path) -> bool {
    entry["command"]
        .as_str()
        .is_some_and(|s| normalized(s) == normalized(&bridge.to_string_lossy()))
        && entry["args"] == expected["args"]
        && entry.get("type").is_none_or(|v| v == "stdio")
        && entry["disabled"] != true
        && entry["enabled"] != false
}

/// Replace only the managed server. A malformed config never turns into an empty server list.
pub fn write_connection(
    path: &Path,
    assistant: Assistant,
    bridge: &Path,
) -> CoreResult<McpConfigWriteResult> {
    let mut plan = FilePlan::default();
    let result = prepare_connection(&mut plan, path, assistant, bridge, None)?;
    plan.commit()?;
    Ok(result)
}

pub(crate) fn prepare_connection(
    plan: &mut FilePlan,
    path: &Path,
    assistant: Assistant,
    bridge: &Path,
    link: Option<&ConnectorId>,
) -> CoreResult<McpConfigWriteResult> {
    let bytes = read_file(path)?;
    let mut root = parse_config(path, bytes.as_deref().unwrap_or_default())?;
    let (name, entry) = managed_entry(assistant, bridge, link);
    let mut result = McpConfigWriteResult {
        config_path: path.display().to_string(),
        backup_path: None,
        generated_snippet: json!({ "mcpServers": { (name.clone()): entry } }),
    };
    if matches_entry(&root["mcpServers"][&name], &entry, bridge) {
        return Ok(result);
    }
    root["mcpServers"][name] = entry;
    let backup = bytes.as_ref().map(|_| {
        let stamp = Utc::now().format("%Y%m%dT%H%M%S%fZ");
        path.with_extension(format!("json.{stamp}.bak"))
    });
    result.backup_path = backup.as_ref().map(|path| path.display().to_string());
    plan.add(
        path.to_owned(),
        bytes,
        serde_json::to_vec_pretty(&root)?,
        backup,
    );
    Ok(result)
}
