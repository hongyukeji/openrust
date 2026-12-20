//! 对生成模型和安装前后差异做语法检查，允许已有业务代码原样保留。
use super::syntax::{SENSITIVE, analyze};
use serde_json::Value;
use std::{fs, path::Path, sync::LazyLock};
const SANCTUM: &str =
    r#"#[openrust::extension("sanctum")] impl openrust::sanctum::HasApiTokens for User {}"#;
const PASSPORT: &str = r#"#[openrust::extension("passport")] impl openrust_passport::HasApiTokens for User { fn get_provider_name(&self) -> &str { "users" } }"#;
const TWO_FACTOR: &str = r#"#[openrust::extension("fortify")] impl openrust_fortify::TwoFactorAuthenticatable for User {}"#;
const PASSKEYS: &str = r#"#[openrust::extension("fortify")] impl openrust_fortify::passkeys::PasskeyAuthenticatable for User {}"#;
const CAPABILITIES: [(&str, &str); 4] = [
    ("sanctum", SANCTUM),
    ("passport", PASSPORT),
    ("fortify", TWO_FACTOR),
    ("fortify", PASSKEYS),
];

type Check = Result<(), String>;
fn tokens(fragment: &str) -> Vec<Value> {
    analyze(fragment, false).unwrap()["tokens"]
        .as_array()
        .unwrap()
        .clone()
}
fn remove(sequence: &mut Vec<Value>, fragment: &str) -> usize {
    let pattern = tokens(fragment);
    let mut count = 0;
    while let Some(i) = sequence.windows(pattern.len()).position(|s| s == pattern) {
        sequence.drain(i..i + pattern.len());
        count += 1;
    }
    count
}
pub fn model(source: &str) -> Check {
    let source = source
        .replace("{{model}}", "LayeringStub")
        .replace("{{table_reference}}", "\"layering_stubs\"")
        .replace("{{table}}", "layering_stubs")
        .replace("{{connection}}", "");
    let parsed = analyze(&source, true)?;
    let code = parsed["code_tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    static FORBIDDEN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"\b(?:Db|DB|DatabaseManager|Transaction|Connection)\b|",
            r"\.\s*(?:table|transaction|lock_for_update|refresh_for_update)\s*\(|",
            r"\b(?:encrypt|decrypt|dispatch)\s*\(|\bHash\s*:\s*:\s*make\s*\("
        ))
        .unwrap()
    });
    if let Some(found) = FORBIDDEN.find(&code) {
        return Err(format!("生成模型混入存储或业务编排：{}", found.as_str()));
    }
    if parsed["declared_user"] != true
        && !(code.contains("ModelState") && code.contains("impl Model for"))
    {
        return Err("缺少模型映射".into());
    }
    Ok(())
}
fn hidden(data: &Value, key: &str) -> usize {
    data["hidden"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| **v == key)
        .count()
}
// 真实安装仅允许在默认 User 结构体开头插入这三个跳过序列化的字段。
// 用期望源码与产物对比，不能从任意位置删除相同 token 来放行改动。
pub fn fortify_input(source: &str) -> String {
    let expected = r#"pub struct User {
    #[serde(skip)]
    pub two_factor_secret: Option<String>,
    #[serde(skip)]
    pub two_factor_recovery_codes: Option<String>,
    #[serde(skip)]
    pub two_factor_confirmed_at: Option<openrust::time::Timestamp>,"#;
    assert_eq!(source.matches("pub struct User {").count(), 1);
    source.replacen("pub struct User {", expected, 1)
}
pub fn delta(before: &str, after: &str, phase: &str) -> Check {
    let old = analyze(before, true)?;
    let new = analyze(after, true)?;
    let mut left = old["normalized"].as_array().unwrap().clone();
    let mut right = if old["hidden_found"] == false && !new["without_inserted_hidden"].is_null() {
        &new["without_inserted_hidden"]
    } else {
        &new["normalized"]
    }
    .as_array()
    .unwrap()
    .clone();
    for key in SENSITIVE {
        let (a, b) = (hidden(&old, key), hidden(&new, key));
        if a > b || (a != b && phase != "fortify") {
            return Err(format!("{phase} 不允许更改隐藏列 {key}"));
        }
    }
    for (owner, block) in CAPABILITIES
        .into_iter()
        .chain([("fortify", "#[derive(Clone)]")])
    {
        let a = remove(&mut left, block);
        let b = remove(&mut right, block);
        if b > 1 || a > b || (a != b && owner != phase) {
            return Err(format!("{phase} 重复、删除或越界写入能力：{block}"));
        }
    }
    if left != right {
        return Err(format!("{phase} 改变了约定接入之外的模型代码"));
    }
    Ok(())
}
pub fn installed(source: &str, phase: &str) -> Check {
    let data = analyze(source, true)?;
    let mut all = data["tokens"].as_array().unwrap().clone();
    for (owner, block) in CAPABILITIES {
        if owner == phase && remove(&mut all, block) != 1 {
            return Err(format!("能力缺少或重复：{block}"));
        }
    }
    if phase == "fortify" {
        if data["declared_user"] != true
            && remove(
                &mut all,
                "#[derive(Clone)] pub(crate) struct User(ModelState);",
            ) != 1
        {
            return Err("默认 User 缺少 Clone".into());
        }
        if data["hidden_found"] != true || SENSITIVE.iter().any(|key| hidden(&data, key) != 1) {
            return Err("User 实际返回的 hidden 缺少双因素隐藏字段或字段重复".into());
        }
    }
    Ok(())
}
pub fn actions(root: &Path) {
    let read =
        |name: &str| fs::read_to_string(root.join("app/actions/fortify").join(name)).unwrap();
    let actions =
        fs::read_to_string(root.join("vendor/openrust-fortify/src/starter/password_actions.rs"))
            .unwrap();
    let helper = actions
        .split_once("pub async fn save_password<")
        .unwrap()
        .1
        .split_once("pub async fn save_password_in_transaction")
        .unwrap()
        .0;
    assert!(helper.contains("Hash::make"));
    let parsed = analyze(&read("create_new_user.rs"), true).unwrap();
    assert_eq!(
        remove(
            &mut parsed["code_tokens"].as_array().unwrap().clone(),
            "<User as Model>::create"
        ),
        1
    );
    for (name, needle) in [
        ("reset_user_password.rs", "save_password"),
        ("update_user_password.rs", "save_password"),
        ("create_new_user.rs", "Hash::make"),
        ("mod.rs", "openrust_fortify::starter::save_password("),
        (
            "update_user_profile_information.rs",
            "send_email_verification_notification",
        ),
    ] {
        assert!(read(name).contains(needle), "{name} 缺少 {needle}");
    }
}

#[path = "cases.rs"]
mod cases;
