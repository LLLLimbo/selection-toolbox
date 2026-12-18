use ozon_sel_core::integrations::{
    inspect, install, task_instructions, write_connection, Assistant, AutomationScheduleConfig,
    BundledSkillsSource, InstallPart, SKILL_NAMES,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
use tempfile::tempdir;

fn skills() -> BundledSkillsSource<'static> {
    BundledSkillsSource::Directory(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../resources/skills"
    )))
}

#[test]
fn installations_are_separate_and_repeatable() {
    let home = tempdir().unwrap();
    let root = home.path();
    let bridge = root.join("选品 toolbox").join("ozon-sel-mcp.exe");
    fs::create_dir_all(bridge.parent().unwrap()).unwrap();
    fs::write(&bridge, []).unwrap();
    let ag = Assistant::Antigravity.config_dir_in(root);
    fs::create_dir_all(&ag).unwrap();
    fs::write(ag.join("mcp_config.json"), "unchanged").unwrap();

    for (assistant, folder, id) in [
        (Assistant::WorkBuddyCn, ".workbuddy", "workbuddy-cn"),
        (Assistant::WorkBuddyIntl, ".workbuddy-ai", "workbuddy-intl"),
    ] {
        let dir = assistant.config_dir_in(root);
        assert_eq!(dir, root.join(folder));
        assert!(!dir.exists());
        let before = inspect(assistant, &dir, &bridge, skills(), Default::default());
        assert!(!before.detected && !before.mcp_configured && !before.skills_installed);
        assert!(!dir.exists());

        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("last-launch.json"), "{}").unwrap();
        let original = "\u{feff}{\"mcpServers\":{\"other\":{\"command\":\"other-tool\"}},\"extra\":[2]}";
        let mcp = dir.join("mcp.json");
        fs::write(&mcp, original).unwrap();
        let cfg = AutomationScheduleConfig {
            daily_hour: 8,
            daily_minute: 7,
            ..Default::default()
        };
        let status = install(assistant, &dir, &bridge, skills(), cfg.clone(), InstallPart::All).unwrap();
        assert!(status.detected && status.attention().is_none());
        assert_eq!(status.task_files, None);
        assert_eq!(status.schedule.research_interval_minutes, 60);
        let parsed: Value = serde_json::from_slice(&fs::read(&mcp).unwrap()).unwrap();
        assert_eq!(parsed["extra"], json!([2]));
        assert_eq!(parsed["mcpServers"]["other"]["command"], "other-tool");
        let entry = &parsed["mcpServers"]["ozon-selection"];
        assert_eq!(entry["args"], json!(["--stdio", "--assistant", id]));
        assert_eq!(entry["command"], bridge.to_string_lossy().as_ref());
        assert_eq!(entry["type"], "stdio");
        assert!(entry.get("env").is_none());
        for skill in SKILL_NAMES {
            assert!(dir.join("skills").join(skill).join("SKILL.md").is_file());
            assert!(dir
                .join("skills")
                .join(skill)
                .join("references/mcp-contract.md")
                .is_file());
        }
        assert!(!dir.join("sidecars").exists());
        assert!(!dir.join("workbuddy.db").exists());
        let script = dir.join("skills/ozon-deep-research/scripts/keyword_trend_hook.js");
        fs::remove_file(&script).unwrap();
        assert!(!inspect(assistant, &dir, &bridge, skills(), cfg.clone()).skills_up_to_date);
        install(assistant, &dir, &bridge, skills(), cfg.clone(), InstallPart::All).unwrap();
        assert!(script.is_file());
        let backups = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "bak"))
            .collect::<Vec<_>>();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(&backups[0]).unwrap(), original);

        let text = task_instructions(assistant, &cfg).unwrap();
        for needle in [
            "08:07",
            "Asia/Shanghai",
            "每隔 1 小时",
            "FREQ=DAILY;BYHOUR=8;BYMINUTE=7",
            "FREQ=HOURLY;INTERVAL=1",
            "connectorIds",
            "prompt",
            "get_selection_preferences",
            "5 件",
            "不要重复创建",
            "本机",
            assistant.label(),
            SKILL_NAMES[0],
            SKILL_NAMES[1],
        ] {
            assert!(text.contains(needle), "{needle}");
        }
        assert_eq!(text.matches("用内置技能功能加载").count(), 2);
        assert_eq!(text.matches("FREQ=").count(), 2);
        assert!(!text.contains("Antigravity") && !text.contains("gemini-"));
        assert!(!text.contains(bridge.to_str().unwrap()));
    }
    assert_eq!(
        fs::read_to_string(ag.join("mcp_config.json")).unwrap(),
        "unchanged"
    );
    let intl = Assistant::WorkBuddyIntl.config_dir_in(root);
    fs::copy(intl.join("mcp.json"), root.join(".workbuddy/mcp.json")).unwrap();
    let drift = inspect(
        Assistant::WorkBuddyCn,
        &root.join(".workbuddy"),
        &bridge,
        skills(),
        Default::default(),
    );
    assert!(drift.mcp_configured && !drift.mcp_matches);
}

