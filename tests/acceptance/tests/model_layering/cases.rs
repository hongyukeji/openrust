use super::*;
const BASE: &str = include_str!("base.rs.stub");
const BOTH: &str = r#""two_factor_secret", "two_factor_recovery_codes""#;
fn fortify() -> String {
    BASE.replace(
        "pub(crate) struct User",
        "#[derive(Clone)] pub(crate) struct User",
    )
    .replace(
        r#".hidden(&["password"])"#,
        &format!(r#".hidden(&["password", {BOTH}])"#),
    ) + TWO_FACTOR
        + PASSKEYS
}
fn user() -> String {
    fs::read_to_string(acceptance::source().join("app/models/user.rs")).unwrap()
}

#[test]
fn first_fortify_install_on_shipped_user() {
    let source = user();
    let tail = ")]\n#[derive(openrust::auth::Authenticatable)]";
    let result = source.replace(tail, &format!("hidden = [{BOTH}],{tail}")) + TWO_FACTOR + PASSKEYS;
    installed(&result, "fortify").unwrap();
    delta(&source, &result, "fortify").unwrap();
    assert!(
        delta(
            &source,
            &result.replace("pub name: String", "pub other: String"),
            "fortify"
        )
        .is_err()
    );
}
#[test]
fn declared_hidden_columns_belong_to_user() {
    let source = r#"#[model(hidden = ["legacy"])] pub(crate) struct User { id: u64 }"#;
    let result =
        source.replace("\"legacy\"", &format!("\"legacy\", {BOTH}")) + TWO_FACTOR + PASSKEYS;
    model(source).unwrap();
    delta(source, &result, "fortify").unwrap();
    installed(&result, "fortify").unwrap();
    for wrong in [
        result.replace("hidden", "fillable"),
        result.replace("struct User", "struct Other"),
        result.replace("hidden =", "hidden = [], hidden ="),
    ] {
        assert!(installed(&wrong, "fortify").is_err());
    }
    assert!(delta(source, &result.replace("legacy", "other"), "fortify").is_err());
}
#[test]
fn default_model_stub_and_published_actions() {
    let root = acceptance::source();
    model(&user()).unwrap();
    model(&fs::read_to_string(root.join(super::super::STUB)).unwrap()).unwrap();
    let resources =
        fs::read_to_string(root.join("vendor/openrust-fortify/src/resources.rs")).unwrap();
    assert!(!resources.contains("\"app/models/"));
    for name in [
        "create_new_user",
        "reset_user_password",
        "update_user_password",
        "update_user_profile_information",
    ] {
        assert!(resources.contains(&format!("\"app/actions/fortify/{name}.rs\"")))
    }
}
#[test]
fn storage_and_workflows_outside_model() {
    model(&format!(
        "{BASE}// Db::connection and .table() are documentation\n"
    ))
    .unwrap();
    for code in [
        "Db::connection(None)",
        r#"x.table("users")"#,
        "x.transaction(work)",
        "x.encrypt(value)",
        "Event::dispatch(event)",
        "Hash::make(password)",
    ] {
        assert!(
            model(&format!("{BASE}fn injected() {{ {code}; }}")).is_err(),
            "{code}"
        );
    }
}
#[test]
fn character_literals_do_not_mask_calls() {
    for literal in [r#"'\"'"#, r#"'"'"#, r"'\\'", "'中'", r#"b'"'"#] {
        assert!(model(&format!(r#"{BASE}fn injected() {{ let quote = {literal}; Db::connection(None).table("users"); }}"#)).is_err(),"{literal}");
    }
    model(&format!(r###"{BASE}fn text() {{ let quote = '"'; let escaped = '\\'; let text = r##"Db::connection // text"##; }}"###)).unwrap();
}
#[test]
fn nested_comments() {
    model(&format!(
        "{BASE}/* 外层 /* 内层 */ Db::connection(None).table(\"users\"); */"
    ))
    .unwrap();
    assert!(
        model(&format!(
            "{BASE}/* 外层 /* 内层 */ 注释 */ fn bad() {{ Db::connection(None); }}"
        ))
        .is_err()
    );
}
#[test]
fn phase_owns_edits() {
    for (phase, capability) in CAPABILITIES {
        let result = format!("{BASE}{capability}");
        delta(BASE, &result, phase).unwrap();
        delta(&result, &result, phase).unwrap();
        assert!(
            delta(
                BASE,
                &format!("{result}fn injected() {{ db.table(\"users\"); }}"),
                phase
            )
            .is_err()
        );
        assert!(delta(BASE, &result.replace("\"custom\"", "\"changed\""), phase).is_err());
    }
    delta(BASE, &fortify(), "fortify").unwrap();
}
#[test]
fn existing_storage_code_is_preserved() {
    let custom = format!("{BASE}fn legacy() {{ Db::connection(None).table(\"legacy\"); }}");
    delta(&custom, &format!("{custom}{SANCTUM}"), "sanctum").unwrap();
    assert!(delta(&custom, &format!("{BASE}{SANCTUM}"), "sanctum").is_err());
}
#[test]
fn required_capabilities() {
    for (phase, result) in [
        ("sanctum", format!("{BASE}{SANCTUM}")),
        ("passport", format!("{BASE}{PASSPORT}")),
        ("fortify", fortify()),
    ] {
        assert!(installed(BASE, phase).is_err());
        installed(&result, phase).unwrap();
    }
}
fn plain() -> String {
    fortify().replace(
        &format!(r#".hidden(&["password", {BOTH}])"#),
        r#".hidden(&["password"])"#,
    )
}
fn reject(wrong: &str) {
    assert!(installed(wrong, "fortify").is_err());
    assert!(delta(BASE, wrong, "fortify").is_err());
}
#[test]
fn fillable_is_not_hidden() {
    reject(&plain().replace(
        r#".fillable(&["name"])"#,
        &format!(r#".fillable(&["name", {BOTH}])"#),
    ));
}
#[test]
fn unrelated_hidden_is_not_metadata() {
    let plain = plain();
    for wrong in [
 format!("{plain}fn fields() {{ hidden(&[{BOTH}]); }}"),
 format!("{plain}struct Other; impl Model for Other {{ fn metadata() {{ hidden(&[{BOTH}]); }} }}"),
 plain.replace("static METADATA:",&format!("static UNUSED: ModelMetadata = ModelMetadata::new(\"unused\").hidden(&[{BOTH}]); static METADATA:")),
 fortify().replace(";\n        &METADATA",".hidden(&[\"password\"]);\n        &METADATA"),
 ]{reject(&wrong)}
}
#[test]
fn strings_raw_strings_and_lifetimes() {
    let custom = format!(
        r##"{BASE}fn urls<'a>(x: &'a str) -> &'a str {{ let a = "https://example.test"; let b = r#"Db::table // text"#; x }}"##
    );
    delta(&custom, &format!("{custom}{SANCTUM}"), "sanctum").unwrap();
    assert!(
        delta(
            &custom,
            &(custom.replace("example.test", "changed.test") + SANCTUM),
            "sanctum"
        )
        .is_err()
    );
    installed(
        &fortify().replace("\"two_factor_secret\"", r##"r#"two_factor_secret"#"##),
        "fortify",
    )
    .unwrap();
}
#[test]
fn foreign_duplicate_and_invalid_syntax() {
    assert!(delta(BASE, &format!("{BASE}{PASSPORT}"), "sanctum").is_err());
    assert!(delta(BASE, &format!("{BASE}{SANCTUM}{SANCTUM}"), "sanctum").is_err());
    assert!(model(&format!("{BASE}fn invalid( {{")).is_err());
}

#[test]
fn private_fields_cannot_be_exposed_or_retyped() {
    let expected = fortify_input(&user());
    let result = expected.clone() + TWO_FACTOR + PASSKEYS;
    delta(&expected, &result, "fortify").unwrap();
    for wrong in [
        result.replace("#[serde(skip)]", ""),
        result.replace(
            "pub two_factor_secret: Option<String>",
            "pub two_factor_secret: String",
        ),
        result.replace("pub two_factor_confirmed_at", "pub published_at"),
        result.replace("pub two_factor_recovery_codes", "pub public_recovery_codes"),
    ] {
        assert!(delta(&expected, &wrong, "fortify").is_err());
    }
}
