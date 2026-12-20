use std::{net::SocketAddr, sync::Arc};

use axum::extract::State;
use openrust::{
    contracts::http::Kernel as _,
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::{
        HttpError, HttpFuture, Request, RequestSecurity, Response, StatusCode, TrustedProxyHeaders,
    },
    routing::Router,
    support::facades::Url,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const CLOUD_ENV: &str = "MANAGED_CLOUD";

fn proxy_info(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let current = Url::current()?;
        Response::json(
            StatusCode::OK,
            json!({
                "secure": request.secure(),
                "ips": request.ips(),
                "url": current,
                "path": request.effective_uri().path(),
                "base": request.get_base_url(),
                "original_host": request.headers().get("host").and_then(|value| value.to_str().ok()),
            }),
        )
    })
}

fn request_identity(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let full = request.normalized_full_url()?;
        Response::json(
            StatusCode::OK,
            json!({
                "path": request.path(),
                "uri": request.uri().to_string(),
                "effective_uri": request.effective_uri().to_string(),
                "native_url": request.url(),
                "native_full": request.full_url(),
                "trimmed": request.trimmed_path(),
                "decoded": request.decoded_path(),
                "mounted_match": request.resembles("/edge/identity/*/"),
                "segments": request.segments(),
                "segment": request.segment(2),
                "get": request.is_method("get"),
                "named": request.route_is(&["missing", "identity.*"]),
                "host": request.get_host()?,
                "native_host": request.host(),
                "http_host": request.http_host()?,
                "origin": request.scheme_and_http_host()?,
                "root": request.root()?,
                "url": request.normalized_url()?,
                "full": full,
                "matches": request.full_url_is(&["https://edge.test:8443/portal/*"])?,
                "with": request.full_url_with_query(&json!({"z":"changed","extra":"new value"}))?,
                "without": request.full_url_without_query(&["z", "items.0"])?,
                "header": request.header(axum::http::HeaderName::from_static("x-probe")),
                "has": request.has_header("x-probe"),
                "bearer": request.bearer_token(),
            }),
        )
    })
}

async fn entry(
    State(kernel): State<Arc<Kernel>>,
    mut request: axum::extract::Request,
) -> axum::response::Response {
    request.extensions_mut().insert(RequestSecurity(false));
    kernel.handle_transport(request).await
}

async fn start(
    at: &'static [&'static str],
    headers: u8,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    start_with(|builder| {
        builder.with_middleware(move |middleware, _| {
            middleware.trust_proxies(at, headers).unwrap();
        })
    })
    .await
}

async fn start_with(
    configure: impl FnOnce(ApplicationBuilder) -> ApplicationBuilder,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app = configure(
        Application::configure_at(std::env::temp_dir())
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into())),
    )
    .with_route_files(Routing::new(|_| {
        let mut router = Router::new();
        router.get("/probe", proxy_info);
        router.get("/", request_identity);
        router
            .get("/identity/{name}", request_identity)
            .name("identity.show");
        Ok(router)
    }))
    .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = axum::Router::new()
        .nest("/edge", axum::Router::new().fallback(entry))
        .fallback(entry)
        .with_state(Arc::new(kernel))
        .into_make_service_with_connect_info::<SocketAddr>();
    (
        address,
        tokio::spawn(async move {
            axum::serve(listener, service).await.unwrap();
        }),
    )
}

