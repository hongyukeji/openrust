//! 在未安装扩展的应用骨架上检查真实的普通依赖图。工作区成员和开发依赖不算启用。
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    process::Command,
};

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}
#[derive(Deserialize)]
struct Package {
    name: String,
    dependencies: Vec<Dependency>,
    features: BTreeMap<String, Vec<String>>,
}
#[derive(Deserialize)]
struct Dependency {
    name: String,
    rename: Option<String>,
    optional: bool,
    kind: Option<String>,
}

fn cargo(args: &[&str]) -> String {
    let result = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn tree(features: &str, reverse: Option<&str>) -> String {
    let mut args = vec![
        "tree", "--locked", "-p", "openrust", "-e", "normal", "--prefix", "none",
    ];
    if !features.is_empty() {
        args.extend(["--features", features]);
    }
    if let Some(package) = reverse {
        args.extend(["-i", package]);
    } else {
        args.extend(["--format", "{p}|{f}"]);
    }
    cargo(&args)
}

fn packages(output: &str) -> BTreeSet<&str> {
    output
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

impl Package {
    fn entries(&self, selection: &str) -> BTreeSet<&str> {
        let mut entries = BTreeSet::new();
        let mut pending: Vec<_> = selection.split(',').filter(|s| !s.is_empty()).collect();
        while let Some(name) = pending.pop() {
            for entry in &self.features[name] {
                if entries.insert(entry.as_str()) && self.features.contains_key(entry) {
                    pending.push(entry);
                }
            }
        }
        entries
    }
}

const AWS: &[(&str, &str)] = &[
    ("s3", "aws-sdk-s3"),
    ("sqs", "aws-sdk-sqs"),
    ("ses", "aws-sdk-ses"),
    ("sesv2", "aws-sdk-sesv2"),
    ("dynamodb", "aws-sdk-dynamodb"),
];
const IMAGE: &[&str] = &["image", "jixel"];
const CODECS: &[&str] = &["image", "jixel", "ravif", "rav1e", "imgalifier-avif"];

#[test]
fn application_compiles_only_requested_drivers_and_extensions() {
    let metadata: Metadata = serde_json::from_str(&cargo(&[
        "metadata",
        "--locked",
        "--no-deps",
        "--format-version",
        "1",
    ]))
    .unwrap();
    let app = metadata
        .packages
        .iter()
        .find(|p| p.name == "openrust")
        .unwrap();
    let mut extensions = BTreeMap::new();
    for dep in app.dependencies.iter().filter(|d| d.kind.is_none()) {
        let name = dep.rename.as_ref().unwrap_or(&dep.name);
        if let Some(feature) = name.strip_prefix("openrust-") {
            assert!(dep.optional, "{name}");
            assert!(
                app.entries(feature)
                    .contains(format!("dep:{name}").as_str()),
                "{name}"
            );
            extensions.insert(name.as_str(), dep.name.as_str());
        }
    }
    let extension_names: BTreeSet<_> = extensions.values().copied().collect();
    let mut drivers = BTreeMap::from([
        (
            "bedrock",
            vec!["aws-config", "aws-sdk-bedrock", "aws-sdk-bedrockruntime"],
        ),
        (
            "inertia",
            vec!["openrust-inertia", "openrust-inertia-macros"],
        ),
        ("sms", vec!["openrust-sms"]),
        ("redis", vec!["redis"]),
        ("grpc", vec!["tonic"]),
        ("image", IMAGE.to_vec()),
        ("avif", CODECS.to_vec()),
    ]);
    for &(feature, sdk) in AWS {
        drivers.insert(feature, vec!["aws-config", sdk]);
    }
    let tracked: BTreeSet<_> = drivers.values().flatten().copied().collect();
    let all: Vec<_> = tracked.iter().copied().collect();
    let check = |selection: &str, expected: &[&str]| {
        let output = tree(selection, None);
        let names = packages(&output);
        let framework = output
            .lines()
            .find(|l| l.starts_with("openrust-framework "))
            .unwrap();
        let enabled = framework
            .rsplit_once('|')
            .unwrap()
            .1
            .trim_end_matches(" (*)");
        let entries = app.entries(selection);
        let search = entries.contains("openrust/search") || entries.contains("dep:openrust-scout");
        assert_eq!(
            enabled.split(',').any(|s| s == "search"),
            search,
            "{selection}: {enabled}"
        );
        assert_eq!(
            &names & &tracked,
            expected.iter().copied().collect(),
            "{selection}: 驱动"
        );
        let mut wanted: BTreeSet<_> = entries
            .iter()
            .filter_map(|e| {
                let name = e.trim_start_matches("dep:").split('/').next()?;
                extensions.get(name).copied()
            })
            .collect();
        if wanted.contains("openrust-evm-wallet-vanity") {
            wanted.insert("openrust-web3");
        }
        assert_eq!(&names & &extension_names, wanted, "{selection}: 扩展");
    };
    check("", &[]);
    for (feature, expected) in &drivers {
        check(feature, expected);
    }
    let presets = ["admin", "admin-api", "blog", "cms", "forum"];
    for feature in presets {
        check(feature, &all);
    }
    for name in app.features.keys().map(String::as_str) {
        if !drivers.contains_key(name)
            && !presets.contains(&name)
            && !matches!(name, "horizon" | "default")
        {
            check(name, &[]);
        }
    }
    check("horizon", &["redis"]);
    check("reverb,telescope,redis", &["redis"]);
    for combination in [
        "fortify,sanctum",
        "fortify,socialite",
        "ai,image",
        "ai-gateway,image",
    ] {
        check(combination, IMAGE);
        check(&format!("{combination},avif"), CODECS);
    }
    let full = app
        .features
        .keys()
        .map(String::as_str)
        .filter(|n| !matches!(*n, "default" | "standalone"))
        .collect::<Vec<_>>()
        .join(",");
    check(&full, &all);
}

#[test]
fn optional_dependencies_reach_their_real_consumers() {
    let check = |selection: &str, package: &str, owner: &str| {
        let output = tree(selection, Some(package));
        let names = packages(&output);
        for required in [package, owner, "openrust"] {
            assert!(
                names.contains(required),
                "{selection}: {required}\n{output}"
            );
        }
    };
    for &(feature, sdk) in AWS {
        for package in ["aws-config", sdk] {
            check(feature, package, "openrust-framework");
        }
    }
    for (selection, package, owner) in [
        ("redis", "redis", "openrust-framework"),
        ("grpc", "tonic", "openrust-framework"),
        ("image", "image", "openrust-framework"),
        ("avif", "ravif", "openrust-framework"),
        ("scout", "openrust-framework", "openrust-scout"),
        ("fortify,sanctum", "image", "openrust-fortify"),
        (
            "ai-gateway,bedrock",
            "aws-sdk-bedrockruntime",
            "openrust-ai",
        ),
        ("avif", "rav1e", "openrust-framework"),
        ("horizon", "redis", "openrust-horizon"),
        ("inertia", "openrust-inertia", "openrust-framework"),
        ("blog", "openrust-admin", "module-blog"),
        ("cms", "openrust-admin", "module-cms"),
        ("forum", "openrust-admin", "module-forum"),
    ] {
        check(selection, package, owner);
    }
}
