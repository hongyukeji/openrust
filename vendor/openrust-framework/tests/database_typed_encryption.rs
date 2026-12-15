use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    config::{ConfigError, Environment},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::http::Kernel as _,
    database::{
        Connection, DatabaseError, DatabaseResult, Db,
        eloquent::{ModelMetadata, ModelState, casts::AttributeCast},
        query,
    },
    encryption::{Cipher, Encrypted, Encrypter},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::HttpError,
    model::{Column, Fill, Model, create, update_filled},
    routing::Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value as JsonValue, json};

const CURRENT: &str = "fixture-current-key-000000000000";
const PREVIOUS: &str = "fixture-previous-key-00000000000";
const UNKNOWN: &str = "fixture-unknown-key-000000000000";

#[derive(Clone, PartialEq, Serialize, Deserialize, openrust::database::Json)]
struct Hook {
    channel: String,
    secret: String,
}

struct Vault(ModelState);

impl Vault {
    const ID: Column<Self, i64> = Column::new("id");
    const TOKEN: Column<Self, Encrypted<String>> = Column::new("token");
    const CODES: Column<Self, Option<Encrypted<Vec<String>>>> = Column::new("codes");
    const HOOK: Column<Self, Option<Encrypted<Hook>>> = Column::new("hook");
    const UNDECLARED: Column<Self, Encrypted<String>> = Column::new("undeclared");
}

impl Model for Vault {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("typed_vaults")
            .incrementing(false)
            .timestamps(None, None)
            .fillable(&["id", "token", "codes", "hook", "undeclared"]);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        const CASTS: &[(&str, AttributeCast)] = &[
            Vault::TOKEN.encrypted_cast(),
            Vault::CODES.encrypted_cast(),
            Vault::HOOK.encrypted_cast(),
        ];
        CASTS
    }
}

#[derive(Fill)]
#[fills(Vault)]
struct Rotate {
    token: String,
    codes: Option<Vec<String>>,
}

fn settings(connection: JsonValue, cipher: Cipher) -> BTreeMap<String, JsonValue> {
    let cipher = match cipher {
        Cipher::Aes256Cbc => "AES-256-CBC",
        Cipher::Aes256Gcm => "AES-256-GCM",
        _ => unreachable!(),
    };
    [
        (
            "app".into(),
            json!({"locale":"en","key":CURRENT,"cipher":cipher,"previous_keys":[PREVIOUS]}),
        ),
        (
            "database".into(),
            json!({"default":"vault","connections":{"vault":connection}}),
        ),
    ]
    .into()
}

fn store_settings(root: &Path, connection: JsonValue, cipher: Cipher) {
    let config = serde_json::to_vec(&settings(connection, cipher)).unwrap();
    std::fs::write(root.join("fixture-settings.json"), config).unwrap();
}

fn load_settings(root: &Path, _: &Environment) -> Result<BTreeMap<String, JsonValue>, ConfigError> {
    Ok(
        serde_json::from_slice(&std::fs::read(root.join("fixture-settings.json")).unwrap())
            .unwrap(),
    )
}

async fn create_table(connection: &Connection) -> DatabaseResult<()> {
    query!(connection, "CREATE TABLE typed_vaults (id BIGINT PRIMARY KEY, token TEXT NOT NULL, codes TEXT, hook TEXT, undeclared TEXT)")
        .statement().await?;
    Ok(())
}

