use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stations", |table| {
            table.id();
            table.string("name");
            table.string("mount").unique();
            table.string("timezone").default("UTC");
            table.timestamps();
        })
        .await
}
