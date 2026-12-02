use std::{sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::{Response, StatusCode},
    support::facades::Route,
    validation::{PasswordRule, Rule, Rules, Valid},
};
use serde_json::{Value, json};

#[openrust::input]
#[validate(anyone)]
struct SignUp {
    #[validate(required, password, confirmed)]
    password: String,
}

#[openrust::input]
#[validate(anyone)]
struct AdminChange {
    #[validate(required, password(min = 8, max = 12, symbols), confirmed)]
    password: String,
}

async fn signup(Valid(input): Valid<SignUp>) -> Response {
    drop(input.password);
    Response::empty(StatusCode::NO_CONTENT)
}

async fn admin(Valid(input): Valid<AdminChange>) -> Response {
    drop(input.password);
    Response::empty(StatusCode::NO_CONTENT)
}

fn configure(builder: ApplicationBuilder, policy: Option<PasswordRule>) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
        })
        .with_services(move |app| {
            if let Some(policy) = policy {
                app.instance(policy);
            }
        })
        .with_routing(Routing::default().api(|| {
            Route::post("/signup", signup)?;
            Route::post("/admin/change", admin)?;
            Ok(())
        }))
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn server(
    root: &std::path::Path,
    policy: Option<PasswordRule>,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let app = configure(Application::configure(root.to_path_buf()), policy)
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    (address, server)
}

async fn submit(
    client: &reqwest::Client,
    address: std::net::SocketAddr,
    path: &str,
    body: Value,
) -> reqwest::Response {
    client
        .post(format!("http://{address}{path}"))
        .header("accept", "application/json")
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn declared_policies_use_the_owning_application_and_explicit_options() {
    const POLICY: PasswordRule = PasswordRule::min(12).letters().mixed_case().numbers();
    let roots = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let (default, default_server) = server(roots[0].path(), None).await;
    let (custom, custom_server) = server(roots[1].path(), Some(POLICY)).await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();

    let valid = json!({"password":"abcd Ef1", "password_confirmation":"abcd Ef1"});
    for (address, endpoint, accepted) in [
        (default, "/api/signup", true),
        (custom, "/api/signup", false),
        (custom, "/api/admin/change", true),
        (default, "/api/admin/change", true),
    ] {
        let result = submit(&client, address, endpoint, valid.clone()).await;
        assert_eq!(result.status().as_u16(), if accepted { 204 } else { 422 });
        if accepted {
            assert!(result.bytes().await.unwrap().is_empty());
        } else {
            assert!(result.json::<Value>().await.unwrap()["errors"]["password"].is_array());
        }
    }
    let valid = json!({"password":"Abcdefghi1jk", "password_confirmation":"Abcdefghi1jk"});
    assert_eq!(
        submit(&client, custom, "/api/signup", valid).await.status(),
        StatusCode::NO_CONTENT
    );
    for (password, confirmation) in [
        ("abcdefgh", "abcdefgh"),
        ("abcd Ef1", "different"),
        ("abcd Ef123456", "abcd Ef123456"),
    ] {
        let invalid = submit(
            &client,
            custom,
            "/api/admin/change",
            json!({
                "password": password, "password_confirmation": confirmation
            }),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(invalid.json::<Value>().await.unwrap()["errors"]["password"].is_array());
    }
    for server in [default_server, custom_server] {
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
}

#[tokio::test]
async fn programmatic_password_rules_work_outside_an_application() {
    let rules = || Rules::new().field("secret", [Rule::password()]);
    let accepted = rules()
        .validate(json!({"secret":"12345678"}).as_object().unwrap())
        .await;
    assert!(accepted.is_ok());
    assert!(
        rules()
            .validate(json!({"secret":"1234567"}).as_object().unwrap())
            .await
            .is_err()
    );

    let explicit = Rules::new().field("secret", [PasswordRule::min(1).max(0).message("超出限制")]);
    let failure = explicit
        .validate(json!({"secret":"a"}).as_object().unwrap())
        .await
        .unwrap_err();
    assert!(format!("{failure:?}").contains("超出限制"));
}
