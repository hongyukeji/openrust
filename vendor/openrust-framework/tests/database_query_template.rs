use std::{collections::BTreeMap, path::Path, sync::Arc};

use openrust::{
    config::{ConfigError, Environment, Repository},
    database::{
        self, DatabaseError, DatabaseManager, DatabaseResult, Db,
        sqlx::{Postgres, Row as _},
    },
    foundation::Application,
};
use serde_json::{Value, json};

fn settings(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok([(
        "database".into(),
        json!({
            "default": "primary",
            "connections": {
                "primary": {"driver": "sqlite", "database": ":memory:", "max_connections": 1},
                "reporting": {"driver": "sqlite", "database": ":memory:", "max_connections": 1}
            }
        }),
    )]
    .into())
}

struct Profile<'a> {
    note: &'a str,
}
struct Record<'a> {
    id: i64,
    profile: Profile<'a>,
}

#[derive(Debug, PartialEq, Eq, database::FromRow)]
struct Note {
    id: i64,
    #[db(rename = "note")]
    text: String,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Preference {
    enabled: bool,
}

#[derive(Debug, PartialEq, Eq, database::FromRow)]
struct Preferences {
    #[db(rename = "settings", json)]
    value: Preference,
    #[db(json)]
    json_null: Option<Preference>,
    #[db(json)]
    sql_null: Option<Preference>,
}

pub async fn load_note(id: i64) -> DatabaseResult<Option<String>> {
    database::query!("SELECT note FROM template_records WHERE id = {id}")
        .scalar::<String>()
        .await
}

#[tokio::test]
async fn sqlite_template_uses_bound_values_and_captures_the_default_connection()
-> DatabaseResult<()> {
    let outside = database::query!("SELECT 1");
    let directory = tempfile::tempdir().unwrap();
    let mut app = Application::configure(directory.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async {
        assert!(outside.scalar::<i64>().await.is_err());
        let data = [
            Record {
                id: 1,
                profile: Profile { note: "首库" },
            },
            Record {
                id: 2,
                profile: Profile {
                    note: "某个 ' 引号；--",
                },
            },
        ];
        let base = Db::connection(None)?;
        database::query!("CREATE TABLE template_records (id BIGINT PRIMARY KEY, note TEXT)")
            .statement()
            .await?;
        assert_eq!(
            database::query!(
                base,
                "INSERT INTO template_records VALUES {...data(id, profile.note)}"
            )
            .insert()
            .await?
            .rows_affected(),
            2
        );
        let reporting = Db::connection(Some("reporting"))?;
        database::query!(
            reporting,
            "CREATE TABLE template_records (id BIGINT PRIMARY KEY, note TEXT)"
        )
        .statement()
        .await?;
        let row = (1_i64, "报表");
        database::query!(
            reporting,
            "INSERT INTO template_records VALUES ({row.0}, {row.1})"
        )
        .insert()
        .await?;

        let capture = database::query!("SELECT note FROM template_records WHERE id = 1");
        Db::using_connection("reporting", async {
            assert_eq!(capture.scalar::<String>().await?.as_deref(), Some("首库"));
            assert_eq!(load_note(1).await?.as_deref(), Some("报表"));
            Ok(())
        })
        .await?;

        let ids = [1_i64, 2];
        let entries = database::query!(
            "SELECT id, note FROM template_records WHERE id IN ({...ids}) ORDER BY id"
        )
        .select_as::<Note>()
        .await?;
        assert_eq!(
            entries[1],
            Note {
                id: 2,
                text: data[1].profile.note.into()
            }
        );
        let empty: [i64; 0] = [];
        assert!(matches!(
            database::query!("DELETE FROM template_records WHERE id IN ({...empty})")
                .delete()
                .await,
            Err(DatabaseError::Driver {
                source: database::sqlx::Error::Encode(_),
                ..
            })
        ));
        assert_eq!(
            database::query!("SELECT COUNT(*) FROM template_records")
                .scalar::<i64>()
                .await?,
            Some(2)
        );
        assert_eq!(
            database::query!("SELECT '{{literal}}' /* {{comment}} */")
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("{literal}")
        );
        let none: Option<i64> = None;
        assert_eq!(
            database::query!("SELECT {none}")
                .scalar::<Option<i64>>()
                .await?,
            Some(None)
        );
        let out_of_range = 128_i64;
        assert!(
            database::query!("SELECT {out_of_range}")
                .scalar::<i8>()
                .await
                .is_err()
        );
        let payload = database::Json(Preference { enabled: true });
        let null = json!(null);
        let result =
            database::query!("SELECT {payload} AS settings, {null} AS json_null, NULL AS sql_null")
                .select_one_as::<Preferences>()
                .await?;
        assert_eq!(
            result,
            Some(Preferences {
                value: payload.0,
                json_null: None,
                sql_null: None
            })
        );
        Ok(())
    })
    .await
}

fn manager(path: &Path, url: &str) -> DatabaseManager {
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default": "main", "connections": {"main": {"url": url, "max_connections": 1}}}),
        )]))),
        path,
    )
}

#[tokio::test]
async fn postgres_template_numbering_retains_native_arrays_and_joins_transactions()
-> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let db = manager(directory.path(), &url).connection(None)?;
    let native = db.typed::<Postgres>()?;
    let tags = vec!["value".to_owned(), "needs ' escaping".to_owned()];
    let id = 5_i64;
    let row = database::query!(
        native,
        "SELECT {tags}::text[] AS tags, {id}::bigint + {id} AS repeated"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<Vec<String>, _>("tags").unwrap(), tags);
    assert_eq!(row.try_get::<i64, _>("repeated").unwrap(), 10);
    let mut tx = db.begin_transaction().await?;
    database::query!(
        tx,
        "CREATE TEMP TABLE numbered_records (id BIGINT PRIMARY KEY, note TEXT) ON COMMIT DROP"
    )
    .statement()
    .await?;
    let rows = [(1_i64, "a"), (3_i64, "b")];
    let tail = (5_i64, "c");
    assert_eq!(
        database::query!(
            tx,
            "INSERT INTO numbered_records VALUES {...rows(0, 1)}, ({tail.0}, {tail.1})"
        )
        .insert()
        .await?
        .rows_affected(),
        3
    );
    let returned = database::query!(tx, "SELECT id, note FROM numbered_records WHERE id = {id}")
        .select_one_as::<Note>()
        .await?;
    assert_eq!(
        returned,
        Some(Note {
            id,
            text: "c".into()
        })
    );
    let unsigned = u64::MAX;
    assert!(
        database::query!(tx, "SELECT {unsigned}")
            .scalar::<u64>()
            .await
            .is_err()
    );
    assert_eq!(
        database::query!(tx, "SELECT COUNT(*) FROM numbered_records")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    tx.commit().await
}

#[tokio::test]
async fn mysql_template_preserves_binary_and_unsigned_bindings() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let connection = manager(directory.path(), &url).connection(None)?;
    let data = [0_u8, 0xff, 0x80, 7];
    let row = database::query!(connection, "SELECT CAST({data} AS BINARY) AS data")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<Vec<u8>>("data")?, data);
    let unsigned = u64::MAX;
    assert_eq!(
        database::query!(connection, "SELECT CAST({unsigned} AS UNSIGNED)")
            .scalar::<u64>()
            .await?,
        Some(unsigned)
    );
    Ok(())
}
