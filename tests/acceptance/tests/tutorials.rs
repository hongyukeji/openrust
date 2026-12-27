//! 直接提取三语 Markdown 中的示例，在真实消费者的依赖和特性下编译并运行。
use acceptance::{source, verify};
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

const LANGUAGES: [(&str, &str); 3] = [("en", "en"), ("zh-Hans", "zh_hans"), ("zh-Hant", "zh_hant")];

fn chapter(source: &Path, locale: &str, chapter: &str) -> String {
    let path = source
        .join("docs")
        .join(locale)
        .join(format!("{chapter}.md"));
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

fn after<'a>(text: &'a str, anchor: &str) -> &'a str {
    text.split_once(&format!("{{#{anchor}}}"))
        .unwrap_or_else(|| panic!("缺少锚点 {anchor}"))
        .1
}

fn blocks<'a>(text: &'a str, language: &str) -> Vec<&'a str> {
    text.split(&format!("```{language}\n"))
        .skip(1)
        .map(|part| part.split_once("\n```").expect("代码块未闭合").0)
        .collect()
}

fn example<'a>(text: &'a str, anchor: &str) -> &'a str {
    blocks(after(text, anchor), "rust")[0]
}

#[test]
fn validation_and_exceptions() {
    let source = source();
    let mut password = String::new();
    let mut validation = String::new();
    for (locale, module) in LANGUAGES {
        let text = chapter(&source, locale, "the-basics/validation");
        writeln!(
            password,
            "mod {module} {{\n{}\n{}\n}}",
            example(&text, "password-policies"),
            include_str!("tutorials/password.rs")
        )
        .unwrap();
        writeln!(
            validation,
            "mod {module} {{\n{}\nmod conditions {{\n{}\n}}\nmod named_redirect {{\n{}\n}}\n{}\n}}",
            example(&text, "direct-validator-entries"),
            example(&text, "conditional-multiple-fields"),
            example(&text, "form-request-redirect-targets"),
            include_str!("tutorials/validation.rs")
        )
        .unwrap();
    }
    let mut consumers = vec![("password", password), ("validation_entries", validation)];
    for (name, anchor, test) in [
        (
            "error",
            "the-report-helper",
            include_str!("tutorials/report.rs"),
        ),
        (
            "exception_behavior",
            "exception-type-behavior",
            include_str!("tutorials/exception_behavior.rs"),
        ),
        (
            "async_exception",
            "async-exception-rendering",
            include_str!("tutorials/async_exception.rs"),
        ),
        (
            "exception_response",
            "respond-with-session",
            include_str!("tutorials/exception_response.rs"),
        ),
    ] {
        let mut code = String::new();
        for (locale, module) in LANGUAGES {
            let text = chapter(&source, locale, "the-basics/errors");
            writeln!(code, "mod {module} {{\n{}", example(&text, anchor)).unwrap();
            if name == "async_exception" {
                let blade = blocks(after(&text, anchor), "blade")[0];
                writeln!(code, "const BLADE: &str = {:?};", format!("{blade}\n")).unwrap();
            }
            writeln!(code, "{test}\n}}").unwrap();
        }
        consumers.push((name, code));
    }
    verify(&source, "openrust-framework", &[], &consumers);
}

#[test]
fn filesystem_and_sms_custom_providers() {
    let source = source();
    let mut code = String::new();
    for (locale, module) in LANGUAGES {
        for (chapter_name, anchor, provider) in [
            ("filesystem", "custom-filesystems", "StorageServiceProvider"),
            ("sms", "custom-sms-providers", "ExampleSmsProvider"),
        ] {
            let text = chapter(&source, locale, &format!("digging-deeper/{chapter_name}"));
            let snippets = blocks(after(&text, anchor), "rust");
            assert_eq!(snippets.len(), 2, "{locale} {chapter_name}");
            writeln!(code,"mod {module}_{chapter_name} {{\n{}\nasync fn recipe() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {{\n{}\nOk(())\n}}\n#[test] fn examples_compile() {{ let _ = recipe; let _ = std::mem::size_of::<{provider}>(); }}\n}}",snippets[0],snippets[1]).unwrap();
        }
    }
    verify(
        &source,
        "openrust",
        &["sms"],
        &[("driver_extensions", code)],
    );
}

