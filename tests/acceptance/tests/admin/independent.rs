//! 纯 API 宿主只提供静态页面和真实接口，浏览器不需要内置后台资产。
use super::*;

#[test]
fn browser() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let features = ["blog", "forum"];
    let case = "independent::browser";
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(case) {
        let bin = target_dir()
            .join("debug")
            .join(format!("main{}", env::consts::EXE_SUFFIX));
        let driver = match (
            env::var("REQUIRE_MYSQL").as_deref(),
            env::var("REQUIRE_POSTGRES").as_deref(),
        ) {
            (Ok("1"), Err(_)) => "mysql",
            (Err(_), Ok("1")) => "pgsql",
            _ => panic!("需要单一隔离数据库"),
        };
        open(driver, &bin, &features);
        return;
    }
    let bin = build(&source(), &features);
    open("sqlite", &bin, &features);
    for engine in ["mysql", "postgres"] {
        db::isolated(case, engine, || unreachable!());
    }
}

fn open(driver: &'static str, bin: &Path, features: &[&str]) {
    let tmp = Scratch::new("independent-browser");
    let mut host = Host::new(tmp.path().join("site"), driver);
    host.check(bin, features, &json!({}));
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1");
    let moderator = host.launch(bin);
    let mut admin = session::Session::login(&moderator, "admin");
    let rights = json!({
        "name":"Writers",
        "abilities":[
            "admin.access", "blog.article.view_any", "blog.article.view", "blog.article.create",
            "forum.topic.view_any", "forum.topic.view", "forum.topic.create"
        ]
    });
    let role = admin.call("POST", "roles", rights, 201)["id"]
        .as_i64()
        .unwrap();
    admin.call("PUT", &format!("roles/{role}/users/2"), Value::Null, 204);
    let spec = host.artisan(bin, &["admin:openapi"]);
    let client =
        PathBuf::from(env::var_os("ADMIN_CLIENT_DIR").expect("请安装隔离 TypeScript 客户端工具"));
    let public = host.root.join("public");
    fs::create_dir_all(&public).unwrap();
    typescript::with_schema(&client, spec.as_bytes(), |dir, tools| {
        let src = source().join("tests/fixtures/admin");
        fs::copy(src.join("standalone.html"), public.join("editor.html")).unwrap();
        fs::copy(src.join("standalone.mts"), dir.join("editor.mts")).unwrap();
        fs::copy(
            tools.join("openapi-fetch/dist/index.mjs"),
            public.join("fetch.js"),
        )
        .unwrap();
        assert!(
            run(
                Command::new("node")
                    .current_dir(dir)
                    .arg(tools.join("typescript/bin/tsc"))
                    .args([
                        "--strict",
                        "--noEmitOnError",
                        "--module",
                        "nodenext",
                        "--target",
                        "es2022",
                        "editor.mts"
                    ]),
                90
            )
            .success()
        );
        fs::copy(dir.join("editor.mjs"), public.join("editor.js")).unwrap();
    });
    let api = host.launch(bin);
    let gate = fixture::Fixture::new();
    let mut cmd = Command::new("node");
    cmd.current_dir(source())
        .arg("tests/admin/independent.mjs")
        .arg(api.address.port().to_string())
        .arg(gate.url());
    gate.respond(
        1,
        |_, req| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.uri, "/revoke");
            let mut owner = session::Session::login(&moderator, "admin");
            let mut writer = session::Session::login(&moderator, "writer");
            for (resource, title, original) in [
                ("blog-articles", "Release notes", "blog"),
                ("forum-topics", "Discussion", "forum"),
            ] {
                let mine = writer.call("GET", resource, Value::Null, 200);
                assert_eq!(mine.as_array().unwrap().len(), 1);
                assert_eq!(mine[0]["title"], title);
                let other = owner.call("GET", resource, Value::Null, 200);
                assert_eq!(other.as_array().unwrap().len(), 1);
                assert_eq!(other[0]["title"], original);
                let path = format!("{resource}/{}", mine[0]["id"]);
                owner.call("GET", &path, Value::Null, 404);
            }
            owner.call("DELETE", &format!("roles/{role}/users/2"), Value::Null, 204);
            fixture::Reply::json(json!({}))
        },
        || assert!(run(&mut cmd, 150).success()),
    );
    assert_eq!(
        host.db
            .column("SELECT title FROM blog_articles WHERE author_id=2"),
        ["Release notes"]
    );
    assert_eq!(
        host.db
            .column("SELECT title FROM forum_topics WHERE author_id=2"),
        ["Discussion"]
    );
    println!("{driver} 独立浏览器、两模块写入和跨进程撤权通过");
}
