//! 资源钩子的装配冲突必须在应用启动时可见，不能依赖链接次序。
#[path = "admin/host.rs"]
mod host;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, source};
use host::HostFile;

#[test]
fn invalid_resource_hooks_fail_at_startup() {
    let source = source();
    let scratch = Scratch::new("admin-hooks");
    for (first, second, reason) in [
        ("", "", "标识重复"),
        ("", ".replace(\"missing\")", "找不到替换目标 missing"),
        (
            ".replace(\"second\")",
            ".replace(\"first\")",
            "不能再次替换",
        ),
        (
            ".replace(\"default\")",
            ".replace(\"default\")",
            "重复替换 default",
        ),
    ] {
        let second_name = if second.is_empty() { "first" } else { "second" };
        let hooks = format!(
            r#"
use openrust_admin::{{ResourceHook, ResourceSlot, register_resource_hook}};
use module_blog::ArticleResource;
register_resource_hook!(ResourceHook::new::<ArticleResource>(ResourceSlot::Header,"first", |_| vec![]){first});
register_resource_hook!(ResourceHook::new::<ArticleResource>(ResourceSlot::Header,"{second_name}", |_| vec![]){second});
"#
        );
        let _guard = HostFile::edit(
            source.join("app/mod.rs"),
            &[(
                "pub(crate) mod http;",
                &format!("pub(crate) mod http;\nmod hooks {{ {hooks} }}"),
            )],
        );
        let binary = build(&source, &["admin", "blog", "forum", "cms"]);
        let result = site::command(&binary, scratch.path())
            .env("DB_CONNECTION", "sqlite")
            .env("DB_DATABASE", ":memory:")
            .args(["artisan", "route:list"])
            .output()
            .unwrap();
        assert!(!result.status.success());
        let message = String::from_utf8_lossy(&result.stderr).to_string()
            + &String::from_utf8_lossy(&result.stdout);
        for expected in [reason, "blog-articles", "app/mod.rs"] {
            assert!(message.replace('\\', "/").contains(expected), "{message}");
        }
        println!("{reason} {}", result.status);
    }
}
