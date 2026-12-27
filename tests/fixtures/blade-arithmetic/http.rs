//! 在隔离应用上复验 Blade 算术、渲染错误、缓存和进程退出。
#[path = "support/child.rs"]
mod child;
#[path = "support/copy_directory.rs"]
mod directory;
#[path = "support/live_http.rs"]
mod live_http;

use openrust::testing::TestApp;
use std::{fs, net::TcpListener, path::Path, process::Command, thread, time::Duration};

#[test]
fn arithmetic_in_the_live_application() {
    let app = TestApp::create(|app| app).unwrap();
    let root = app.root();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["resources", "public", "storage/app/public"] {
        let source = project.join(name);
        if source.is_dir() {
            directory::copy_directory(&source, &root.join(name));
        } else {
            fs::create_dir_all(root.join(name)).unwrap();
        }
    }
    let views = root.join("resources/views");
    fs::create_dir_all(views.join("components")).unwrap();
    fs::write(
        views.join("components/native-num.blade.html"),
        "@props(['value']){{ $value }}",
    )
    .unwrap();
    fs::write(views.join("native-part.blade.html"), "{{ $value }}").unwrap();
    let template = |text: &str| {
        thread::sleep(Duration::from_millis(40));
        fs::write(views.join("welcome.blade.html"), text).unwrap();
    };
    // Windows 会锁定运行中的程序，Artisan 启动脚本仍需替换 Cargo 的原始制品。
    let binary = root.join(format!("main{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_main"), &binary).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let command = |exe: &Path| {
        let mut cmd = Command::new(exe);
        cmd.current_dir(project)
            .env("APP_BASE_PATH", root)
            .env("APP_PORT", port.to_string())
            .env("APP_ENV", "production")
            .env("APP_DEBUG", "false")
            .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc")
            .env("SESSION_DRIVER", "array")
            .env("CACHE_STORE", "array")
            .env("LOG_DEPRECATIONS_CHANNEL", "single")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            );
        for cache in [
            "APP_CONFIG_CACHE",
            "APP_PACKAGES_CACHE",
            "APP_ROUTES_CACHE",
            "APP_EVENTS_CACHE",
            "APP_VIEW_CACHE",
        ] {
            cmd.env_remove(cache);
        }
        cmd
    };
    template("{{ 1 + 2 * 3 }}|{{ (1+2)*3 }}|{{ 2**3**2 }}|{{ 1e309 }}|{{ -0.0 }}");
    let mut server = live_http::Server::launch(&mut command(&binary));
    let render = |expected: &str| {
        let reply = server.send("GET", "/", "text/html", None);
        assert_eq!(reply.status(), 200, "{}", reply.body);
        assert_eq!(reply.body, expected);
    };
    render("7|9|512|INF|-0");
    assert!(server.send("HEAD", "/", "text/html", None).body.is_empty());
    assert_eq!(
        server.send("GET", "/up", "application/json", None).status(),
        200
    );
    template("{{ 5.5%2 }}|{{ 0**-1 }}");
    render("1|INF");
    let logs = fs::read_dir(root.join("storage/logs"))
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "log"))
        .map(|path| fs::read_to_string(path).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(logs.contains("Implicit conversion from float 5.5 to int loses precision"));
    assert!(logs.contains("Power of base 0 and negative exponent is deprecated"));
    for &(input, expected) in VALID {
        template(input);
        render(expected);
    }
    for &input in INVALID {
        template(input);
        for mime in ["application/json", "text/html"] {
            let reply = server.send("GET", "/", mime, None);
            assert_eq!(reply.status(), 500, "{input}");
            assert!(reply.header("content-type").unwrap().contains(mime));
            if mime == "application/json" {
                serde_json::from_str::<serde_json::Value>(&reply.body).unwrap();
            }
        }
    }
    template("{{ 1+2 }}");
    render("3");
    let artisan = |name: &str| {
        let log = root.join("artisan.log");
        let mut process = command(&binary)
            .args(["artisan", name])
            .stdout(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        assert!(child::wait(&mut process, 30).success());
        assert!(!fs::read_to_string(log).unwrap().trim().is_empty());
    };
    artisan("view:cache");
    render("3");
    artisan("view:clear");
    artisan("inspire");
    let mut launcher = command(&project.join(if cfg!(windows) {
        "artisan.bat"
    } else {
        "artisan"
    }))
    .arg("inspire")
    .spawn()
    .unwrap();
    assert!(child::wait(&mut launcher, 180).success());
    #[cfg(unix)]
    {
        assert!(
            Command::new("kill")
                .arg("-INT")
                .arg(server.child.id().to_string())
                .status()
                .unwrap()
                .success()
        );
        assert!(child::wait(&mut server.child, 20).success());
    }
    #[cfg(not(unix))]
    {
        server.child.kill().unwrap();
        server.child.wait().unwrap();
    }
    TcpListener::bind(server.address).expect("未释放 HTTP 端口");
}
const VALID: &[(&str, &str)] = &[
    (
        "{{ [...[INF,NAN,-0.0]][0] }}|{{ [...[INF,NAN,-0.0]][1] }}|{{ [...[INF,NAN,-0.0]][2] }}",
        "INF|NAN|-0",
    ),
    ("@include('native-part',[...['value'=>INF]])", "INF"),
    (
        "{{ [INF][0] }}|{{ [NAN][0] }}|{{ [-0.0][0] }}",
        "INF|NAN|-0",
    ),
    ("@include('native-part',['value'=>INF])", "INF"),
    ("<x-native-num :value=\"NAN\" />", "NAN"),
    ("<s>A</s>@if(true)\n<b>B</b>@endif\nC", "<s>A</s><b>B</b>C"),
    ("中@if(true)<b>B</b>@endif", "中<b>B</b>"),
    ("@i{{-- c --}}f(true)<b>A</b>@end{{-- c --}}if", "<b>A</b>"),
    ("{{ 'a{{-- c --}}b' }}|{{ 1 {{-- c --}} + 2 }}", "ab|3"),
    (
        "@verbatim{{ 1/0 }}{{-- keep --}}<x-missing />@endverbatim",
        "{{ 1/0 }}{{-- keep --}}<x-missing />",
    ),
    (
        "@ver{{-- c --}}batim<b>A</b>@endverbatim",
        "@verbatim<b>A</b>@endverbatim",
    ),
    (
        "{{ '@verbatim<b>A</b>@endverbatim' }}",
        "&lt;b&gt;A&lt;/b&gt;",
    ),
    ("{{-- incomplete", "{{-- incomplete"),
    (
        "<b>p</b>{{-- {{-- nested --}}@if(true)<i>A</i>@endif",
        "<b>p</b><i>A</i>",
    ),
    ("@IF(true)<b>B</b>@ENDIF", "<b>B</b>"),
    (
        "@@ @@unknown @if::custom(true)",
        "@@ @unknown @if::custom(true)",
    ),
    ("\0 \t\r\n<p>trimmed</p>", "<p>trimmed</p>"),
    ("\x0c<p>kept</p>", "\x0c<p>kept</p>"),
];
const INVALID: &[&str] = &[
    "a{{-- {{-- nested --}}@if(true)<b>A</b>@endif",
    "@if(true)word@endif",
    "<b>prefix</b>@if\n(true)<b>x</b>@endif",
    "{{ 1/0 }}",
    "{{ 1+$missing }}",
    "{{ \"tail\"+1 }}",
    "@js([INF])",
    "{{ Js::from([NAN]) }}",
    "{{ [...null] }}",
    "@php $x = 1; @endphp",
    "@use('App\\Model')",
];
