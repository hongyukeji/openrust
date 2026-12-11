/// 从 Cargo 缓存路径识别注册表包名或 Git 仓库名。
pub fn cargo_package(path: &str) -> Option<&str> {
    if let Some(source) = registry_source(path) {
        let (package, _) = source.split_once(['/', '\\'])?;
        // 包名没有点号，语义版本的第一处点号紧跟主版本号。
        let (name_and_major, _) = package.split_once('.')?;
        let (name, major) = name_and_major.rsplit_once('-')?;
        return (!major.is_empty() && major.bytes().all(|byte| byte.is_ascii_digit()))
            .then_some(name);
    }
    let (checkout, _) = git_source(path)?.split_once(['/', '\\'])?;
    strip_cargo_cache_fingerprint(checkout)
}

pub(crate) fn display_source_path(path: &str) -> &str {
    registry_source(path)
        .or_else(|| git_source(path))
        .unwrap_or(path)
}

fn registry_source(path: &str) -> Option<&str> {
    let tail = after_cache_directory(path, "/registry/src/", r"\registry\src\")?;
    let (index, source) = tail.split_once(['/', '\\'])?;
    strip_cargo_cache_fingerprint(index)?;
    Some(source)
}

fn git_source(path: &str) -> Option<&str> {
    let tail = after_cache_directory(path, "/git/checkouts/", r"\git\checkouts\")?;
    let (checkout, _) = tail.split_once(['/', '\\'])?;
    strip_cargo_cache_fingerprint(checkout)?;
    Some(tail)
}

fn after_cache_directory<'a>(path: &'a str, unix: &str, windows: &str) -> Option<&'a str> {
    path.split_once(unix)
        .or_else(|| path.split_once(windows))
        .map(|(_, tail)| tail)
}

fn strip_cargo_cache_fingerprint(component: &str) -> Option<&str> {
    let (name, fingerprint) = component.rsplit_once('-')?;
    (fingerprint.len() == 16 && fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::{cargo_package, display_source_path};

    #[test]
    fn display_paths_keep_the_dependency_relative_source() {
        for (path, shown, package) in [
            (
                r"C:\custom\registry\src\index.crates.io-1949cf8c6b5b557f\sample-1.0.0\src\lib.rs",
                r"sample-1.0.0\src\lib.rs",
                Some("sample"),
            ),
            (
                r"C:\custom\git\checkouts\sample-library-3d5e6e0871bfd2bd\1c2f5a8\src\lib.rs",
                r"sample-library-3d5e6e0871bfd2bd\1c2f5a8\src\lib.rs",
                Some("sample-library"),
            ),
            (
                "/custom/registry/src/index.crates.io-1949cf8c6b5b557f/sample-1.0.0/src/lib.rs",
                "sample-1.0.0/src/lib.rs",
                Some("sample"),
            ),
            (
                r"C:\app\registry\src\notes\lib.rs",
                r"C:\app\registry\src\notes\lib.rs",
                None,
            ),
        ] {
            assert_eq!(display_source_path(path), shown);
            assert_eq!(cargo_package(path), package);
        }
    }

    #[test]
    fn cargo_cache_paths_preserve_the_full_package_or_repository_name() {
        let registry =
            "/build/openrust-framework-cache/registry/src/index.crates.io-1949cf8c6b5b557f";
        for (directory, name) in [
            ("openrust-pulse-0.1.0", "openrust-pulse"),
            (
                "openrust-pulse-exporter-1.2.3-alpha.2",
                "openrust-pulse-exporter",
            ),
            ("observer-0.1.0", "observer"),
        ] {
            let path = format!("{registry}/{directory}/src/lib.rs");
            assert_eq!(cargo_package(&path), Some(name), "{path}");
        }
        let path =
            "/build/cargo/git/checkouts/openrust-framework-3d5e6e0871bfd2bd/1c2f5a8/src/lib.rs";
        assert_eq!(cargo_package(path), Some("openrust-framework"));
        assert_eq!(
            cargo_package("/app/registry/src/notes/module/src/lib.rs"),
            None
        );
    }
}
