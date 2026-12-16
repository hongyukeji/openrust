use std::{fs, path::Path};

pub(crate) fn cargo_fixture(root: &Path, name: &str) {
    let manifest = root.join("Cargo.toml");
    let source = fs::read_to_string(&manifest).unwrap();
    fs::write(manifest, format!("{source}\n[workspace]\n")).unwrap();
    let lock = format!("version = 4\n\n[[package]]\nname = {name:?}\nversion = \"0.0.0\"\n");
    fs::write(root.join("Cargo.lock"), lock).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/lib.rs"), "").unwrap();
}
