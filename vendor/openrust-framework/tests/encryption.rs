use std::{net::SocketAddr, sync::Arc};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use openrust::{
    console::Output,
    contracts::{console::Kernel as _, foundation::Application as _, http::Kernel as _},
    encryption::{Cipher, Crypt, DecryptException, EncryptException, Encrypter, KeyError},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{Body, HttpError, Request, Response, StatusCode},
    support::facades::{App, Facade as _, Request as RequestFacade, Route},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

const CIPHERS: &[Cipher] = &[
    Cipher::Aes128Cbc,
    Cipher::Aes256Cbc,
    Cipher::Aes128Gcm,
    Cipher::Aes256Gcm,
];

#[test]
fn reference_payloads_rotate_and_authenticate_for_every_cipher() {
    let fixtures: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/encryption_vectors.json")).unwrap();
    for (cipher, fixture) in CIPHERS.iter().copied().zip(fixtures) {
        assert_eq!(
            fixture["cipher"]
                .as_str()
                .unwrap()
                .to_uppercase()
                .parse::<Cipher>()
                .unwrap(),
            cipher
        );
        let size = cipher.key_length();
        let current = Encrypter::new(vec![b'n'; size], cipher).unwrap();
        let previous = Encrypter::new(vec![b'o'; size], cipher).unwrap();
        let old = fixture["wire"].as_str().unwrap();
        assert!(matches!(
            current.decrypt_string(old),
            Err(DecryptException::AuthenticationFailed)
        ));
        let rotated = Encrypter::new(vec![b'n'; size], cipher)
            .unwrap()
            .previous_keys(vec![vec![b'x'; size], vec![b'o'; size]])
            .unwrap();
        assert_eq!(rotated.decrypt_string(old).unwrap(), b"persisted\0\xff");
        assert_eq!(rotated.get_all_keys().len(), 3);

        let raw = b"binary\0\xff\"data";
        let serialized = rotated.encrypt(raw, true).unwrap();
        assert_eq!(rotated.decrypt(&serialized, true).unwrap(), raw);
        assert_eq!(
            rotated.decrypt_string(&serialized).unwrap(),
            b"s:13:\"binary\0\xff\"data\";"
        );
        let value = rotated.encrypt_string(raw).unwrap();
        assert_ne!(value, rotated.encrypt_string(raw).unwrap());
        assert_eq!(current.decrypt_string(&value).unwrap(), raw);
        assert!(previous.decrypt_string(&value).is_err());
        assert_eq!(
            rotated
                .decrypt_string(&rotated.encrypt_string(b"").unwrap())
                .unwrap(),
            b""
        );
        assert!(matches!(
            rotated.decrypt(&value, true),
            Err(DecryptException::Deserialization)
        ));
        assert!(Encrypter::appears_encrypted(&value));
        assert!(!Encrypter::appears_encrypted("arbitrary text"));

        let mut envelope: Value = serde_json::from_slice(&STANDARD.decode(value).unwrap()).unwrap();
        if matches!(cipher, Cipher::Aes128Gcm | Cipher::Aes256Gcm) {
            envelope["tag"] = serde_json::json!(STANDARD.encode([0; 15]));
        } else {
            envelope["mac"] = serde_json::json!("0".repeat(64));
        }
        let tampered = STANDARD.encode(serde_json::to_vec(&envelope).unwrap());
        assert!(matches!(
            rotated.decrypt_string(&tampered),
            Err(DecryptException::AuthenticationFailed)
        ));
        envelope["iv"] = serde_json::json!(STANDARD.encode([0; 17]));
        assert!(matches!(
            rotated.decrypt_string(&STANDARD.encode(serde_json::to_vec(&envelope).unwrap())),
            Err(DecryptException::InvalidPayload)
        ));
        assert!(matches!(
            rotated.previous_keys(vec![vec![0; size + 1]]),
            Err(EncryptException::InvalidKey)
        ));
    }
}

#[tokio::test]
async fn crypt_uses_each_apps_current_and_previous_keys_over_http() {
    use std::{collections::BTreeMap, path::Path, sync::Arc};

    use axum::{extract::State, handler::Handler as _};
    use openrust::{
        config::{ConfigError, Environment},
        contracts::http::Kernel as _,
        foundation::{Application, configuration::Routing, http::Kernel},
        http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
        support::facades::{Crypt, Route},
    };
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    fn config(root: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
        let name = root.file_name().unwrap().to_str().unwrap();
        let (key, previous) = match name {
            "first" => (Some("o".repeat(32)), Vec::new()),
            "rotated" => (
                Some(format!("base64:{}", STANDARD.encode([b'n'; 32]))),
                vec!["o".repeat(32)],
            ),
            "missing" => (None, Vec::new()),
            _ => unreachable!(),
        };
        Ok(BTreeMap::from([(
            "app".into(),
            serde_json::json!({
                "cipher": "AES-256-CBC", "key": key, "previous_keys": previous, "locale": "en",
            }),
        )]))
    }

    fn encrypt(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            match Crypt::encrypt_string("hello") {
                Ok(value) => Ok(Response::new((StatusCode::OK, Body::from(value)))),
                Err(EncryptException::MissingKey) => {
                    Ok(Response::empty(StatusCode::SERVICE_UNAVAILABLE))
                }
                Err(error) => Err(HttpError::Internal {
                    source: Box::new(error),
                }),
            }
        })
    }

    fn decrypt(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        let payload = request
            .headers()
            .get("x-encrypted")
            .unwrap()
            .to_str()
            .unwrap();
        Box::pin(async move {
            match Crypt::decrypt_string(payload) {
                Ok(value) => Ok(Response::new((StatusCode::OK, Body::from(value)))),
                Err(_) => Ok(Response::empty(StatusCode::UNPROCESSABLE_ENTITY)),
            }
        })
    }

    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        incoming: axum::extract::Request,
    ) -> axum::response::Response {
        let (parts, body) = incoming.into_parts();
        let (parts, body) = kernel
            .handle(&mut Request::from_parts(parts, body))
            .await
            .into_parts();
        axum::response::Response::from_parts(parts, body)
    }

    async fn start(root: &Path) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
        let application = Application::configure(root.to_owned())
            .with_config(config)
            .with_routing(Routing::default().web(|| {
                Route::get("/encrypt", encrypt)?;
                Route::get("/decrypt", decrypt)?;
                Ok(())
            }))
            .create()
            .unwrap();
        let mut kernel = Kernel::new(application);
        kernel.bootstrap().await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let task = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        (address, task)
    }

    async fn get(address: std::net::SocketAddr, path: &str, payload: &str, status: u16) -> String {
        let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {address}\r\nx-encrypted: {payload}\r\nConnection: close\r\n\r\n"
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(
            headers.starts_with(&format!("HTTP/1.1 {status} ")),
            "{headers}"
        );
        body.to_owned()
    }

    struct Root(std::path::PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let root =
        Root(std::env::temp_dir().join(format!("openrust-crypt-{:016x}", fastrand::u64(..))));
    for name in ["first", "rotated", "missing"] {
        std::fs::create_dir_all(root.0.join(name)).unwrap();
    }
    let (first, first_task) = start(&root.0.join("first")).await;
    let (rotated, rotated_task) = start(&root.0.join("rotated")).await;
    let (missing, missing_task) = start(&root.0.join("missing")).await;
    let (old, new) = tokio::join!(
        get(first, "/encrypt", "", 200),
        get(rotated, "/encrypt", "", 200)
    );
    assert_eq!(get(rotated, "/decrypt", &old, 200).await, "hello");
    assert_eq!(get(rotated, "/decrypt", &new, 200).await, "hello");
    assert!(get(first, "/decrypt", &new, 422).await.is_empty());
    assert!(get(rotated, "/decrypt", "invalid", 422).await.is_empty());
    assert!(get(missing, "/encrypt", "", 503).await.is_empty());
    for task in [first_task, rotated_task, missing_task] {
        task.abort();
        let _ = task.await;
    }
}

