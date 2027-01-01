use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Arc,
    time::Duration,
};

use openrust::{
    contracts::{http::Kernel as _, validation::Factory as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    str::{Ulid, Uuid},
    support::{Date, DateTimezone},
    testing::TestApp,
    time::{Timestamp, civil::Date as CalendarDate},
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
    #[validate(date_format("%d/%m/%Y", "%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S%.fZ"))]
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

#[openrust::input]
#[validate(anyone)]
struct ConnectionWindow {
    #[validate(label = "active date", invalid = ":Attribute must be a calendar date.")]
    active_on: CalendarDate,
    expires_at: Timestamp,
    address: IpAddr,
    previous: Option<Ipv4Addr>,
    fallback: Ipv6Addr,
    history: Vec<Option<CalendarDate>>,
    record: Uuid,
    #[validate(uuid(7))]
    revision: Uuid,
    key: Ulid,
}

async fn connection_window(Valid(input): Valid<ConnectionWindow>) -> Json<Value> {
    Json(json!({
        "active_on": input.active_on,
        "expires_at": input.expires_at,
        "address": input.address,
        "previous": input.previous,
        "fallback": input.fallback,
        "history": input.history,
        "record": input.record,
        "revision": input.revision,
        "key": input.key,
    }))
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
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/appointments", store);
            router.post("/range", observe);
            router.post("/clock", event);
            router.post("/clocks", batch);
            router.post("/connection-window", connection_window);
            Ok(())
        }))
}

#[tokio::test]
async fn typed_date_rules_match_formats_and_compare_instants_over_tcp() {
    let root = tempfile::tempdir().unwrap();
    let app = configure(Application::configure_at(root.path().to_owned())).create();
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
    for reported in [
        "2024-02-29T09:30:00.120Z",
        "2024-02-29T09:30:00.000Z",
        "2024-02-29T09:30:00Z",
    ] {
        let mut input = valid.clone();
        input["reported"] = json!(reported);
        let response = post().json(&input).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.json::<Value>().await.unwrap(), input);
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
        ("reported", "2024-02-29T09:30:00.Z"),
        ("reported", "2024-02-29T09:30:00.1234567890Z"),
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

    let submit_window = || {
        client
            .post(format!("{origin}/api/connection-window"))
            .header("accept", "application/json")
    };
    let valid = json!({
        "active_on":"2024-02-29",
        "expires_at":"2024-02-29T10:00:00Z",
        "address":"192.0.2.1",
        "previous":null,
        "fallback":"2001:db8::1",
        "history":[null,"2024-02-28"],
        "record":"018f6b9e-4c3a-4b2d-9e1f-0a1b2c3d4e5f",
        "revision":"018f6b9e-4c3a-7b2d-9e1f-0a1b2c3d4e5f",
        "key":"01ARZ3NDEKTSV4RRFFQ69G5FAV",
    });
    let response = submit_window().json(&valid).send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, valid);

    let form = [
        ("active_on", "2024-02-29"),
        ("expires_at", "2024-02-29T10:00:00Z"),
        ("address", "2001:db8::1"),
        ("previous", "192.0.2.1"),
        ("fallback", "::1"),
        ("history[0]", "2024-02-28"),
        ("record", "018f6b9e-4c3a-4b2d-9e1f-0a1b2c3d4e5f"),
        ("revision", "018f6b9e-4c3a-7b2d-9e1f-0a1b2c3d4e5f"),
        ("key", "01ARZ3NDEKTSV4RRFFQ69G5FAV"),
    ];
    let response = submit_window().form(&form).send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["previous"], "192.0.2.1");

    for (key, expected) in [
        ("7ZZZZZZZZZZZZZZZZZZZZZZZZZ", 200),
        ("81ARZ3NDEKTSV4RRFFQ69G5FAV", 422),
        ("9ZZZZZZZZZZZZZZZZZZZZZZZZZ", 422),
    ] {
        let mut payload = valid.clone();
        payload["key"] = json!(key);
        let form = form.map(|(name, value)| (name, if name == "key" { key } else { value }));
        for request in [submit_window().json(&payload), submit_window().form(&form)] {
            let response = request.send().await.unwrap();
            let status = response.status();
            let body: Value = response.json().await.unwrap();
            assert_eq!(status, expected, "{key}: {body}");
            if expected == 200 {
                assert_eq!(body["key"], key);
            } else {
                assert_eq!(
                    body["errors"]["key"],
                    json!(["The key field must be a valid ULID."])
                );
            }
        }
    }

    let response = submit_window()
        .json(&json!({
            "active_on":"2024-02-30",
            "expires_at":"2024-02-29T10:00:60Z",
            "address":"nowhere",
            "previous":"::1",
            "fallback":"192.0.2.1",
            "history":[null,"2024-02-31"],
            "record":"018f6b9e4c3a4b2d9e1f0a1b2c3d4e5f",
            "revision":"018f6b9e-4c3a-4b2d-9e1f-0a1b2c3d4e5f",
            "key":"invalid",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    let errors = &body["errors"];
    assert_eq!(
        errors["active_on"],
        json!(["Active date must be a calendar date."])
    );
    for (field, message) in [
        ("expires_at", "RFC 3339 timestamp"),
        ("address", "valid IP address"),
        ("previous", "valid IPv4 address"),
        ("fallback", "valid IPv6 address"),
        ("history.1", "valid date"),
        ("record", "valid UUID"),
        ("revision", "valid UUID"),
        ("key", "valid ULID"),
    ] {
        let messages = errors[field]
            .as_array()
            .unwrap_or_else(|| panic!("{field}: {body}"));
        assert_eq!(messages.len(), 1, "{body}");
        assert!(
            messages[0].as_str().unwrap().contains(message),
            "{field}: {body}"
        );
    }
    assert!(errors["history.0"].is_null(), "{body}");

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
        ("12:00:00.500", Rule::date_format(["%H:%M:%S.%f"]), true),
        (
            "12:00:00.5000000000",
            Rule::date_format(["%H:%M:%S.%f"]),
            false,
        ),
        ("12:00:%f", Rule::date_format(["%H:%M:%%f"]), true),
        ("12:00:00.500", Rule::date_format(["%H:%M:%S%.3f"]), true),
        ("12:00:00.50", Rule::date_format(["%H:%M:%S%.3f"]), false),
    ] {
        let data = Data::new(json!({"value": value})).unwrap();
        let rules = RuleSet::new().field("value", [rule]).unwrap();
        let mut validator = Factory::default()
            .make(data, rules, Default::default(), Default::default())
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{value}");
    }
}