#[test]
fn invalid_input_never_replaces_an_existing_config() {
    let home = tempdir().unwrap();
    let dir = home.path();
    let assistant = Assistant::WorkBuddyCn;
    let path = dir.join("mcp.json");
    let bridge = dir.join("bridge.exe");
    for bad in [
        "{",
        "[]",
        "null",
        r#"{"mcpServers":["other"]}"#,
        r#"{"mcpServers":null}"#,
    ] {
        fs::write(&path, bad).unwrap();
        assert!(write_connection(&path, assistant, &bridge).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }
    fs::write(&path, "\n{bad").unwrap();
    let error = write_connection(&path, assistant, &bridge).unwrap_err();
    assert!(error.to_string().contains("mcp.json 第 2 行第 2 列"));
    assert!(!error.to_string().contains("key must be a string"));
    fs::write(&path, "{}").unwrap();
    assert!(install(
        assistant,
        dir,
        &bridge,
        skills(),
        Default::default(),
        InstallPart::All
    )
    .is_err());
    fs::write(&bridge, []).unwrap();
    let invalid = AutomationScheduleConfig {
        daily_hour: 24,
        ..Default::default()
    };
    assert!(install(
        assistant,
        dir,
        &bridge,
        skills(),
        invalid.clone(),
        InstallPart::All
    )
    .is_err());
    assert!(task_instructions(assistant, &invalid).is_err());
    let invalid_zone = AutomationScheduleConfig {
        timezone: "Mars/Unknown".into(),
        ..Default::default()
    };
    assert!(task_instructions(assistant, &invalid_zone).is_err());
    assert!(install(
        assistant,
        dir,
        &bridge,
        skills(),
        Default::default(),
        InstallPart::AntigravityTasks
    )
    .is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "{}");
    assert!(!dir.join("skills").exists() && !dir.join("sidecars").exists());
}

#[test]
fn incomplete_bundles_and_unwritable_targets_leave_existing_files_intact() {
    let home = tempdir().unwrap();
    let dir = home.path();
    let bridge = dir.join("bridge.exe");
    fs::write(&bridge, []).unwrap();
    let mcp = dir.join("mcp.json");
    fs::write(&mcp, r#"{"existing":true}"#).unwrap();
    let assistant = Assistant::WorkBuddyIntl;
    let bundle = dir.join("incomplete");
    fs::create_dir_all(bundle.join(SKILL_NAMES[0])).unwrap();
    fs::write(bundle.join(SKILL_NAMES[0]).join("SKILL.md"), "partial").unwrap();
    let partial = BundledSkillsSource::Directory(&bundle);
    let apply = |source| {
        install(
            assistant,
            dir,
            &bridge,
            source,
            Default::default(),
            InstallPart::All,
        )
    };
    assert!(apply(partial).is_err());
    assert_eq!(fs::read_to_string(&mcp).unwrap(), r#"{"existing":true}"#);
    assert!(!dir.join("skills").exists());

    let target = dir.join("skills").join(SKILL_NAMES[1]);
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("scripts"), "user file blocks a directory").unwrap();
    assert!(apply(skills()).is_err());
    assert_eq!(fs::read_to_string(mcp).unwrap(), r#"{"existing":true}"#);
    assert_eq!(
        fs::read_to_string(target.join("scripts")).unwrap(),
        "user file blocks a directory"
    );
    assert!(!target.join("SKILL.md").exists());
}

#[test]
fn updates_preserve_unrelated_settings_files_and_backup_customized_skill() {
    let home = tempdir().unwrap();
    let dir = home.path();
    let bridge = dir.join("bridge.exe");
    fs::write(&bridge, []).unwrap();
    let assistant = Assistant::WorkBuddyCn;
    let mcp = dir.join("mcp.json");
    let apply = || {
        install(
            assistant,
            dir,
            &bridge,
            skills(),
            Default::default(),
            InstallPart::All,
        )
    };
    apply().unwrap();
    let mut custom: Value = serde_json::from_slice(&fs::read(&mcp).unwrap()).unwrap();
    custom["mcpServers"]["ozon-selection"]["timeout"] = json!(90);
    let config = serde_json::to_vec(&custom).unwrap();
    fs::write(&mcp, &config).unwrap();
    let folder = dir.join("skills").join(SKILL_NAMES[0]);
    fs::write(folder.join("SKILL.md"), "customized").unwrap();
    fs::write(folder.join("notes.txt"), "keep me").unwrap();
    assert!(apply().unwrap().skills_up_to_date);
    assert_eq!(fs::read(&mcp).unwrap(), config);
    assert_eq!(fs::read_to_string(folder.join("notes.txt")).unwrap(), "keep me");
    let backups = dir.join(".ozon-skill-backups");
    let snapshot = fs::read_dir(&backups).unwrap().next().unwrap().unwrap().path();
    assert_eq!(
        fs::read_to_string(snapshot.join(SKILL_NAMES[0]).join("SKILL.md")).unwrap(),
        "customized"
    );
    apply().unwrap();
    assert_eq!(fs::read_dir(backups).unwrap().count(), 1);
    assert!(
        !inspect(
            assistant,
            dir,
            &bridge,
            BundledSkillsSource::Embedded(&[]),
            Default::default()
        )
        .skills_up_to_date
    );
}

#[test]
fn advanced_actions_keep_mcp_and_skills_independent() {
    let home = tempdir().unwrap();
    let bridge = home.path().join("bridge.exe");
    let assistant = Assistant::WorkBuddyIntl;
    let dir = assistant.config_dir_in(home.path());
    let apply = |part| install(assistant, &dir, &bridge, skills(), Default::default(), part);
    let skills_only = apply(InstallPart::Skills).unwrap();
    assert!(skills_only.skills_up_to_date && !skills_only.mcp_configured);
    assert!(!dir.join("mcp.json").exists());
    fs::write(&bridge, []).unwrap();
    let source = dir.join("skills").join(SKILL_NAMES[1]).join("SKILL.md");
    fs::write(&source, "customized").unwrap();
    let connection = apply(InstallPart::Connection).unwrap();
    assert!(connection.mcp_matches && !connection.skills_up_to_date);
    assert_eq!(fs::read_to_string(source).unwrap(), "customized");
}

#[tokio::test]
async fn upgrading_keeps_existing_antigravity_jobs_and_locks() {
    use ozon_sel_core::{credentials::MemorySecretStore, db::Database, service::AppService};
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let path = dir.path().join("previous.db");
    let previous = SqlitePoolOptions::new()
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    let mut baseline = sqlx::migrate!("./migrations");
    baseline.migrations.to_mut().retain(|m| m.version < 3);
    baseline.run(&previous).await.unwrap();
    sqlx::query(
        "INSERT INTO session_locks (system, holder, until_epoch, updated_at)
                 VALUES ('seerfar', 'legacy-job', ?, datetime('now'))",
    )
    .bind(chrono::Utc::now().timestamp() + 600)
    .execute(&previous)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO cron_heartbeats (job_type,last_seen_at,last_tool,last_status)
                 VALUES ('daily', ?, 'save_recommendations', 'ok')",
    )
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(&previous)
    .await
    .unwrap();
    previous.close().await;

    let db = Database::open(&path).await.unwrap();
    let lock: (String, i64) =
        sqlx::query_as("SELECT holder, research_claims FROM session_locks WHERE system = 'seerfar'")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(lock, ("legacy-job".to_string(), 0));
    let service = AppService::new(db, Arc::new(MemorySecretStore::new()), None,
        ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));
    assert_eq!(
        service.assistant_preferences().await.unwrap().active,
        Assistant::Antigravity
    );
    let status = service.get_system_health().await.unwrap();
    assert_eq!(status.crons[0].last_tool.as_deref(), Some("save_recommendations"));
    assert!(!status.crons[0].overdue);
    assert!(service
        .configure_assistant(Assistant::WorkBuddyCn, Default::default(), || {
            panic!("must keep the active legacy job")
        })
        .await
        .is_err());
    assert_eq!(
        service.assistant_preferences().await.unwrap().active,
        Assistant::Antigravity
    );
}