fn seal(encrypter: &Encrypter, status: StatusCode) -> Result<Response, HttpError> {
    let ciphertext = encrypter
        .encrypt_string(b"application scope")
        .map_err(|source| HttpError::Internal {
            source: Box::new(source),
        })?;
    Ok(Response::new((status, Body::from(ciphertext))))
}

async fn seal_request(request: Request) -> Result<Response, HttpError> {
    let encrypter = request.encrypter()?;
    let app_encrypter = App::get_facade_root().unwrap().encrypter().unwrap();
    assert!(std::ptr::eq(encrypter, app_encrypter.as_ref()));
    assert!(std::ptr::eq(encrypter, Crypt::get_facade_root()?.as_ref()));
    seal(encrypter, StatusCode::OK)
}

#[tokio::test]
async fn application_encrypter_shares_artisan_keys_and_reports_configuration_errors() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().into())
        .registered(|app| {
            let config = app.config()?;
            config.set("app.key", json!(null))?;
            config.set("app.previous_keys", json!([]))?;
            config.set("app.cipher", json!("AES-256-CBC"))?;
            Ok(())
        })
        .with_artisan_commands(|artisan| {
            artisan.command("encryption:probe", |output| {
                let app = App::get_facade_root().unwrap();
                let encrypter = app.encrypter().unwrap();
                assert!(Arc::ptr_eq(&encrypter, &Crypt::get_facade_root().unwrap()));
                let payload = encrypter.encrypt_string(b"Artisan").unwrap();
                output.stdout =
                    String::from_utf8(Crypt::decrypt_string(&payload).unwrap()).unwrap();
            })?;
            Ok(())
        })
        .create()
        .unwrap();
    assert!(matches!(app.encrypter(), Err(KeyError::Missing)));
    app.boot().await.unwrap();
    assert!(matches!(app.encrypter(), Err(KeyError::Missing)));
    let config = app.config().unwrap();
    config.set("app.key", json!("short")).unwrap();
    assert!(matches!(
        app.encrypter(),
        Err(KeyError::InvalidLength {
            cipher: Cipher::Aes256Cbc,
            length: 5
        })
    ));
    config
        .set(
            "app.key",
            json!(format!("base64:{}!", STANDARD.encode([b'b'; 32]))),
        )
        .unwrap();
    assert!(matches!(app.encrypter(), Err(KeyError::InvalidEncoding)));

    config.set("app.key", json!("b".repeat(32))).unwrap();
    config
        .set("app.previous_keys", json!(["a".repeat(32), "base64:!"]))
        .unwrap();
    assert!(matches!(
        app.encrypter(),
        Err(KeyError::InvalidPreviousKey {
            cipher: Cipher::Aes256Cbc,
            position: 2
        })
    ));
    config.set("app.previous_keys", json!([])).unwrap();
    config.set("app.cipher", json!("unsupported")).unwrap();
    assert!(matches!(
        app.encrypter(),
        Err(KeyError::UnsupportedCipher(cipher)) if cipher == "unsupported"
    ));
    config.set("app.cipher", json!(false)).unwrap();
    assert!(matches!(
        app.encrypter(),
        Err(KeyError::InvalidConfiguration("app.cipher"))
    ));
    config.set("app.cipher", json!("AES-256-CBC")).unwrap();

    let encrypter = app.encrypter().unwrap();
    assert!(Arc::ptr_eq(&encrypter, &app.encrypter().unwrap()));
    let mut kernel =
        openrust::foundation::console::Kernel::new(app, openrust::console::Application::new());
    let mut output = Output::default();
    assert_eq!(
        kernel
            .handle(&["encryption:probe".into()], &mut output)
            .await,
        0
    );
    assert_eq!(output.stdout, "Artisan");
    assert!(output.stderr.is_empty());
}

