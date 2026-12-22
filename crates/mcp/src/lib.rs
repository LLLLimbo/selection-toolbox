mod access;
pub mod dispatcher;
pub mod http;
pub mod ipc;
pub mod server;
pub mod stdio_compat;

#[cfg(test)]
async fn service() -> ozon_sel_core::service::AppService {
    use ozon_sel_core::{
        credentials::MemorySecretStore, db::Database, service::AppService, session::Session,
    };
    AppService::new(
        Database::open_in_memory().await.unwrap(),
        std::sync::Arc::new(MemorySecretStore::new()),
        None,
        Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
    )
}

#[cfg(test)]
fn test_links(
    subject: &str,
) -> (
    std::sync::Arc<ozon_sel_core::integrations::Connectors>,
    String,
    String,
) {
    use ozon_sel_core::{
        credentials::MemorySecretStore,
        integrations::{Assistant, Connectors},
        workspace::Owner,
    };
    let vault = std::sync::Arc::new(MemorySecretStore::new());
    let owner = Owner::from_subject("issuer", subject).unwrap();
    let links = std::sync::Arc::new(Connectors::load(&owner, vault.clone()).unwrap());
    links.enable(Assistant::Antigravity).unwrap();
    let id = links.id(Assistant::Antigravity).clone();
    let proof = id.credential(vault.as_ref()).unwrap().unwrap();
    (links, id.as_str().to_owned(), proof)
}
