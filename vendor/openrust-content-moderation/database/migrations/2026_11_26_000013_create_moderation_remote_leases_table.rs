use openrust::database::{
    DatabaseError, DatabaseResult, Transaction, migrations::MigrationDefinition,
};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .create("moderation_remote_leases", |table| {
            table.string("check_id", 36).primary();
            table.string("account_key", 64);
            table.big_integer("expires_at");
            table.index(
                &["account_key", "expires_at"],
                Some("moderation_remote_lease_expiry"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    let now = clock(transaction.get_connection().get_driver_name());
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_remote_leases")
            .where_raw(&format!("expires_at > {now}"), Vec::new())
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容审核远端在途租约"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_remote_leases")
        .await
}

fn clock(driver: &str) -> &'static str {
    match driver {
        "sqlite" => "unixepoch()",
        "pgsql" => "floor(extract(epoch from statement_timestamp()))::bigint",
        "sqlsrv" => "datediff_big(second, '19700101', sysutcdatetime())",
        _ => "unix_timestamp()",
    }
}
