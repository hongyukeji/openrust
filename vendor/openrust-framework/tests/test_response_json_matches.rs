use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    foundation::configuration::Routing,
    http::{Response, StatusCode},
    support::facades::Route,
    testing::{AssertableJson, MakesHttpRequests, TestApp, TestResponse},
};
use serde::Serialize;
use serde_json::json;

fn app() -> TestApp {
    TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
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
            Route::get("/dictionary", || {
                Response::json(
                    StatusCode::OK,
                    json!({"data":{"":{"name":"Ada"}, "last.name":{"name":"Grace"}}}),
                )
            })?;
            Route::get("/scalar", || Response::json(StatusCode::OK, json!(null)))?;
            Route::get("/false", || Response::json(StatusCode::OK, json!(false)))?;
            Route::get("/empty", || {
                Response::json(StatusCode::OK, json!({"data":[]}))
            })?;
            Route::get("/bad", || "not JSON")?;
            Route::get("/redirect", || {
                Response::empty(StatusCode::FOUND).with_header("location", "/api/users")
            })?;
            Ok(())
        }))
    })
    .unwrap()
}

fn assert_users(json: &AssertableJson) -> &AssertableJson {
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
    app.app()
        .get("/api/users")
        .await
        .assert_ok()
        .assert_json_matches(assert_users)
        .assert_json_matches(|json| {
            json.scope("data", |items| {
                items.each("", |user| user.has("id").has("name"))
            })
            .has("meta")
        })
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
async fn object_scopes_use_literal_keys_from_the_http_response() {
    let fixture = app();
    let response = fixture.app().get("/api/dictionary").await;
    response.assert_json_matches(|json| {
        json.scope("data", |entries| {
            entries.each("", |entry| entry.has("name"))
        })
    });
    fails(&response, "data.last.name", |r| {
        r.assert_json_matches(|json| {
            json.scope("data", |entries| {
                entries.first("", |entry| entry.has("name"))
            })
        })
    });
    let mut names = Vec::new();
    response.assert_ok().assert_json_matches(|json| {
        json.first("data", |first: &openrust::testing::json::AssertableJson| {
            first.equals("name", "Ada")
        })
        .each("data", |entry| {
            names.push(entry.prop("name").unwrap().as_str().unwrap().to_owned());
            entry
        })
    });
    assert_eq!(names, ["Ada", "Grace"]);
    fails(&response, "data.last.name.name", |r| {
        r.assert_json_matches(|json| json.each("data", |entry| entry.equals("name", "Ada")))
    });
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
async fn fragments_and_missing_paths_use_the_same_json_tree() {
    #[derive(Serialize)]
    struct UserId {
        id: u64,
    }

    let mut app = app();
    let users = app.get("/api/users").await.unwrap();
    users
        .assert_json_fragment(UserId { id: 2 })
        .assert_json_fragment([UserId { id: 1 }])
        .assert_json_fragments(&[json!({"name":"Ada"}), json!(null)])
        .assert_json_missing(json!({"id":1,"name":"Grace"}))
        .assert_json_missing(json!({"id":"1"}))
        .assert_json_missing([UserId { id: 2 }])
        .assert_json_missing_paths(&["data.0.password", "data.2", "data.*.name"]);
    fails(&users, "data.1", |r| {
        r.assert_json_missing(UserId { id: 2 })
    });
    fails(&users, "data.0.name", |r| r.assert_json_missing("Ada"));
    fails(&users, "meta.cursor", |r| {
        r.assert_json_missing_path("meta.cursor")
    });
    fails(&users, "缺少片段", |r| {
        r.assert_json_fragment(json!({"id":1,"name":"Grace"}))
    });
    let scalar = app.get("/api/scalar").await.unwrap();
    scalar
        .assert_json_fragment(json!(null))
        .assert_json_missing_path("missing");
    fails(&scalar, "响应根", |r| r.assert_json_missing(json!(null)));
    fails(&scalar, "值为 null", |r| r.assert_json_missing_path(""));
    let invalid = app.get("/api/bad").await.unwrap();
    fails(&invalid, "不是有效 JSON", |r| {
        r.assert_json_missing(false)
    });
    fails(&invalid, "不是有效 JSON", |r| {
        r.assert_json_missing_path("missing")
    });
}

#[tokio::test]
async fn field_assertions_distinguish_absence_null_and_deserialization_failure() {
    let mut app = app();
    let users = app.get("/api/users").await.unwrap();
    users
        .assert_json_path("data.0.id", 1)
        .assert_json_path("meta.cursor", Option::<String>::None)
        .assert_json_path_where("meta.total", |count: u64| count == 2)
        .assert_json_path_where("meta.cursor", |cursor: Option<String>| cursor.is_none());
    fails(&users, "缺少路径", |r| {
        r.assert_json_path("meta.absent", json!(null))
    });
    fails(&users, "缺少路径", |r| {
        r.assert_json_path("data.*.id", [1, 2])
    });
    fails(&users, "不匹配", |r| {
        r.assert_json_path("data.0.id", "1")
    });
    fails(&users, "未满足断言条件", |r| {
        r.assert_json_path_where("meta.total", |count: u64| count == 3)
    });
    for (path, message) in [("meta.total", "无法反序列化"), ("meta.absent", "缺少路径")] {
        fails(&users, message, |r| {
            r.assert_json_path_where(path, |_: Option<String>| {
                panic!("路径查找或反序列化失败时不应执行谓词")
            })
        });
    }
    let scalar = app.get("/api/false").await.unwrap();
    scalar
        .assert_json_path("", false)
        .assert_json_path_where("", |value: bool| !value);
    let invalid = app.get("/api/bad").await.unwrap();
    fails(&invalid, "不是有效 JSON", |r| {
        r.assert_json_path("", false)
    });
}

#[tokio::test]
async fn reads_complete_json_values_and_reports_invalid_bodies() {
    #[derive(serde::Deserialize)]
    struct Metadata {
        total: u64,
    }

    #[derive(serde::Deserialize)]
    struct Payload {
        meta: Metadata,
    }

    let mut app = app();
    let users = app.get("/api/users").await.unwrap();
    assert_eq!(users.json()["data"][0]["name"], "Ada");
    assert_eq!(users.try_json::<Payload>().unwrap().meta.total, 2);
    assert!(users.try_json::<Vec<u64>>().unwrap_err().is_data());
    for (route, expected) in [("/api/scalar", json!(null)), ("/api/false", json!(false))] {
        assert_eq!(app.get(route).await.unwrap().json(), expected);
    }

    let bad = app.get("/api/bad").await.unwrap();
    assert!(bad.try_json::<serde_json::Value>().unwrap_err().is_syntax());
    fails(&bad, "not JSON", |response| {
        response.json();
        response
    });
    let redirect = app.get("/api/redirect").await.unwrap();
    fails(
        &redirect,
        "302 Found，重定向到 /api/users",
        |response| {
            response.json();
            response
        },
    );
}

#[tokio::test]
async fn structure_assertions_apply_exactness_to_objects_selected_by_wildcards() {
    let mut app = app();
    let users = app.get("/api/users").await.unwrap();
    users
        .assert_json_structure(["data", "meta"])
        .assert_json_structure(json!([{"data":{"*":["id"]}}, "meta"]))
        .assert_exact_json_structure(json!({
            "data":{"*":["id", "name"]},
            "meta":["total", "cursor"],
        }))
        .assert_exact_json_structure(json!({"*":null}));
    fails(&users, "额外字段 data.0.name", |r| {
        r.assert_exact_json_structure(json!({"data":{"*":["id"]}, "meta":null}))
    });
    fails(&users, "额外字段 data", |r| {
        r.assert_exact_json_structure(json!({}))
    });
    fails(&users, "JSON 缺少字段 meta.absent", |r| {
        r.assert_json_structure(json!({"meta":{"absent":null}}))
    });
    fails(&users, "meta.cursor.id 要求对象", |r| {
        r.assert_json_structure(json!({"meta":{"cursor":["id"]}}))
    });
    fails(&users, "meta.cursor 要求数组或对象", |r| {
        r.assert_json_structure(json!({"meta":{"cursor":["*"]}}))
    });
    fails(
        &users,
        "结构列表只接受字段名或嵌套对象",
        |r| r.assert_json_structure([false]),
    );
    let array = app.get("/api/array").await.unwrap();
    array.assert_exact_json_structure(["*"]);
    fails(&array, "0 要求对象", |r| r.assert_json_structure(["0"]));
    app.get("/api/empty")
        .await
        .unwrap()
        .assert_exact_json_structure(json!({"data":{"*":["id"]}}));
    app.get("/api/scalar")
        .await
        .unwrap()
        .assert_exact_json_structure(json!(null));
    let invalid = app.get("/api/bad").await.unwrap();
    fails(&invalid, "不是有效 JSON", |r| {
        r.assert_json_structure(json!(null))
    });
}

#[tokio::test]
async fn count_failures_identify_the_selected_collection_and_reason() {
    let mut app = app();
    let users = app.get("/api/users").await.unwrap();
    fails(
        &users,
        r#""data" 项目数量不匹配，预期 3 项，实际 2 项"#,
        |r| r.assert_json_count_at("data", 3),
    );
    fails(&users, r#""meta.missing" 不存在"#, |r| {
        r.assert_json_count_at("meta.missing", 0)
    });
    fails(
        &users,
        r#""meta.cursor" 不是可计数的数组或对象"#,
        |r| r.assert_json_count_at("meta.cursor", 0),
    );
    let dictionary = app.get("/api/dictionary").await.unwrap();
    fails(
        &dictionary,
        r#"["data", "last.name"] 项目数量不匹配"#,
        |r| r.assert_json_count_at_segments(2, &["data", "last.name"]),
    );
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
    users.assert_json(json!({"data": [User { id: 1, name: "Ada" }]}));
    users.assert_json(json!({"meta": {"cursor": null}}));
    for expected in [
        json!({"data":[{"id":"1"}]}),
        json!({"data":[{"id":2}]}),
        json!({"data":{"0":{"id":1}}}),
        json!({"meta":{"missing":null}}),
    ] {
        fails(&users, "缺少预期子集", |r| r.assert_json(expected));
    }
    let array = app.get("/api/array").await.unwrap();
    array
        .assert_json([1])
        .assert_exact_json([1, 2])
        .assert_similar_json([2, 1]);
    fails(&array, "不完全相同", |r| r.assert_exact_json([2, 1]));
    fails(&array, "不相似", |r| r.assert_similar_json([1, 1]));
    users.assert_similar_json(json!({
        "meta": {"cursor":null, "total":2},
        "data":[{"name":"Grace", "id":2},{"name":"Ada", "id":1}]
    }));
    fails(&users, "不相似", |r| {
        r.assert_similar_json(json!({"data":[{"id":1},{"id":2}]}))
    });
    for (path, value) in [("/api/scalar", json!(null)), ("/api/false", json!(false))] {
        let response = app.get(path).await.unwrap();
        response
            .assert_json(&value)
            .assert_exact_json(&value)
            .assert_similar_json(&value);
        assert!(response.decode_response_json().is_err());
    }
    let invalid = app.get("/api/bad").await.unwrap();
    fails(&invalid, "不是有效 JSON", |r| {
        r.assert_exact_json(false)
    });
    fails(&users, "无法序列化", |r| {
        r.assert_json(std::collections::BTreeMap::from([((1, 2), "value")]))
    });
}
