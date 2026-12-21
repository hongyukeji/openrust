use super::*;

// 以安装器实际改写的默认特性构建。固定 --features 会掩盖停用失败。
fn rebuild(root: &Path) -> PathBuf {
    assert!(
        run(
            acceptance::cargo()
                .current_dir(root)
                .args(["build", "--locked", "--bin", "main"]),
            600
        )
        .success()
    );
    acceptance::target_dir()
        .join("debug")
        .join(format!("main{}", std::env::consts::EXE_SUFFIX))
}

fn change(host: &Host, root: &Path, command: &str) {
    let mut cli = site::command(&host.binary, root);
    cli.env("APP_URL", &host.base)
        .env("DB_CONNECTION", "sqlite")
        .env("DB_DATABASE", &host.db)
        .args(["artisan", command, "--no-interaction"]);
    if command.starts_with("uninstall:") {
        cli.arg("--offline");
    }
    if let Some(required) = command
        .strip_prefix("uninstall:")
        .filter(|name| *name != "admin")
    {
        let result = cli.output().unwrap();
        assert!(!result.status.success());
        let diagnostic = String::from_utf8_lossy(&result.stderr).to_string()
            + &String::from_utf8_lossy(&result.stdout);
        assert!(
            diagnostic.contains(&format!("admin → admin-api → {required}")),
            "未返回反向依赖 {diagnostic}"
        );
    } else {
        assert!(run(&mut cli, 900).success(), "{command}");
    }
}

fn credentials() -> Value {
    json!({"email":"admin@example.test","password":"admin-session-fixture"})
}

fn local(host: &Host) {
    let server = Server::start(host);
    let c = Client::new(host);
    let session = c.get("session");
    assert!(session["login"].is_null());
    assert!(session["host_methods"].is_null());
    assert!(array(&session["login_methods"]).contains(&json!("password")));
    c.call(
        "POST",
        "login",
        200,
        credentials(),
        text(&session["csrf_token"]),
    );
    assert_eq!(c.get("me")["id"], 1);
    server.shutdown();
}

fn hosted(host: &Host, keys: bool) {
    let server = Server::start(host);
    let c = Client::new(host);
    let session = c.get("session");
    assert_eq!(session["login"], "/login");
    assert!(array(&session["login_methods"]).is_empty());
    assert_eq!(session["host_methods"]["passkey"].is_object(), keys);
    let token = text(&session["csrf_token"]);
    c.call("POST", "login", 404, credentials(), token);
    c.call("POST", "/login", 200, credentials(), token);
    let active = c.get("session");
    assert_eq!(active["allowed"], true);
    assert_eq!(active["host_methods"]["register"].is_object(), keys);
    assert!(active["host_methods"]["two_factor"].is_object());
    // 仅安装 Fortify 不会发布完整用户套件的令牌管理页面。
    assert!(active["host_methods"].get("api_tokens").is_none());
    if !keys {
        c.call(
            "POST",
            "/passkeys/login",
            404,
            json!({}),
            text(&active["csrf_token"]),
        );
    }
    host.sql("INSERT INTO admin_suspensions(user_id) VALUES (1)");
    c.deny("me", 403);
    let revoked = c.get("session");
    assert_eq!(revoked["allowed"], false);
    assert_eq!(revoked["host_methods"], json!({}));
    host.sql("DELETE FROM admin_suspensions WHERE user_id=1");
    server.shutdown();
}

#[test]
fn fortify_round_trip() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Scratch::new("admin-fortify-cycle");
    let root = tmp.application(&source());
    let manifest = root.join("Cargo.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    assert_eq!(original.matches("[features]\n").count(), 1);
    fs::write(
        &manifest,
        original.replace("[features]\n", "[features]\ndefault = [\"admin\"]\n"),
    )
    .unwrap();
    let mut host = Host::new(
        &tmp,
        &rebuild(&root),
        Mode {
            fortify: true,
            ..Mode::default()
        },
    );
    host.install();
    // 只编入包还没有发布应用 Provider，后台仍由原登录方式接管。
    assert!(!root.join("config/fortify.rs").exists());
    local(&host);
    change(&host, &root, "fortify:install");
    variants::configure_fortify(&root);
    let config = root.join("config/fortify.rs");
    let all = fs::read_to_string(&config).unwrap();
    let no_keys = all.replace(",\"passkeys\"]", "]");
    assert_ne!(no_keys, all);
    fs::write(&config, no_keys).unwrap();
    host.binary = rebuild(&root);
    host.cli(&["migrate", "--force"]);
    hosted(&host, false);

    fs::write(&config, &all).unwrap();
    host.binary = rebuild(&root);
    host.cli(&["migrate", "--force"]);
    hosted(&host, true);
    let server = Server::start(&host);
    let mut client = Client::new(&host);
    browser::launch(
        &mut client,
        &json!({"base":host.base,"credentials":credentials(),"manage":false}),
        "tests/admin/passkey.mjs",
    );
    server.shutdown();
    let saved = |h: &Host| {
        h.rows("SELECT id,credential_id,credential FROM passkeys WHERE user_id=1 ORDER BY id")
    };
    let original = saved(&host);
    assert_eq!(array(&original).len(), 1);
    let user = fs::read(root.join("app/models/user.rs")).unwrap();

    // 后台预设依赖认证组件，不允许绕过反向依赖检查单独卸载。
    let enabled = fs::read(&manifest).unwrap();
    for required in ["fortify", "sanctum", "passport", "socialite", "oidc"] {
        change(&host, &root, &format!("uninstall:{required}"));
        assert_eq!(fs::read(&manifest).unwrap(), enabled);
    }
    change(&host, &root, "uninstall:admin");
    host.binary = rebuild(&root);
    let server = Server::start(&host);
    let c = Client::new(&host);
    c.get("/up");
    c.deny("session", 404);
    c.deny("/admin", 404);
    c.deny("/user/passkeys/options", 404);
    server.shutdown();
    assert_eq!(fs::read_to_string(&config).unwrap(), all);
    assert!(saved(&host) == original);
    change(&host, &root, "install:admin");
    host.binary = rebuild(&root);
    host.cli(&["migrate", "--force"]);
    assert_eq!(fs::read_to_string(&config).unwrap(), all);
    assert!(fs::read(root.join("app/models/user.rs")).unwrap() == user);
    assert!(saved(&host) == original);
    hosted(&host, true);
}
