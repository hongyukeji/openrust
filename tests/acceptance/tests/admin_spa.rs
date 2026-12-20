//! 用可信的第一方页面复核管理端跨子域会话。只修改隔离源码中的宿主配置。
use openrust_acceptance as support;
use std::{fs, path::PathBuf, process::Command};

struct HostFile(PathBuf, String);

impl HostFile {
    fn edit(path: PathBuf, changes: &[(&str, &str)]) -> Self {
        let original = fs::read_to_string(&path).unwrap();
        let mut updated = original.clone();
        for (from, to) in changes {
            assert_eq!(updated.matches(from).count(), 1, "宿主模板有变动 {path:?}");
            updated = updated.replace(from, to);
        }
        let guard = Self(path, original);
        fs::write(&guard.0, updated).unwrap();
        guard
    }
}

impl Drop for HostFile {
    fn drop(&mut self) {
        fs::write(&self.0, &self.1).expect("还原隔离宿主配置");
    }
}

#[test]
fn first_party_spa_uses_credentialed_session_and_csrf() {
    let source = support::source();
    let mut default = Command::new("node");
    default
        .current_dir(&source)
        .arg("tests/admin/spa.mjs")
        .arg(support::build(&source, &["blog", "forum"]))
        .arg("--defaults");
    assert!(support::run(&mut default, 90).success());
    let binary = {
        let _bootstrap = HostFile::edit(
            source.join("bootstrap/app.rs"),
            &[(
                "middleware.web(",
                "middleware.stateful_api();\n            middleware.web(",
            )],
        );
        let _cors = HostFile::edit(
            source.join("config/cors.rs"),
            &[
                (
                    r#""allowed_origins": ["*"]"#,
                    r#""allowed_origins": [env.get_utf8("ADMIN_TEST_ORIGIN")?.unwrap_or_default()]"#,
                ),
                (
                    r#""supports_credentials": false"#,
                    r#""supports_credentials": true"#,
                ),
            ],
        );
        support::build(&source, &["blog", "forum"])
    };
    let mut node = Command::new("node");
    node.current_dir(source)
        .arg("tests/admin/spa.mjs")
        .arg(binary);
    assert!(support::run(&mut node, 90).success());
}
