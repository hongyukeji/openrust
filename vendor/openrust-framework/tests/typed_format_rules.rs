use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{http::Kernel as _, validation::Factory as _},
    foundation::configuration::{ApplicationBuilder, Routing},
    prelude::*,
    support::Str,
    testing::TestApp,
    validation::{Data, Factory, Rule, RuleSet},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
#[validate(anyone)]
struct Device {
    #[validate(required, email)]
    email: String,
    #[validate(required, url)]
    website: url::Url,
    #[validate(url("https", "wss"))]
    callback: String,
    #[serde(alias = "id")]
    #[validate(uuid(7))]
    device_id: uuid::Uuid,
    #[validate(uuid)]
    alternate: String,
    #[validate(ulid)]
    public_id: String,
    #[validate(ip)]
    address: String,
    #[validate(ipv4)]
    dns4: String,
    #[validate(ipv6)]
    dns6: String,
    #[validate(mac_address)]
    mac: String,
    #[validate(hex_color)]
    color: String,
    #[validate(json)]
    media: String,
    #[validate(base64)]
    challenge: String,
    #[validate(regex(r"\A[A-Z]{3}-[0-9]{4}\z").message("Bad code for :attribute."))]
    code: String,
    #[validate(not_regex(r"(?i)admin|root"))]
    label: String,
}

async fn store(Valid(device): Valid<Device>) -> Json<Value> {
    Json(json!({
        "email": device.email, "website": device.website, "callback": device.callback,
        "id": device.device_id, "alternate": device.alternate, "public_id": device.public_id,
        "address": device.address, "dns4": device.dns4, "dns6": device.dns6, "mac": device.mac,
        "color": device.color, "media": device.media, "challenge": device.challenge,
        "code": device.code, "label": device.label,
    }))
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_route_files(Routing::default().api(|router: &mut Router| {
        router.post("/device", store);
        Ok(())
    }))
}

#[tokio::test]
async fn typed_format_rules_check_real_http_and_submitted_uuid_spellings() {
    let mut fixture = TestApp::create(configure).unwrap();
    let mut kernel = fixture.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/device", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = || client.post(&url).header("accept", "application/json");
    let accepted = json!({
        "email":"name@example.test",
        "website":"HTTPS://example.test./resource?filter[status]=active",
        "callback":"wss://example.test/subscribe?rooms[]=open#top",
        "id":"019414f0-de98-7689-8ada-2e99a7d84eb6",
        "alternate":"00000000-0000-0000-0000-000000000000",
        "public_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV",
        "address":"2001:db8::1",
        "dns4":"192.0.2.1",
        "dns6":"2001:db8::2",
        "mac":"aabb.ccdd.eeff",
        "color":"#1e90ff",
        "media":"null",
        "challenge":"Zg==",
        "code":"RUS-0001",
        "label":"sensor-7",
    });
    let form: Vec<_> = accepted
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| (key, value.as_str().unwrap()))
        .collect();
    for request in [post().json(&accepted), post().form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        let mut projected = accepted.clone();
        projected["website"] = json!("https://example.test./resource?filter[status]=active");
        assert_eq!(body, projected);
    }

    for (field, value) in [
        ("website", "https://example.test/a[b]?ok[]=1"),
        ("callback", "wss://example.test/subscribe?ok[]=1#part[x]"),
        ("website", "https://example..test/path"),
        ("callback", "wss://.example.test/subscribe"),
        ("website", "https://example.test../path"),
    ] {
        let mut invalid = accepted.clone();
        invalid[field] = json!(value);
        let response = post().json(&invalid).send().await.unwrap();
        assert_eq!(response.status(), 422);
        let body: Value = response.json().await.unwrap();
        assert!(body["errors"][field].is_array(), "{field}: {body}");
    }

    let invalid = json!({
        "email":"missing-domain",
        "website":"https:example.test/resource",
        "callback":"http://example.test/",
        "id":"019414f0de9876898ada2e99a7d84eb6",
        "alternate":"00000000000000000000000000000000",
        "public_id":"81ARZ3NDEKTSV4RRFFQ69G5FAV",
        "address":"192.0.2.256",
        "dns4":"2001:db8::2",
        "dns6":"192.0.2.1",
        "mac":"aa-bb-cc:dd:ee:ff",
        "color":"#ab",
        "media":"{",
        "challenge":"Zh==",
        "code":"RUS 0001",
        "label":"AdMiN-data",
    });
    let response = post().json(&invalid).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    for key in invalid.as_object().unwrap().keys() {
        assert!(body["errors"][key].is_array(), "{key}: {body}");
    }
    assert_eq!(body["errors"]["code"][0], "Bad code for code.");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let console = fixture.artisan(["route:list", "--json"]).await;
    console.assert_successful();
    assert!(console.stdout.contains("api/device"));
}