#[tokio::test]
async fn request_identity_reads_named_paths_headers_and_trusted_origins() {
    let (address, server) = start(&["127.0.0.0/8"], TrustedProxyHeaders::DEFAULT).await;
    let data = request(
        address,
        "/identity/caf%C3%A9?z=old&items[]=one&items[]=two&b=hello+world&a.b=keep",
        concat!(
            "X-Forwarded-Proto: https\r\nX-Forwarded-Host: EDGE.TEST\r\n",
            "X-Forwarded-Port: 8443\r\nX-Forwarded-Prefix: /portal/\r\n",
            "X-Probe: first\r\nX-Probe: second\r\n",
            "Authorization: bEaReR fixture-token\r\n",
        ),
        200,
    )
    .await;
    assert_eq!(
        data,
        json!({
            "path": "/identity/caf%C3%A9", "trimmed": "identity/caf%C3%A9", "decoded": "identity/café",
            "uri": "/identity/caf%C3%A9?z=old&items[]=one&items[]=two&b=hello+world&a.b=keep",
            "effective_uri": "https://EDGE.TEST:8443/identity/caf%C3%A9?z=old&items[]=one&items[]=two&b=hello+world&a.b=keep",
            "native_url": "https://EDGE.TEST:8443/identity/caf%C3%A9",
            "native_full": "https://EDGE.TEST:8443/identity/caf%C3%A9?z=old&items[]=one&items[]=two&b=hello+world&a.b=keep",
            "mounted_match": false,
            "segments": ["identity", "café"], "segment": "café",
            "get": true, "named": true,
            "host": "edge.test", "http_host": "edge.test:8443",
            "native_host": "EDGE.TEST",
            "origin": "https://edge.test:8443", "root": "https://edge.test:8443/portal",
            "url": "https://edge.test:8443/portal/identity/caf%C3%A9",
            "full": "https://edge.test:8443/portal/identity/caf%C3%A9?a.b=keep&b=hello%20world&items%5B0%5D=one&items%5B1%5D=two&z=old",
            "matches": true,
            "with": "https://edge.test:8443/portal/identity/caf%C3%A9?z=changed&items%5B0%5D=one&items%5B1%5D=two&b=hello%20world&a_b=keep&extra=new%20value",
            "without": "https://edge.test:8443/portal/identity/caf%C3%A9?items%5B1%5D=two&b=hello%20world&a_b=keep",
            "header": "first", "has": true, "bearer": "fixture-token",
        })
    );
    let root = request_with_host(address, "/?z=remove&a=keep", "[2001:db8::1]:80", "", 200).await;
    assert_eq!(root["path"], "/");
    assert_eq!(root["native_url"], "http://[2001:db8::1]:80/");
    assert_eq!(
        root["native_full"],
        "http://[2001:db8::1]:80/?z=remove&a=keep"
    );
    assert_eq!(root["trimmed"], "/");
    assert_eq!(root["segments"], json!([]));
    assert!(root["segment"].is_null());
    assert_eq!(root["named"], false);
    assert_eq!(root["has"], false);
    assert!(root["bearer"].is_null());
    assert_eq!(root["http_host"], "[2001:db8::1]");
    assert_eq!(root["native_host"], "[2001:db8::1]");
    assert_eq!(root["full"], "http://[2001:db8::1]/?a=keep&z=remove");
    assert_eq!(root["without"], "http://[2001:db8::1]/?a=keep");
    let nested = request(address, "/edge/identity/caf%c3%a9/?tag=%2b&tag=+", "", 200).await;
    assert_eq!(nested["path"], "/edge/identity/caf%c3%a9/");
    assert_eq!(nested["uri"], "/edge/identity/caf%c3%a9/?tag=%2b&tag=+");
    assert_eq!(
        nested["native_url"],
        "http://backend.test/edge/identity/caf%c3%a9/"
    );
    assert_eq!(
        nested["native_full"],
        "http://backend.test/edge/identity/caf%c3%a9/?tag=%2b&tag=+"
    );
    assert_eq!(nested["trimmed"], "identity/caf%c3%a9");
    assert_eq!(nested["decoded"], "identity/café");
    assert_eq!(nested["mounted_match"], true);
    assert_eq!(nested["named"], true);
    server.abort();
}

async fn request(address: SocketAddr, uri: &str, fields: &str, status: u16) -> Value {
    request_with_host(address, uri, "backend.test", fields, status).await
}

