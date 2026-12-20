use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{
        Application,
        configuration::Routing,
        http::{Kernel, ValidatedFormRequest},
    },
    http::{HttpError, Response, StatusCode},
    routing::Router,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
#[path = "fixtures/request_generated/approved.rs"]
mod approved;
#[path = "fixtures/request_generated/denied.rs"]
mod denied;
async fn deny(_: ValidatedFormRequest<denied::StoreArticleRequest>) -> Result<Response, HttpError> {
    panic!("默认生成的表单必须先获得授权");
}
async fn approve(
    form: ValidatedFormRequest<approved::ApprovedRequest>,
) -> Result<Response, HttpError> {
    Response::json(StatusCode::CREATED, form.into_parts().1.into_value())
}

// DOC modules

async fn collision<F: openrust::foundation::http::FormRequest + Default + 'static>(
    _: ValidatedFormRequest<F>,
) -> Result<Response, HttpError> {
    panic!("默认表单必须拒绝");
}

// DOC transport

// DOC send

#[tokio::test]
async fn generated_request_types_authorize_and_validate_real_http_before_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok(BTreeMap::from([(
                "app".into(),
                json!({"locale":"en","supported_locales":[]}),
            )]))
        })
        .with_route_files(Routing::new(|_| {
            let mut r = Router::new();
            r.post("/deny", deny);
            r.post("/approve", approve);
            r.post(
                "/collision/Request",
                collision::<collision_request::Request>,
            );
            r.post(
                "/collision/FormRequest",
                collision::<collision_formrequest::FormRequest>,
            );
            r.post("/collision/Box", collision::<collision_box::Box>);
            r.post("/collision/Option", collision::<collision_option::Option>);
            r.post("/collision/Vec", collision::<collision_vec::Vec>);
            r.post("/collision/Result", collision::<collision_result::Result>);
            Ok(r)
        }))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    for path in [
        "/collision/Request",
        "/collision/FormRequest",
        "/collision/Box",
        "/collision/Option",
        "/collision/Vec",
        "/collision/Result",
    ] {
        assert_eq!(send(address, "POST", path, "{}", "").await.0, 403);
    }
    assert_eq!(
        send(address, "POST", "/deny", r#"{"title":"Hello"}"#, "")
            .await
            .0,
        403
    );
    for body in ["{}", r#"{"title":"x"}"#] {
        let (status, data, _) = send(address, "POST", "/approve", body, "").await;
        assert_eq!(status, 422, "{data}");
        assert!(data["errors"]["title"].is_array());
    }
    let (status, data, _) = send(
        address,
        "POST",
        "/approve",
        r#"{"title":"Hello","admin":true}"#,
        "",
    )
    .await;
    assert_eq!(status, 201);
    assert_eq!(data, json!({"title":"Hello"}));
    server.abort();
    let _ = server.await;
}