#[tokio::test]
async fn format_constructors_preserve_legacy_builders_and_reject_url_repairs() {
    assert!(Rule::rust_regex("(?=admin)").is_err());
    assert!(Rule::rust_not_regex("[").is_err());
    for (url, expected) in [
        ("https://example.test./", true),
        ("https://127.0.0.1/", true),
        ("https://[2001:db8::1]/", true),
        ("https://.example.test/", false),
        ("https://example..test/", false),
        ("https://example.test../", false),
        ("https://./", false),
    ] {
        assert_eq!(Str::is_url(url, &[]), expected, "{url}");
        let data = Data::new(json!({"address": url})).unwrap();
        let rules = RuleSet::new()
            .field("address", [Rule::url_schemes(["https"])])
            .unwrap();
        let mut validator = Factory::default()
            .make(data, rules, Default::default(), Default::default())
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{url}");
    }
    for (url, expected) in [
        ("https://example.test?filter[]=open#top", true),
        ("https://[2001:db8::1]/中文?filter[]=open", true),
        ("https://example.test/a%5Bb%5D", true),
        ("https://example.test/a[b]?ok[]=1", false),
        ("https://example.test/#part?ok[]=1", false),
        ("https://example.test/?ok[]=%zz", false),
    ] {
        assert_eq!(Str::is_url(url, &[]), expected, "{url}");
    }
    for (value, rule, expected) in [
        (
            json!("https://example.test/%zz"),
            Rule::url_schemes(["https"]),
            false,
        ),
        (
            json!("https://[2001:db8::1]/?filter[]=open#top"),
            Rule::url_schemes(["https"]),
            true,
        ),
        (
            json!("https://example.test/a[b]?ok[]=1"),
            Rule::url_schemes(["https"]),
            false,
        ),
        (
            json!("https://example.test/?ok[]=1#part[x]"),
            Rule::url_schemes(["https"]),
            false,
        ),
        (
            json!("https://user:password@example.test/a?x=a#b"),
            Rule::url_schemes(["HTTPS"]),
            true,
        ),
        (
            json!("https://example.test"),
            Rule::url_schemes(Vec::<String>::new()),
            false,
        ),
        (
            json!("https://exa mple.test"),
            Rule::url_schemes(["https"]),
            false,
        ),
        (
            json!("https://example.test\\path"),
            Rule::url_schemes(["https"]),
            false,
        ),
        (
            json!("019414f0-de98-7689-8ada-2e99a7d84eb6"),
            Rule::uuid_version(7),
            true,
        ),
        (
            json!("019414f0-de98-7689-8ada-2e99a7d84eb6"),
            Rule::uuid_version(4),
            false,
        ),
        (
            json!("00000000-0000-0000-0000-000000000000"),
            Rule::uuid_version(0),
            true,
        ),
        (
            json!("ffffffff-ffff-ffff-ffff-ffffffffffff"),
            Rule::uuid_version(None),
            true,
        ),
        (json!(12), Rule::rust_regex(r"\A[0-9]+\z").unwrap(), true),
        (json!(true), Rule::rust_not_regex("false").unwrap(), false),
        (json!("admin"), Rule::regex("/(?=admin)/").into(), true),
        (
            json!("019414f0de9876898ada2e99a7d84eb6"),
            Rule::uuid().version(7).into(),
            true,
        ),
    ] {
        let data = Data::new(json!({"value":value})).unwrap();
        let rules = RuleSet::new().field("value", [rule]).unwrap();
        let mut validator = Factory::default()
            .make(data, rules, Default::default(), Default::default())
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{value}");
    }
}
