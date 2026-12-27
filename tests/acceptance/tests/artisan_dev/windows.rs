//! 使用独立控制台发送真实信号，检查 Job 关闭后的整个子进程树。
use super::*;
use std::{
    env, io,
    os::windows::process::CommandExt,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, GetLastError,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    },
    System::{
        Console::{
            AttachConsole, CTRL_BREAK_EVENT, CTRL_C_EVENT, FreeConsole, GenerateConsoleCtrlEvent,
            SetConsoleCtrlHandler,
        },
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            CREATE_NEW_CONSOLE, DETACHED_PROCESS, OpenProcess, PROCESS_SYNCHRONIZE,
            WaitForSingleObject,
        },
    },
};

fn checked(ok: i32) {
    assert_ne!(ok, 0, "{}", io::Error::last_os_error());
}

pub fn descendants(pid: u32) -> Vec<u32> {
    let mut rows = Vec::new();
    // SAFETY: 只读取系统快照中的 PID 和父 PID。提供正确的结构大小，句柄用完立即关闭。
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        assert_ne!(snapshot, INVALID_HANDLE_VALUE);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            rows.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snapshot, &mut entry);
        }
        let error = GetLastError();
        checked(CloseHandle(snapshot));
        assert_eq!(error, ERROR_NO_MORE_FILES);
    }
    let mut result = vec![pid];
    let mut i = 0;
    while i < result.len() {
        for &(child, parent) in &rows {
            if parent == result[i] && !result.contains(&child) {
                result.push(child);
            }
        }
        i += 1;
    }
    result.remove(0);
    result
}
pub fn alive(pid: u32) -> bool {
    // SAFETY: 只申请同步权限；PID 已被回收时只接受系统明确返回的无效参数。
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            assert_eq!(GetLastError(), ERROR_INVALID_PARAMETER);
            return false;
        }
        let status = WaitForSingleObject(handle, 3000);
        checked(CloseHandle(handle));
        status != WAIT_OBJECT_0
    }
}
pub fn cleanup(p: &mut Child) {
    let _ = Command::new("taskkill.exe")
        .args(["/PID", &p.id().to_string(), "/T", "/F"])
        .output();
}
pub fn console(cmd: &mut Command) {
    // SAFETY: 只重置本测试进程从调用端继承的 Ctrl+C 忽略位，子进程使用独立控制台。
    unsafe {
        checked(SetConsoleCtrlHandler(None, 0));
    }
    cmd.creation_flags(CREATE_NEW_CONSOLE);
}

static RECEIVED: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn record(event: u32) -> i32 {
    if event == CTRL_BREAK_EVENT {
        RECEIVED.store(true, Ordering::Release);
    }
    1
}
fn send_event(pid: u32, event: u32) {
    assert!(pid > 0 && matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT));
    // SAFETY: 只有隔离的信号发送进程调用。附加到测试创建的控制台后向该控制台发送事件。
    unsafe {
        FreeConsole();
        checked(AttachConsole(pid));
        checked(SetConsoleCtrlHandler(None, 1));
        if event == CTRL_BREAK_EVENT {
            checked(SetConsoleCtrlHandler(Some(record), 1));
        }
        checked(GenerateConsoleCtrlEvent(event, 0));
        if event == CTRL_BREAK_EVENT {
            until(5, "发送端未收到 Ctrl+Break", || {
                RECEIVED.load(Ordering::Acquire)
            });
        }
        checked(FreeConsole());
    }
}
fn interrupt(proc: &mut Process, event: u32) {
    assert!(proc.0.try_wait().unwrap().is_none());
    let mut helper = Command::new(env::current_exe().unwrap());
    helper
        .creation_flags(DETACHED_PROCESS)
        .args(["--exact", "terminal::supervision", "--nocapture"])
        .env("DEV_TEST_SUBPROCESS", "interrupt")
        .env("DEV_TEST_TARGET_PID", proc.0.id().to_string())
        .env("DEV_TEST_CONSOLE_EVENT", event.to_string());
    assert!(run(&mut helper, 15).success());
}
pub fn signal(proc: &mut Process) {
    interrupt(proc, CTRL_C_EVENT);
}

