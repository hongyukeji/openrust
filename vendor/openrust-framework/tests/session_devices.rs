use openrust::{
    auth::SessionGuard,
    contracts::{
        auth::StatefulGuard as _,
        config::Repository,
        session::{Session as _, SessionHandler as _},
    },
    database::{DatabaseManager, Value, eloquent::Model},
    foundation::Application,
    http::{Body, Request},
    session::{
        ArraySessionHandler, DatabaseSessionMetadata, EncryptedStore, SessionManager, Store,
    },
    support::facades::{App, Auth, Facade as _},
};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, time::Duration};
#[path = "../../../app/models/user.rs"]
mod user;

#[tokio::test]
async fn array_storage_physically_removes_only_other_matching_sessions() {
    let mut storage = ArraySessionHandler::new(Duration::from_secs(120));
    storage.write("current", b"matched").await.unwrap();
    storage.write("obsolete", b"matched").await.unwrap();
    storage.write("different-user", b"unrelated").await.unwrap();
    storage
        .destroy_other_sessions(&Value::Integer(7), "current", &|payload| {
            payload == b"matched"
        })
        .await
        .unwrap();
    assert!(storage.read("obsolete").await.unwrap().is_none());
    assert_eq!(storage.read("current").await.unwrap().unwrap(), b"matched");
    assert_eq!(
        storage.read("different-user").await.unwrap().unwrap(),
        b"unrelated"
    );
}

#[tokio::test]
async fn failed_save_keeps_other_devices_until_a_successful_request() {
    use openrust::{
        foundation::configuration::Routing,
        routing::Router,
        session::{Session, SessionInternals, USER_ID_KEY},
        testing::{MakesHttpRequests, TestApp},
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"key":"s".repeat(32)})),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"device_session"}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                for (path, id) in [("/member", 7), ("/other", 8)] {
                    router.get(path, move |session: Session| async move {
                        session.put(USER_ID_KEY, id);
                        "seeded"
                    });
                }
                for (path, fail) in [("/fail", true), ("/cleanup", false)] {
                    router.get(path, move |session: Session| async move {
                        assert_eq!(session.get::<i32>(USER_ID_KEY), Some(7));
                        session.destroy_other_sessions(json!(7));
                        if fail {
                            session.put("oversized", "x".repeat(1024 * 1024));
                        }
                        "done"
                    });
                }
                router.get("/identity", |session: Session| async move {
                    session
                        .get::<i32>(USER_ID_KEY)
                        .unwrap_or_default()
                        .to_string()
                });
                Ok(())
            }))
    })
    .unwrap();
    let current = app.get("/member").await.unwrap();
    let second = app.get("/member").await.unwrap();
    let other = app.get("/other").await.unwrap();
    for (path, status, expected) in [("/fail", 500, "7"), ("/cleanup", 200, "0")] {
        let result = MakesHttpRequests::get(app.app(), path)
            .with_cookies_from(&current)
            .await;
        result.assert_status(status);
        if status == 500 {
            result.assert_cookie_missing("device_session");
        }
        for (device, identity) in [(&current, "7"), (&second, expected), (&other, "8")] {
            MakesHttpRequests::get(app.app(), "/identity")
                .with_cookies_from(device)
                .await
                .assert_ok()
                .assert_content(identity);
        }
    }
}

fn settings(encrypt: bool) -> BTreeMap<String, Json> {
    let driver = std::env::var("SESSION_DEVICE_DATABASE").unwrap_or_else(|_| "sqlite".into());
    let connection = if driver == "sqlite" {
        json!({"driver":"sqlite","database":":memory:"})
    } else {
        assert!(matches!(driver.as_str(), "mysql" | "pgsql"));
        json!({"url":std::env::var("SESSION_DEVICE_DATABASE_URL").expect("external device tests require an isolated database URL")})
    };
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let suffix = format!(
        "{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    [
        ("app".into(),json!({"key":"s".repeat(32)})),
        ("database".into(),json!({"default":"device_test","connections":{"device_test":connection}})),
        ("session".into(),json!({"driver":"database","table":format!("device_sessions_{suffix}"),"lifetime":120,"encrypt":encrypt,"lottery":[0,100]})),
        ("auth".into(),json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"session","provider":"users"},"admin":{"driver":"session","provider":"users"}},"providers":{"users":{"driver":"database","table":format!("device_users_{suffix}")}},"session_fingerprint_on_login":true,"session_credential_version_attribute":"credential_version"})),
    ].into()
}
async fn restored_request(id: &str, attributes: &BTreeMap<String, Json>) -> Request {
    let mut store = Store::new(
        "validator_cookie",
        Box::new(ArraySessionHandler::new(Duration::from_secs(120))),
    )
    .unwrap();
    store.set_id(Some(id)).unwrap();
    store.start().await.unwrap();
    for (key, value) in attributes {
        store.put(key, value.clone()).unwrap();
    }
    let mut request: Request = http::Request::new(Body::empty()).into();
    request.set_session(store);
    request
}

