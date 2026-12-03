use openrust::{
    foundation::configuration::Routing,
    http::{Body, HttpError, Json, Response},
    support::facades::{Route, Session},
    testing::TestApp,
};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

struct CannotSerialize;

impl Serialize for CannotSerialize {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("fixture serialization failed"))
    }
}

async fn store_notice() -> Result<Response, HttpError> {
    let before = Session::get("notice")?;
    Ok(
        Response::json(openrust::http::StatusCode::OK, json!({"before": before}))?
            .with("notice", "first")
            .with("ignored", CannotSerialize)
            .with("notice", "saved")
            .with("receipt", json!({"number":42})),
    )
}

async fn read_notice() -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({
        "notice": Session::get("notice")?,
        "receipt": Session::get("receipt")?,
        "ignored": Session::get("ignored")?,
    })))
}

#[tokio::test]
async fn response_flash_crosses_exactly_one_request_in_the_same_web_session() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","key":"a".repeat(32)}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"flash_session"}),
                    ),
                ]
                .into())
            })
            .with_routing(
                Routing::default()
                    .web(|| {
                        Route::get("/draft/write", store_notice)?;
                        Route::get("/draft/read", read_notice)?;
                        Ok(())
                    })
                    .api(|| {
                        Route::get("/draft/write", || async {
                            Response::no_content().with("notice", "api")
                        })?;
                        Ok(())
                    }),
            )
    })
    .unwrap();

    let first = app.get("/draft/write").await.unwrap();
    first.assert_ok().assert_json_exact(json!({"before":null}));
    let cookie = first
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap())
        .find(|value| value.starts_with("flash_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap();

    let cookie_read = || {
        ::http::Request::get("/draft/read")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap()
    };
    app.get("/draft/read")
        .await
        .unwrap()
        .assert_json_exact(json!({"notice":null,"receipt":null,"ignored":null}));
    app.call(cookie_read())
        .await
        .unwrap()
        .assert_json_exact(json!({"notice":"saved","receipt":{"number":42},"ignored":null}));
    app.call(cookie_read())
        .await
        .unwrap()
        .assert_json_exact(json!({"notice":null,"receipt":null,"ignored":null}));

    let rejected_flash = app
        .call(
            ::http::Request::get("/api/draft/write")
                .header("cookie", cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    rejected_flash.assert_no_content(None);
    assert!(!rejected_flash.headers().contains_key("set-cookie"));
    app.call(cookie_read())
        .await
        .unwrap()
        .assert_json_exact(json!({"notice":null,"receipt":null,"ignored":null}));
}