async fn request_with_host(
    address: SocketAddr,
    uri: &str,
    host: &str,
    fields: &str,
    status: u16,
) -> Value {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    stream.write_all(format!(
        "GET {uri} HTTP/1.1\r\nHost: {host}\r\nAccept: application/json\r\nConnection: close\r\n{fields}\r\n",
    ).as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    let (headers, body) = reply.split_once("\r\n\r\n").unwrap();
    assert!(
        headers.starts_with(&format!("HTTP/1.1 {status} ")),
        "{reply}"
    );
    serde_json::from_str(body).unwrap()
}

#[tokio::test]
async fn uses_trusted_proxy_metadata_without_changing_the_route_path() {
    let (address, server) =
        start(&["127.0.0.0/8", "10.0.0.0/8"], TrustedProxyHeaders::DEFAULT).await;
    let data = request(
        address,
        "/probe?keep=1",
        concat!(
            "X-Forwarded-For: 203.0.113.7\r\nX-Forwarded-For: 10.0.0.8\r\n",
            "X-Forwarded-Proto: https\r\nX-Forwarded-Host: edge.test\r\n",
            "X-Forwarded-Port: 8443\r\nX-Forwarded-Prefix: /portal/\r\n",
        ),
        200,
    )
    .await;
    assert_eq!(
        data,
        json!({
            "secure": true, "ips": ["203.0.113.7"], "url": "https://edge.test:8443/portal/probe",
            "path": "/probe", "base": "/portal", "original_host": "backend.test",
        })
    );
    server.abort();
}

#[tokio::test]
async fn validates_direct_and_trusted_authorities_before_building_urls() {
    let (address, server) = start(&["REMOTE_ADDR"], TrustedProxyHeaders::DEFAULT).await;
    for host in ["[2001:db8::1]:65535", "edge_1.test:1"] {
        let direct = request_with_host(address, "/probe", host, "", 200).await;
        let forwarded = request(
            address,
            "/probe",
            &format!("X-Forwarded-Host: {host}\r\n"),
            200,
        )
        .await;
        assert_eq!(direct["url"], format!("http://{host}/probe"));
        assert_eq!(forwarded["url"], direct["url"]);
    }
    for host in [
        "[invalid]",
        "[127.0.0.1]",
        "bad!host",
        "user@edge.test",
        "edge.test:65536",
        "edge.test:000080",
        "edge.test:+80",
    ] {
        request_with_host(address, "/probe", host, "", 400).await;
        request(
            address,
            "/probe",
            &format!("X-Forwarded-Host: {host}\r\n"),
            400,
        )
        .await;
    }
    for port in ["0", "65536", "000080", "+80"] {
        request(
            address,
            "/probe",
            &format!("X-Forwarded-Port: {port}\r\n"),
            400,
        )
        .await;
    }
    server.abort();
    let (address, server) = start(&["10.0.0.0/8"], TrustedProxyHeaders::DEFAULT).await;
    let direct = request(
        address,
        "/probe",
        "X-Forwarded-Host: [invalid]\r\nX-Forwarded-Port: 65536\r\n",
        200,
    )
    .await;
    assert_eq!(direct["url"], "http://backend.test/probe");
    server.abort();
}

#[tokio::test]
async fn wildcard_only_trusts_the_connected_proxy() {
    let policies: [&[&str]; 2] = [&["*", "198.51.100.0/24"], &["**", "198.51.100.0/24"]];
    for proxies in policies {
        let (address, server) = start(
            proxies,
            TrustedProxyHeaders::DEFAULT | TrustedProxyHeaders::FORWARDED,
        )
        .await;
        let unforwarded = request(address, "/probe", "", 200).await;
        assert_eq!(unforwarded["ips"], json!(["127.0.0.1"]));
        for headers in [
            "X-Forwarded-For: 203.0.113.8, 198.51.100.7\r\n",
            "Forwarded: for=203.0.113.8, for=198.51.100.7\r\n",
        ] {
            let result = request(address, "/probe", headers, 200).await;
            assert_eq!(result["ips"], json!(["198.51.100.7", "203.0.113.8"]));
        }
        server.abort();
    }
}

#[tokio::test]
async fn requires_a_trusted_peer_and_rejects_conflicting_forwarding_fields() {
    let (untrusted, first) = start(&["10.0.0.0/8"], TrustedProxyHeaders::DEFAULT).await;
    let data = request(
        untrusted,
        "https://backend.test/probe",
        concat!(
            "X-Forwarded-Proto: https\r\nX-Forwarded-For: 203.0.113.7\r\n",
            "X-Forwarded-Host: edge.test\r\n",
        ),
        200,
    )
    .await;
    assert_eq!(data["secure"], false);
    assert_eq!(data["ips"], json!(["127.0.0.1"]));
    assert_eq!(data["url"], "http://backend.test/probe");
    first.abort();

    let (trusted, second) = start(
        &["REMOTE_ADDR"],
        TrustedProxyHeaders::FORWARDED | TrustedProxyHeaders::DEFAULT,
    )
    .await;
    let data = request(
        trusted,
        "/probe",
        "Forwarded: for=\"[2001:db8::7]:1234\";proto=https;host=\"edge.test:444\"\r\n",
        200,
    )
    .await;
    assert_eq!(data["url"], "https://edge.test:444/probe");
    assert_eq!(data["ips"], json!(["2001:db8::7"]));
    request(
        trusted,
        "/probe",
        "Forwarded: proto=https;host=edge.test\r\nX-Forwarded-Proto: http\r\n",
        400,
    )
    .await;
    second.abort();
}

#[tokio::test]
async fn defaults_to_the_configured_public_host_in_production() {
    let (address, server) = start_with(|builder| builder.with_config(public_host_config)).await;
    request_with_host(address, "/probe", "example.test", "", 200).await;
    request_with_host(address, "/probe", "deep.api.example.test:8443", "", 200).await;
    request(address, "/probe", "", 400).await;
    server.abort();
}

#[tokio::test]
async fn cloud_flag_controls_proxy_trust_with_the_same_values_as_database_urls() {
    for (flag, ip) in [
        (Some("YES"), "203.0.113.26"),
        (Some("on"), "203.0.113.26"),
        (Some("(true)"), "203.0.113.26"),
        (Some("true"), "203.0.113.26"),
        (Some("1"), "203.0.113.26"),
        (Some("0"), "127.0.0.1"),
        (Some("false"), "127.0.0.1"),
        (Some("Off"), "127.0.0.1"),
        (Some("no"), "127.0.0.1"),
        (Some(""), "127.0.0.1"),
        (None, "127.0.0.1"),
    ] {
        let (address, server) = start_with(|builder| {
            builder
                .replace_env(flag.map(|flag| (CLOUD_ENV, flag)).into_iter().collect())
                .with_config(public_host_config)
        })
        .await;
        let response = request_with_host(
            address,
            "/probe",
            "example.test",
            "X-Forwarded-For: 203.0.113.26\r\n",
            200,
        )
        .await;
        assert_eq!(response["ips"], json!([ip]), "{flag:?}");
        server.abort();
    }
}

#[tokio::test]
async fn cloud_applies_the_same_default_host_policy_to_direct_and_forwarded_hosts() {
    let (address, server) = start_with(|builder| {
        builder
            .replace_env([(CLOUD_ENV, "1")].into_iter().collect())
            .with_config(public_host_config)
    })
    .await;
    request_with_host(address, "/probe", "preview.test", "", 400).await;
    request_with_host(
        address,
        "/probe",
        "preview.test",
        "X-Forwarded-Host:\r\n",
        400,
    )
    .await;
    let response = request(
        address,
        "/probe",
        "X-Forwarded-Host: api.example.test\r\nX-Forwarded-Proto: https\r\nX-Forwarded-For: 203.0.113.26\r\n",
        200,
    )
    .await;
    assert_eq!(response["url"], "https://api.example.test/probe");
    assert_eq!(response["ips"], json!(["203.0.113.26"]));
    request(address, "/probe", "X-Forwarded-Host: outside.test\r\n", 400).await;
    server.abort();
}

#[test]
fn invalid_cloud_setting_fails_during_application_configuration() {
    let result = Application::configure_at(std::env::temp_dir())
        .replace_env([(CLOUD_ENV, "invalid")].into_iter().collect())
        .with_config(public_host_config)
        .try_create();
    let error = result.err().expect("非法环境值应在创建应用时失败");
    assert!(error.to_string().contains(CLOUD_ENV), "{error}");
}

#[tokio::test]
async fn cloud_respects_explicit_host_patterns_and_proxy_configuration() {
    let (address, server) = start_with(|builder| {
        builder
            .replace_env([(CLOUD_ENV, "1")].into_iter().collect())
            .with_config(public_host_config)
            .with_middleware(|middleware, _| {
                middleware.trust_hosts(&[r"^shop\.test$"], false).unwrap();
                middleware
                    .trust_proxies(&[], TrustedProxyHeaders::DEFAULT)
                    .unwrap();
            })
    })
    .await;
    let response = request_with_host(
        address,
        "/probe",
        "shop.test",
        "X-Forwarded-Host: outside.test\r\nX-Forwarded-For: 203.0.113.26\r\n",
        200,
    )
    .await;
    assert_eq!(response["url"], "http://shop.test/probe");
    assert_eq!(response["ips"], json!(["127.0.0.1"]));
    request_with_host(address, "/probe", "example.test", "", 400).await;
    server.abort();
}

fn public_host_config(
    _: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, Value>, openrust::config::ConfigError> {
    Ok([(
        "app".into(),
        json!({"env":"production","url":"https://example.test","locale":"en"}),
    )]
    .into())
}

#[tokio::test]
async fn validates_incoming_and_effective_hosts_against_pcre_and_application_subdomains() {
    let (address, server) = start_with(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"production","url":"https://example.test","locale":"en"}),
                )]
                .into())
            })
            .with_middleware(|middleware, _| {
                middleware
                    .trust_hosts(&[r"^(?=backend\.)backend\.test$"], true)
                    .unwrap();
                middleware
                    .trust_proxies(&["127.0.0.1"], TrustedProxyHeaders::DEFAULT)
                    .unwrap();
            })
    })
    .await;
    let data = request(
        address,
        "/probe",
        "X-Forwarded-Host: Api.Example.Test\r\nX-Forwarded-Proto: https\r\n",
        200,
    )
    .await;
    assert_eq!(data["url"], "https://api.example.test/probe");
    request(address, "/probe", "X-Forwarded-Host: other.test\r\n", 400).await;
    request_with_host(
        address,
        "/probe",
        "other.test",
        "X-Forwarded-Host: api.example.test\r\n",
        400,
    )
    .await;
    request_with_host(address, "/probe", "deep.api.example.test:8080", "", 200).await;
    server.abort();
}

