//! 真实会话上传和下载媒体，验证私有文件内容与缓存策略。
use super::{http, session::Session};
use acceptance::Scratch;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{fs, process::Command, time::Duration};

pub(super) fn png() -> Vec<u8> {
    STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap()
}
fn cookies(user: &Session<'_>) -> String {
    user.cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ")
}
pub(super) fn upload(user: &Session<'_>, png: &[u8], name: &str) -> i64 {
    assert!(matches!(name, "avatar.png" | "file.png"));
    let data=[format!("--test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: image/png\r\n\r\n").as_bytes(),png,b"\r\n--test--\r\n"].concat();
    let response = http::request_bytes(
        user.server.address,
        "POST",
        "/api/admin/v1/media",
        "application/json",
        [
            ("Cookie", cookies(user).as_str()),
            ("Content-Type", "multipart/form-data; boundary=test"),
            ("X-CSRF-TOKEN", user.token.as_str()),
        ],
        &data,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(response.status(), 201);
    serde_json::from_str::<Value>(&response.body).unwrap()["data"]["id"]
        .as_i64()
        .unwrap()
}

pub(super) fn image(user: &Session<'_>, path: &str, public: bool) -> Vec<u8> {
    let tmp = Scratch::new("image");
    let mut curl = Command::new("curl");
    curl.args([
        "-qsS",
        "--noproxy",
        "*",
        "--max-time",
        if public { "5" } else { "10" },
        "--dump-header",
        "-",
        "-o",
        "image",
    ])
    .current_dir(tmp.path());
    if !public {
        fs::write(
            tmp.path().join("headers"),
            format!("Cookie: {}\n", cookies(user)),
        )
        .unwrap();
        curl.args(["-H", "@headers"]);
    }
    let result = curl
        .arg(format!(
            "http://{}/api/admin/v1/{path}",
            user.server.address
        ))
        .output()
        .unwrap();
    assert!(result.status.success());
    let headers = String::from_utf8(result.stdout).unwrap();
    assert_eq!(headers.split_whitespace().nth(1), Some("200"));
    let cache = headers
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(key, _)| key.eq_ignore_ascii_case("cache-control"))
                .map(|(_, s)| s.trim())
        })
        .unwrap();
    if public {
        assert_eq!(cache, "no-store");
    } else {
        assert!(cache.contains("no-store"));
    }
    if path.starts_with("avatars/") {
        assert!(
            headers
                .lines()
                .any(|line| line.split_once(':').is_some_and(|(k, v)| k
                    .eq_ignore_ascii_case("content-type")
                    && v.trim() == "image/png"))
        );
    }
    fs::read(tmp.path().join("image")).unwrap()
}
