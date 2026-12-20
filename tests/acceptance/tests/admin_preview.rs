//! 预览服务使用独立前缀。浏览器授权和文章联调分开启动，防止复用角色掩盖撤权。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/review.rs"]
mod review;
#[path = "admin/session.rs"]
mod session;
use acceptance::{Scratch, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::Path,
    process::Command,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

fn launch(bin: &Path) -> http::Server {
    let address = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let child = Command::new(bin)
        .current_dir(source().join("vendor/openrust-admin"))
        .args(["--exact", "browser_preview", "--ignored", "--nocapture"])
        .env("ADMIN_PREVIEW_PORT", address.port().to_string())
        .env_remove("ADMIN_PREVIEW_SPEC")
        .spawn()
        .unwrap();
    let mut server = http::Server { address, child };
    let start = Instant::now();
    while TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_err() {
        assert!(
            server.child.try_wait().unwrap().is_none()
                && start.elapsed() < Duration::from_secs(120)
        );
        thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        server
            .send("GET", "/service/admin/v1/session", "application/json", None)
            .status(),
        400
    );
    assert_eq!(
        server
            .send(
                "GET",
                "/service/admin/v1/session",
                "application/json",
                Some(("Host", &format!("localhost:{}", address.port())))
            )
            .status(),
        200
    );
    server
}
fn login<'a>(app: &'a http::Server, name: &str) -> Session<'a> {
    Session::login_at(app, name, "/service")
}
fn benchmark(server: &http::Server) {
    let mut author = login(server, "author");
    let listing = "articles?per_page=20";
    assert_eq!(
        author.envelope("GET", listing, Null, 200)["meta"]["total"],
        1
    );
    for path in [listing, "articles/1"] {
        author.call("GET", path, Null, 200);
        let mut samples = [0.0; 30];
        for s in &mut samples {
            let start = Instant::now();
            author.call("GET", path, Null, 200);
            *s = start.elapsed().as_secs_f64() * 1000.0;
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "{path} n=30 median={:.2}ms p95={:.2}ms",
            (samples[14] + samples[15]) / 2.0,
            samples[28]
        );
    }
    author.call("POST", "logout", json!({}), 204);
}
fn pagination(server: &http::Server) {
    let mut author = login(server, "author");
    let mut other = login(server, "other");
    for i in 0..12 {
        author.call(
            "POST",
            "articles",
            json!({"title":format!("Page {i:02}"),"content":"原正文"}),
            201,
        );
    }
    let hidden = other.call(
        "POST",
        "articles",
        json!({"title":"Page 99","content":"其他作者正文"}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    let query = "search=Page&filter[status]=draft&sort=-title&page=2&per_page=10";
    let rows = author.envelope("GET", &format!("articles?{query}"), Null, 200);
    assert_eq!(rows["meta"]["total"], 12);
    assert_eq!(
        rows["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["title"].clone())
            .collect::<Vec<_>>(),
        ["Page 01", "Page 00"]
    );
    author.call("GET", &format!("articles/{hidden}"), Null, 404);
    for mut client in [author, other] {
        client.call("POST", "logout", json!({}), 204);
    }
    println!(
        "http://localhost:{}/admin/articles?{query} 其他作者编号 {hidden}",
        server.address.port()
    );
}
fn excel(server: &http::Server) {
    use calamine::{Data, Reader, Xlsx};
    let mut admin = login(server, "admin");
    let mut author = login(server, "author");
    let other = login(server, "other");
    let roles = admin.call("GET", "roles", Null, 200);
    let role = roles
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "作者")
        .unwrap();
    let path = format!("roles/{}", role["id"]);
    let original = json!({"name":"作者","abilities":role["abilities"]});
    let mut grant = original.clone();
    grant["abilities"]
        .as_array_mut()
        .unwrap()
        .extend([json!("article.import"), json!("article.export")]);
    author.call("POST", "articles/export", json!({}), 403);
    admin.call("PUT", &path, grant, 200);
    // 固定输入由 openpyxl 3.1.5 生成，与框架导出的工作簿相互独立。
    let mut body=b"--admin-sheet\r\nContent-Disposition: form-data; name=\"file\"; filename=\"import.xlsx\"\r\nContent-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\r\n".to_vec();
    body.extend_from_slice(include_bytes!("../../fixtures/admin/import.xlsx"));
    body.extend_from_slice(b"\r\n--admin-sheet--\r\n");
    let cookie = author
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let reply = http::request_bytes(
        server.address,
        "POST",
        "/service/admin/v1/articles/import",
        "application/json",
        [
            (
                "Host",
                format!("localhost:{}", server.address.port()).as_str(),
            ),
            ("X-CSRF-TOKEN", author.token.as_str()),
            ("Cookie", cookie.as_str()),
            ("Content-Type", "multipart/form-data; boundary=admin-sheet"),
        ],
        &body,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(reply.status(), 201);
    let data: Value = serde_json::from_str(&reply.body).unwrap();
    let ids = data["data"]["ids"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(
        author.call("GET", &format!("articles/{}", ids[0]), Null, 200)["content"],
        "不应导出"
    );
    for (session, count) in [(&author, 2), (&other, 0)] {
        let tmp = Scratch::new("excel-preview");
        let output = tmp.path().join("articles.xlsx");
        let header = tmp.path().join("headers");
        let auth = tmp.path().join("session");
        let cookie = session
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        fs::write(
            &auth,
            format!(
                "Accept: application/json\nX-CSRF-TOKEN: {}\nCookie: {cookie}\n",
                session.token
            ),
        )
        .unwrap();
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("search", "跨工具")
            .finish();
        assert!(
            run(
                Command::new("curl")
                    .args([
                        "--disable",
                        "--noproxy",
                        "*",
                        "--fail",
                        "--silent",
                        "--show-error",
                        "--max-time",
                        "10",
                        "--header"
                    ])
                    .arg(format!("@{}", auth.display()))
                    .args(["--data", "", "--dump-header"])
                    .arg(&header)
                    .arg("--output")
                    .arg(&output)
                    .arg(format!(
                        "http://localhost:{}/service/admin/v1/articles/export?{query}",
                        server.address.port()
                    )),
                15
            )
            .success()
        );
        assert!(fs::read_to_string(header).unwrap().lines().any(|l| {
            l.eq_ignore_ascii_case("content-disposition: attachment; filename=\"articles.xlsx\"")
        }));
        let mut book: Xlsx<_> = calamine::open_workbook(&output).unwrap();
        let sheet = book.worksheet_range_at(0).unwrap().unwrap();
        let rows = sheet.rows().collect::<Vec<_>>();
        assert_eq!(rows.len(), count + 1);
        assert_eq!(
            rows[0],
            ["id", "title", "status", "author"].map(|v| Data::String(v.into()))
        );
        for (i, title) in ["跨工具甲", "跨工具乙"].iter().take(count).enumerate() {
            assert_eq!(
                rows[i + 1],
                [
                    ids[i].to_string(),
                    title.to_string(),
                    "draft".to_owned(),
                    "author".to_owned()
                ]
                .map(Data::String)
            );
        }
    }
    admin.call("PUT", &path, original, 200);
    for id in ids {
        author.call("DELETE", &format!("articles/{id}"), Null, 200);
    }
    for action in ["import", "export"] {
        author.call("POST", &format!("articles/{action}"), json!({}), 403);
    }
}
fn browser(server: &http::Server) {
    let bridge = fixture::Fixture::new();
    let role = OnceLock::new();
    let (ok,_)=bridge.respond(3,|n,request|{
 assert_eq!(request.method,"POST");assert_eq!(request.uri,["/grant","/draft","/cleanup"][n]);
 let mut data=json!({});
 match n{
 0=>{
 let mut client=login(server,"admin");
 let id=client.call("POST","roles",json!({"name":"发布复验","abilities":["admin.access","article.view_any","article.view","article.publish"]}),201)["id"].as_u64().unwrap();
 role.set(id).unwrap();data=json!({"path":format!("roles/{id}/users/10")});
 }
 1=>assert_eq!(login(server,"editor").call("GET","articles/1",Null,200)["status"],"draft"),
 2=>{
 let mut client=login(server,"admin");
 let key=role.get().unwrap();
 client.call("DELETE",&format!("roles/{key}/users/10"),json!({}),204);
 client.call("DELETE",&format!("roles/{key}"),Null,204);
 }
 _=>unreachable!()
 }
 fixture::Reply::json(data)
 },||run(Command::new("node").current_dir(source()).arg("tests/admin/browser.mjs").arg(format!("http://localhost:{}/admin",server.address.port())).arg(bridge.url()),290));
    assert!(ok.success());
}
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "admin/layout.rs"]
mod layout;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/site.rs"]
pub mod site;
fn preview_host() -> std::path::PathBuf {
    artifacts::binary(
        &artifacts::build(&[
            "test",
            "--no-run",
            "-p",
            "openrust-admin",
            "--all-features",
            "--test",
            "access",
        ]),
        "access",
    )
}
#[test]
fn preview() {
    let binary = preview_host();
    {
        let app = launch(&binary);
        review::review(&app, true);
        benchmark(&app);
        excel(&app);
        pagination(&app);
    }
    browser(&launch(&binary));
}