#[tokio::test]
async fn resolves_dynamic_host_patterns_and_skips_them_in_local_environment() {
    use openrust::support::facades::Config;

    let (production, first) = start_with(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"production","url":"https://example.test","locale":"en"}),
                    ),
                    ("probe".into(), json!({"host":r"^backend\.test$"})),
                ]
                .into())
            })
            .with_middleware(|middleware, _| {
                middleware.trust_hosts_with(
                    || async {
                        let value = Config::get("probe.host")?.expect("host pattern");
                        Ok(vec![value.as_str().expect("string pattern").to_owned()])
                    },
                    false,
                );
            })
    })
    .await;
    request(production, "/probe", "", 200).await;
    request_with_host(production, "/probe", "example.test", "", 400).await;
    first.abort();

    let (local, second) = start_with(|builder| {
        builder
            .with_config(|_, _| Ok([("app".into(), json!({"env":"local","locale":"en"}))].into()))
            .with_middleware(|middleware, _| {
                middleware.trust_hosts_with(|| async { panic!("disabled callback ran") }, false);
            })
    })
    .await;
    request_with_host(local, "/probe", "other.test", "", 200).await;
    second.abort();
}

#[tokio::test]
async fn honors_proxy_deployment_presets_and_explicit_configuration_precedence() {
    fn config(
        _: &std::path::Path,
        _: &openrust::config::Environment,
    ) -> Result<std::collections::BTreeMap<String, Value>, openrust::config::ConfigError> {
        Ok([
            ("app".into(), json!({"locale":"en"})),
            (
                "trustedproxy".into(),
                json!({
                    "proxies":"127.0.0.0/8, 10.0.0.0/8",
                    "headers":"HEADER_X_FORWARDED_AWS_ELB",
                }),
            ),
        ]
        .into())
    }
    let fields = concat!(
        "X-Forwarded-For: 203.0.113.7, 10.0.0.8\r\n",
        "X-Forwarded-Proto: https\r\nX-Forwarded-Host: ignored.test\r\nX-Forwarded-Port: 8443\r\n",
    );
    let (configured, first) = start_with(|builder| builder.with_config(config)).await;
    let data = request(configured, "/probe", fields, 200).await;
    assert_eq!(data["url"], "https://backend.test:8443/probe");
    assert_eq!(data["ips"], json!(["203.0.113.7"]));
    first.abort();

    let (disabled, second) = start_with(|builder| {
        builder
            .with_config(config)
            .with_middleware(|middleware, _| {
                middleware
                    .trust_proxies(&[], TrustedProxyHeaders::DEFAULT)
                    .unwrap();
            })
    })
    .await;
    let data = request(disabled, "/probe", fields, 200).await;
    assert_eq!(data["url"], "http://backend.test/probe");
    assert_eq!(data["ips"], json!(["127.0.0.1"]));
    second.abort();
}
