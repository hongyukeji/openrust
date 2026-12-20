use openrust::{
    container::Callback,
    contracts::auth::{Authenticatable, MustVerifyEmail},
    database::{
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult, Value,
        eloquent::{
            Model,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
        },
    },
    testing::TestApp,
};
use serde_json::json;
use std::sync::{Arc, Mutex};

#[path = "../../app/models/mod.rs"]
mod models;

#[derive(Clone, Default)]
struct VerificationEvents(Arc<Mutex<Vec<ModelEvent>>>);

impl ModelEventListener<models::User> for VerificationEvents {
    fn handle<'a>(
        &'a self,
        event: ModelEvent,
        _: &'a mut models::User,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        self.0.lock().unwrap().push(event);
        Box::pin(async { Ok(ModelEventResponse::Continue) })
    }
}

struct ChangeEmail;

impl ModelEventListener<models::User> for ChangeEmail {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        _: &'a mut models::User,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            connection
                .statement(
                    "UPDATE layer_users SET email = 'member@example.test' WHERE id = 7",
                    &[],
                )
                .await?;
            Ok(ModelEventResponse::Continue)
        })
    }
}

#[tokio::test]
async fn stock_user_keeps_conditional_verification_on_its_named_connection() {
    let mut fixture = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            let driver = std::env::var("LAYERING_TEST_DRIVER").unwrap_or("sqlite".into());
            let mut database = match driver.as_str() {
                "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
                "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
                "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
                _ => panic!("未知验收数据库"),
            };
            database["prefix"] = json!("layer_");
            Ok([(
                "database".into(),
                json!({
                    "default":"unrelated",
                    "connections":{
                        "unrelated":{"driver":"sqlite","database":":memory:"},
                        "verification":database
                    }
                }),
            )]
            .into())
        })
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let events = VerificationEvents::default();
    for event in [ModelEvent::Updating, ModelEvent::Updated] {
        models::User::register_model_event(fixture.app(), event, events.clone()).unwrap();
    }
    let connection = fixture
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(Some("verification"))
        .unwrap();
    connection
        .get_schema_builder()
        .create("users", |table| {
            table.big_integer("id").primary();
            table.string("name", 255);
            table.string("email", 255);
            table.timestamp("email_verified_at", None).nullable();
            table.string("password", 255).nullable();
            table.remember_token();
            table.timestamp("created_at", None).nullable();
            table.timestamp("updated_at", None).nullable();
        })
        .await
        .unwrap();
    connection
        .table("users")
        .insert(&[[
            ("id".into(), Value::Integer(7)),
            ("name".into(), "Member".into()),
            ("email".into(), "Member@example.test".into()),
        ]
        .into()])
        .await
        .unwrap();

    fixture
        .app()
        .call(
            Callback::new(&[], |_| async {
                let users = models::User::query_on(&connection);
                let key: <models::User as Model>::Key = 7_u64;
                let mut user = users.find(key).await.unwrap().unwrap();
                assert!(users.find(99_u64).await.unwrap().is_none());
                assert_eq!(openrust::auth::Authenticatable::auth_id(&user), 7);
                assert_eq!(
                    user.get_email_verification_identifier().unwrap(),
                    user.get_auth_identifier()
                );
                assert_eq!(
                    user.get_auth_attribute("email").unwrap(),
                    Some("Member@example.test".into())
                );
                assert!(
                    user.as_password_reset().is_some() && user.as_email_verification().is_some()
                );
                user.set_attribute("name", "Unsaved");
                assert!(user.mark_email_as_verified().await.unwrap());
                assert!(user.has_verified_email());
                assert!(user.updated_at.is_some());
                let verified = user.state().get_attributes().clone();
                assert!(!user.mark_email_as_verified().await.unwrap());
                assert_eq!(user.state().get_attributes(), &verified);
                assert_eq!(
                    *events.0.lock().unwrap(),
                    [ModelEvent::Updating, ModelEvent::Updated]
                );
                let row = connection
                    .table("users")
                    .first_row()
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(row.get("name"), Some(&Value::from("Member")));
                assert_eq!(
                    row.get(models::User::EMAIL_VERIFIED_AT.name()),
                    user.get_attribute(models::User::EMAIL_VERIFIED_AT.name())
                );
                assert!(user.mark_email_as_unverified().await.unwrap());
                assert!(!user.has_verified_email());
                assert!(!user.mark_email_as_unverified().await.unwrap());

                // 大小写不同的旧邮箱不能验证或撤销当前邮箱。
                user.set_attribute(models::User::EMAIL.name(), "member@example.test");
                let stale = user.state().get_attributes().clone();
                assert!(!user.mark_email_as_verified().await.unwrap());
                assert_eq!(user.state().get_attributes(), &stale);
                user.set_attribute(models::User::EMAIL.name(), "Member@example.test");
                assert!(user.mark_email_as_verified().await.unwrap());
                user.set_attribute(models::User::EMAIL.name(), "member@example.test");
                let stale_verified = user.state().get_attributes().clone();
                assert!(!user.mark_email_as_unverified().await.unwrap());
                assert_eq!(user.state().get_attributes(), &stale_verified);

                user.set_attribute(models::User::EMAIL.name(), "Member@example.test");
                assert!(user.mark_email_as_unverified().await.unwrap());
                models::User::register_model_event(
                    fixture.app(),
                    ModelEvent::Updating,
                    ChangeEmail,
                )
                .unwrap();
                events.0.lock().unwrap().clear();
                assert!(!user.mark_email_as_verified().await.unwrap());
                assert!(!user.has_verified_email());
                assert_eq!(*events.0.lock().unwrap(), [ModelEvent::Updating]);
                assert_eq!(
                    connection
                        .scalar("SELECT COUNT(email_verified_at) FROM layer_users", &[])
                        .await
                        .unwrap(),
                    Value::Integer(0)
                );
                user.set_attribute(models::User::ID.name(), 99_i64);
                assert!(!user.mark_email_as_unverified().await.unwrap());
                connection.get_schema_builder().drop("users").await.unwrap();
                let before_error = user.state().get_attributes().clone();
                assert!(user.mark_email_as_verified().await.is_err());
                assert_eq!(user.state().get_attributes(), &before_error);
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}