fn asset() -> ! {
    let root = PathBuf::from(env::var_os("APP_BASE_PATH").unwrap());
    let mut descendant = Command::new(env::current_exe().unwrap());
    console(&mut descendant);
    let mut child = descendant
        .args(["--exact", "terminal::supervision", "--nocapture"])
        .env("DEV_TEST_SUBPROCESS", "descendant")
        .spawn()
        .unwrap();
    fs::write(root.join("asset.pid"), child.id().to_string()).unwrap();
    println!("asset started");
    while !root.join("asset-fail").exists() {
        assert!(child.try_wait().unwrap().is_none());
        thread::sleep(Duration::from_millis(50));
    }
    // 由被测命令的 Job 对象回收独立控制台中的后代。
    std::process::exit(9)
}
fn events(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|s| s.ends_with('}'))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn launch(mut command: Command, log: &Path, errors: &Path) -> Process {
    console(&mut command);
    let out = fs::File::create(log).unwrap();
    let err = if log == errors {
        out.try_clone().unwrap()
    } else {
        fs::File::create(errors).unwrap()
    };
    Process(command.stdout(out).stderr(err).spawn().unwrap())
}
fn supervise(fail: bool) {
    let mut app = App::new("sqlite", false);
    // 暂停标记需要跨独立的 Artisan 和 Worker 进程读取。
    app.cache_store = "database";
    let root = app.root();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(
        root.join(".env"),
        "APP_NAME=WindowsDevelopment\nAPP_ENV=local\n",
    )
    .unwrap();
    fs::write(root.join("package.json"), "{}").unwrap();
    fs::write(bin.join("npm.cmd"),"@echo off\r\nset DEV_TEST_SUBPROCESS=asset\r\n\"%DEV_TEST_BINARY%\" --exact terminal::supervision --nocapture\r\nexit /b %ERRORLEVEL%\r\n").unwrap();
    app.cli(&["migrate", "--force"], 45);
    let log = root.join("stdout");
    let errors = root.join("stderr");
    let mut cmd = app.command(&["artisan", "dev", "--json"]);
    cmd.env("DEV_TEST_BINARY", env::current_exe().unwrap());
    if fail {
        cmd.arg("--no-restart");
    }
    let mut proc = launch(cmd, &log, &errors);
    let pid = root.join("asset.pid");
    until(45, "开发服务未就绪", || {
        assert!(
            proc.0.try_wait().unwrap().is_none(),
            "{}",
            fs::read_to_string(&errors).unwrap()
        );
        pid.is_file()
            && events(&log).iter().any(|e| {
                e["text"]
                    .as_str()
                    .is_some_and(|s| s.contains("Processing jobs"))
            })
            && app.ready()
    });
    let mut pids: Vec<u32> = events(&log)
        .iter()
        .filter(|e| e["type"] == "start")
        .map(|e| e["pid"].as_u64().unwrap().try_into().unwrap())
        .collect();
    assert!(!pids.is_empty());
    pids.push(fs::read_to_string(pid).unwrap().parse().unwrap());
    if fail {
        fs::write(root.join("asset-fail"), "").unwrap();
    } else {
        signal(&mut proc);
    }
    let code = if fail { 9 } else { 0 };
    assert_eq!(child::wait(&mut proc.0, 15).code(), Some(code));
    let records = events(&log);
    let last = records.last().unwrap();
    assert_eq!(last["type"], "done");
    assert_eq!(last["code"], code);
    if fail {
        assert!(records.iter().any(|v| v["reason"] == "restart-disabled"));
    } else {
        assert!(
            records
                .iter()
                .any(|v| v["label"] == "server" && v["type"] == "exit" && v["code"] == 0)
        );
    }
    app.stopped(&pids);
}

#[test]
fn supervision() {
    match env::var("DEV_TEST_SUBPROCESS").as_deref() {
        Ok("interrupt") => {
            return send_event(
                env::var("DEV_TEST_TARGET_PID").unwrap().parse().unwrap(),
                env::var("DEV_TEST_CONSOLE_EVENT").unwrap().parse().unwrap(),
            );
        }
        Ok("asset") => asset(),
        Ok("descendant") => return thread::sleep(Duration::from_secs(120)),
        Err(env::VarError::NotPresent) => {}
        _ => panic!("未知控制台夹具"),
    }
    supervise(false);
    supervise(true);
}
#[test]
fn worker_break() {
    let mut app = App::new("sqlite", false);
    // 暂停标记需要跨独立的 Artisan 和 Worker 进程读取。
    app.cache_store = "database";
    fs::write(app.root().join(".env"), "APP_ENV=local\n").unwrap();
    app.cli(&["migrate", "--force"], 45);
    app.cli(&["queue:pause", "database:default"], 15);
    let log = app.root().join("worker.log");
    let mut worker = launch(
        app.command(&["artisan", "queue:work", "database", "--json", "--sleep=1"]),
        &log,
        &log,
    );
    until(15, "Worker 未进入暂停状态", || {
        assert!(worker.0.try_wait().unwrap().is_none());
        events(&log).iter().any(|e| e["status"] == "paused")
    });
    interrupt(&mut worker, CTRL_BREAK_EVENT);
    assert!(child::wait(&mut worker.0, 15).success());
    assert!(
        events(&log)
            .iter()
            .any(|e| e["status"] == "stopped" && e["reason"] == "interrupted")
    );
}
