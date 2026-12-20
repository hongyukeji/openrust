//! 在独立应用中编译三语指南的宿主页面、主题和输入组件，核对权限和服务端校验。
mod admin;
#[path = "admin/host.rs"]
mod host;
use host::HostFile;
#[path = "../../support/live_http.rs"]
pub mod http;

use acceptance::{Scratch, build, run, source};
use std::{fs, process::Command};

fn example<'a>(doc: &'a str, delimiter: &str) -> &'a str {
    doc.split_once(delimiter)
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
}

#[test]
fn components_use_the_host_module_and_resource_permissions() {
    let source = source();
    let scratch = Scratch::new("admin-components");

    let guide =
        |lang| fs::read_to_string(source.join(format!("docs/{lang}/packages/admin.md"))).unwrap();
    let doc = guide("zh-Hans");
    let pages = doc.split_once("{#pages}").unwrap().1;
    let config = pages
        .split('`')
        .find(|s| s.starts_with("values.insert(\"admin\""))
        .unwrap();
    let widget = pages
        .split('`')
        .find(|s| s.starts_with("Block::Component {"))
        .unwrap();
    let page = example(pages, "```rust\n").replace(
        "vec![Block::Details",
        &format!("vec![{widget},Block::Details"),
    );
    let fields = pages.split_once("{#custom-inputs}").unwrap().1;
    let field = fields
        .split('`')
        .find(|s| s.starts_with("Field::new("))
        .unwrap();
    let control = example(fields, "```js\n");
    let hooks = example(
        pages.split_once("{#resource-hooks}").unwrap().1,
        "```rust\n",
    );
    for lang in ["en", "zh-Hant"] {
        let translation = guide(lang);
        let section = translation.split_once("{#custom-inputs}").unwrap().1;
        assert_eq!(example(section, "```js\n"), control);
        assert!(section.contains(field));
        assert_eq!(
            example(
                section.split_once("{#resource-hooks}").unwrap().1,
                "```rust\n"
            ),
            hooks
        );
    }
    let binary = {
        let _config = HostFile::edit(
            source.join("config/mod.rs"),
            &[("    Ok(values)", &format!("    {config}\n    Ok(values)"))],
        );
        let consumer = r#"
fn note(label:&str)->Vec<Block> {
    vec![Block::Text{title: "Note".into(), body: label.into()}]
}
register_resource_hook!(ResourceHook::new::<ArticleResource>(ResourceSlot::Header,"z", |_|note("Last")).priority(5));
register_resource_hook!(ResourceHook::new::<ArticleResource>(ResourceSlot::Header,"b", |_|note("Second")));
register_resource_hook!(ResourceHook::new::<ArticleResource>(ResourceSlot::Header,"a", |_|note("First")));
register_resource_hook!(ResourceHook::new::<ArticleResource>(ResourceSlot::Edit,"a", |_|note("Authorized")));
register_resource_hook!(ResourceHook::new::<module_forum::TopicResource>(ResourceSlot::Header,"a", |_|note("Forum only")).replace("default"));
"#;
        let _page = HostFile::edit(
            source.join("app/mod.rs"),
            &[(
                "pub(crate) mod http;",
                &format!(
                    "pub(crate) mod http;\nmod briefing {{\n{page}\n}}\nmod hooks {{\n{hooks}\n{consumer}\n}}"
                ),
            )],
        );
        let _article = HostFile::edit(
            source.join("modules/blog/src/admin/resources/articles.rs"),
            &[
                (
                    "impl Resource for Articles {",
                    r#"impl Resource for Articles {
                fn blocks(slot:openrust_admin::ResourceSlot,_:&Value)->Vec<Block> {
                    if slot==openrust_admin::ResourceSlot::Header {
                        vec![Block::Text{title:"Module".into(),body:"Default".into()}]
                    } else { vec![] }
                }
            "#,
                ),
                (
                    "Field::new(\"title\", \"标题\")\n            .copyable()\n            .writable(\"required|string|max:160\")",
                    &format!("{field}.copyable()"),
                ),
            ],
        );
        build(&source, &["admin", "blog", "forum", "cms"])
    };
    let root = scratch.path();
    fs::create_dir_all(root.join("public")).unwrap();
    fs::write(
        root.join("public/admin-components.js"),
        format!("{}\n{control}", example(pages, "```js\n")),
    )
    .unwrap();
    let language = root.join("lang/vendor/blog/en");
    fs::create_dir_all(&language).unwrap();
    fs::write(
        language.join("admin.json"),
        r#"{"articles":{"fields":{"title":"Editorial headline"}}}"#,
    )
    .unwrap();
    let app = admin::application(&binary, root);
    let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
    assert!(spec.status.success());
    fs::write(root.join("schema.json"), spec.stdout).unwrap();
    let address = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let configured = || {
        let mut cmd = app();
        cmd.env("APP_PORT", address.port().to_string())
            .env("APP_HOST", "127.0.0.1")
            .env("APP_URL", format!("http://{address}"));
        cmd
    };
    assert!(run(configured().args(["artisan", "config:cache"]), 60).success());
    let server = http::Server::launch(&mut configured());
    let mut check = Command::new("node");
    check
        .current_dir(source)
        .arg("tests/admin/components.mjs")
        .arg(format!("http://{}", server.address))
        .arg(root);
    assert!(run(&mut check, 90).success());
}