#[test]
fn webhook_client_and_server() {
    let source = source();
    let mut code = String::new();
    for (locale, module) in LANGUAGES {
        for (kind, count, test) in [
            ("client", 2, include_str!("tutorials/webhook_client.rs")),
            ("server", 1, include_str!("tutorials/webhook_server.rs")),
        ] {
            let text = chapter(&source, locale, &format!("packages/webhook-{kind}"));
            let snippets = blocks(&text, "rust");
            assert_eq!(snippets.len(), count, "{locale} {kind}");
            writeln!(
                code,
                "mod {module}_{kind} {{\n{}\n{test}\n}}",
                snippets.join("\n")
            )
            .unwrap();
        }
    }
    verify(
        &source,
        "openrust",
        &["webhook-client", "webhook-server"],
        &[("webhooks", code)],
    );
}

/// 只使用指定小节中唯一匹配的示例。子模块仅向路由夹具暴露教程函数。
fn request_examples(template: &str, validation: &str, urls: &str) -> String {
    let mut result = String::new();
    for line in template.lines() {
        let Some(name) = line.trim().strip_prefix("// DOC ") else {
            writeln!(result, "{line}").unwrap();
            continue;
        };
        let (chapter, anchor) = match name {
            "directory_rules" => (validation, "database-validation-rules"),
            "localized_failure" => (validation, "translating-validation-messages"),
            "store" => (validation, "validating-incoming-requests"),
            "store_aware" => (validation, "accessing-additional-data"),
            "store_callback" => (validation, "using-closures"),
            "store_choice" => (validation, "rule-any-of"),
            "store_each" => (validation, "accessing-nested-array-data"),
            "store_email" => (validation, "email-validation-modes"),
            "store_factories" => (validation, "named-rule-factories"),
            "store_implicit" => (validation, "implicit-rules"),
            "store_photos" => (validation, "error-message-indexes-and-positions"),
            "store_policy" => (validation, "fluent-rule-builders"),
            "store_safe" => (validation, "working-with-validated-input"),
            "store_status" => (validation, "rule-enum"),
            "store_strict" => (validation, "failing-on-unknown-fields"),
            "store_with_messages" => (validation, "custom-validation-messages"),
            "unsubscribe" => (urls, "validating-signed-route-requests"),
            _ => panic!("未登记的示例 {name}"),
        };
        let section = after(chapter, anchor).split("\n## ").next().unwrap();
        let mut found = section.split("```rust").skip(1).filter_map(|block| {
            let (attrs, body) = block.split_once('\n')?;
            if !attrs.is_empty() && !attrs.starts_with(',') {
                return None;
            }
            let (code, _) = body.split_once("```")?;
            code.contains(&format!("fn {name}(")).then_some(code)
        });
        let mut code = found
            .next()
            .unwrap_or_else(|| panic!("{anchor}: {name}"))
            .to_string();
        assert!(found.next().is_none(), "重复的示例 {name}");
        let visible: &[&str] = match name {
            "store" | "unsubscribe" | "localized_failure" | "directory_rules" => &[],
            "store_policy" => &["store_policy", "store_typed", "store_condition"],
            "store_status" => &["store_status", "store_zone"],
            "store_choice" => &["store_choice", "store_contact"],
            "store_each" => &["store_each", "store_bulk", "store_nested"],
            "store_email" => &[
                "store_email",
                "store_native_email",
                "store_custom_email",
                "configure_email_tests",
            ],
            _ => &[name],
        };
        for function in visible {
            code = code.replacen(
                &format!("fn {function}("),
                &format!("pub(super) fn {function}("),
                1,
            );
        }
        writeln!(result, "{code}").unwrap();
    }
    result
}

