//! 两个独立实例同时存活时，验证退出、失败、取消的回收边界。
use acceptance::{Scratch, source};
use std::{
    fs,
    path::Path,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

enum Launcher {
    Script(&'static str),
    Horizon,
}
struct Fixture {
    runner: Launcher,
    variable: &'static str,
    directory: &'static str,
    query: &'static str,
}

fn docker(args: &[&str]) -> String {
    let output = Command::new("docker").args(args).output().unwrap();
    assert!(
        output.status.success(),
        "Docker {} 失败 {}",
        args[0],
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[cfg(unix)]
fn cancel(pid: u32) -> std::io::Result<i32> {
    if Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()?
        .success()
    {
        Ok(128 + 15)
    } else {
        Err(std::io::Error::other("发送 SIGTERM 失败"))
    }
}
#[cfg(windows)]
fn cancel(pid: u32) -> std::io::Result<i32> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GenerateConsoleCtrlEvent(event: u32, group: u32) -> i32;
    }
    // CTRL_BREAK_EVENT 仅发给本次创建的非零进程组，夹具按 SIGBREAK 返回。
    if pid == 0 || unsafe { GenerateConsoleCtrlEvent(1, pid) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(128 + 21)
    }
}

struct Runner(Child);
impl Runner {
    fn wait(&mut self, timeout: u64) -> std::io::Result<i32> {
        let deadline = Instant::now() + Duration::from_secs(timeout);
        while Instant::now() < deadline {
            if let Some(status) = self.0.try_wait()? {
                return status
                    .code()
                    .ok_or_else(|| std::io::Error::other("夹具异常退出"));
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(std::io::ErrorKind::TimedOut.into())
    }
    fn ready(&mut self, marker: &Path) -> String {
        let deadline = Instant::now() + Duration::from_secs(110);
        loop {
            assert!(self.0.try_wait().unwrap().is_none(), "夹具提前退出");
            if let Ok(id) = fs::read_to_string(marker)
                && id.len() == 64
                && id.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return id;
            }
            assert!(Instant::now() < deadline, "夹具未报告容器");
            thread::sleep(Duration::from_millis(100));
        }
    }
}
impl Drop for Runner {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait()
            && let Err(error) = cancel(self.0.id()).and_then(|_| self.wait(120))
        {
            eprintln!("夹具未正常退出，请核对本批容器标签：{error}");
        }
    }
}
impl Fixture {
    fn start(&self, marker: &Path, outcome: &str) -> Runner {
        let mut command = match self.runner {
            Launcher::Horizon => Command::new(env!("CARGO_BIN_EXE_horizon-redis")),
            Launcher::Script(script) => {
                #[cfg(unix)]
                let mut cmd = Command::new("python3");
                #[cfg(windows)]
                let mut cmd = {
                    let mut cmd = Command::new("py");
                    cmd.arg("-3");
                    cmd
                };
                cmd.arg("-B")
                    .arg(source().join("scripts/fixtures").join(script));
                cmd
            }
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x200);
        }
        Runner(
            command
                .args(["--", env!("CARGO_BIN_EXE_database-probe")])
                .arg(marker)
                .args([self.variable, outcome])
                .spawn()
                .unwrap(),
        )
    }

    fn verify(&self) {
        let tmp = Scratch::new("db-fixtures");
        let marker = tmp.path().join("running");
        let mut other = self.start(&marker, "hold");
        let survivor = other.ready(&marker);
        for outcome in ["0", "37", "hold"] {
            let marker = tmp.path().join(outcome);
            let mut run = self.start(&marker, outcome);
            let id = run.ready(&marker);
            assert_ne!(id, survivor);
            let inspect = |template: &str| docker(&["inspect", "--format", template, &id]);
            let key = match self.runner {
                Launcher::Horizon => "org.openrust.horizon.acceptance.run",
                Launcher::Script(_) => "org.openrust.acceptance.run",
            };
            let label = inspect(&format!(r#"{{{{index .Config.Labels "{key}"}}}}"#));
            assert!(!label.is_empty() && label.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(inspect("{{len .HostConfig.Tmpfs}}"), "1");
            assert_eq!(
                inspect("{{range $key, $value := .HostConfig.Tmpfs}}{{$key}}{{end}}"),
                self.directory
            );
            assert_eq!(
                inspect(r#"{{range .Mounts}}{{if ne .Type "tmpfs"}}{{.Type}}{{end}}{{end}}"#),
                ""
            );
            let expected = if outcome == "hold" {
                cancel(run.0.id()).unwrap()
            } else {
                fs::File::create_new(marker.with_extension("release")).unwrap();
                outcome.parse().unwrap()
            };
            assert_eq!(run.wait(30).unwrap(), expected);
            let filter = format!("label={key}={label}");
            assert_eq!(docker(&["ps", "-aq", "--filter", &filter]), "");
            assert_eq!(docker(&["volume", "ls", "-q", "--filter", &filter]), "");
            let answer = match self.runner {
                Launcher::Script(_) => docker(&["exec", &survivor, "sh", "-ec", self.query]),
                Launcher::Horizon => {
                    let auth =
                        docker(&["inspect", "--format", "{{index .Config.Cmd 6}}", &survivor]);
                    assert!(auth.len() == 48 && auth.bytes().all(|c| c.is_ascii_hexdigit()));
                    docker(&[
                        "exec",
                        "-e",
                        &format!("REDISCLI_AUTH={auth}"),
                        &survivor,
                        "sh",
                        "-ec",
                        self.query,
                    ])
                }
            };
            assert_eq!(answer, "42");
        }
        let status = cancel(other.0.id()).unwrap();
        assert_eq!(other.wait(120).unwrap(), status);
        assert!(
            !docker(&["ps", "-aq", "--no-trunc"])
                .lines()
                .any(|id| id == survivor)
        );
    }
}
#[test]
fn mysql_lifecycle() {
    Fixture{runner:Launcher::Script("mysql_acceptance.py"),variable:"ACCEPTANCE_MYSQL_CONTAINER",directory:"/var/lib/mysql",query:r#"MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -h 127.0.0.1 -uroot -Nse "SELECT 42" "$MYSQL_DATABASE""#}.verify();
}
#[test]
fn postgres_lifecycle() {
    Fixture{runner:Launcher::Script("postgres_acceptance.py"),variable:"ACCEPTANCE_POSTGRES_CONTAINER",directory:"/var/lib/postgresql",query:r#"PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atc "SELECT 42""#}.verify();
}

#[test]
fn horizon_lifecycle() {
    Fixture {
        runner: Launcher::Horizon,
        variable: "HORIZON_ACCEPTANCE_REDIS_ID",
        directory: "/data",
        query: "redis-cli EVAL 'return 42' 0",
    }
    .verify();
}
