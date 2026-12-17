use std::collections::{BTreeMap, HashMap};

use indexmap::IndexMap;
use openrust::{
    foundation::configuration::Routing,
    prelude::*,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::{Value, json};

type Counts = IndexMap<u16, Option<u8>>;

#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum Channel {
    #[serde(rename = "01")]
    Primary,
    #[serde(rename = "backup")]
    Backup,
}

#[openrust::input]
struct Group {
    #[serde(alias = "numbers")]
    counts: Counts,
    channels: BTreeMap<Channel, u8>,
}

#[openrust::input]
#[validate(anyone)]
struct Report {
    #[serde(alias = "departments")]
    groups: Vec<Group>,
}

async fn report(Valid(input): Valid<Report>) -> Json<Value> {
    Json(json!(input.groups[0].channels))
}

#[openrust::input]
struct Reading {
    #[validate(min_value(1))]
    amount: u8,
}

#[openrust::input]
#[validate(anyone)]
struct Samples {
    #[validate]
    readings: BTreeMap<jiff::Timestamp, Reading>,
}

async fn samples(Valid(input): Valid<Samples>) -> Json<Value> {
    Json(input.validation_data().unwrap().as_value().clone())
}

#[openrust::input]
#[validate(anyone)]
struct Metrics {
    counts: BTreeMap<i8, u8>,
    flags: HashMap<bool, u8>,
    totals: Counts,
    labels: BTreeMap<String, String>,
}

async fn store(Valid(input): Valid<Metrics>) -> Json<Value> {
    Json(
        json!({"counts":input.counts,"flags":input.flags,"totals":input.totals,"labels":input.labels}),
    )
}

fn parse(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let input = request.parse::<Metrics>().await?;
        Ok(Json(json!(input.totals.len())))
    })
}

fn fixture() -> TestApp {
    TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/parse", parse);
            router.post("/samples", samples);
            router.post("/report", report);
            router
                .post("/metrics", store)
                .middleware_name("precognitive");
            Ok(())
        }))
    })
    .unwrap()
}

#[tokio::test]
async fn custom_keys_follow_serde_and_errors_preserve_nested_aliases() {
    let fixture = fixture();
    let post = || {
        fixture
            .app()
            .post("/api/report")
            .header("accept", "application/json")
    };
    post()
        .json(json!({"departments":[{"numbers":{"1":2},"channels":{"01":3}}]}))
        .await
        .assert_ok()
        .assert_json_path("01", json!(3));
    let data =
        json!({"departments":[{"numbers":{"01":2,"2":256},"channels":{"01":1,"backup":256}}]});
    for request in [
        post().json(data),
        post().form([
            ("departments[0][numbers][01]", "2"),
            ("departments[0][numbers][2]", "256"),
            ("departments[0][channels][01]", "1"),
            ("departments[0][channels][backup]", "256"),
        ]),
    ] {
        let response = request.await;
        response.assert_status(422).assert_json_validation_errors(&[
            "departments.0.numbers.01",
            "departments.0.numbers.2",
            "departments.0.channels.backup",
        ]);
        assert_eq!(response.json()["errors"].as_object().unwrap().len(), 3);
    }
    let unknown = json!({"departments":[{"numbers":{"1":2},"channels":{"unknown":1}}]});
    post()
        .json(unknown)
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["departments.0.channels.unknown"]);
}

#[tokio::test]
async fn map_errors_preserve_submitted_keys_and_respect_selection() {
    let fixture = fixture();
    let app = fixture.app();
    let post = || {
        app.post("/api/metrics")
            .header("accept", "application/json")
    };
    let data = json!({"counts":{"01":1,"128":1,"-129":1,"2":256,"-0":1,"+1":1},
        "flags":{"bad":1,"true":256},"totals":{"0":null,"01":1,"2":256},"labels":{"01":"ok"}});
    for request in [
        post().json(&data),
        post().form([
            ("counts[01]", "1"),
            ("counts[128]", "1"),
            ("counts[-129]", "1"),
            ("counts[2]", "256"),
            ("counts[-0]", "1"),
            ("counts[+1]", "1"),
            ("flags[bad]", "1"),
            ("flags[true]", "256"),
            ("totals[01]", "1"),
            ("totals[2]", "256"),
            ("labels[01]", "ok"),
        ]),
    ] {
        let response = request.await;
        let errors = response.json()["errors"].clone();
        let expected = [
            "counts.01",
            "counts.128",
            "counts.-129",
            "counts.2",
            "counts.-0",
            "counts.+1",
            "flags.bad",
            "flags.true",
            "totals.01",
            "totals.2",
        ];
        response.assert_status(422);
        for key in expected {
            assert!(errors[key].is_array(), "{key}: {errors}");
        }
        assert_eq!(errors.as_object().unwrap().len(), expected.len());
    }
    post()
        .json(&data)
        .header("precognition", "true")
        .header("precognition-validate-only", "labels")
        .await
        .assert_status(204);
    let valid = json!({"counts":{"-1":2,"0":3},"flags":{"false":4},"totals":{"0":null},"labels":{"01":"ok"}});
    post()
        .json(valid)
        .await
        .assert_ok()
        .assert_json_path("labels.01", json!("ok"));
}

#[tokio::test]
async fn equivalent_form_keys_collide_and_nested_rules_use_submitted_timestamps() {
    let fixture = fixture();
    let app = fixture.app();
    app.post("/api/metrics")
        .header("accept", "application/json")
        .form([
            ("counts[0]", "1"),
            ("totals[1]", "2"),
            ("labels[key]", "ok"),
            ("flags[on]", "1"),
            ("flags[true]", "2"),
        ])
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["flags"]);
    let key = "2026-12-18T08:00:00+08:00";
    let post = |amount| {
        app.post("/api/samples")
            .json(json!({"readings":{(key):{"amount":amount}}}))
    };
    let accepted = post(1).await;
    accepted.assert_ok();
    assert_eq!(
        accepted.json()["readings"]["2026-12-18T00:00:00Z"]["amount"],
        1
    );
    post(0)
        .await
        .assert_status(422)
        .assert_json_validation_errors(&[&format!("readings.{key}.amount")]);
}

#[tokio::test]
async fn map_errors_after_a_long_valid_prefix_share_the_diagnostic_budget() {
    let fixture = fixture();
    let mut totals = serde_json::Map::new();
    for key in 10000..15000 {
        totals.insert(key.to_string(), json!(1));
    }
    totals.insert("15000".into(), json!(256));
    totals.insert("15001".into(), json!(257));
    totals.insert("70000".into(), json!(2));
    let data = json!({"counts":{},"flags":{},"totals":totals,"labels":{}});
    fixture
        .app()
        .post("/api/metrics")
        .json(&data)
        .await
        .assert_status(413);
    let response = fixture.app().post("/api/parse").json(&data).await;
    response.assert_status(422).assert_json_validation_errors(&[
        "totals.15000",
        "totals.15001",
        "totals.70000",
    ]);
}

#[tokio::test]
async fn invalid_keys_stop_at_the_field_error_limit() {
    let fixture = fixture();
    let counts = (10000..11001)
        .map(|key| (key.to_string(), 1))
        .collect::<BTreeMap<_, _>>();
    let data = json!({"counts":counts,"flags":{},"totals":{},"labels":{}});
    let response = fixture.app().post("/api/metrics").json(data).await;
    response.assert_status(422);
    let body = response.json();
    let errors = body["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 1000);
    assert!(errors.contains_key("counts.10000"));
    assert!(errors.contains_key("counts.10999"));
    assert!(!errors.contains_key("counts.11000"));
}
