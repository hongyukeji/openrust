//! 每个实例只使用本地镜像、回环端口和 tmpfs。清理时同时核实容器 ID 和随机标签。
use acceptance::{Scratch, run};
use serde_json::Value;
use signal_hook::{SigId, consts::SIGTERM, flag, low_level::unregister};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    fs,
    net::{Ipv4Addr, SocketAddr},
    process::Command,
};
use uuid::Uuid;

pub const MAILPIT: &str =
    "axllent/mailpit@sha256:b1f1be18af530d939a11ee8820b379e0c88eeec204d904bfad68862adced3a5a";
const LABEL: &str = "org.openrust.acceptance.run";

fn fixture_mount(path: &std::path::Path, destination: &str) -> String {
    let host = path.to_str().expect("Docker 夹具路径必须是 UTF-8");
    if cfg!(windows) {
        // canonicalize 返回扩展长度路径，Docker 的 --volume 需要普通 Windows 路径。
        if let Some(unc) = host.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}:{destination}");
        }
        return format!(
            "{}:{destination}",
            host.strip_prefix(r"\\?\").unwrap_or(host)
        );
    }
    format!("{host}:{destination}")
}

pub(crate) fn docker(args: &[&str]) -> String {
    docker_env(args, &[])
}
fn docker_env(args: &[&str], env: &[(&str, &str)]) -> String {
    let tmp = Scratch::new("docker-output");
    let file = tmp.path().join("result");
    assert!(
        run(
            Command::new("docker")
                .envs(env.iter().copied())
                .args(args)
                .stdout(fs::File::create_new(&file).unwrap()),
            30
        )
        .success(),
        "Docker {} 执行失败",
        args[0]
    );
    fs::read_to_string(file).unwrap().trim().to_owned()
}
pub fn inspect(name: &str, field: &str) -> Value {
    serde_json::from_str(&docker(&[
        "inspect",
        name,
        "--format",
        &format!("{{{{json .{field}}}}}"),
    ]))
    .unwrap()
}
pub fn check_tmpfs(name: &str) {
    let mounts = inspect(name, "Mounts");
    assert!(
        mounts
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["Type"] != "volume")
    );
}
pub fn address(id: &str, port: u16) -> SocketAddr {
    let addr = docker(&["port", id, &format!("{port}/tcp")])
        .parse::<SocketAddr>()
        .unwrap();
    assert_eq!(addr.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(addr.port(), 0);
    addr
}
pub struct Service {
    interrupted: Arc<AtomicBool>,
    handler: SigId,
    label: String,
    id: String,
}
impl Service {
    pub fn start(image: &str, ports: &[u16], args: &[&str]) -> Self {
        Self::create(image, ports, args, false, &[], None, None)
    }
    /// Sentinel 将网络地址写入发现结果，本地映射必须与容器端口一致。
    pub fn mirrored(image: &str, ports: &[u16], args: &[&str]) -> Self {
        Self::create(image, ports, args, true, &[], None, None)
    }
    pub fn configured(image: &str, ports: &[u16], env: &[(&str, &str)]) -> Self {
        Self::create(image, ports, &[], false, env, None, None)
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn with_env_args(image: &str, ports: &[u16], env: &[(&str, &str)], args: &[&str]) -> Self {
        Self::create(image, ports, args, false, env, None, None)
    }
    pub fn smtp(root: &std::path::Path, args: &[&str]) -> Self {
        let path = root.canonicalize().unwrap();
        assert!(
            path.is_dir()
                && path.starts_with(std::env::temp_dir().canonicalize().unwrap())
                && path.ends_with("mailpit")
        );
        Self::create(
            MAILPIT,
            &[1025, 8025],
            args,
            false,
            &[],
            None,
            Some(&fixture_mount(&path, "/fixture")),
        )
    }
    pub fn elasticmq(file: &std::path::Path) -> Self {
        let path = file.canonicalize().unwrap();
        assert!(
            path.is_file()
                && path.starts_with(std::env::temp_dir().canonicalize().unwrap())
                && path.ends_with("elasticmq.conf")
        );
        Self::create(
            "softwaremill/elasticmq-native@sha256:ed1504d2c43eb5dda2613c5a9c06b4632ea637470f0000fe32493bb271511bb4",
            &[9324],
            &[],
            false,
            &[],
            None,
            Some(&fixture_mount(&path, "/opt/elasticmq.conf:ro")),
        )
    }
    fn create(
        image: &str,
        ports: &[u16],
        args: &[&str],
        mirrored: bool,
        env: &[(&str, &str)],
        member: Option<(&Network, &str)>,
        config: Option<&str>,
    ) -> Self {
        let (data, mount) = match image {
            "mysql:8.4" => ("/var/lib/mysql", "/var/lib/mysql:rw,size=1g"),
            "postgres:18" => ("/var/lib/postgresql", "/var/lib/postgresql:rw,size=1g"),
            // mini 创建卷前检查剩余空间，沿用独立 SeaweedFS 夹具的 tmpfs 配置。
            image if image.starts_with("chrislusf/seaweedfs@") => ("/data", "/data:rw"),
            _ => ("/data", "/data:rw,size=128m"),
        };
        let volumes = inspect(image, "Config.Volumes");
        assert!(volumes.is_null() || volumes.as_object().unwrap().keys().all(|key| key == data));
        if member.is_some() {
            assert!(volumes.get(data).is_some());
        }
        let image = docker(&["image", "inspect", image, "--format", "{{.Id}}"]);
        // 收到终止信号后先按随机标签回收本次实例，再报告中断。
        let interrupted = Arc::new(AtomicBool::new(false));
        let mut service = Self {
            handler: flag::register(SIGTERM, Arc::clone(&interrupted)).unwrap(),
            interrupted,
            label: format!("{LABEL}={}", Uuid::new_v4().simple()),
            id: String::new(),
        };
        let publish = ports
            .iter()
            .map(|port| {
                if mirrored {
                    format!("127.0.0.1:{port}:{port}")
                } else {
                    format!("127.0.0.1::{port}")
                }
            })
            .collect::<Vec<_>>();
        let mut argv = vec![
            "run",
            "--rm",
            "-d",
            "--label",
            &service.label,
            "--tmpfs",
            mount,
        ];
        if let Some(file) = config {
            argv.extend(["--volume", file]);
        }
        if let Some((net, alias)) = member {
            argv.extend(["--network", &net.0, "--network-alias", alias]);
        }
        for port in &publish {
            argv.extend(["-p", port]);
        }
        for (name, _) in env {
            argv.extend(["--env", *name]);
        }
        argv.push(&image);
        argv.extend_from_slice(args);
        service.id = docker_env(&argv, env);
        assert_eq!(service.containers(), service.id);
        check_tmpfs(&service.id);
        service
    }
    pub fn stop(&self) {
        assert_eq!(self.containers(), self.id);
        docker(&["stop", &self.id]);
        assert!(self.containers().is_empty());
    }
    pub fn address(&self, port: u16) -> SocketAddr {
        address(&self.id, port)
    }
    pub fn evidence(&self) -> Value {
        serde_json::json!({"image":inspect(&self.id,"Image"),"id":self.id,"label":self.label})
    }
    pub fn exec(&self, args: &[&str]) -> String {
        let mut command = vec!["exec", self.id.as_str()];
        command.extend_from_slice(args);
        docker(&command)
    }
    pub fn launch(&self, args: &[&str]) {
        let mut command = vec!["exec", "-d", self.id.as_str()];
        command.extend_from_slice(args);
        docker(&command);
    }
    pub fn cli(&self, port: &str, args: &[&str]) -> String {
        let mut command = vec!["redis-cli", "--raw", "-p", port];
        command.extend_from_slice(args);
        self.exec(&command)
    }
    fn containers(&self) -> String {
        docker(&[
            "ps",
            "-aq",
            "--no-trunc",
            "--filter",
            &format!("label={}", self.label),
        ])
    }
    fn cleanup(&self) {
        for id in self.containers().lines() {
            assert!(self.id.is_empty() || self.id == id);
            docker(&["rm", "-f", id]);
        }
        assert!(self.containers().is_empty(), "测试容器未移除");
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        let result = std::panic::catch_unwind(|| self.cleanup());
        unregister(self.handler);
        if !std::thread::panicking() {
            assert!(
                !self.interrupted.load(Ordering::Relaxed),
                "验收收到终止信号"
            );
        }
        if let Err(e) = result {
            eprintln!("无法确认容器已清理，核对 {}", self.label);
            if !std::thread::panicking() {
                std::panic::resume_unwind(e)
            }
        }
    }
}

/// 仅在隔离网络内使用节点别名。退出时按 Docker 返回的网络 ID 回收。
pub struct Network(String);
impl Network {
    pub fn id(&self) -> &str {
        &self.0
    }
    pub fn isolated() -> Self {
        let name = format!("openrust-acceptance-{}", Uuid::new_v4().simple());
        let id = docker(&[
            "network",
            "create",
            "--label",
            &format!("{LABEL}={name}"),
            &name,
        ]);
        assert!(id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()));
        Self(id)
    }
    pub fn member(
        &self,
        name: &str,
        image: &str,
        port: u16,
        env: &[(&str, &str)],
        args: &[&str],
    ) -> Service {
        Service::create(image, &[port], args, false, env, Some((self, name)), None)
    }
}
impl Drop for Network {
    fn drop(&mut self) {
        if let Err(e) = std::panic::catch_unwind(|| docker(&["network", "rm", &self.0])) {
            eprintln!("临时网络未回收 {}", self.0);
            if !std::thread::panicking() {
                std::panic::resume_unwind(e);
            }
        }
    }
}
