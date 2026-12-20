use serde_json::{Value, json};
pub(super) fn check(spec: &Value) {
    let paths = &spec["paths"];
    let form = &paths["/blog-articles"]["post"]["requestBody"]["content"]["application/json"]["schema"]
        ["properties"];
    let child = &form["references"]["items"]["properties"];
    assert!(form.get("$display").is_none());
    for path in ["/blog-articles", "/blog-articles/{record}"] {
        let data = &paths[path]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["properties"]["data"];
        assert_eq!(
            data.get("items").unwrap_or(data)["properties"]["$display"]["readOnly"],
            true
        );
    }
    for (key, attr, expected) in [
        ("visited_on", "format", json!("date")),
        ("leaving_on", "x-admin-after-or-equal", json!("visited_on")),
        ("alert_until", "x-admin-after-or-equal", json!("alert_time")),
        (
            "formatted",
            "x-admin-delta",
            json!({"maxBytes":65535,"maxOps":1024,"formats":["bold","italic","underline","strike"]}),
        ),
        (
            "settings_text",
            "contentMediaType",
            json!("application/json"),
        ),
        ("instructions", "uniqueItems", json!(true)),
        (
            "instructions",
            "items",
            json!({"type":"string","minLength":1,"maxLength":500}),
        ),
        ("attributes", "x-admin-unique-keys", json!(true)),
        ("weighting", "minimum", json!(-10)),
        ("weighting", "maximum", json!(10)),
        ("glyph", "x-admin-control", json!("icon_picker")),
        (
            "glyph",
            "enum",
            json!(["roles", "settings", "articles", null]),
        ),
        ("origin_code", "const", json!("backoffice")),
        ("origin_code", "default", json!("backoffice")),
        ("password", "writeOnly", json!(true)),
        ("password", "x-admin-max-bytes", json!(72)),
        ("password", "x-admin-control", json!("password")),
        (
            "password",
            "x-admin-write",
            json!("blog.article.fields.password.write"),
        ),
        ("region_code", "enum", json!(["0101", "0202", null])),
        ("region_code", "x-enum-labels", json!(["一街", "二街"])),
        ("market", "enum", json!(["hz", "cn", "zj", null])),
        ("shade", "pattern", json!("^#[a-fA-F0-9]{6}$")),
        ("cost", "x-currency", json!("CNY")),
        ("cost", "x-decimal-places", json!(2)),
        ("weight", "x-decimal-places", json!(5)),
    ] {
        assert_eq!(form[key][attr], expected, "{key}.{attr}");
    }
    for name in ["instructions", "keywords"] {
        assert_eq!(form[name]["type"], json!(["array", "null"]));
        assert_eq!(form[name]["maxItems"], 2);
    }
    assert_eq!(form["attributes"]["items"]["maxItems"], 2);
    for field in [form, child] {
        assert_eq!(
            field["formats"]["items"]["enum"],
            json!(["pdf", "epub", "txt"])
        );
    }
    assert_eq!(form["formats"]["maxItems"], 2);
    assert_eq!(child["expires_at"]["x-admin-after-or-equal"], "verified_at");
    assert_eq!(child["until_time"]["x-admin-after-or-equal"], "from_time");
    assert_eq!(child["stars"]["minimum"], 1);
    assert_eq!(child["stars"]["maximum"], 5);
    assert_eq!(child["stars"]["type"], json!(["integer", "null"]));
    assert_eq!(
        child["progress"]["x-percent"],
        json!({"minimum":0,"maximum":100})
    );
    assert_eq!(
        form["catalog"]["x-admin-control"]["tree_select"],
        json!([["art", "book"], ["design", "art"]])
    );
    assert_eq!(
        form["market"]["x-admin-control"]["cascader"],
        json!([["hz", "zj"], ["zj", "cn"]])
    );
    assert_eq!(
        form["region_code"]["x-admin-control"]["region"],
        json!([["0101", "01"], ["0202", "02"]])
    );
    assert_eq!(
        form["region_code"]["x-admin-region-options"][0],
        json!(["01", "北区"])
    );
    for (path, op) in paths.as_object().unwrap() {
        if path.starts_with("/blog-articles/{") && op.get("patch").is_some() {
            let properties =
                op["patch"]["requestBody"]["content"]["application/json"]["schema"]["properties"]
                    .as_object()
                    .unwrap();
            assert!(!properties.contains_key("origin_code"));
        }
    }
    for (field, kind) in [("cellphone", "mobile"), ("citizen", "id_card")] {
        assert_eq!(form[field]["x-admin-control"], kind);
        for action in ["read", "write"] {
            assert_eq!(
                form[field][format!("x-admin-{action}")],
                format!("blog.article.fields.{field}.{action}")
            );
        }
    }
    assert!(
        form["cost"]["type"]
            .as_array()
            .unwrap()
            .contains(&json!("string"))
    );
    let instant = &child["verified_at"];
    assert_eq!(instant["format"], "date-time");
    for (schema, valid, invalid) in [
        (&form["alert_time"], "23:59:59", "24:00:00"),
        (instant, "2024-02-29T23:59:59Z", "2024-02-29T23:59:59+00:00"),
    ] {
        let pattern = schema["pattern"].as_str().unwrap();
        let rule = regex::Regex::new(&format!("^(?:{pattern})$")).unwrap();
        assert!(rule.is_match(valid) && !rule.is_match(invalid));
    }
}
