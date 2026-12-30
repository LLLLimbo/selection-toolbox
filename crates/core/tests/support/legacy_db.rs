use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use std::path::Path;

/// Build an actual released schema, with its original migration checksums.
pub async fn open(path: &Path, version: i64) -> SqlitePool {
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    let mut baseline = sqlx::migrate!("./migrations");
    baseline.migrations.to_mut().retain(|m| m.version <= version);
    baseline.run(&pool).await.unwrap();
    pool
}
