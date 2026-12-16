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
    let registry = "/build/openrust-framework-cache/registry/src/index.crates.io-1949cf8c6b5b557f";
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
    let path = "/build/cargo/git/checkouts/openrust-framework-3d5e6e0871bfd2bd/1c2f5a8/src/lib.rs";
    assert_eq!(cargo_package(path), Some("openrust-framework"));
    assert_eq!(
        cargo_package("/app/registry/src/notes/module/src/lib.rs"),
        None
    );
}
