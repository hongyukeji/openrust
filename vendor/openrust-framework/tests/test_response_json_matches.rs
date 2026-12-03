use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    foundation::configuration::Routing,
    http::{Response, StatusCode},
    support::facades::Route,
    testing::{TestApp, TestResponse, json::AssertableJson},
};
use serde::Serialize;
use serde_json::json;

fn app() -> TestApp {
    TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|| {
            Route::get("/users", || {
                Response::json(
                    StatusCode::OK,
                    json!({
                        "data":[{"id":1,"name":"Ada"},{"id":2,"name":"Grace"}],
                        "meta":{"total":2,"cursor":null},
                    }),
                )
            })?;
            Route::get("/array", || Response::json(StatusCode::OK, json!([1, 2])))?;
            Route::get("/scalar", || Response::json(StatusCode::OK, json!(null)))?;
            Route::get("/false", || Response::json(StatusCode::OK, json!(false)))?;
            Route::get("/empty", || {
                Response::json(StatusCode::OK, json!({"data":[]}))
            })?;
            Route::get("/bad", || "not JSON")?;
            Ok(())
        }))
    })
    .unwrap()
}

fn assert_users<'a, 'json>(json: &'a AssertableJson<'json>) -> &'a AssertableJson<'json> {
    json.has_count("data", 2)
        .has_count_in("data", 1..=3)
        .first("data", |user| {
            user.equals("name", "Ada").missing("password").etc()
        })
        .each("data", |user| {
            user.satisfies("id", |id: u64| id > 0).has("name")
        })
        .scope("meta", |meta| {
            meta.has_any(&["total", "cursor", "missing"])
                .equals("total", 2)
                .contains("", 2)
                .satisfies("cursor", |cursor: Option<String>| cursor.is_none())
        })
}

#[tokio::test]
async fn native_chain_matches_the_actual_json_response() {
    let mut app = app();
    app.get("/api/users")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_matches(assert_users)
        .assert_json_matches(|json| {
            assert_eq!(json.prop("data.1.name"), Some(&json!("Grace")));
            json.has("meta.cursor")
        });
    app.get("/api/array")
        .await
        .unwrap()
        .assert_json_matches(|json| json.equals("0", 1).has("1").contains("", 1))
        .assert_json_matches(|json| json.has_count_in("", 2..).etc())
        .assert_json_with(|json| {
            json.has("0");
        });
    for (path, value) in [("/api/scalar", json!(null)), ("/api/false", json!(false))] {
        let response = app.get(path).await.unwrap();
        assert!(response.decode_response_json().is_err());
        response.assert_json_matches(|json| json.equals("", value));
        assert!(response.decode_response_json().is_err());
    }
}

#[tokio::test]
async fn unmatched_keys_and_wrong_shapes_stop_the_public_consumer() {
    let mut app = app();
    let response = app.get("/api/users").await.unwrap();
    fails(&response, "meta", |r| {
        r.assert_json_matches(|json| json.has("data"))
    });
    fails(&response, "cursor", |r| {
        r.assert_json_matches(|json| json.etc().scope("meta", |meta| meta.equals("total", 2)))
    });
    fails(&response, "无法反序列化", |r| {
        r.assert_json_matches(|json| json.etc().satisfies("data.0.id", |_: String| true))
    });
    fails(&response, "meta.cursor", |r| {
        r.assert_json_matches(|json| json.etc().missing("meta.cursor"))
    });
    fails(&response, "数组或对象", |r| {
        r.assert_json_matches(|json| json.etc().scope("meta.total", |value| value.etc()))
    });

    let response = app.get("/api/empty").await.unwrap();
    fails(&response, "没有项目", |r| {
        r.assert_json_matches(|json| json.first("data", |item| item.etc()))
    });
    fails(&response, "没有项目", |r| {
        r.assert_json_matches(|json| json.each("data", |item| item.etc()))
    });
    let response = app.get("/api/array").await.unwrap();
    fails(&response, "未经检查", |r| {
        r.assert_json_matches(|json| json.has("0"))
    });
    let response = app.get("/api/bad").await.unwrap();
    fails(&response, "不是有效 JSON", |r| {
        r.assert_json_matches(|json| json.etc())
    });
}

fn fails(
    response: &TestResponse,
    diagnostic: &str,
    invoke: impl FnOnce(&TestResponse) -> &TestResponse,
) {
    let failure = catch_unwind(AssertUnwindSafe(|| invoke(response))).unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains(diagnostic), "{message}");
}

#[tokio::test]
async fn serialized_assertions_keep_json_document_types_and_array_positions() {
    #[derive(Serialize)]
    struct User<'a> {
        id: u64,
        name: &'a str,
    }

    let mut app = app();
    let users = app.get("/api/users").await.unwrap();
    users.assert_json_contains(json!({"data": [User { id: 1, name: "Ada" }]}));
    users.assert_json_contains(json!({"meta": {"cursor": null}}));
    for expected in [
        json!({"data":[{"id":"1"}]}),
        json!({"data":[{"id":2}]}),
        json!({"data":{"0":{"id":1}}}),
        json!({"meta":{"missing":null}}),
    ] {
        fails(&users, "缺少预期子集", |r| {
            r.assert_json_contains(expected)
        });
    }
    let array = app.get("/api/array").await.unwrap();
    array
        .assert_json_contains([1])
        .assert_json_exact([1, 2])
        .assert_json_similar([2, 1]);
    fails(&array, "不完全相同", |r| r.assert_json_exact([2, 1]));
    fails(&array, "不相似", |r| r.assert_json_similar([1, 1]));
    users.assert_json_similar(json!({
        "meta": {"cursor":null, "total":2},
        "data":[{"name":"Grace", "id":2},{"name":"Ada", "id":1}]
    }));
    fails(&users, "不相似", |r| {
        r.assert_json_similar(json!({"data":[{"id":1},{"id":2}]}))
    });
    for (path, value) in [("/api/scalar", json!(null)), ("/api/false", json!(false))] {
        let response = app.get(path).await.unwrap();
        response
            .assert_json_contains(&value)
            .assert_json_exact(&value)
            .assert_json_similar(&value);
        assert!(response.decode_response_json().is_err());
    }
    let invalid = app.get("/api/bad").await.unwrap();
    fails(&invalid, "不是有效 JSON", |r| {
        r.assert_json_exact(false)
    });
    fails(&users, "无法序列化", |r| {
        r.assert_json_contains(std::collections::BTreeMap::from([((1, 2), "value")]))
    });
}
