//! 通过应用二进制和真实伪终端验证取消、脚手架及语言选择。
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/copy_directory.rs"]
mod directory;
#[path = "../../support/locales.rs"]
mod locales;
#[path = "../../support/pty.rs"]
mod pty;

use super::Fixture;
use pty::{Driver, Terminal, drain};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

fn fixture(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("artisan-{name}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    Fixture(root)
}
fn project() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn artisan(root: &Path, locale: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_main"));
    cmd.current_dir(root)
        .arg("artisan")
        .args(args)
        .env("APP_BASE_PATH", root)
        .env("APP_LOCALE", locale)
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    cmd
}

/// 响应函数只接收尚未消费的输出，防止把上一次的提示当作新的输入请求。
fn dialogue(
    mut cmd: Command,
    expected: i32,
    seconds: u64,
    mut respond: impl FnMut(&[u8]) -> Option<(usize, String)>,
) -> String {
    let mut tty = Terminal::new(80);
    let mut process = Driver(
        cmd.stdin(tty.slave.try_clone().unwrap())
            .stdout(tty.slave.try_clone().unwrap())
            .stderr(tty.slave.try_clone().unwrap())
            .spawn()
            .unwrap(),
    );
    let mut offset = 0;
    let mut data = Vec::new();
    let code = process.finish(seconds, |_| {
        drain(&mut tty.master, &mut data);
        if let Some((used, answer)) = respond(&data[offset..]) {
            offset += used;
            tty.master.write_all(answer.as_bytes()).unwrap();
        }
    });
    // 在比较属性前检查从端是否还有未消费的回答，BSD 同时会结算 PENDIN。
    assert_eq!(rustix::io::ioctl_fionread(&tty.slave).unwrap(), 0);
    tty.restored();
    let output = String::from_utf8(data).unwrap();
    assert_eq!(code, expected, "{cmd:?}\n{output}");
    output
}

fn session(cmd: &mut Command) {
    // SAFETY: 子进程在 exec 前仅调用 setsid，不分配或持锁。
    unsafe {
        cmd.pre_exec(|| {
            rustix::process::setsid()?;
            Ok(())
        });
    }
}

fn snapshot(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, current: &Path, out: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for item in fs::read_dir(current).unwrap() {
            let item = item.unwrap();
            let path = item.path();
            let kind = item.file_type().unwrap();
            if kind.is_dir() {
                visit(root, &path, out);
            } else {
                assert!(kind.is_file(), "意外路径 {path:?}");
                out.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut files = std::collections::BTreeMap::new();
    visit(root, root, &mut files);
    files
}

#[test]
fn cancelling_install_leaves_the_application_untouched() {
    let dir = fixture("cancel");
    let app = &dir.0;
    for file in [
        "Cargo.toml",
        ".env.example",
        "routes/mod.rs",
        "bootstrap/app.rs",
        "config/mod.rs",
    ] {
        let target = app.join(file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(project().join(file), target).unwrap();
    }
    fs::write(
        app.join(".env"),
        "APP_NAME=before\nDB_CONNECTION=sqlite\nAPP_ENV=local\n",
    )
    .unwrap();
    let before = snapshot(app);
    let mut cmd = artisan(app, "en", &["install:init"]);
    session(&mut cmd);
    let mut changes = [false; 3];
    let text = dialogue(cmd, 1, 30, |bytes| {
        let pending = String::from_utf8_lossy(bytes);
        if ![": ", "[Y/n] ", "[y/N] "]
            .iter()
            .any(|tail| pending.ends_with(tail))
        {
            return None;
        }
        let answer = if pending.contains("EXTENSIONS [") {
            changes[0] = true;
            "grpc"
        } else if pending.contains("APP_NAME [") {
            changes[1] = true;
            "changed"
        } else if pending.contains("Apply this configuration") {
            changes[2] = true;
            "n"
        } else {
            ""
        };
        Some((bytes.len(), format!("{answer}\n")))
    });
    assert!(changes.into_iter().all(|sent| sent));
    assert!(text.contains("routes/grpc.rs") && text.contains("Initialization cancelled"));
    let mut after = snapshot(app);
    if let Some(log) = after.remove(Path::new("storage/logs/app.log")) {
        assert!(
            log.is_empty()
                || String::from_utf8(log)
                    .unwrap()
                    .contains("Initialization cancelled")
        );
    }
    assert_eq!(before, after, "取消安装后文件发生变化");
}

fn ask(root: &Path, locale: &str, args: &[&str], steps: &[(&str, &str)], expected: i32) -> String {
    let mut steps = steps.iter().peekable();
    let output = dialogue(artisan(root, locale, args), expected, 8, |bytes| {
        let (marker, answer) = steps.peek()?;
        let used = bytes
            .windows(marker.len())
            .position(|chunk| chunk == marker.as_bytes())?
            + marker.len();
        let answer = answer.to_string();
        steps.next();
        Some((used, answer))
    });
    assert!(steps.next().is_none(), "未按顺序收到提示 {args:?} {output}");
    output
}

#[test]
fn message_generator_terminal() {
    let dir = fixture("messages");
    let root = &dir.0;
    if project().join("lang").is_dir() {
        directory::copy_directory(&project().join("lang"), &root.join("lang"));
    }
    let mail = "What is the name of the mailable?";
    let notification = "What is the name of the notification?";
    let choose = "Choose [1]";
    let confirm = "Would you like to create a markdown view? [Y/n]";
    let view = |name: &str| {
        root.join("resources/views/mail")
            .join(format!("{name}.blade.html"))
    };
    let generate = |args: &[&str], steps: &[(&str, &str)]| ask(root, "en", args, steps, 0);
    generate(
        &["make:mail"],
        &[(mail, "\n"), (mail, "Orders/Ready\n"), (choose, "\n")],
    );
    assert!(
        fs::read_to_string(view("orders/ready"))
            .unwrap()
            .contains("<x-mail::message>")
    );
    generate(
        &["make:mail"],
        &[
            (mail, "Billing/InvoiceReady\n"),
            (choose, "8\n"),
            (choose, "2\n"),
        ],
    );
    assert!(
        fs::read_to_string(view("billing/invoice-ready"))
            .unwrap()
            .contains("<p>")
    );
    generate(
        &["make:mail", "--"],
        &[(mail, "PlainMessage\n"), (choose, "3\n")],
    );
    assert!(root.join("app/mail/plain_message.rs").is_file() && !view("plain-message").exists());
    let out = generate(&["make:mail", "--view"], &[(mail, "ManualView\n")]);
    assert!(!out.contains(choose) && view("manual-view").is_file());
    let out = generate(&["make:mail", "NamedMessage"], &[]);
    assert!(!out.contains(mail) && !out.contains(choose));
    generate(
        &["make:notification"],
        &[
            (notification, "Billing/Completed\n"),
            (confirm, "\n"),
            ("[mail.billing.completed]", "\n"),
        ],
    );
    assert!(view("billing/completed").is_file());
    generate(
        &["make:notification"],
        &[
            (notification, "CustomNotice\n"),
            (confirm, "yes\n"),
            ("[mail.custom-notice]", "mail.custom.test\n"),
        ],
    );
    assert!(view("custom/test").is_file());
    generate(
        &["make:notification"],
        &[(notification, "PlainNotice\n"), (confirm, "no\n")],
    );
    assert!(!view("plain-notice").exists());
    let out = generate(
        &["make:notification", "--markdown=mail.ordered"],
        &[(notification, "AlreadyConfigured\n")],
    );
    assert!(!out.contains(confirm) && view("ordered").is_file());
    for (command, prompt) in [("make:mail", mail), ("make:notification", notification)] {
        for args in [
            ["-n", command],
            [command, "--no-interaction"],
            ["-qn", command],
            [command, "--unknown"],
        ] {
            // 缺少必填参数与未知选项都是解析错误。仅用户取消时退出 1。
            let out = ask(root, "en", &args, &[], 2);
            assert!(!out.contains(prompt) && !out.contains(choose), "{out}");
        }
        assert!(generate(&[command, "--help"], &[]).contains("<name>"));
    }
    let out = ask(
        root,
        "en",
        &["make:mail"],
        &[(mail, "Cancelled\n"), (choose, "\x04")],
        1,
    );
    assert!(out.contains("Command cancelled.") && !root.join("app/mail/cancelled.rs").exists());
    ask(
        root,
        "zh-Hans",
        &["make:mail", "--test"],
        &[("邮件类叫什么？", "SimplifiedMail\n")],
        0,
    );
    ask(
        root,
        "zh-Hant",
        &["make:notification", "--test"],
        &[("通知類別叫什麼？", "TraditionalNotice\n")],
        0,
    );
    for (locale, heading, option) in [
        ("en", "Usage:", "Print help"),
        ("zh-Hans", "用法：", "显示帮助"),
        ("zh-Hant", "用法：", "顯示說明"),
    ] {
        let out = ask(root, locale, &["help", "list"], &[], 0);
        assert!(out.contains(heading) && out.contains(option), "{out}");
    }
    // 法语有内置词条，应用只覆盖其中几项。另用未内置的语言验证缺词回退到英语。
    let overrides = serde_json::json!({
        "usage":"Utilisation:",
        "commands":{"list":{"description":"Liste des commandes","arguments":{"help":"Aide locale"}}}
    });
    for (locale, options) in [("fr", "Possibilités\u{a0}:"), ("eo", "Options:")] {
        let path = root.join("lang").join(locale).join("console.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, overrides.to_string()).unwrap();
        let mut cmd = artisan(root, locale, &["help", "list"]);
        cmd.env("APP_FALLBACK_LOCALE", "en");
        let out = dialogue(cmd, 0, 8, |_| None);
        for expected in [
            "Utilisation:",
            "Liste des commandes",
            "Aide locale",
            options,
        ] {
            assert!(out.contains(expected), "{locale} {out}");
        }
    }
}

fn production(root: &Path, locale: &str, args: &[&str]) -> Command {
    let mut cmd = artisan(root, locale, args);
    cmd.env("APP_ENV", "production")
        .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc")
        .env("SESSION_DRIVER", "array")
        .env("CACHE_STORE", "array")
        .env(
            "APP_KEY",
            "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        );
    cmd
}
fn console(root: &Path, locale: &str, args: &[&str], expected: i32) -> String {
    let path = root.join("cli-output.log");
    let file = fs::File::create(&path).unwrap();
    let mut child = production(root, locale, &["--no-ansi"])
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .spawn()
        .unwrap();
    let status = child::wait(&mut child, 40);
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(status.code(), Some(expected), "{locale} {args:?} {text}");
    text
}
fn translations() -> PathBuf {
    project().join("vendor/openrust-framework/src/localization/lang")
}

#[test]
fn eighteen_locales_cover_help_errors_and_generator_prompts() {
    let dir = fixture("locales");
    let root = &dir.0;
    for name in ["lang", "resources", "public"] {
        let from = project().join(name);
        if name != "lang" || from.exists() {
            directory::copy_directory(&from, &root.join(name));
        }
    }
    assert_eq!(locales::LOCALES.len(), 18);
    for (index, &locale) in locales::LOCALES.iter().enumerate() {
        let catalog: Value = serde_json::from_slice(
            &fs::read(translations().join(locale).join("console.json")).unwrap(),
        )
        .unwrap();
        let help = console(root, locale, &["inspire", "--help"], 0);
        assert!(
            help.contains(
                catalog["commands"]["inspire"]["description"]
                    .as_str()
                    .unwrap()
            ),
            "{locale} {help}"
        );
        let missing = console(root, locale, &["missing-locale-command"], 1);
        assert!(
            missing.contains(
                &catalog["command_missing"]
                    .as_str()
                    .unwrap()
                    .replace(":name", "missing-locale-command")
            ),
            "{locale} {missing}"
        );
        for (name, group, kind, key, answer) in [
            ("make:mail", "mail", "Mail", "view", "3"),
            (
                "make:notification",
                "notification",
                "Notification",
                "markdown",
                "n",
            ),
        ] {
            let mut cmd = production(root, locale, &[name]);
            session(&mut cmd);
            let prompts = &catalog["make"][group];
            let mut answers = [
                ("name", format!("Locale{kind}{index}\n")),
                (key, format!("{answer}\n")),
            ]
            .into_iter()
            .peekable();
            let out = dialogue(cmd, 0, 30, |bytes| {
                let (field, answer) = answers.peek()?;
                let prompt = prompts[*field].as_str().unwrap().replace('\n', "\r\n");
                let marker = prompt.as_bytes();
                let used = bytes
                    .windows(marker.len())
                    .position(|part| part == marker)?
                    + marker.len();
                let answer = answer.clone();
                answers.next();
                Some((used, answer))
            });
            assert!(answers.next().is_none(), "{locale} {name} {out}");
        }
    }
}

#[test]
fn language_publish_respects_overrides_existing_and_license() {
    let dir = fixture("publish");
    let bundled = translations();
    for location in ["lang", "resources/lang"] {
        let root = dir.0.join(location.replace('/', "-"));
        let target = root.join(location);
        let custom = target.join("ja/validation.json");
        let other = target.join("custom-extra.json");
        fs::create_dir_all(custom.parent().unwrap()).unwrap();
        let keep = "{\"custom\":\"preserve\"}\n";
        fs::write(&custom, keep).unwrap();
        fs::write(&other, "{\"keep\":true}\n").unwrap();
        console(&root, "en", &["lang:publish"], 0);
        assert_eq!(fs::read_to_string(&custom).unwrap(), keep);
        let compare = |relative: &str| {
            assert_eq!(
                fs::read(target.join(relative)).unwrap(),
                fs::read(bundled.join(relative)).unwrap(),
                "{location} {relative}"
            )
        };
        for locale in locales::LOCALES {
            for group in [
                "auth",
                "passwords",
                "pagination",
                "validation",
                "welcome",
                "languages",
                "console",
                "schema",
            ] {
                let file = format!("{locale}/{group}.json");
                assert!(target.join(&file).is_file(), "{file}");
                if target.join(&file) != custom {
                    compare(&file);
                }
            }
            compare(&format!("{locale}.json"));
        }
        console(&root, "en", &["lang:publish", "--force"], 0);
        compare("ja/validation.json");
        let deleted = target.join("de/auth.json");
        fs::remove_file(&deleted).unwrap();
        fs::write(&custom, "{\"custom\":\"replace\"}\n").unwrap();
        console(&root, "en", &["lang:publish", "--existing", "--force"], 0);
        assert!(!deleted.exists());
        compare("ja/validation.json");
        assert_eq!(fs::read_to_string(other).unwrap(), "{\"keep\":true}\n");
        assert_eq!(
            fs::read(target.join("NOTICE")).unwrap(),
            fs::read(bundled.parent().unwrap().join("stubs/NOTICE")).unwrap()
        );
    }
}