#[test]
fn request_kernel_and_database_validation() {
    assert!(
        std::env::var_os("ACCEPTANCE_MYSQL_CONTAINER").is_some(),
        "通过 scripts/fixtures/mysql_acceptance.py 启动专用 MySQL 容器"
    );
    let source = source();
    let mut code = String::from(include_str!("tutorials/requests.rs"));
    for (locale, module) in LANGUAGES {
        let validation = chapter(&source, locale, "the-basics/validation");
        let urls = chapter(&source, locale, "the-basics/urls");
        for (prefix, template, check) in [
            ("", include_str!("tutorials/request_routes.rs"), "verify"),
            (
                "database_",
                include_str!("tutorials/request_database.rs"),
                "verify_database",
            ),
        ] {
            let routes = request_examples(template, &validation, &urls);
            writeln!(code,"mod {prefix}{module} {{\n{routes}\n}}\n#[tokio::test] async fn tutorial_{prefix}{module}() {{ {check}({prefix}{module}::register).await; }}").unwrap();
        }
    }
    verify(&source, "openrust-framework", &[], &[("request", code)]);
}

/// 保留带 ignore 等属性的 Rust 示例。缺失和重复都应中止验收。
fn rust_snippet<'a>(text: &'a str, token: &str) -> &'a str {
    let mut found = text
        .split("```rust")
        .skip(1)
        .map(|example| {
            example
                .split_once('\n')
                .unwrap()
                .1
                .split_once("```")
                .expect("未闭合的 Rust 示例")
                .0
        })
        .filter(|body| body.contains(token));
    let code = found.next().unwrap_or_else(|| panic!("缺少示例 {token}"));
    assert!(found.next().is_none(), "重复示例 {token}");
    code
}