async fn verify(encrypt: bool) {
    let builder = Application::configure_at(std::env::temp_dir());
    let builder = if encrypt {
        builder.with_config(|_, _| Ok(settings(true)))
    } else {
        builder.with_config(|_, _| Ok(settings(false)))
    };
    let mut app = builder.create();
    app.boot().await.unwrap();
    let manager = app.make::<SessionManager>().await.unwrap();
    let config = app.make::<dyn Repository>().await.unwrap();
    let database = app.make::<DatabaseManager>().await.unwrap();
    let db = database.connection(None).unwrap();
    let table = config
        .get("session.table")
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    db.get_schema_builder()
        .create(&table, |t| {
            t.string("id", 255).primary();
            t.big_integer("user_id").nullable();
            t.string("ip_address", 45).nullable();
            t.text("user_agent").nullable();
            t.long_text("payload");
            t.integer("last_activity");
        })
        .await
        .unwrap();
    let users = config
        .get("auth.providers.users.table")
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    db.get_schema_builder()
        .create(&users, |t| {
            t.big_integer("id").primary();
            t.string("password", 255);
            t.big_integer("credential_version");
        })
        .await
        .unwrap();
    db.table(&users)
        .insert(&[[
            ("id".into(), Value::Integer(7)),
            ("password".into(), Value::Text("hash-before".into())),
            ("credential_version".into(), Value::Integer(0)),
        ]
        .into()])
        .await
        .unwrap();
    App::set_facade_application(Some(&app), async {
        let mut user = <user::User as Model>::from_state(Default::default());
        user.set_attribute("id", Value::Integer(7));
        user.set_attribute("email", Value::Text("device@example.test".into()));
        user.set_attribute("password", Value::Text("hash-before".into()));
        user.set_attribute("credential_version", Value::Integer(0));
        // 模拟新注册的用户和数据库提供器使用不同的整数表示，仍须核对凭据和完整主键。
        for (key, password, expected) in [
            (Value::Unsigned(7), "hash-before", true),
            (Value::Unsigned(7), "stale", false),
            (Value::Text("007".into()), "hash-before", false),
            (Value::Unsigned(8), "hash-before", false),
        ] {
            let mut candidate = <user::User as Model>::from_state(user.state().clone());
            candidate.set_attribute("id", key.clone());
            candidate.set_attribute("password", Value::Text(password.into()));
            let mut probe = restored_request(&"a".repeat(40), &BTreeMap::new()).await;
            let login = Auth::session_guard(&mut probe, Some("web"))
                .unwrap()
                .login(Box::new(candidate), false)
                .await;
            assert_eq!(login.is_ok(), expected, "{key:?}: {login:?}");
            assert_eq!(
                probe
                    .session()
                    .unwrap()
                    .get(&SessionGuard::storage_key("web"))
                    .is_some(),
                expected,
                "{key:?}"
            );
        }
        let mut handler = manager.database_handler().unwrap();
        handler.set_metadata(DatabaseSessionMetadata {
            user_id: Some(Value::Integer(7)),
            ip_address: Some(Some("127.0.0.9".into())),
            user_agent: Some("Device test".into()),
        });
        let handler: Box<dyn openrust::contracts::session::SessionHandler> = if encrypt {
            Box::new(EncryptedStore::new(
                Box::new(handler),
                app.make::<dyn openrust::contracts::encryption::Encrypter>()
                    .await
                    .unwrap(),
            ))
        } else {
            Box::new(handler)
        };
        let mut store = Store::new("device_cookie", handler).unwrap();
        store.start().await.unwrap();
        let mut request: Request = http::Request::new(Body::empty()).into();
        request.set_session(store);
        let copied = <user::User as Model>::from_state(user.state().clone());
        Auth::session_guard(&mut request, Some("web"))
            .unwrap()
            .login(Box::new(copied), false)
            .await
            .unwrap();
        request.session_mut().unwrap().save().await.unwrap();
        let id = request.session().unwrap().get_id().to_owned();
        let rows = manager
            .database_handler()
            .unwrap()
            .sessions_for(Value::Integer(7))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert_eq!(rows[0].ip_address.as_deref(), Some("127.0.0.9"));
        assert_eq!(rows[0].user_agent.as_deref(), Some("Device test"));
        assert!(
            manager
                .database_handler()
                .unwrap()
                .sessions_for(Value::Integer(8))
                .await
                .unwrap()
                .is_empty()
        );
        let before = db.table(&table).get_rows().await.unwrap();
        let attributes = manager.read_database_session(&id).await.unwrap();
        // 独立生成的 v1 向量，固定字段长度、主键 JSON、凭据版本与 web 守卫绑定。
        assert_eq!(
            attributes["password_hash_web"],
            json!([
                55, 205, 49, 139, 202, 117, 149, 68, 219, 127, 89, 218, 133, 37, 19, 181, 255, 14,
                147, 177, 175, 2, 188, 177, 143, 26, 85, 167, 163, 255, 105, 162
            ])
        );
        assert!(
            SessionGuard::session_belongs_to_user(config.as_ref(), "web", &user, &attributes)
                .unwrap()
        );
        assert!(
            !SessionGuard::session_belongs_to_user(config.as_ref(), "admin", &user, &attributes)
                .unwrap()
        );
        use openrust::contracts::auth::Guard as _;
        let order = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let first_order = order.clone();
        Auth::add_session_validator("first", move |guard, user, session| {
            let first_order = first_order.clone();
            Box::pin(async move {
                assert_eq!(guard, "web");
                assert_eq!(user.get_auth_identifier().to_string(), "7");
                assert_eq!(session.get_id().len(), 40);
                tokio::task::yield_now().await;
                first_order.lock().unwrap().push(1);
                Ok(true)
            })
        })
        .unwrap();
        let deny_order = order.clone();
        Auth::add_session_validator("deny", move |_, _, _| {
            let deny_order = deny_order.clone();
            Box::pin(async move {
                deny_order.lock().unwrap().push(2);
                Ok(false)
            })
        })
        .unwrap();
        let mut restored = restored_request(&id, &attributes).await;
        restored
            .session_mut()
            .unwrap()
            .put("cart", serde_json::json!(["keep"]))
            .unwrap();
        restored
            .session_mut()
            .unwrap()
            .put("login_admin", serde_json::json!(99))
            .unwrap();
        assert!(
            Auth::session_guard(&mut restored, Some("web"))
                .unwrap()
                .user()
                .await
                .is_err()
        );
        assert_eq!(
            restored.session().unwrap().get("cart"),
            Some(&serde_json::json!(["keep"]))
        );
        assert_eq!(
            restored.session().unwrap().get("login_admin"),
            Some(&serde_json::json!(99))
        );
        assert!(
            restored
                .session()
                .unwrap()
                .get(openrust::auth::USER_ID_KEY)
                .is_none()
        );
        assert_eq!(*order.lock().unwrap(), [1, 2]);
        assert!(!restored.session().unwrap().has(openrust::auth::USER_ID_KEY));
        let replacement_order = order.clone();
        order.lock().unwrap().clear();
        Auth::add_session_validator("first", move |_, _, _| {
            let replacement_order = replacement_order.clone();
            Box::pin(async move {
                replacement_order.lock().unwrap().push(3);
                Ok(false)
            })
        })
        .unwrap();
        let mut restored = restored_request(&id, &attributes).await;
        assert!(
            Auth::session_guard(&mut restored, Some("web"))
                .unwrap()
                .user()
                .await
                .is_err()
        );
        assert_eq!(
            *order.lock().unwrap(),
            [3],
            "同名替换保持顺序，拒绝后不继续调用其他规则"
        );
        assert!(Auth::remove_session_validator("first").unwrap());
        assert!(!Auth::remove_session_validator("first").unwrap());
        assert!(Auth::remove_session_validator("deny").unwrap());
        let mut restored = restored_request(&id, &attributes).await;
        assert!(
            Auth::session_guard(&mut restored, Some("web"))
                .unwrap()
                .user()
                .await
                .unwrap()
                .is_some()
        );
        Auth::add_session_validator("error", |_, _, _| {
            Box::pin(async {
                Err(openrust::auth::AuthError::Configuration("会话策略不可用"))
            })
        })
        .unwrap();
        let mut restored = restored_request(&id, &attributes).await;
        assert!(
            Auth::session_guard(&mut restored, Some("web"))
                .unwrap()
                .user()
                .await
                .is_err()
        );
        assert!(Auth::remove_session_validator("error").unwrap());
        assert!(Auth::add_session_validator(" ", |_, _, _| Box::pin(async { Ok(true) })).is_err());
        let mut forged = attributes.clone();
        forged.remove("password_hash_web");
        assert!(
            !SessionGuard::session_belongs_to_user(config.as_ref(), "web", &user, &forged).unwrap()
        );
        forged.insert("password_hash_web".into(), json!(vec![0u8; 32]));
        assert!(
            !SessionGuard::session_belongs_to_user(config.as_ref(), "web", &user, &forged).unwrap()
        );
        user.set_attribute("credential_version", Value::Integer(1));
        assert!(
            !SessionGuard::session_belongs_to_user(config.as_ref(), "web", &user, &attributes)
                .unwrap()
        );
        assert!(
            manager
                .read_database_session("not-a-session-id")
                .await
                .is_err()
        );
        let missing = manager
            .read_database_session(&"z".repeat(40))
            .await
            .unwrap();
        assert!(!missing.contains_key("_auth"));
        assert_eq!(
            db.table(&table).get_rows().await.unwrap(),
            before,
            "只读加载不能保存、刷新时间或回收其他会话"
        );
        assert!(!SessionGuard::session_has_other_guard("web", &attributes));
        assert!(SessionGuard::session_has_other_guard("admin", &attributes));
        let mut shared = attributes.clone();
        shared.insert("login_admin".into(), json!(9));
        assert!(SessionGuard::session_has_other_guard("web", &shared));
        assert!(
            !manager
                .destroy_database_session_if(&id, 8_i64.into(), |_| true)
                .await
                .unwrap()
        );
        assert!(
            !manager
                .destroy_database_session_if(&id, 7_i64.into(), |_| false)
                .await
                .unwrap()
        );
        db.table(&table)
            .r#where("id", "=", id.as_str())
            .update(openrust::database::query::Record::from([(
                "last_activity".into(),
                Value::Integer(0),
            )]))
            .await
            .unwrap();
        assert!(
            manager
                .database_handler()
                .unwrap()
                .sessions_for(Value::Integer(7))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            !manager
                .read_database_session(request.session().unwrap().get_id())
                .await
                .unwrap()
                .contains_key("_auth")
        );
        assert!(
            !manager
                .destroy_database_session_if(&id, 7_i64.into(), |_| true)
                .await
                .unwrap()
        );
        request.session_mut().unwrap().save().await.unwrap();
        user.set_attribute("credential_version", Value::Integer(0));
        assert!(
            manager
                .destroy_database_session_if(&id, 7_i64.into(), |snapshot| {
                    SessionGuard::session_belongs_to_user(config.as_ref(), "web", &user, snapshot)
                        .unwrap()
                })
                .await
                .unwrap()
        );
        // 已读请求的迟到写回应使用 Existing，不得复活已退出设备。
        request.session_mut().unwrap().save().await.unwrap();
        assert!(
            !manager
                .database_handler()
                .unwrap()
                .validate_id(&id)
                .await
                .unwrap()
        );
        manager
            .extend("database", |_, _| {
                Ok(ArraySessionHandler::new(Duration::from_secs(120)))
            })
            .unwrap();
        assert!(
            manager.database_handler().is_err(),
            "同名自定义驱动不能冒充原生枚举支持"
        );
    })
    .await;
    db.get_schema_builder().drop(&table).await.unwrap();
    db.get_schema_builder().drop(&users).await.unwrap();
}
#[tokio::test]
async fn database_session_metadata_and_guard_ownership_are_read_only() {
    verify(false).await;
}
#[tokio::test]
async fn encrypted_database_sessions_use_native_store_and_key_resolution() {
    verify(true).await;
}
