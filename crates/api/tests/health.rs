// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::create;
use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test(app = create)]
async fn health_is_ok(app: Application) {
    app.get("/health").await.assert_ok().assert_json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }));
}

#[laravel::test(app = create)]
async fn sqlite_is_reachable(_app: Application) -> laravel::Result<()> {
    assert_eq!(db::query!("SELECT 1").scalar::<i64>().await?, Some(1));
    Ok(())
}
