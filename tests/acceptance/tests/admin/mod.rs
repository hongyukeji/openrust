//! Admin 浏览器验收共用独立数据库、临时应用根和初始管理员。
use acceptance::run;
use std::{path::Path, process::Command};

pub fn application<'a>(binary: &'a Path, root: &'a Path) -> impl Fn() -> Command + 'a {
    let database = root.join("links.sqlite");
    let db = rusqlite::Connection::open(&database).unwrap();
    let app = move || {
        let mut cmd = Command::new(binary);
        cmd.current_dir(root)
            .env("APP_BASE_PATH", root)
            .env("DB_DATABASE", &database)
            .envs([
                ("APP_ENV", "testing"),
                ("APP_KEY", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                ("APP_URL", "http://127.0.0.1"),
                ("DB_CONNECTION", "sqlite"),
                ("DB_URL", ""),
                ("DATABASE_URL", ""),
                ("DB_PREFIX", ""),
                ("CACHE_STORE", "file"),
                ("QUEUE_CONNECTION", "sync"),
                ("BCRYPT_ROUNDS", "4"),
                ("SESSION_DRIVER", "file"),
                ("SESSION_SECURE_COOKIE", "false"),
            ]);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.execute("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')",[]).unwrap();
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    app
}
