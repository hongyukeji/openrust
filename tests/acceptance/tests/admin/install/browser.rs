//! 浏览器和断言进程使用子进程管道通信，不在网络上暴露夹具命令。
use super::*;
use std::{
    io::{BufRead, BufReader, Cursor, Read},
    process::{Child, Stdio},
};
struct Driver(Child);
impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn request(client: &mut Client, args: &[Value]) -> Value {
    let [agent, url, status, body, token, method] = args else {
        panic!("请求格式有误")
    };
    let method = method
        .as_str()
        .unwrap_or(if body.is_null() { "GET" } else { "POST" });
    let status = status.as_u64().unwrap().try_into().unwrap();
    let previous = std::mem::replace(&mut client.agent, agent.as_str().unwrap().to_owned());
    let out = client.call(
        method,
        url.as_str().unwrap(),
        status,
        body.clone(),
        token.as_str().unwrap(),
    );
    client.agent = previous;
    out
}
fn handle(client: &mut Client, start: &Value, msg: &[Value]) -> Value {
    let host = client.host;
    let args = &msg[1..];
    match msg[0].as_str().unwrap() {
        "start" => start.clone(),
        "request" => request(client, args),
        "artisan" => {
            host.cli(&args.iter().map(|v| v.as_str().unwrap()).collect::<Vec<_>>());
            Null
        }
        "otp" => json!(otp::totp(text(&args[0]), now() / 30)),
        "letter" => {
            let msg = host.mail.message(2, 0);
            json!({"subject":msg["Subject"],"body":msg["Text"]})
        }
        "sharedStrings" => {
            let data = B64.decode(args[0].as_str().unwrap()).unwrap();
            let mut book = zip::ZipArchive::new(Cursor::new(data)).unwrap();
            let mut strings = String::new();
            book.by_name("xl/sharedStrings.xml")
                .unwrap()
                .read_to_string(&mut strings)
                .unwrap();
            json!(strings)
        }
        "change" => json!(host.change(args[0].as_str().unwrap(), &args[1])),
        "query" => host.query(args[0].as_str().unwrap(), &args[1]),
        _ => panic!("未知浏览器夹具命令"),
    }
}
pub(super) fn check(client: &mut Client, mut start: Value) {
    let host = client.host;
    host.change("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data,created_at) VALUES (?, 'fixture', 'openrust.admin', 1, ?, CURRENT_TIMESTAMP)",&json!([["00000000-0000-4000-8000-000000000002",json!({"title":"First inbox message","body":"Inbox fixture"}).to_string()]]));
    let out = host.root.join("layout");
    fs::create_dir(&out).unwrap();
    start["out"] = json!(out);
    start["base"] = json!(&host.base);
    start["api"] = json!(API);
    start["csrf"] = json!(&client.token);
    start["env"] = json!({"QUEUE_CONNECTION":host.queue()});
    start["args"] = json!({"fortify":host.mode.fortify,"databaseSessions":host.mode.sessions,"databaseQueue":host.mode.queue,"module":host.mode.modules,"protectedSummary":host.mode.protected});
    launch(client, &start, "tests/admin/install.mjs");
}
pub(super) fn launch(client: &mut Client, start: &Value, script: &str) {
    let mut driver = Driver(
        Command::new("node")
            .current_dir(source())
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut stdin = driver.0.stdin.take().unwrap();
    let stdout = BufReader::new(driver.0.stdout.take().unwrap());
    let mut started = false;
    for line in stdout.lines() {
        let row: Vec<Value> = serde_json::from_str(&line.unwrap()).expect("浏览器应逐行返回 JSON");
        if row[0] == "start" {
            assert!(!started);
            started = true;
        }
        assert!(started);
        let reply = handle(client, start, &row);
        writeln!(stdin, "{reply}").unwrap();
    }
    assert!(driver.0.wait().unwrap().success() && started);
}
