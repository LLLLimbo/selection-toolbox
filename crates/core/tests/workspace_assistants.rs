use ozon_sel_core::{
    antigravity::{DAILY_SIDECAR_ID, RESEARCH_SIDECAR_ID},
    credentials::{MemorySecretStore, SecretStore},
    integrations::{
        bound_task_instructions, inspect_for, install_for, Assistant, AutomationScheduleConfig,
        BundledSkillsSource, Connectors, InstallPart,
    },
    workspace::Owner,
};
use serde_json::Value;
use std::{fs, path::Path, sync::Arc};

fn owner(user: &str) -> Owner {
    Owner::from_subject("https://identity.test/oidc", user).unwrap()
}

#[test]
fn setup_preserves_other_workspaces_and_never_exposes_the_key() {
    let home = tempfile::tempdir().unwrap();
    let bridge = home.path().join("ozon-sel-mcp");
    fs::write(&bridge, []).unwrap();
    let source = BundledSkillsSource::Directory(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../resources/skills"
    )));
    let vault = Arc::new(MemorySecretStore::new());
    let a = Connectors::load(&owner("A"), vault.clone()).unwrap();
    let b = Connectors::load(&owner("B"), vault.clone()).unwrap();
    for assistant in Assistant::ALL {
        let dir = assistant.config_dir_in(home.path());
        fs::create_dir_all(&dir).unwrap();
        let config = dir.join(assistant.mcp_file());
        fs::write(
            &config,
            r#"{"mcpServers":{"ozon-selection":{"command":"old"}}}"#,
        )
        .unwrap();
        for (links, other, hour) in [(&a, &b, 8), (&b, &a, 21)] {
            let id = links.id(assistant);
            let schedule = AutomationScheduleConfig {
                daily_hour: hour,
                ..Default::default()
            };
            let before = inspect_for(assistant, &dir, &bridge, source, schedule.clone(), Some(id));
            assert!(!before.mcp_configured && !links.enabled(assistant));
            assert_eq!(before.schedule.daily_hour, hour);
            let installed = install_for(
                assistant,
                &dir,
                &bridge,
                source,
                schedule,
                InstallPart::All,
                Some(id),
            )
            .unwrap();
            links.enable(assistant).unwrap();
            let proof = id.credential(vault.as_ref()).unwrap().unwrap();
            assert!(links.verify(assistant, id.as_str(), &proof).is_ok());
            assert!(other.verify(assistant, id.as_str(), &proof).is_err());
            assert!(!installed
                .snippet
                .to_string()
                .contains(other.id(assistant).as_str()));
            assert!(!installed.snippet.to_string().contains(&proof));
            if assistant.is_workbuddy() {
                let tasks = bound_task_instructions(assistant, &installed.schedule, id).unwrap();
                assert_eq!(tasks.matches("本任务仅允许使用").count(), 2);
                assert!(tasks.contains(&id.label("Ozon 每日选品")));
                assert!(tasks.contains(&id.label("Ozon 深度调研轮询")));
                assert!(!tasks.contains(other.id(assistant).as_str()));
                assert!(!tasks.contains(&proof));
            } else {
                for task in [DAILY_SIDECAR_ID, RESEARCH_SIDECAR_ID] {
                    let path = dir
                        .join("sidecars")
                        .join(format!("{task}-{}", id.as_str()))
                        .join("sidecar.json");
                    let body = fs::read_to_string(&path).unwrap();
                    assert!(!body.contains(&proof));
                    let v: Value = serde_json::from_str(&body).unwrap();
                    assert!(v["args"][5].as_str().unwrap().contains(&id.name()));
                    for grant in v["agent_permissions"]["access_grants"].as_array().unwrap() {
                        assert!(grant
                            .as_str()
                            .unwrap()
                            .starts_with(&format!("mcp({}/", id.name())));
                    }
                }
            }
        }
        let raw = fs::read_to_string(&config).unwrap();
        assert!(!raw.contains(owner("A").digest()) && !raw.contains(owner("B").digest()));
        let files: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(files["mcpServers"]["ozon-selection"]["command"], "old");
        assert_eq!(files["mcpServers"].as_object().unwrap().len(), 3);
        let loaded = Connectors::load(&owner("A"), vault.clone()).unwrap();
        assert_eq!(loaded.id(assistant), a.id(assistant));
        assert!(loaded.enabled(assistant));
        let current = inspect_for(
            assistant,
            &dir,
            &bridge,
            source,
            Default::default(),
            Some(loaded.id(assistant)),
        );
        assert!(current.attention().is_none());
        if !assistant.is_workbuddy() {
            assert_eq!(current.schedule.daily_hour, 8);
            let path = dir
                .join("sidecars")
                .join(format!("{DAILY_SIDECAR_ID}-{}", a.id(assistant).as_str()))
                .join("sidecar.json");
            let payload = fs::read_to_string(&path)
                .unwrap()
                .replace(&a.id(assistant).name(), &b.id(assistant).name());
            fs::write(path, payload).unwrap();
            let state = inspect_for(
                assistant,
                &dir,
                &bridge,
                source,
                Default::default(),
                Some(a.id(assistant)),
            );
            assert_eq!(state.task_files, Some(1));
        }
    }
}

#[test]
fn an_inconsistent_keyring_never_overwrites_another_grant() {
    let vault = Arc::new(MemorySecretStore::new());
    let assistant = Assistant::Antigravity;
    let a = Connectors::load(&owner("A"), vault.clone()).unwrap();
    let key = format!("mcp/v2/{}", a.id(assistant).as_str());
    vault.set_secret(&key, "unrelated").unwrap();
    assert!(a.enable(assistant).is_err());
    assert_eq!(vault.get_secret(&key).unwrap().unwrap(), "unrelated");
    assert!(!a.enabled(assistant));
}
