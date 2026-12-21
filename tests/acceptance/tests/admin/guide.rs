//! 从当前或旧版指南提取独立宿主实际使用的配置与页面。
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};
pub fn customize(root: &Path, component: bool) {
    let doc = fs::read_to_string(root.join("docs/zh-Hans/packages/admin.md")).unwrap();
    let section = doc.split_once("{#pages}").unwrap().1;
    let example = |delimiter: &str| {
        section
            .split_once(delimiter)
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0
    };
    let fragment = |prefix: &str| section.split('`').find(|v| v.starts_with(prefix)).unwrap();
    let mut page = example("```rust\n").to_owned();
    if component {
        let block = fragment("Block::Component {");
        assert_eq!(page.matches("vec![Block::Details").count(), 1);
        page = page.replace(
            "vec![Block::Details",
            &format!("vec![{block}, Block::Details"),
        );
        fs::write(root.join("public/admin-components.js"), example("```js\n")).unwrap();
    }
    File::create_new(root.join("app/briefing.rs"))
        .unwrap()
        .write_all(page.as_bytes())
        .unwrap();
    writeln!(
        File::options()
            .append(true)
            .open(root.join("app/mod.rs"))
            .unwrap(),
        "\nmod briefing;"
    )
    .unwrap();
    let theme = fragment("values.insert(\"admin\"");
    let config = root.join("config/mod.rs");
    let code = fs::read_to_string(&config).unwrap();
    assert_eq!(code.matches("    Ok(values)").count(), 1);
    fs::write(
        config,
        code.replace("    Ok(values)", &format!("    {theme}\n    Ok(values)")),
    )
    .unwrap();
}
