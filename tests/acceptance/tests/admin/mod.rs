//! Admin 浏览器验收共用独立数据库、临时应用根和初始管理员。
pub(super) mod site;
use acceptance::run;
use std::{path::Path, process::Command};

pub fn application<'a>(binary: &'a Path, root: &'a Path) -> impl Fn() -> Command + 'a {
    let database = root.join("links.sqlite");
    let db = rusqlite::Connection::open(&database).unwrap();
    let app = move || {
        let mut cmd = site::command(binary, root);
        cmd.env("DB_DATABASE", &database)
            .env("DB_CONNECTION", "sqlite");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.execute(site::ACCOUNT, []).unwrap();
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    app
}
