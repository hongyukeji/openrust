//! 同一组 transport 测试分别通过隔离 TLS 代理和 Docker Desktop Nginx 运行。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "../../support/localhost_certificate.rs"]
mod tls;
use acceptance::{Scratch, run, source};
use std::{env, fs, path::PathBuf, process::Command};

const IMAGE: &str = "nginx@sha256:caf4e1e032a20f9c3c5e28fc7f25ffd768ad8677b4975c54193075997b3a97e3";
struct Network(String);
impl Drop for Network {
    fn drop(&mut self) {
        let name = &self.0;
        let containers = service::docker(&[
            "ps",
            "-aq",
            "--filter",
            &format!("label=openrust.reverb.transport={name}"),
        ]);
        for id in containers.lines() {
            service::docker(&["stop", "--time", "2", id]);
        }
        service::docker(&["network", "rm", name]);
    }
}
#[test]
fn secure_transport() {
    let scratch = Scratch::new("reverb-tls");
    let dir = scratch.path();
    for key in ["ca", "wrong-ca", "localhost"] {
        tls::certificate(dir, key, "1");
    }
    let artifacts = artifacts::build(&[
        "test",
        "-p",
        "openrust-reverb",
        "--test",
        "transport",
        "--no-run",
    ]);
    let transport = artifacts::binary(&artifacts, "transport");
    let mut cmd = Command::new(transport);
    // 隔离不同用例的 Docker、浏览器子进程和端口重绑，保留每个用例内的并发连接。
    cmd.current_dir(source())
        .args(["--show-output", "--test-threads=1"])
        .env_remove("REVERB_TLS_NGINX_IMAGE");
    for (key, file) in [
        ("REVERB_TLS_CERT", "localhost.pem"),
        ("REVERB_TLS_KEY", "localhost.key"),
        ("REVERB_TLS_CA", "ca.pem"),
        ("REVERB_TLS_WRONG_CA", "wrong-ca.pem"),
        ("NODE_EXTRA_CA_CERTS", "ca.pem"),
    ] {
        cmd.env(key, dir.join(file));
    }
    let modules = PathBuf::from(
        env::var_os("REVERB_ECHO_MODULES").expect("请提供固定 Echo、Pusher 客户端依赖目录"),
    );
    for file in [
        "pusher-js/dist/web/pusher.js",
        "laravel-echo/dist/echo.iife.js",
    ] {
        assert!(modules.join(file).is_file(), "{file}");
    }
    cmd.env("REVERB_ECHO_MODULES", modules.canonicalize().unwrap());
    for nginx in [false, true] {
        let _network = nginx.then(|| {
            let name = dir.file_name().unwrap().to_str().unwrap();
            service::docker(&["network", "create", name]);
            cmd.env("REVERB_TLS_NGINX_IMAGE", IMAGE);
            Network(name.to_owned())
        });
        let file = dir.join(format!("transport-{nginx}"));
        let status = run(cmd.stdout(fs::File::create_new(&file).unwrap()), 300);
        let log = fs::read_to_string(file).unwrap();
        print!("{log}");
        assert!(
            status.success() && log.contains("test result: ok.") && !log.contains("ok. 0 passed")
        );
        for driver in ["reverb", "pusher"] {
            assert!(log.contains(&format!(
                "Chromium Echo ({driver}, HTTPS/WSS certificate pinned)"
            )));
        }
        assert!(log.contains(
            "Rust Pusher HTTPS: trusted CA delivered; default trust, wrong CA and hostname rejected"
        ));
        for case in [
            "framework_broadcaster_signs_guard_identity_and_delivers_to_real_client",
            "named_pusher_connection_authorizes_and_publishes_through_artisan",
        ] {
            assert!(log.contains(&format!("test {case} ... ok")), "{case}");
        }
    }
}