async fn install_old(connection: &Connection, cipher: Cipher) -> DatabaseResult<String> {
    let old = Encrypter::new(PREVIOUS, cipher).unwrap();
    let token = old.encrypt_string(b"rotating-token").unwrap();
    let codes = old.encrypt_string(br#"["one","two"]"#).unwrap();
    query!(
        connection,
        "INSERT INTO typed_vaults (id, token, codes) VALUES (2, {token}, {codes})"
    )
    .insert()
    .await?;
    Ok(token)
}

async fn raw_token(connection: &Connection, id: i64) -> DatabaseResult<String> {
    query!(connection, "SELECT token FROM typed_vaults WHERE id = {id}")
        .scalar::<String>()
        .await?
        .ok_or(DatabaseError::RecordNotFound)
}

async fn exercise(connection: &Connection, cipher: Cipher) -> DatabaseResult<()> {
    create_table(connection).await?;
    let old_ciphertext = install_old(connection, cipher).await?;
    let current = Encrypter::new(CURRENT, cipher).unwrap();
    let hook = Hook {
        channel: "staging".into(),
        secret: "private-hook".into(),
    };
    let vault = create!(Vault {
        id: 1,
        token: "current-token",
        codes: vec!["three".to_owned()],
        hook: &hook
    })
    .await?;
    let ciphertext = raw_token(connection, 1).await?;
    assert_eq!(
        current.decrypt_string(&ciphertext).unwrap(),
        b"current-token"
    );
    assert_eq!(Vault::TOKEN.read(&vault)?.as_ref(), "current-token");
    assert_eq!(
        Vault::HOOK
            .read(&vault)?
            .as_deref()
            .map(|value| value.channel.as_str()),
        Some("staging")
    );
    let serialized = vault.to_array()?;
    assert_eq!(serialized["id"], 1);
    assert!(
        ["token", "codes", "hook"]
            .iter()
            .all(|name| !serialized.contains_key(*name))
    );
    assert_eq!(
        format!("{:?}", Vault::TOKEN.read(&vault)?),
        "Encrypted([redacted])"
    );

    let mut vault = Vault::find_or_fail(2).await?;
    assert!(Vault::TOKEN.read(&vault)?.uses_previous_key());
    assert_eq!(
        Vault::CODES.read(&vault)?.as_deref(),
        Some(&vec!["one".to_owned(), "two".to_owned()])
    );
    assert!(Vault::HOOK.read(&vault)?.is_none());
    vault.save().await?;
    assert_eq!(raw_token(connection, 2).await?, old_ciphertext);
    let original = Rotate {
        token: Vault::TOKEN.read(&vault)?.into_inner(),
        codes: Vault::CODES.read(&vault)?.map(Encrypted::into_inner),
    };
    update_filled(&mut vault, &original).await?;
    let rotated = raw_token(connection, 2).await?;
    assert_ne!(rotated, old_ciphertext);
    assert_eq!(current.decrypt_string(&rotated).unwrap(), b"rotating-token");
    assert!(
        !Vault::TOKEN
            .read(&Vault::find_or_fail(2).await?)?
            .uses_previous_key()
    );
    let writes = Arc::new(AtomicUsize::new(0));
    let observed = writes.clone();
    connection.before_executing_with_transaction(move |sql, _, _, _| {
        if sql.starts_with("update ") {
            observed.fetch_add(1, Ordering::Relaxed);
        }
        Box::pin(async { Ok(()) })
    });
    update_filled(&mut vault, &original).await?;
    assert!(!vault.is_dirty()?);
    assert_eq!(writes.load(Ordering::Relaxed), 0);
    assert_eq!(raw_token(connection, 2).await?, rotated);
    assert_eq!(vault.get_attribute("token"), Some(&rotated.as_str().into()));
    let result = query!(connection, "SELECT token FROM typed_vaults WHERE id = 2")
        .scalar::<Encrypted<String>>()
        .await?
        .unwrap();
    assert_eq!(result.as_ref(), "rotating-token");
    assert!(!result.uses_previous_key());
    let matching = query!(
        connection,
        "SELECT token FROM typed_vaults WHERE token = {result}"
    )
    .scalar::<String>()
    .await?
    .unwrap();
    assert_eq!(matching, rotated);

    assert!(matches!(
        create!(Vault { id: 3, token: "another", undeclared: "unconfigured" }).await,
        Err(DatabaseError::EncryptedColumn { column, .. }) if column == "undeclared"
    ));
    assert_eq!(Vault::query()?.count_column("*").await?, 2);
    vault.set_attribute("token", "plaintext");
    assert!(
        matches!(vault.save().await, Err(DatabaseError::EncryptedColumn { column, .. }) if column == "token")
    );
    assert_eq!(raw_token(connection, 2).await?, rotated);

    let foreign = Encrypter::new(UNKNOWN, cipher)
        .unwrap()
        .encrypt_string(b"foreign")
        .unwrap();
    let malformed_codes = current.encrypt_string(br#"{"invalid":true}"#).unwrap();
    query!(connection, "INSERT INTO typed_vaults (id, token, codes) VALUES (3, {foreign}, NULL), (4, {ciphertext}, {malformed_codes})").insert().await?;
    assert!(
        matches!(Vault::find_or_fail(3).await, Err(DatabaseError::EncryptedColumn { column, .. }) if column == "token")
    );
    assert!(
        matches!(Vault::find_or_fail(4).await, Err(DatabaseError::EncryptedColumn { column, .. }) if column == "codes")
    );
    assert_eq!(
        Vault::query()?.select(["id"]).get_collection().await?.len(),
        4
    );
    let without_codes = Vault::query()?
        .filter(Vault::ID.eq(1))
        .filter(!Vault::CODES.is_null())
        .count_column("*")
        .await?;
    assert_eq!(without_codes, 1);
    query!(connection, "DROP TABLE typed_vaults")
        .statement()
        .await?;
    Ok(())
}

async fn configured_exercise(config: JsonValue, cipher: Cipher) -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    store_settings(root.path(), config, cipher);
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(load_settings)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async { exercise(&Db::connection(None)?, cipher).await })
        .await
}