fn encryption_config(
    _: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, Value>, openrust::config::ConfigError> {
    Ok([(
        "app".into(),
        json!({
            "key": env.get_utf8("PREBOOT_STAGE_KEY")?.or(env.get_utf8("APP_KEY")?),
            "locale": "en",
            "previous_keys": env.get("APP_PREVIOUS_KEYS").into_iter().collect::<Vec<_>>()
        }),
    )]
    .into())
}

#[tokio::test]
async fn preboot_encrypter_uses_cached_and_testing_keys_and_respects_artisan_env() {
    use openrust::testing::prelude::MakesConsoleRequests;

    let root = tempfile::tempdir().unwrap();
    let cache = root.path().join("storage/framework/config.json");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, "invalid").unwrap();
    let mut cached = Application::configure(root.path().into())
        .with_config(encryption_config)
        .create()
        .unwrap();
    assert!(matches!(
        cached.encrypter(),
        Err(KeyError::Configuration(_))
    ));
    std::fs::write(&cache, json!({"app": {"key": "c".repeat(32)}}).to_string()).unwrap();
    let ciphertext = cached
        .encrypter()
        .unwrap()
        .encrypt_string(b"cached")
        .unwrap();
    cached.boot().await.unwrap();
    assert!(cached.configuration_is_cached());
    assert_eq!(
        cached
            .encrypter()
            .unwrap()
            .decrypt_string(&ciphertext)
            .unwrap(),
        b"cached"
    );

    let mut testing = Application::configure(root.path().into())
        .for_testing(root.path())
        .with_config(encryption_config)
        .create()
        .unwrap();
    let ciphertext = testing
        .encrypter()
        .unwrap()
        .encrypt_string(b"testing")
        .unwrap();
    testing.boot().await.unwrap();
    assert!(!testing.configuration_is_cached());
    assert_eq!(
        testing
            .encrypter()
            .unwrap()
            .decrypt_string(&ciphertext)
            .unwrap(),
        b"testing"
    );

    std::fs::remove_file(cache).unwrap();
    std::fs::write(
        root.path().join(".env"),
        format!("PREBOOT_STAGE_KEY={}\n", "d".repeat(32)),
    )
    .unwrap();
    std::fs::write(
        root.path().join(".env.preboot"),
        format!("PREBOOT_STAGE_KEY={}\n", "s".repeat(32)),
    )
    .unwrap();
    let app = Application::configure(root.path().into())
        .with_config(encryption_config)
        .with_env("APP_PREVIOUS_KEYS", "p".repeat(32))
        .with_artisan_commands(|artisan| {
            artisan.command("encryption:stage", |output| {
                let payload = Crypt::encrypt_string("stage").unwrap();
                output.stdout = payload;
            })?;
            Ok(())
        })
        .create()
        .unwrap();
    assert_eq!(app.encrypter().unwrap().get_key(), &[b'd'; 32]);
    let selected = app
        .command_args(["encryption:stage", "--env=preboot"])
        .await;
    selected.assert_successful();
    let key = Encrypter::new([b's'; 32], Cipher::Aes256Cbc).unwrap();
    assert_eq!(key.decrypt_string(&selected.stdout).unwrap(), b"stage");
}

