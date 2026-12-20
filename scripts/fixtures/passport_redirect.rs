//! 下载并验证 Passport 重定向协议的固定 PHP 参考源。只写入显式给定的输出目录。
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Cursor},
    path::{Component, Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn fetch(url: &str) -> Result<Vec<u8>> {
    let output = Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "60",
            "--retry",
            "2",
            "--user-agent",
            "OpenRust-Passport-reference",
            "--",
            url,
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "下载失败 {url}，{}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output.stdout)
}
fn verify(bytes: &[u8], expected: &str) -> Result<()> {
    if hex::encode(Sha256::digest(bytes)) != expected {
        return Err("固定参考源 SHA-256 不符".into());
    }
    Ok(())
}
// 只解包普通文件，去掉发行包的顶层目录。拒绝跨平台的绝对路径和父级引用。
fn relative(name: &str) -> Result<PathBuf> {
    if name.contains(['\\', ':']) || name.split('/').any(|s| s == "..") {
        return Err(format!("无效归档路径 {name}").into());
    }
    let mut parts = Path::new(name).components();
    if !matches!(parts.next(), Some(Component::Normal(_))) {
        return Err(format!("未找到归档根目录 {name}").into());
    }
    Ok(parts.collect())
}
fn unpack(data: &[u8], dest: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    for i in 0..archive.len() {
        let mut item = archive.by_index(i)?;
        let name = relative(&item.name()?)?;
        if name.as_os_str().is_empty() {
            continue;
        }
        let file = dest.join(name);
        if item.is_dir() {
            fs::create_dir_all(&file)?;
        } else {
            fs::create_dir_all(file.parent().unwrap())?;
            io::copy(&mut item, &mut fs::File::create_new(file)?)?;
        }
    }
    Ok(())
}
fn archive_url<'a>(index: &'a Value, package: &str, pin: &Value) -> Result<&'a str> {
    let selected = index["packages"][package]
        .as_array()
        .ok_or("未找到包")?
        .iter()
        .find(|item| {
            item["version"]
                .as_str()
                .is_some_and(|v| v.strip_prefix('v').unwrap_or(v) == pin["version"])
        })
        .ok_or("未找到固定版本")?;
    if selected["dist"]["reference"].as_str().is_none()
        || selected["dist"]["reference"] != pin["reference"]
    {
        return Err("发行包提交与固定版本不符".into());
    }
    selected["dist"]["url"]
        .as_str()
        .ok_or_else(|| "发行包缺少下载地址".into())
}
fn prepare(reference: &Path, out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    if fs::read_dir(out)?.next().is_some() {
        return Err("请使用空目录，避免覆盖已有文件".into());
    }
    for name in [
        "redirect-input.json",
        "league-sha256.json",
        "php-vendor-sha256.json",
    ] {
        fs::copy(reference.join(name), out.join(name))?;
    }
    fs::copy(reference.join("oracle.php.stub"), out.join("oracle.php"))?;
    let upstream = out.join("upstream");
    fs::create_dir(&upstream)?;
    let sources: BTreeMap<String, String> =
        serde_json::from_slice(&fs::read(out.join("league-sha256.json"))?)?;
    for (name, digest) in sources {
        let data = fetch(&format!(
            "https://raw.githubusercontent.com/thephpleague/oauth2-server/9d2f6fc0a0b5aa1bb02506971d3a4ecff2c6526c/{name}"
        ))?;
        verify(&data, &digest)?;
        fs::write(
            upstream.join(format!("league__{}", name.replace('/', "__"))),
            data,
        )?;
    }
    let packages: BTreeMap<String, Value> =
        serde_json::from_slice(&fs::read(out.join("php-vendor-sha256.json"))?)?;
    for (package, pin) in packages {
        let index: Value = serde_json::from_slice(&fetch(&format!(
            "https://repo.packagist.org/p2/{package}.json"
        ))?)?;
        let data = fetch(archive_url(&index, &package, &pin)?)?;
        verify(&data, pin["sha256"].as_str().ok_or("缺少固定摘要")?)?;
        unpack(
            &data,
            &out.join("php-vendor").join(package.replace('/', "__")),
        )?;
    }
    Ok(())
}
fn main() -> Result<()> {
    let [out]: [_; 1] = env::args_os()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "用法：passport-redirect OUTPUT_DIR")?;
    let reference = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/openrust-passport/tests/reference/redirect");
    prepare(&reference, Path::new(&out))?;
    println!("Passport 重定向参考源校验完成");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_paths() {
        assert_eq!(
            relative("project-123/src/a.php").unwrap(),
            Path::new("src/a.php")
        );
        for name in [
            "/bad",
            "../a",
            "root/a/../b",
            r"root\..\file",
            "C:/file",
            "root/C:/file",
        ] {
            assert!(relative(name).is_err(), "{name}");
        }
    }
    #[test]
    fn fixed_digest() {
        let expected = hex::encode(Sha256::digest(b"source"));
        verify(b"source", &expected).unwrap();
        assert!(verify(b"modified", &expected).is_err());
    }
    #[test]
    fn fixed_reference() {
        let index = serde_json::json!({"packages":{"league/uri":[{"version":"v7.5.1","dist":{"reference":"abc","url":"https://example.test/file"}}]}});
        let mut pin = serde_json::json!({"version":"7.5.1","reference":"abc"});
        assert_eq!(
            archive_url(&index, "league/uri", &pin).unwrap(),
            "https://example.test/file"
        );
        pin["reference"] = "different".into();
        assert!(archive_url(&index, "league/uri", &pin).is_err());
        pin["version"] = "7.5.0".into();
        assert!(archive_url(&index, "league/uri", &pin).is_err());
    }
}
