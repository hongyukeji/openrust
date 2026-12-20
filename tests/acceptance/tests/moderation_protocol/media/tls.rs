//! 私有 CA 模式使用专用验收桶，下载经夹具域名和 HTTPS 验签代理。
use super::*;
use std::{env, path::Path, process::Output};
pub(super) fn storage(name: &str, test: impl FnOnce(&Bucket, Option<&Path>)) {
    if name != "hive-ocr"
        && let Some(ca) = env::var_os("TEST_MODERATION_MEDIA_CA")
    {
        let bucket = Bucket {
            endpoint: env::var("AWS_ENDPOINT").unwrap(),
            access: env::var("AWS_ACCESS_KEY_ID").unwrap(),
            secret: env::var("AWS_SECRET_ACCESS_KEY").unwrap(),
            name: env::var("AWS_BUCKET").unwrap(),
        };
        assert!(Path::new(&ca).is_file());
        assert!(
            bucket
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        );
        let origin = bucket.endpoint.split_once("://").unwrap();
        assert!(
            matches!(origin.0, "http" | "https")
                && !origin.1.contains('/')
                && !origin.1.contains('@')
        );
        assert!(!bucket.name.is_empty());
        bucket.put("", b"");
        test(&bucket, Some(Path::new(&ca)));
    } else {
        objects::isolated(|b| test(b, None))
    }
}
fn request(url: &str, ca: Option<&Path>, range: bool) -> Output {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-qs",
        "--noproxy",
        "*",
        "--max-time",
        "5",
        "--write-out",
        "\n%{http_code}",
    ]);
    if let Some(port) = env::var_os("TEST_MODERATION_MEDIA_HTTPS_PORT") {
        let port = port.to_str().unwrap().parse::<u16>().unwrap();
        assert_ne!(port, 0);
        cmd.arg("--connect-to").arg(format!(
            "moderation-media.fixture.invalid:443:127.0.0.1:{port}"
        ));
    }
    if let Some(ca) = ca {
        cmd.arg("--cacert").arg(ca);
    }
    if range {
        cmd.args(["--range", "0-15"]);
    }
    cmd.arg(url).output().unwrap()
}
fn fetch(url: &str, ca: &Path, range: bool, expected: u16) -> Vec<u8> {
    let output = request(url, Some(ca), range);
    assert!(output.status.success());
    let mut data = output.stdout;
    assert!(data.ends_with(format!("\n{expected}").as_bytes()));
    data.truncate(data.len() - 4);
    data
}
pub(super) fn download(
    images: &Images<'_>,
    url: &str,
    fields: &Form,
    ca: &Path,
    status: u16,
) -> Vec<u8> {
    let payload = fetch(url, ca, false, status);
    if !images.verified.get() {
        assert_eq!(request(url, None, false).status.code(), Some(60));
        fetch(url.split_once('?').unwrap().0, ca, false, 403);
        let version = &fields["versionId"];
        let other = images.versions.iter().find(|v| *v != version).unwrap();
        let replaced = url.replacen(
            &format!("versionId={version}"),
            &format!("versionId={other}"),
            1,
        );
        assert!(replaced != url);
        fetch(&replaced, ca, false, 403);
        let signature = &fields["X-Amz-Signature"];
        let forged = format!(
            "{}{}",
            if signature.starts_with('0') { '1' } else { '0' },
            &signature[1..]
        );
        let modified = url.replacen(signature, &forged, 1);
        assert!(modified != url);
        fetch(&modified, ca, false, 403);
        assert_eq!(status, 200);
        assert_eq!(fetch(url, ca, true, 206), payload[..16]);
        images.verified.set(true);
    }
    payload
}
