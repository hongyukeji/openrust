//! 核对 Webhook 源码中的固定依赖及交付物中的许可，不解压或执行 ZIP 内文件。
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};
use toml_edit::DocumentMut;
use zip::ZipArchive;

type Files = BTreeMap<String, Vec<u8>>;
const PACKAGES: [&str; 2] = ["webhook-client", "webhook-server"];
fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn check_pins() {
    let root = source();
    let lock = fs::read_to_string(root.join("Cargo.lock"))
        .unwrap()
        .parse::<DocumentMut>()
        .unwrap();
    let pins: Vec<Value> = serde_json::from_slice(
        &fs::read(root.join(".agents/project/audits/webhooks/dependency-pins.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(pins.len(), 2);
    for pin in pins {
        let package = lock["package"]
            .as_array_of_tables()
            .unwrap()
            .iter()
            .find(|p| {
                p["name"].as_str() == pin["crate"].as_str()
                    && p["version"].as_str() == pin["version"].as_str()
            })
            .expect("锁文件缺少指定版本");
        assert_eq!(package["checksum"].as_str().unwrap(), pin["checksum"]);
        for name in PACKAGES {
            let dir = root.join(format!("vendor/openrust-{name}"));
            let license = fs::read(
                dir.join("LICENSES")
                    .join(pin["license_file"].as_str().unwrap()),
            )
            .unwrap();
            assert_eq!(hex::encode(Sha256::digest(&license)), pin["license_sha256"]);
            assert!(str::from_utf8(&license).unwrap().contains("Copyright"));
            assert_eq!(
                fs::read(dir.join("LICENSE")).unwrap(),
                fs::read(root.join("LICENSE")).unwrap()
            );
            assert!(dir.join("LICENSES/Spatie-MIT.txt").is_file());
            assert!(
                fs::read_to_string(dir.join("THIRD_PARTY_NOTICES.md"))
                    .unwrap()
                    .contains("1.3.0")
            );
        }
    }
}

fn expected(packages: &[String], copyright: Option<&Path>) -> Files {
    let root = source();
    let mut files = Files::new();
    for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"] {
        files.insert(name.into(), fs::read(root.join(name)).unwrap());
    }
    if let Some(path) = copyright {
        files.insert("COPYRIGHT-library.html".into(), fs::read(path).unwrap());
    }
    for name in packages {
        assert!(PACKAGES.contains(&name.as_str()));
        let dir = root.join(format!("vendor/openrust-{name}"));
        files.insert(
            format!("licenses/{name}/THIRD_PARTY_NOTICES.md"),
            fs::read(dir.join("THIRD_PARTY_NOTICES.md")).unwrap(),
        );
        for entry in fs::read_dir(dir.join("LICENSES")).unwrap() {
            let file = entry.unwrap().path();
            if file.extension().is_some_and(|ext| ext == "txt") {
                files.insert(
                    format!(
                        "licenses/{name}/LICENSES/{}",
                        file.file_name().unwrap().to_str().unwrap()
                    ),
                    fs::read(file).unwrap(),
                );
            }
        }
    }
    files
}

fn compare(files: &Files, actual: &Files) {
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        actual.keys().collect::<Vec<_>>(),
        "许可清单差异"
    );
    for (name, expected) in files {
        assert!(actual[name] == *expected, "文件内容不一致 {name}");
    }
}

fn verify_zip(path: &Path, files: &Files) {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert!(!archive.has_duplicate_names(), "ZIP 包含重名条目");
    let mut actual = Files::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).unwrap();
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().unwrap().into_owned();
        if !name.starts_with("licenses/") && !files.contains_key(&name) {
            continue;
        }
        let expected = files
            .get(&name)
            .unwrap_or_else(|| panic!("多余许可 {name}"));
        let limit = expected.len() as u64;
        assert_eq!(entry.size(), limit, "许可文件大小不一致 {name}");
        let mut data = Vec::new();
        entry.take(limit + 1).read_to_end(&mut data).unwrap();
        assert!(actual.insert(name, data).is_none(), "ZIP 包含重名文件");
    }
    compare(files, &actual);
}

fn verify_image(image: &str, files: &Files) {
    assert!(!image.starts_with('-') && !image.is_empty());
    // 以运行镜像内的默认用户读取原文。输出为路径、长度和原始内容，避免临时解包。
    let script = r#"cd /app
emit() {
    size=$(wc -c < "$1")
    printf '%s\0%s\0' "$1" "$size"
    cat "$1"
}
for name in "$@"; do emit "$name"; done
if [ -d licenses ]; then
    find licenses -type f -exec sh -ec 'for file in "$@"; do
        size=$(wc -c < "$file")
        printf "%s\0%s\0" "$file" "$size"
        cat "$file"
    done' sh {} +
fi"#;
    let output = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--pull",
            "never",
            "--network",
            "none",
            "--read-only",
            "--entrypoint",
            "/bin/sh",
            image,
            "-ec",
            script,
            "sh",
        ])
        .args(files.keys().filter(|k| !k.contains('/')))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut data = output.stdout.as_slice();
    let mut actual = Files::new();
    while !data.is_empty() {
        let mut fields = data.splitn(3, |b| *b == 0);
        let name = str::from_utf8(fields.next().unwrap()).unwrap().to_owned();
        let len = str::from_utf8(fields.next().unwrap())
            .unwrap()
            .trim()
            .parse::<usize>()
            .unwrap();
        let (file, rest) = fields.next().unwrap().split_at(len);
        assert!(actual.insert(name, file.to_vec()).is_none());
        data = rest;
    }
    compare(files, &actual);
}

