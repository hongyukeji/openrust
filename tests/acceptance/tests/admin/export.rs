//! 独立下载二进制工作簿，核对附件名和缓存响应头，再直接读取 XLSX 共享字符串。
use super::session::Session;
use acceptance::{Scratch, run};
use std::{fs, io::Read, process::Command};
pub fn grid(session: &Session, resource: &str, query: &str) -> String {
    download(session, resource, query, "{}", resource)
}
pub fn download(session: &Session, resource: &str, query: &str, body: &str, name: &str) -> String {
    let tmp = Scratch::new("grid-export");
    let headers = tmp.path().join("response");
    let file = tmp.path().join("report.xlsx");
    let credentials = tmp.path().join("headers");
    let cookie = session
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    fs::write(
        &credentials,
        format!(
            "Content-Type: application/json\nCookie: {cookie}\nX-CSRF-TOKEN: {}\n",
            session.token
        ),
    )
    .unwrap();
    assert!(session.server.address.ip().is_loopback());
    let result = run(
        Command::new("curl")
            .args([
                "--disable",
                "--noproxy",
                "*",
                "--globoff",
                "--fail",
                "--silent",
                "--show-error",
                "--max-time",
                "10",
                "--header",
            ])
            .arg(format!("@{}", credentials.display()))
            .args(["--data", body, "--dump-header"])
            .arg(&headers)
            .arg("--output")
            .arg(&file)
            .arg(format!(
                "http://{}/api/admin/v1/{resource}/export{query}",
                session.server.address
            )),
        15,
    );
    assert!(result.success());
    let headers = fs::read_to_string(headers).unwrap();
    let header = |key: &str| {
        headers
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .unwrap()
            .1
            .trim()
    };
    assert_eq!(
        header("content-disposition"),
        format!("attachment; filename=\"{name}.xlsx\"")
    );
    assert!(header("cache-control").contains("no-store"));
    let mut zip = zip::ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    let mut data = String::new();
    zip.by_name("xl/sharedStrings.xml")
        .unwrap()
        .read_to_string(&mut data)
        .unwrap();
    data
}
