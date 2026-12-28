//! 已在同一工作流构建的示例应用。各测试单独指定应用根和日志。
use crate::{source, target_dir};
use std::{
    env, fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

pub fn binary(name: &str) -> PathBuf {
    let file =
        target_dir()
            .join("debug/examples")
            .join(format!("{}{}", name, env::consts::EXE_SUFFIX));
    assert!(file.is_file(), "请先在同一工作流构建 {name} 示例");
    file
}
pub fn artisan(name: &str, root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(binary(name));
    cmd.current_dir(source())
        .env("APP_BASE_PATH", root)
        .arg("artisan")
        .args(args);
    cmd
}

/// 由 Artisan 绑定回环地址，端口被占用时由监听器尝试下一个端口。
pub struct Server {
    child: Child,
    pub address: SocketAddr,
}
impl Server {
    pub fn launch(command: &mut Command, log: &Path, timeout: Duration) -> Self {
        let stdout = fs::File::create_new(log).unwrap();
        let child = command
            .env_remove("SERVER_PORT")
            .args(["serve", "--host=127.0.0.1"])
            .stdout(stdout.try_clone().unwrap())
            .stderr(stdout)
            .spawn()
            .unwrap();
        let mut server = Self {
            child,
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
        };
        let start = Instant::now();
        loop {
            let bytes = fs::read(log).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(
                start.elapsed() < timeout && server.child.try_wait().unwrap().is_none(),
                "服务启动失败，检查 {}",
                log.display()
            );
            if let Some(address) = text.lines().find_map(|s| {
                s.strip_prefix("Server running on [http://")?
                    .split_once(']')
            }) {
                server.address = address.0.parse().unwrap();
                assert!(server.address.ip().is_loopback() && server.address.port() != 0);
                return server;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            #[cfg(unix)]
            {
                use rustix::process::{Pid, Signal, kill_process};
                let _ = kill_process(Pid::from_child(&self.child), Signal::TERM);
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(10) {
                    if self.child.try_wait().is_ok_and(|s| s.is_some()) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
