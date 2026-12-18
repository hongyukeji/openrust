use super::*;

#[tokio::test]
async fn nonzero_lease_is_available_at_the_exact_nanosecond() -> Result<()> {
    let config = match std::env::var("TEST_WORKFLOW_WORKER_URL") {
        Ok(url) => serde_json::json!({"url":url,"max_connections":1}),
        Err(_) => serde_json::json!({"driver":"sqlite","database":":memory:","max_connections":1}),
    };
    let db = crate::database::connectors::ConnectionFactory.make("lease", config, ".".as_ref())?;
    db.statement(
        "CREATE TEMPORARY TABLE lease_probe (leased_until timestamp, lease_nanos integer)",
        &[],
    )
    .await?;
    let start = Timestamp::new(1_800_000_000, 250_000_000)?;
    let until = start.checked_add(Duration::from_millis(125))?;
    db.table("lease_probe")
        .insert(&[Record::from([
            ("leased_until".into(), date(until)),
            ("lease_nanos".into(), subsecond(until).into()),
        ])])
        .await?;
    for (at, expected) in [
        (start, false),
        (until.checked_sub(Duration::from_nanos(1))?, false),
        (until, true),
        (until.checked_add(Duration::from_nanos(1))?, true),
    ] {
        assert_eq!(
            db.table("lease_probe")
                .where_nested(|query| lease_available(query, at))
                .exists()
                .await?,
            expected,
            "{at}"
        );
    }
    Ok(())
}
