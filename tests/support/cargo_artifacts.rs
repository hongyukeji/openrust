//! 通过 Cargo 返回的清单定位本次构建的产物，避免误用缓存内其他版本的二进制。
use acceptance::{Scratch, run, source, target_dir};
use serde_json::Value;
use std::{fs, path::PathBuf};
pub fn build(args: &[&str]) -> Vec<Value> {
    let temp = Scratch::new("cargo-artifacts");
    let file = temp.path().join("cargo.jsonl");
    let mut cmd = acceptance::cargo();
    cmd.current_dir(source())
        .args(args)
        .args(["--locked", "--message-format=json-render-diagnostics"])
        .stdout(fs::File::create_new(&file).unwrap());
    assert!(run(&mut cmd, 600).success());
    fs::read_to_string(file)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["reason"] == "compiler-artifact")
        .collect()
}
pub fn binary(artifacts: &[Value], name: &str) -> PathBuf {
    let mut items = artifacts
        .iter()
        .filter(|a| a["target"]["name"] == name)
        .filter_map(|a| a["executable"].as_str());
    let file = PathBuf::from(items.next().unwrap()).canonicalize().unwrap();
    assert!(file.starts_with(target_dir()) && items.next().is_none());
    file
}
