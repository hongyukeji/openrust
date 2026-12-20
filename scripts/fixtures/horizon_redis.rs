//! 给指定验收进程分配一次性 Redis 8，只允许本机回环地址。
use signal_hook::{consts::signal::*, flag};
use std::{
    env,
    ffi::OsString,
    io,
    net::SocketAddr,
    process::{Child, Command, ExitCode, Output},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

fn docker(args: &[&str]) -> io::Result<Output> {
    Command::new("docker").args(args).output()
}
fn checked(args: &[&str]) -> io::Result<String> {
    let out = docker(args)?;
    if !out.status.success() {
        // 不输出带口令的命令行。
        return Err(io::Error::other(format!(
            "Docker {} 失败，{}",
            args[0], out.status
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
fn random_hex<const N: usize>() -> io::Result<String> {
    let mut buf = [0; N];
    getrandom::fill(&mut buf).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

struct Redis {
    name: String,
    label: String,
}
impl Redis {
    // 按随机标签确认所有权，按容器 ID 清理。启动时中断也检查是否已创建容器。
    fn cleanup(&self) -> io::Result<()> {
        let filter = format!("label={}", self.label);
        let list = || checked(&["ps", "-aq", "--no-trunc", "--filter", &filter]);
        for id in list()?.lines() {
            let _ = docker(&["stop", "--time", "3", id]);
            checked(&["rm", "-f", id])?;
            if docker(&["inspect", id])?.status.success() {
                return Err(io::Error::other("容器仍可访问"));
            }
        }
        if !list()?.is_empty() {
            return Err(io::Error::other("Redis 未清理"));
        }
        Ok(())
    }

    fn run(&self, command: &[OsString], interrupted: &AtomicUsize) -> io::Result<u8> {
        let name = &self.name;
        let password = random_hex::<24>()?;
        let image = checked(&["image", "inspect", "redis:8", "--format", "{{.Id}}"])?;
        let id = checked(&[
            "run",
            "-d",
            "--name",
            name,
            "--label",
            &self.label,
            "--tmpfs",
            "/data:rw,size=64m",
            "-p",
            "127.0.0.1::6379",
            &image,
            "redis-server",
            "--save",
            "",
            "--appendonly",
            "no",
            "--requirepass",
            &password,
        ])?;
        let auth = format!("REDISCLI_AUTH={password}");
        let ping = || docker(&["exec", "-e", &auth, name, "redis-cli", "PING"]);
        for _ in 0..100 {
            if interrupted.load(Ordering::Relaxed) != 0 {
                return Err(io::Error::other("初始化被中断"));
            }
            if ping().is_ok_and(|out| out.status.success() && out.stdout.trim_ascii() == b"PONG") {
                let info = checked(&["exec", "-e", &auth, name, "redis-cli", "INFO", "server"])?;
                let version = info
                    .lines()
                    .find(|line| line.starts_with("redis_version:8."))
                    .ok_or_else(|| io::Error::other("需要 Redis 8"))?;
                let addr = checked(&["port", name, "6379/tcp"])?;
                if !addr
                    .parse::<SocketAddr>()
                    .is_ok_and(|s| s.ip() == std::net::Ipv4Addr::LOCALHOST && s.port() > 0)
                {
                    return Err(io::Error::other("端口未绑定本机回环地址"));
                }
                println!("{name} {version}");
                // 沿用构建守卫指定的临时目录，由每个验收场景分配自己的子目录。
                let mut child = Command::new(&command[0])
                    .args(&command[1..])
                    .env(
                        "HORIZON_TEST_REDIS_URL",
                        format!("redis://:{password}@{addr}/0"),
                    )
                    .env("HORIZON_ACCEPTANCE_REDIS_ID", id)
                    .env("HORIZON_REQUIRE_REDIS", "1")
                    .env("HORIZON_ACCEPTANCE_REDIS_CONTAINER", name)
                    .spawn()?;
                return wait(&mut child, interrupted);
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::other("Redis 未就绪"))
    }
}

fn wait(child: &mut Child, interrupted: &AtomicUsize) -> io::Result<u8> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.code().and_then(|v| v.try_into().ok()).unwrap_or(1));
        }
        let signal = interrupted.load(Ordering::Relaxed) as i32;
        if signal != 0 {
            #[cfg(unix)]
            {
                use rustix::process::{Pid, Signal, kill_process};
                let sig = match signal {
                    SIGINT => Signal::INT,
                    SIGHUP => Signal::HUP,
                    _ => Signal::TERM,
                };
                if let Some(pid) = Pid::from_raw(child.id() as i32) {
                    let _ = kill_process(pid, sig);
                }
                let start = std::time::Instant::now();
                while start.elapsed() < Duration::from_secs(10) {
                    if child.try_wait()?.is_some() {
                        return Ok(128 + signal as u8);
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
            let _ = child.kill();
            child.wait()?;
            return Ok(128 + signal as u8);
        }
        thread::sleep(Duration::from_millis(30));
    }
}
fn main() -> io::Result<ExitCode> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let cmd = if args.first().is_some_and(|a| a == "--") {
        &args[1..]
    } else {
        &args
    };
    if cmd.is_empty() {
        return Err(io::Error::other("请提供验收命令"));
    }
    let interrupted = Arc::new(AtomicUsize::new(0));
    for sig in [
        SIGINT,
        SIGTERM,
        #[cfg(unix)]
        SIGHUP,
        #[cfg(windows)]
        SIGBREAK,
    ] {
        flag::register_usize(sig, Arc::clone(&interrupted), sig as usize)?;
    }
    let batch = random_hex::<12>()?;
    let redis = Redis {
        name: format!("openrust-horizon-{batch}"),
        label: format!("org.openrust.horizon.acceptance.run={batch}"),
    };
    let result = redis.run(cmd, &interrupted);
    redis.cleanup()?;
    result.map(ExitCode::from)
}
