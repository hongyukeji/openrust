//! 在隔离应用根生成配置缓存，只修改当前验收所需的后台配置。
use acceptance::run;
use std::{path::Path, process::Command};

pub fn application(
    root: &Path,
    app: impl Fn() -> Command,
    configure: impl FnOnce(&mut serde_json::Value),
) -> Command {
    let address = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let command = || {
        let mut cmd = app();
        cmd.env("APP_PORT", address.port().to_string())
            .env("APP_URL", format!("http://{address}"));
        cmd
    };
    assert!(run(command().args(["artisan", "config:cache"]), 30).success());
    let path = root.join("storage/framework/config.json");
    let mut config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    configure(&mut config["admin"]);
    std::fs::write(path, serde_json::to_vec(&config).unwrap()).unwrap();
    command()
}
