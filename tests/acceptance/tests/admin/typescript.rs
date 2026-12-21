//! 用宿主实际导出的 OpenAPI 契约生成客户端，编译消费者后发起真实请求。
use acceptance::run;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Generated(PathBuf);
impl Drop for Generated {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("清理客户端临时目录失败 {error}");
            assert!(std::thread::panicking());
        }
    }
}
pub fn verify(client: &Path, port: u16, spec: &[u8], consumer: &str, args: &[&str]) {
    with_schema(client, spec, |dir, tools| {
        fs::write(
            dir.join("session.mts"),
            include_str!("../../../fixtures/admin/session.mts").replace("18754", &port.to_string()),
        )
        .unwrap();
        fs::write(dir.join("consumer.mts"), consumer).unwrap();
        let node = || {
            let mut cmd = Command::new("node");
            cmd.current_dir(dir);
            cmd
        };
        assert!(
            run(
                node().arg(tools.join("typescript/bin/tsc")).args([
                    "--strict",
                    "--noEmit",
                    "--allowImportingTsExtensions",
                    "--module",
                    "nodenext",
                    "--target",
                    "es2022",
                    "consumer.mts"
                ]),
                90
            )
            .success()
        );
        assert!(run(node().arg("consumer.mts").args(args), 90).success());
    });
}

pub fn with_schema(client: &Path, spec: &[u8], consume: impl FnOnce(&Path, &Path)) {
    let client = client.canonicalize().unwrap();
    assert!(
        client.starts_with(
            acceptance::target_dir()
                .canonicalize()
                .unwrap()
                .ancestors()
                .nth(2)
                .unwrap()
        )
    );
    let dir = client.join(format!("consumer-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let _generated = Generated(dir.clone());
    fs::write(dir.join("admin.json"), spec).unwrap();
    let tools = client.join("node_modules");
    let node = || {
        let mut cmd = Command::new("node");
        cmd.current_dir(&dir);
        cmd
    };
    assert!(
        run(
            node()
                .arg(tools.join("openapi-typescript/bin/cli.js"))
                .args(["admin.json", "-o", "schema.d.ts"]),
            90
        )
        .success()
    );
    consume(&dir, &tools);
}
