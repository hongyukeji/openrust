use std::{fs, path::Path};

fn check_application_sources(root: &Path, directory: &Path) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            check_application_sources(root, &path);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            for identifier in source.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                assert!(
                    !identifier.starts_with("openrust_"),
                    "{} references extension {identifier}; package setup belongs in its own provider, application examples in fixtures",
                    path.display()
                );
            }
            // Inertia 是框架内置的前端入口，仅在这些骨架文件中允许按 feature 装配。
            let relative = path.strip_prefix(root).unwrap();
            let feature_wiring = if [
                "app/http/controllers/home_controller.rs",
                "app/http/middleware/mod.rs",
                "routes/web.rs",
            ]
            .iter()
            .any(|file| relative == Path::new(file))
            {
                source.replace("#[cfg(feature = \"inertia\")]", "")
            } else {
                source
            };
            let compact: String = feature_wiring
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect();
            assert!(
                !compact.contains("cfg(feature") && !compact.contains("cfg_attr(feature"),
                "{} contains feature-gated application wiring",
                path.display()
            );
        }
    }
}

#[test]
fn default_application_providers_do_not_preinstall_extensions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_application_sources(root, &root.join("app/providers"));
    let bootstrap = fs::read_to_string(root.join("bootstrap/providers.rs")).unwrap();
    assert!(!bootstrap.contains("openrust_"));
    assert!(!bootstrap.contains("cfg(feature"));
}

#[test]
fn default_application_does_not_ship_optional_package_configuration() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = fs::read_to_string(root.join("config/mod.rs")).unwrap();
    let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let features = manifest
        .split("[features]")
        .nth(1)
        .unwrap()
        .split("[dependencies]")
        .next()
        .unwrap();
    for line in features
        .lines()
        .filter(|line| line.contains("dep:openrust-"))
    {
        let name = line.split('=').next().unwrap().trim();
        assert!(
            !root.join(format!("config/{name}.rs")).exists(),
            "optional {name} configuration belongs to its package until explicitly published"
        );
        let module = name.replace('-', "_");
        assert!(
            !root.join(format!("config/{module}.rs")).exists(),
            "optional {name} configuration belongs to its package until explicitly published"
        );
        assert!(
            !source.contains(&format!("mod {module};")),
            "default loader preinstalls {name}"
        );
    }
    for directory in ["app", "routes"] {
        check_application_sources(root, &root.join(directory));
    }
}