#[tokio::test]
async fn invalid_preboot_key_does_not_prevent_provider_from_configuring_encryption() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().into())
        .replace_env([("APP_KEY", "base64:invalid!")].into_iter().collect())
        .with_config(encryption_config)
        .registered(|app| {
            app.config()?.set("app.key", json!("r".repeat(32)))?;
            Ok(())
        })
        .create()
        .unwrap();
    assert!(matches!(app.encrypter(), Err(KeyError::InvalidEncoding)));
    assert!(!app.is_booted());
    app.boot().await.unwrap();
    assert_eq!(app.encrypter().unwrap().get_key(), &[b'r'; 32]);
}

async fn seal_facade() -> Result<Response, HttpError> {
    let encrypter = RequestFacade::encrypter()?;
    assert!(Arc::ptr_eq(&encrypter, &Crypt::get_facade_root()?));
    seal(&encrypter, StatusCode::OK)
}

async fn open_request(request: Request) -> Result<Response, HttpError> {
    let ciphertext = request.try_header("x-ciphertext")?.unwrap_or_default();
    let result = request.encrypter()?.decrypt_string(ciphertext);
    Ok(match result {
        Ok(plaintext) => Response::new((StatusCode::OK, Body::from(plaintext))),
        Err(_) => Response::empty(StatusCode::BAD_REQUEST),
    })
}