fn main() {
    use clap::{Arg, ArgAction, ArgGroup, value_parser};
    let cli = clap::Command::new("webhook-licenses")
        .about("核对 Webhook 固定依赖、许可原文和本地交付物")
        .arg(Arg::new("image").long("image").help("本地 Docker 镜像"))
        .arg(
            Arg::new("zip")
                .long("zip")
                .value_parser(value_parser!(PathBuf))
                .requires("rust-copyright")
                .help("独立部署归档"),
        )
        .group(ArgGroup::new("artifact").args(["image", "zip"]))
        .arg(
            Arg::new("package")
                .long("package")
                .action(ArgAction::Append)
                .value_parser(PACKAGES)
                .requires("artifact")
                .help("制品实际启用的包，可多次指定"),
        )
        .arg(
            Arg::new("rust-copyright")
                .long("rust-copyright")
                .value_parser(value_parser!(PathBuf))
                .requires("artifact")
                .help("对应 Rust 工具链的标准库版权文件"),
        )
        .get_matches();
    let packages = cli
        .get_many::<String>("package")
        .into_iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>();
    let image = cli.get_one::<String>("image");
    let zip = cli.get_one::<PathBuf>("zip");
    let copyright = cli
        .get_one::<PathBuf>("rust-copyright")
        .map(PathBuf::as_path);
    check_pins();
    println!("依赖版本、校验和与两包许可原文一致");
    let files = expected(&packages, copyright);
    if let Some(image) = image {
        verify_image(image, &files);
        println!("镜像中的 {} 份许可与源码一致", files.len());
    }
    if let Some(path) = zip {
        verify_zip(path, &files);
        println!("ZIP 中的 {} 份许可与源码一致", files.len());
    }
}

#[test]
fn repository_licenses() {
    check_pins();
    for (packages, count) in [
        (vec![], 2),
        (vec!["webhook-client".into()], 6),
        (vec!["webhook-server".into()], 6),
        (PACKAGES.map(String::from).to_vec(), 10),
    ] {
        let files = expected(&packages, None);
        assert_eq!(files.len(), count);
        for name in PACKAGES {
            assert_eq!(
                files.contains_key(&format!("licenses/{name}/THIRD_PARTY_NOTICES.md")),
                packages.iter().any(|n| n == name)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn archive_excludes_unselected_packages_and_rejects_wrong_bytes() {
        let tmp = acceptance::Scratch::new("licenses");
        let archive = tmp.path().join("app.zip");
        let all = PACKAGES.map(String::from);
        let expected = expected(&all, None);
        let write = |data: &Files| {
            let mut writer = ZipWriter::new(fs::File::create(&archive).unwrap());
            for (name, bytes) in data {
                writer
                    .start_file(name.as_str(), SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(bytes).unwrap();
            }
            writer.finish().unwrap();
        };
        write(&expected);
        verify_zip(&archive, &expected);
        let rejects =
            |files: &Files| std::panic::catch_unwind(|| verify_zip(&archive, files)).is_err();
        let mut missing = expected.clone();
        missing
            .remove("licenses/webhook-client/THIRD_PARTY_NOTICES.md")
            .unwrap();
        assert!(rejects(&missing));
        write(&missing);
        assert!(rejects(&expected));
        let mut altered = expected.clone();
        altered.get_mut("LICENSE").unwrap()[0] ^= 1;
        write(&altered);
        assert!(rejects(&expected));

        // ZIP 写入器禁止重名，构造完成后同时替换本地头与中央目录中的等长文件名。
        let mut duplicated = expected.clone();
        duplicated.insert("1-other".into(), vec![1]);
        duplicated.insert("2-other".into(), vec![2]);
        write(&duplicated);
        let mut bytes = fs::read(&archive).unwrap();
        let offsets = bytes
            .windows(7)
            .enumerate()
            .filter_map(|(i, name)| (name == b"2-other").then_some(i))
            .collect::<Vec<_>>();
        assert_eq!(offsets.len(), 2);
        for i in offsets {
            bytes[i] = b'1';
        }
        fs::write(&archive, bytes).unwrap();
        assert!(rejects(&expected));
    }
}
