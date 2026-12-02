use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{http::Kernel as _, validation::Factory as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    support::{Date, DateTimezone},
    testing::TestApp,
    validation::{Data, Factory, Rule, RuleSet},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
#[validate(anyone)]
struct StoreAppointment {
    #[validate(required, date)]
    starts_on: String,
    #[validate(after_or_equal(starts_on))]
    ends_on: String,
    #[validate(date_equals(starts_on))]
    same_day: String,
    #[validate(datetime)]
    starts_at: String,
    #[validate(datetime, after(starts_at))]
    ends_at: String,
    #[validate(before_or_equal(ends_at), before(ends_at))]
    opened_at: String,
    #[validate(date_format("%d/%m/%Y", "%Y-%m-%dT%H:%M"))]
    reported: String,
    #[validate(timezone)]
    timezone: String,
}

async fn store(Valid(form): Valid<StoreAppointment>) -> Json<Value> {
    Json(json!({
        "starts_on": form.starts_on,
        "ends_on": form.ends_on,
        "same_day": form.same_day,
        "starts_at": form.starts_at,
        "ends_at": form.ends_at,
        "opened_at": form.opened_at,
        "reported": form.reported,
        "timezone": form.timezone,
    }))
}

#[openrust::input]
#[validate(anyone)]
struct ClockEvent {
    #[serde(alias = "stamp")]
    #[validate(datetime)]
    at: jiff::Timestamp,
    #[validate(after(at))]
    end: jiff::Timestamp,
}

async fn event(Valid(event): Valid<ClockEvent>) -> Json<Value> {
    Json(json!({"stamp": event.at, "end": event.end}))
}

#[openrust::input]
#[validate(anyone)]
struct ClockBatch {
    events: Vec<ClockEvent>,
}

async fn batch(Valid(batch): Valid<ClockBatch>) -> Json<Value> {
    Json(json!({"count": batch.events.len()}))
}

#[openrust::input]
#[validate(anyone)]
struct DateRange {
    #[validate(today_or_after)]
    now: String,
    #[validate(after_today)]
    bound: String,
    #[validate(before_today)]
    earlier: String,
    #[validate(today_or_before)]
    earlier_or_now: String,
}

async fn observe(Valid(input): Valid<DateRange>) -> Json<Value> {
    Json(json!({
        "now":input.now,
        "bound":input.bound,
        "earlier":input.earlier,
        "earlier_or_now":input.earlier_or_now,
    }))
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"env":"testing", "locale":"en", "timezone":"America/Chicago"}),
            )]
            .into())
        })
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/appointments", store)?;
            router.post("/range", observe)?;
            router.post("/clock", event)?;
            router.post("/clocks", batch)?;
            Ok(())
        }))
}

