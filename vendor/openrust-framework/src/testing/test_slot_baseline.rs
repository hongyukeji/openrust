use crate::database::{
    Connection, DatabaseError, DatabaseResult, Value,
    query::Record,
    seeder::{__CompiledSeeder, SeedGraph},
};

const STATE: &str = "__test_database_refresh";

pub(super) async fn previous_baseline(
    connection: &Connection,
    fingerprint: &str,
) -> DatabaseResult<Option<SeedGraph>> {
    if !connection.get_schema_builder().has_table(STATE).await? {
        return Ok(None);
    }
    let rows = connection.table(STATE).get_rows().await?;
    let [row] = rows.as_slice() else {
        return Ok(None);
    };
    let (Some(Value::Text(stamp)), Some(Value::Text(seeds))) =
        (row.get("fingerprint"), row.get("seeded"))
    else {
        return Ok(None);
    };
    if stamp != fingerprint {
        return Ok(None);
    }
    let Ok(seeds) = serde_json::from_str::<Vec<String>>(seeds) else {
        return Ok(None);
    };
    let mut baseline = SeedGraph::new();
    for seed in seeds {
        let mut matches = inventory::iter::<__CompiledSeeder>
            .into_iter()
            .map(|seeder| (seeder.path)())
            .filter(|path| *path == seed);
        let Some(path) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() || !baseline.insert(path) {
            return Ok(None);
        }
    }
    Ok(Some(baseline))
}

pub(super) async fn record(
    connection: &Connection,
    fingerprint: String,
    baseline: &SeedGraph,
) -> DatabaseResult<()> {
    connection
        .get_schema_builder()
        .create(STATE, |table| {
            table.text("fingerprint");
            table.text("seeded");
            Ok(())
        })
        .await?;
    let seeds = serde_json::to_string(baseline)
        .map_err(|_| DatabaseError::InvalidConfiguration("test database seed history"))?;
    connection
        .table(STATE)
        .insert(&[Record::from([
            ("fingerprint".into(), fingerprint.into()),
            ("seeded".into(), seeds.into()),
        ])])
        .await?;
    Ok(())
}

pub(super) async fn claim(connection: &Connection) -> DatabaseResult<()> {
    if connection.table(STATE).delete().await? != 1 {
        return Err(DatabaseError::UnsupportedOperation(
            "测试槽位准备记录已失效",
        ));
    }
    Ok(())
}