#[tokio::test]
async fn sqlite_typed_encryption_cbc_and_gcm() -> DatabaseResult<()> {
    for cipher in [Cipher::Aes256Cbc, Cipher::Aes256Gcm] {
        configured_exercise(json!({"driver":"sqlite","database":":memory:"}), cipher).await?;
    }
    Ok(())
}

#[tokio::test]
async fn postgres_typed_encryption() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    configured_exercise(json!({"url":url,"max_connections":1}), Cipher::Aes256Cbc).await
}

#[tokio::test]
async fn mysql_typed_encryption() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    configured_exercise(json!({"url":url,"max_connections":1}), Cipher::Aes256Gcm).await
}

#[tokio::test]
async fn sqlite_typed_encryption_through_http() {
    fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, JsonValue>, ConfigError> {
        Ok(settings(
            json!({"driver":"sqlite","database":"vault.sqlite"}),
            Cipher::Aes256Gcm,
        ))
    }

    async fn rotate() -> Result<openrust::http::Json<JsonValue>, HttpError> {
        let mut vault = Vault::find_or_fail(2).await?;
        let token = Vault::TOKEN.read(&vault)?;
        let old_key = token.uses_previous_key();
        let codes = Vault::CODES.read(&vault)?.map(Encrypted::into_inner);
        update_filled(
            &mut vault,
            Rotate {
                token: token.into_inner(),
                codes,
            },
        )
        .await?;
        let encrypted = Vault::TOKEN.read(&vault)?;
        Ok(openrust::http::Json(
            json!({"rotated": old_key && !encrypted.uses_previous_key(), "vault": vault.to_array()?}),
        ))
    }

    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("vault.sqlite")).unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(config)
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/vault/rotate", rotate)?;
            Ok(())
        }))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async {
        let connection = Db::connection(None).unwrap();
        create_table(&connection).await.unwrap();
        install_old(&connection, Cipher::Aes256Gcm).await.unwrap();
    })
    .await;
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/vault/rotate", listener.local_addr().unwrap());
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for rotated in [true, false] {
        let response = client.post(&url).send().await.unwrap();
        let status = response.status();
        let body: JsonValue = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["rotated"], rotated);
        assert!(body["vault"].get("token").is_none());
        assert!(body["vault"].get("codes").is_none());
        assert!(!body.to_string().contains("rotating-token"));
    }
    server.abort();
}

struct Rotation(CommandDefinition);

impl Command for Rotation {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            exercise(&Db::connection(None)?, Cipher::Aes256Gcm).await?;
            output.stdout.push_str("typed vault rotation verified\n");
            Ok(0)
        })
    }
}

#[tokio::test]
async fn postgres_typed_encryption_through_artisan() {
    const CHILD: &str = "TEST_TYPED_ENCRYPTION_CHILD";
    if std::env::var_os("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        let url = std::env::var("TEST_NEUTRAL_ARTISAN_POSTGRES_URL").unwrap();
        let root = tempfile::tempdir().unwrap();
        store_settings(
            root.path(),
            json!({"url":url,"max_connections":1}),
            Cipher::Aes256Gcm,
        );
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(load_settings)
            .with_artisan_commands(|artisan| {
                artisan.add_command(Box::new(Rotation(CommandDefinition::new(
                    clap::Command::new("db:rotate-vaults"),
                ))))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:rotate-vaults".into()])
                .await
                .unwrap(),
            0
        );
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "postgres_typed_encryption_through_artisan",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line == "typed vault rotation verified")
    );
    assert!(output.stderr.is_empty());
}