#[test]
fn settings() {
    let source = source();
    let chapter_for = |locale| chapter(&source, locale, "packages/settings");
    let text = chapter_for("en");
    let site_token = "pub(crate) struct SiteSettings";
    let boot_token = "fn boot<'a>";
    let site = rust_snippet(&text, site_token);
    let provider = rust_snippet(&text, boot_token);
    let (imports, method) = provider.split_at(provider.find(boot_token).unwrap());
    let mut code = include_str!("tutorials/settings.rs")
        .replace("// DOC site", site)
        .replace("// DOC imports", imports)
        .replace("// DOC boot", method);
    for (locale, module) in LANGUAGES {
        let text = chapter_for(locale);
        assert_eq!(rust_snippet(&text, site_token), site, "{locale}");
        assert_eq!(rust_snippet(&text, boot_token), provider, "{locale}");
        let operations = [
            "let current = settings.get().await;",
            r#"settings.lock("title").await?;"#,
            "let mut transaction =",
            "let handler = manager.on_change",
        ]
        .map(|token| rust_snippet(&text, token))
        .concat();
        code.push_str(
            &include_str!("tutorials/settings_consumer.rs")
                .replace("tutorial_LOCALE", &format!("tutorial_{module}"))
                .replace("// DOC operations", &operations)
                .replace(
                    "// DOC forget",
                    rust_snippet(&text, r#"manager.forget_handler("site", handler).await;"#),
                ),
        );
    }
    verify(&source, "openrust-settings", &[], &[("settings", code)]);
}
#[test]
fn logging() {
    let source = source();
    let mut code = String::from(include_str!("tutorials/logging/temporary.rs"));
    writeln!(
        code,
        "mod checks {{ {} }}",
        include_str!("tutorials/logging/checks.rs")
    )
    .unwrap();
    for (locale, module) in LANGUAGES {
        let text = chapter(&source, locale, "the-basics/logging");
        let mut main = 0;
        let snippets = blocks(&text, "rust");
        assert_eq!(
            snippets.len(),
            14,
            "{locale} 日志示例数量变化，请核对消费者"
        );
        for (index, example) in snippets.into_iter().enumerate() {
            let name = format!("{module}_case_{index}");
            let mut body = example;
            let mut qualifier = "";
            let test = if example.contains("fn main()") {
                if example.contains("std::{os::unix") {
                    qualifier = "#[cfg(unix)]";
                }
                let test = include_str!("tutorials/logging/main.rs")
                    .replace("check_INDEX", &format!("check_{main}"));
                main += 1;
                test
            } else if example.contains("fn register_own_formatter") {
                include_str!("tutorials/logging/own.rs").to_owned()
            } else if example.contains("fn register_formatter_tap") {
                include_str!("tutorials/logging/tap.rs").to_owned()
            } else if example.contains("fn register_log_listener") {
                include_str!("tutorials/logging/listener.rs").to_owned()
            } else if example.contains("fn show(id: RequestId)") {
                include_str!("tutorials/logging/request_id.rs").to_owned()
            } else if example.contains("Log::log_with_request(") {
                body = "";
                include_str!("tutorials/logging/request.rs").replace("// DOC snippet", example)
            } else if example.contains("fn select(") {
                include_str!("tutorials/logging/pail.rs").to_owned()
            } else if example.contains("let default_native") {
                body = "";
                let example = example.replace(
                    "use openrust::{log::LogContext, support::facades::Log};",
                    "",
                );
                include_str!("tutorials/logging/native.rs").replace("// DOC snippet", &example)
            } else if example.contains("let settings =") {
                body = "";
                include_str!("tutorials/logging/remote.rs").replace("// DOC snippet", example)
            } else {
                panic!("{locale} 未分类的日志示例 {index}")
            };
            let helper = if test.contains("tempfile::") {
                "use crate::doc_temp as tempfile;"
            } else {
                ""
            };
            writeln!(
                code,
                "{qualifier}\nmod {name} {{\n{helper}\n{body}\n{}\n}}",
                test.replace("DOC_NAME", &name)
            )
            .unwrap();
        }
        assert_eq!(main, 6, "{locale}");
        for anchor in ["native-log-components", "browser-log-output"] {
            let section = after(&text, anchor).split("\n## ").next().unwrap();
            let settings = blocks(section, "json")[0];
            let test = include_str!("tutorials/logging/json.rs")
                .replace(
                    "BROWSER",
                    if anchor == "browser-log-output" {
                        "true"
                    } else {
                        "false"
                    },
                )
                .replace("SETTINGS", &format!("{settings:?}"));
            writeln!(
                code,
                "mod {module}_{} {{\n{test}\n}}",
                anchor.replace('-', "_")
            )
            .unwrap();
        }
    }
    verify(&source, "openrust", &["pail"], &[("logging", code)]);
}

struct GeneratedFiles(PathBuf);

impl Drop for GeneratedFiles {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("清理生成器夹具失败：{error}");
        }
    }
}

fn generated_consumer(source: &Path, kind: &str, template: &str) -> String {
    let is_form = kind == "request";
    let helper = if is_form {
        "request_signature_tutorial.rs"
    } else {
        "validation_rule_tutorial.rs"
    };
    let support =
        fs::read_to_string(source.join("vendor/openrust-framework/tests").join(helper)).unwrap();
    let transport = &support
        [support.find("async fn transport(").unwrap()..support.find("async fn start(").unwrap()];
    let mut code = template.replace("// DOC transport", transport);
    if is_form {
        let send = &support
            [support.find("async fn send(").unwrap()..support.find("#[tokio::test]").unwrap()];
        code = code.replace("// DOC send", send);
    }
    let mut modules = String::new();
    let mut checks = String::new();
    let collision = if is_form {
        [("Request", "request"), ("FormRequest", "formrequest")]
    } else {
        [("RuleContext", "rule_context"), ("Value", "value")]
    };
    for (name, module) in collision.into_iter().chain([
        ("Box", "box"),
        ("Option", "option"),
        ("Vec", "vec"),
        ("Result", "result"),
    ]) {
        writeln!(
            modules,
            r#"#[path="fixtures/{kind}_generated/collision_{module}.rs"] mod collision_{module};"#
        )
        .unwrap();
        if !is_form {
            writeln!(checks, "assert!(collision_{module}::{name}.is_implicit());").unwrap();
        }
    }
    code.replace("// DOC modules", &modules)
        .replace("// DOC checks", &checks)
}

