use auto_launch::AutoLaunchBuilder;
use std::path::{Path, PathBuf};

pub fn app_title() -> &'static str {
    if cfg!(debug_assertions) {
        "Ozon 智能选品 · 开发版"
    } else {
        "Ozon 智能选品"
    }
}

pub fn resolve_data_dir() -> PathBuf {
    let root = directories::ProjectDirs::from("com", "OzonSelection", "Toolbox")
        .map(|dirs| dirs.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("ozon_selection_data"));
    if cfg!(debug_assertions) {
        root.join("development")
    } else {
        root
    }
}

pub fn load_or_create_device_id(data_dir: &Path) -> String {
    let id_file = data_dir.join("device_id");
    if let Ok(existing) = std::fs::read_to_string(&id_file) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let _ = std::fs::create_dir_all(data_dir);
    let new_id = format!("dev_{}", uuid::Uuid::new_v4().simple());
    let _ = std::fs::write(&id_file, &new_id);
    new_id
}

pub fn local_hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Desktop".to_string())
}

pub fn resolve_bundled_skills_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("skills"));
            candidates.push(dir.join("skills"));
            // macOS .app/Contents/MacOS/exe -> ../Resources/skills
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources").join("skills"));
            }
        }
    }
    #[cfg(debug_assertions)]
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("resources")
            .join("skills"),
    );
    candidates.push(PathBuf::from("resources/skills"));

    for path in &candidates {
        if path.join("seerfar-ozon-product-selection").exists() {
            return path.clone();
        }
    }
    for path in candidates {
        if path.exists() {
            return path;
        }
    }
    PathBuf::from("resources/skills")
}

pub fn resolve_bridge_binary_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            #[cfg(windows)]
            let candidate = dir.join("ozon-sel-mcp.exe");
            #[cfg(not(windows))]
            let candidate = dir.join("ozon-sel-mcp");
            return candidate;
        }
    }
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\Program Files\OzonSelection\ozon-sel-mcp.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/Applications/OzonSelection.app/Contents/MacOS/ozon-sel-mcp")
    }
}

pub fn open_local_path(path: impl AsRef<Path>) -> anyhow::Result<()> {
    open::that_detached(path.as_ref()).map_err(|e| anyhow::anyhow!("无法打开本地路径：{}", e))
}

pub fn open_external_url(url: &str) -> anyhow::Result<()> {
    open::that_detached(url).map_err(|e| anyhow::anyhow!("无法打开链接：{}", e))
}

pub fn send_desktop_notification(title: &str, body: &str) {
    if notify_rust::Notification::new()
        .summary(title)
        .body(body)
        .appname("OzonSelection")
        .show()
        .is_err()
    {
        tracing::debug!("Desktop notification failed");
    }
}

pub fn apply_autostart(enabled: bool) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy().to_string();
    let mut builder = AutoLaunchBuilder::new();
    builder
        .set_app_name(if cfg!(debug_assertions) {
            "OzonSelectionDev"
        } else {
            "OzonSelection"
        })
        .set_app_path(&exe_str)
        .set_args(&["--minimized"]);
    #[cfg(target_os = "macos")]
    builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);

    let auto = builder
        .build()
        .map_err(|e| anyhow::anyhow!("开机自启配置失败: {e}"))?;
    if enabled {
        auto.enable()
            .map_err(|e| anyhow::anyhow!("启用开机自启失败: {e}"))?;
    } else if auto.is_enabled().unwrap_or(false) {
        auto.disable()
            .map_err(|e| anyhow::anyhow!("关闭开机自启失败: {e}"))?;
    }
    Ok(())
}
