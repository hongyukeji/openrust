use std::{collections::BTreeMap, net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[openrust::input]
struct Address {
    #[validate(required, min_length(2))]
    city: String,
    #[transform(uppercase)]
    #[validate(min_length(2), max_length(2))]
    country: String,
    #[validate(confirmed)]
    code: String,
}

#[openrust::input]
struct Item {
    #[validate(required, min_length(3))]
    label: String,
}

#[openrust::input]
#[validate(anyone)]
struct Order {
    shipping: Address,
    billing: Option<Box<Address>>,
    #[serde(default)]
    items: Vec<Item>,
    #[validate]
    #[serde(default)]
    translations: BTreeMap<String, Item>,
}

async fn order(Valid(input): Valid<Order>) -> Json<Value> {
    Json(json!({
        "city": input.shipping.city,
        "country": input.shipping.country,
        "code": input.shipping.code,
        "billing": input.billing.as_ref().map(|address| &address.city),
        "items": input.items.iter().map(|item| &item.label).collect::<Vec<_>>(),
        "translations": input.translations.iter().map(|(key, item)| (key, &item.label)).collect::<BTreeMap<_, _>>(),
    }))
}

fn api(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/orders", order)?;
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"env": "testing", "locale": "en", "url": "http://localhost"}),
            )]
            .into())
        })
        .with_routing(Routing::default().api(api))
}

async fn post(address: SocketAddr, media: &str, body: &str, status: u16) -> Value {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let wire = format!(
            "POST /api/orders HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(wire.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{response}");
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    }).await.unwrap()
}

#[tokio::test]
async fn typed_children_validate_json_form_lists_and_maps_without_serializing_the_structs() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure(root.path().to_owned()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let media = "application/json";
    let failure = post(
        address,
        media,
        r#"{
        "shipping":{"city":"X","country":"usa","code":"ABC","code_confirmation":"wrong"},
        "billing":null,
        "items":[{"label":"Widget"},{"label":"N"}],
        "translations":{"fr":{"label":"A"}}
    }"#,
        422,
    )
    .await;
    for key in [
        "shipping.city",
        "shipping.country",
        "shipping.code",
        "items.1.label",
        "translations.fr.label",
    ] {
        assert!(failure["errors"][key].is_array(), "{key}: {failure}");
    }
    assert_eq!(failure["errors"].as_object().unwrap().len(), 5);

    let failure = post(
        address,
        media,
        r#"{
        "shipping":{"country":"NL","code":"ABC","code_confirmation":"ABC"},
        "billing":{"city":"A","country":"NL","code":"D","code_confirmation":"D"}
    }"#,
        422,
    )
    .await;
    assert!(failure["errors"]["shipping.city"].is_array(), "{failure}");
    assert!(failure["errors"]["billing.city"].is_array(), "{failure}");

    let response = post(
        address,
        media,
        r#"{
        "shipping":{"city":"Utrecht","country":"nl","code":"ABC","code_confirmation":"ABC"},
        "billing":{"city":"Delft","country":"nl","code":"DIR","code_confirmation":"DIR"},
        "items":[{"label":"Widget"}],
        "translations":{"en-US":{"label":"Widget"}}
    }"#,
        200,
    )
    .await;
    assert_eq!(
        response,
        json!({
            "city":"Utrecht","country":"NL","code":"ABC","billing":"Delft",
            "items":["Widget"],"translations":{"en-US":"Widget"}
        })
    );
    let response = post(address, "application/x-www-form-urlencoded",
        "shipping%5Bcity%5D=Utrecht&shipping%5Bcountry%5D=nl&shipping%5Bcode%5D=ABC&shipping%5Bcode_confirmation%5D=ABC&items%5B0%5D%5Blabel%5D=Widget",
        200).await;
    assert_eq!(response["billing"], Value::Null);
    assert_eq!(response["items"], json!(["Widget"]));

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/orders"), "{routes:?}");
}
