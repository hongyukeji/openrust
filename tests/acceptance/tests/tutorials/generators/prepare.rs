//! 在框架测试依赖下执行文档命令、发布模板并保存生成证据。
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn format_stub(path: &Path, text: String, class: &str) {
    let mut fmt = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    fmt.stdin
        .take()
        .unwrap()
        .write_all(text.replace("{{class}}", class).as_bytes())
        .unwrap();
    let output = fmt.wait_with_output().unwrap();
    assert!(output.status.success());
    fs::write(
        path,
        String::from_utf8(output.stdout)
            .unwrap()
            .replace(class, "{{class}}"),
    )
    .unwrap();
}

fn hash_files(path: &Path) -> BTreeMap<String, String> {
    fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let f = entry.unwrap().path();
            let digest =
                aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &fs::read(&f).unwrap());
            (
                f.file_name().unwrap().to_str().unwrap().to_owned(),
                hex::encode(digest.as_ref()),
            )
        })
        .collect()
}

fn prepare(kind: &str, anchor: &str, collisions: &[(&str, &str)]) {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = package.parent().unwrap().parent().unwrap();
    let fixture = package.join(format!("tests/fixtures/{kind}_generated"));
    let staging = tempfile::tempdir().unwrap();
    let app = staging.path();
    let mut commands = Vec::new();
    let mut artisan = |base: &Path, locale: Option<&str>, args: &[&str]| {
        let launcher = if cfg!(windows) {
            "artisan.bat"
        } else {
            "artisan"
        };
        let output = Command::new(source.join(launcher))
            .current_dir(source)
            .env("APP_BASE_PATH", base)
            .args(args)
            .output()
            .unwrap();
        let record = json!({"locale":locale,"args":args,"status":output.status.code(),
            "stdout":String::from_utf8(output.stdout).unwrap(),"stderr":String::from_utf8(output.stderr).unwrap()});
        assert!(output.status.success(), "{record}");
        commands.push(record);
    };
    let request = kind == "request";
    let action = format!("make:{kind}");
    let mut generated = Vec::new();
    for locale in ["en", "zh-Hans", "zh-Hant"] {
        let local = app.join(locale);
        fs::create_dir(&local).unwrap();
        let text =
            fs::read_to_string(source.join(format!("docs/{locale}/the-basics/validation.md")))
                .unwrap()
                .replace("\r\n", "\n");
        let lines = text
            .split_once(&format!("{{#{anchor}}}"))
            .unwrap()
            .1
            .split_once("```sh\n")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0
            .trim()
            .lines()
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), 2);
        for line in lines {
            let words = shlex::split(line).unwrap();
            let args = words.iter().map(String::as_str).collect::<Vec<_>>();
            assert_eq!(args[..2], ["./artisan", action.as_str()]);
            artisan(&local, Some(locale), &args[1..]);
        }
        let files = if request {
            assert!(
                local
                    .join("app/http/requests/admin/store_article_request.rs")
                    .is_file()
            );
            vec![("denied", "app/http/requests/store_article_request.rs")]
        } else {
            vec![
                ("plain", "app/rules/uppercase.rs"),
                ("implicit", "app/rules/required_title.rs"),
            ]
        };
        generated.push(
            files
                .into_iter()
                .map(|(name, path)| (name, fs::read(local.join(path)).unwrap()))
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(generated[0], generated[1]);
    assert_eq!(generated[0], generated[2]);
    for (name, bytes) in &generated[0] {
        fs::write(fixture.join(format!("{name}.rs")), bytes).unwrap();
    }
    let directory = app.join(if request {
        "app/http/requests"
    } else {
        "app/rules"
    });
    for &(name, module) in collisions {
        let mut args = vec![action.as_str(), name];
        if !request {
            args.push("--implicit");
        }
        artisan(app, None, &args);
        let key = if request {
            name.to_lowercase()
        } else {
            module.to_owned()
        };
        fs::copy(
            directory.join(format!("{module}.rs")),
            fixture.join(format!("collision_{key}.rs")),
        )
        .unwrap();
    }
    artisan(app, None, &["stub:publish"]);
    if request {
        let path = app.join("stubs/request.rs.stub");
        let mut text = fs::read_to_string(&path).unwrap();
        let start = text.find("        ::std::boxed::Box::pin(async {").unwrap();
        let end = "\n        })";
        let until = start + text[start..].find(end).unwrap() + end.len();
        text.replace_range(
            start..until,
            "        ::std::boxed::Box::pin(async { ::std::result::Result::Ok(()) })",
        );
        let text = text.replace(
            "::std::result::Result::Ok(validation::RuleSet::new())",
            r#"validation::RuleSet::parse([("title", "required|string|min:3")])"#,
        );
        format_stub(&path, text, "GeneratedRequest");
        artisan(app, None, &[&action, "ApprovedRequest"]);
        fs::copy(
            directory.join("approved_request.rs"),
            fixture.join("approved.rs"),
        )
        .unwrap();
    } else {
        for name in ["rule.rs.stub", "rule.implicit.rs.stub"] {
            let path = app.join("stubs").join(name);
            let text=fs::read_to_string(&path).unwrap().replace("_attribute:", "attribute:").replace("_value:", "value:").replace("Box::pin(async {","Box::pin(async move {").replace("::std::result::Result::Ok(::std::vec::Vec::new())",r#"::std::result::Result::Ok(if value.is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())) { vec![validation::RuleFailure::new(format!("The {attribute} is required."))] } else { ::std::vec::Vec::new() })"#);
            format_stub(&path, text, "GeneratedRule");
        }
        artisan(app, None, &[&action, "Checked"]);
        artisan(app, None, &[&action, "ImplicitChecked", "--implicit"]);
        for name in ["checked.rs", "implicit_checked.rs"] {
            fs::copy(directory.join(name), fixture.join(name)).unwrap();
        }
    }
    let files = hash_files(&fixture);
    let evidence = source.canonicalize().unwrap().join("target").join("tmp");
    fs::create_dir_all(&evidence).unwrap();
    assert_eq!(evidence.canonicalize().unwrap(), evidence);
    let log = evidence.join(format!(
        "{kind}-generator-commands-{}.json",
        std::process::id()
    ));
    fs::File::create_new(&log)
        .unwrap()
        .write_all(
            &serde_json::to_vec_pretty(&json!({"commands":commands,"sha256":files})).unwrap(),
        )
        .unwrap();
    println!("{}", log.display());
    let status = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .args(files.keys().map(|name| fixture.join(name)))
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(hash_files(&fixture), files);
}

#[test]
fn prepare_form_request_and_validation_rules() {
    prepare(
        "request",
        "creating-form-requests",
        &[
            ("Request", "request"),
            ("FormRequest", "form_request"),
            ("Box", "box"),
            ("Option", "option"),
            ("Vec", "vec"),
            ("Result", "result"),
        ],
    );
    prepare(
        "rule",
        "creating-custom-rules",
        &[
            ("RuleContext", "rule_context"),
            ("Value", "value"),
            ("Box", "box"),
            ("Option", "option"),
            ("Vec", "vec"),
            ("Result", "result"),
        ],
    );
}