async fn start_http_encryption(
    key: Option<char>,
    previous: Option<char>,
) -> (tempfile::TempDir, SocketAddr, tokio::task::JoinHandle<()>) {
    let repeated_key = |character: char| character.to_string().repeat(32);
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure(root.path().into())
        .registered(move |app| {
            let config = app.config()?;
            config.set("app.key", json!(key.map(repeated_key)))?;
            config.set(
                "app.previous_keys",
                json!(previous.into_iter().map(repeated_key).collect::<Vec<_>>()),
            )?;
            config.set("app.locale", json!("en"))?;
            Ok(())
        })
        .with_middleware(|middleware| {
            middleware
                .trust_proxies(&["127.0.0.1"], openrust::http::TrustedProxyHeaders::DEFAULT)
                .unwrap();
        })
        .with_exceptions(|exceptions| {
            exceptions.render::<HttpError>(|error, request| {
                if !matches!(error, HttpError::InvalidRequest) {
                    return None;
                }
                seal(request.encrypter().ok()?, StatusCode::BAD_REQUEST).ok()
            });
        })
        .with_routing(Routing::default().routes(|| {
            Route::get("/seal", seal_request)?;
            Route::get("/facade", seal_facade)?;
            Route::get("/open", open_request)?;
            Route::get("/plain", || "ready")?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    (root, address, server)
}

async fn send_encryption_request(
    address: SocketAddr,
    path: &str,
    ciphertext: &str,
    forwarded_host: Option<&str>,
) -> (StatusCode, String) {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let forwarded =
        forwarded_host.map_or_else(String::new, |host| format!("X-Forwarded-Host: {host}\r\n"));
    socket
        .write_all(format!(
            "GET {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nX-Ciphertext: {ciphertext}\r\nConnection: close\r\n{forwarded}\r\n"
        ).as_bytes())
        .await
        .unwrap();
    let mut result = String::new();
    socket.read_to_string(&mut result).await.unwrap();
    let (headers, body) = result.split_once("\r\n\r\n").unwrap();
    (
        headers.split_whitespace().nth(1).unwrap().parse().unwrap(),
        body.into(),
    )
}

#[tokio::test]
async fn request_encrypter_matches_the_application_through_real_http_and_errors() {
    let (one, two, missing) = tokio::join!(
        start_http_encryption(Some('a'), None),
        start_http_encryption(Some('b'), Some('a')),
        start_http_encryption(None, None),
    );
    let (direct, facade) = tokio::join!(
        send_encryption_request(one.1, "/seal", "", None),
        send_encryption_request(two.1, "/facade", "", None),
    );
    assert_eq!(direct.0, StatusCode::OK);
    assert_eq!(facade.0, StatusCode::OK);
    let (rotated, isolated) = tokio::join!(
        send_encryption_request(two.1, "/open", &direct.1, None),
        send_encryption_request(one.1, "/open", &facade.1, None),
    );
    assert_eq!(rotated, (StatusCode::OK, "application scope".into()));
    assert_eq!(isolated.0, StatusCode::BAD_REQUEST);

    let (status, ciphertext) =
        send_encryption_request(two.1, "/seal", "", Some("invalid@example.test")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        send_encryption_request(two.1, "/open", &ciphertext, None).await,
        (StatusCode::OK, "application scope".into())
    );
    assert_eq!(
        send_encryption_request(missing.1, "/seal", "", None)
            .await
            .0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        send_encryption_request(missing.1, "/plain", "", None).await,
        (StatusCode::OK, "ready".into())
    );
    assert!(
        Request::from_http(http::Request::new(Body::empty()))
            .encrypter()
            .is_err()
    );
    assert!(RequestFacade::encrypter().is_err());

    for (_, _, server) in [one, two, missing] {
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
}