#[tokio::test]
async fn typed_date_rules_match_formats_and_compare_instants_over_tcp() {
    let root = tempfile::tempdir().unwrap();
    let app = configure(Application::configure(root.path().to_owned()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{origin}/api/appointments");
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = || client.post(&url).header("accept", "application/json");

    let valid = json!({
        "starts_on":"2024-02-29",
        "ends_on":"2024-02-29",
        "same_day":"2024-02-29",
        "starts_at":"2024-02-29T10:00:00.000000001Z",
        "ends_at":"2024-02-29T09:30:00-05:00",
        "opened_at":"2024-02-29T10:00:00Z",
        "reported":"29/02/2024",
        "timezone":"America/Chicago",
    });
    let form: Vec<_> = valid
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| (key, value.as_str().unwrap()))
        .collect();
    for request in [post().json(&valid), post().form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, valid);
    }
    for (field, bad) in [
        ("starts_on", "2024-02-30"),
        ("starts_on", "0000-02-29"),
        ("ends_on", "2024-02-28"),
        ("same_day", "2024-03-01"),
        ("starts_at", "2024-02-29T10:00:60Z"),
        ("ends_at", "2024-02-29T09:30:00"),
        ("ends_at", "2024-02-29T09:30:00Z"),
        ("ends_at", "2024-02-29T09:30:00.0000000001-05:00"),
        ("reported", "1/02/2024"),
        ("reported", "29/02/2023"),
        ("reported", "2024-02-30T12:00"),
        ("timezone", "Unknown/Timezone"),
    ] {
        let mut rejected = valid.clone();
        rejected[field] = json!(bad);
        let response = post().json(&rejected).send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 422, "{field}: {bad} {body}");
        assert!(body["errors"][field].is_array(), "{field}: {bad} {body}");
    }
    let clock = format!("{origin}/api/clock");
    for (stamp, status) in [
        ("2024-02-29T09:00:59-01:00", 200),
        ("2024-02-29T10:00:60Z", 422),
        ("2024-02-29T10:00:59.0000000001Z", 422),
    ] {
        let response = client
            .post(&clock)
            .header("accept", "application/json")
            .json(&json!({"stamp": stamp, "end":"2024-02-29T10:01:00Z"}))
            .send()
            .await
            .unwrap();
        let actual = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(actual, status, "{stamp}: {body}");
        if status == 422 {
            assert!(body["errors"]["stamp"].is_array(), "{body}");
        }
    }
    let rejected = client
        .post(format!("{origin}/api/clocks"))
        .header("accept", "application/json")
        .json(&json!({"events": [{
            "stamp": "2024-02-29T10:00:60Z",
            "end": "2024-02-29T10:01:00Z",
        }]}))
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), 422);
    let body: Value = rejected.json().await.unwrap();
    assert!(body["errors"]["events.0.stamp"].is_array(), "{body}");

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(configure).unwrap();
    let output = app.artisan(["route:list", "--json"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("api/appointments"));
}

#[tokio::test]
async fn calendar_boundaries_follow_the_application_clock_in_utc() {
    let mut app = TestApp::create(configure).unwrap();
    let utc = "2026-10-01T00:00:05Z".parse().unwrap();
    app.travel_to(Date::from_utc(utc, DateTimezone::UTC));
    for (data, status) in [
        (
            json!({"now":"2026-10-01","bound":"2026-10-02","earlier":"2026-09-30T23:59:59Z","earlier_or_now":"2026-10-01"}),
            200,
        ),
        (
            json!({"now":"2026-09-30","bound":"2026-10-01","earlier":"2026-09-30T20:00:00-04:00","earlier_or_now":"2026-10-02"}),
            422,
        ),
    ] {
        let response = app
            .call(
                http::Request::post("/api/range")
                    .header("accept", "application/json")
                    .header("content-type", "application/json")
                    .body(Body::from(data.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        if status == 422 {
            response.assert_json_validation_errors(&["now", "bound", "earlier", "earlier_or_now"]);
        }
    }
}

#[tokio::test]
async fn native_date_format_preserves_the_legacy_rule_builders() {
    for (value, rule, expected) in [
        ("2024-02-29", Rule::calendar_date(), true),
        ("2024/02/29", Rule::calendar_date(), false),
        ("29/02/2024", Rule::date_format(["%d/%m/%Y"]), true),
        (
            "2024-02-29T16:09",
            Rule::date_format(["%Y-%m-%dT%H:%M"]),
            true,
        ),
        ("2024-02-29T16:09", Rule::datetime(), false),
        ("2024-02-29T16:09:00+23:59", Rule::datetime(), true),
        ("2024-02-29T16:09:00+24:00", Rule::datetime(), false),
        ("29/02/2024", Rule::date().format("d/m/Y").into(), true),
    ] {
        let data = Data::new(json!({"value": value})).unwrap();
        let rules = RuleSet::new().field("value", [rule]).unwrap();
        let mut validator = Factory::default()
            .make(data, rules, Default::default(), Default::default())
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{value}");
    }
}