#[test]
fn generated_form_requests_and_rules() {
    let source = source();
    let fixtures = source.join("vendor/openrust-framework/tests/fixtures");
    assert_eq!(fixtures.canonicalize().unwrap(), fixtures);
    let _owned = ["request_generated", "rule_generated"].map(|name| {
        let path = fixtures.join(name);
        fs::create_dir(&path).unwrap();
        GeneratedFiles(path)
    });
    verify(
        &source,
        "openrust-framework",
        &[],
        &[(
            "generator_commands",
            include_str!("tutorials/generators/prepare.rs").to_owned(),
        )],
    );
    let request = generated_consumer(
        &source,
        "request",
        include_str!("tutorials/generators/request.rs"),
    );
    let rule = generated_consumer(
        &source,
        "rule",
        include_str!("tutorials/generators/rule.rs"),
    );
    verify(
        &source,
        "openrust-framework",
        &[],
        &[("request_generated", request), ("rule_generated", rule)],
    );
}

/// 断言模板按章节维护，示例始终从当前语言的正式文档读取。
fn artisan_examples(source: &Path) -> String {
    let mut out = String::from(
        r#"
fn artisan_test_root(module: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "artisan-doc-{}-{}",
        std::process::id(),
        module.replace("::", "-")
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn windows_style_docs_oracle(name: &str, decorated: bool) -> String {
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../.agents/project/audits/artisan-tutorial/windows-style-docs-oracle.json"
    ))
    .unwrap();
    let mode = if decorated { "ansi" } else { "plain" };
    expected[name][mode].as_str().unwrap().to_owned()
}
"#,
    );
    for (locale, module) in LANGUAGES {
        let text = chapter(source, locale, "digging-deeper/artisan");
        let mut seen = std::collections::BTreeSet::new();
        for checks in [
            include_str!("tutorials/artisan/signature.rs"),
            include_str!("tutorials/artisan/output.rs"),
            include_str!("tutorials/artisan/tables.rs"),
            include_str!("tutorials/artisan/sections.rs"),
            include_str!("tutorials/artisan/styles.rs"),
            include_str!("tutorials/artisan/components.rs"),
            include_str!("tutorials/artisan/rendering.rs"),
            include_str!("tutorials/artisan/helpers.rs"),
            include_str!("tutorials/artisan/terminal.rs"),
            include_str!("tutorials/artisan/execution.rs"),
        ] {
            if !out.is_empty() {
                out.push('\n');
            }
            for line in checks.lines() {
                if let Some(spec) = line.trim_start().strip_prefix("// snippet ") {
                    let (anchor, index) = spec.split_once(' ').unwrap();
                    let index = index.parse::<usize>().unwrap();
                    assert!(seen.insert((anchor, index)), "重复示例 {spec}");
                    let section = after(&text, anchor).split("\n## ").next().unwrap();
                    let code = blocks(section, "rust");
                    writeln!(
                        out,
                        "{}",
                        code.get(index)
                            .unwrap_or_else(|| panic!("{locale} 缺少 {spec}"))
                    )
                    .unwrap();
                } else if let Some(suffix) = line.strip_prefix("mod locale") {
                    writeln!(out, "mod {module}{suffix}").unwrap();
                } else {
                    writeln!(out, "{line}").unwrap();
                }
            }
        }
        assert_eq!(seen.len(), 85, "{locale} 的 Artisan 文档覆盖数量变化");
    }
    out
}

#[test]
fn artisan() {
    let source = source();
    let folder = acceptance::Scratch::new("artisan-docs");
    let file = folder.path().join("artisan_docs_generated.rs");
    fs::write(&file, artisan_examples(&source)).unwrap();
    assert!(
        acceptance::run(
            std::process::Command::new("rustfmt")
                .args(["--edition", "2024"])
                .arg(&file),
            60
        )
        .success()
    );
    acceptance::verify_with(
        &source,
        "openrust",
        &[],
        &[("artisan", fs::read_to_string(file).unwrap())],
        |command| {
            command.env("COLUMNS", "80");
        },
    );
}
