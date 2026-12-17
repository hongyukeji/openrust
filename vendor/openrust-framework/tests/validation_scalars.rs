use openrust::{
    contracts::validation::{Factory as _, Validator as _},
    validation::{Data, Factory, RuleSet},
};
use serde_json::{Value, json};

async fn validate(value: Value, rule: &str) -> bool {
    Factory::default()
        .make(
            Data::new(json!({"value":value})).unwrap(),
            RuleSet::parse([("value", rule)]).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap()
        .validate()
        .await
        .is_ok()
}

#[tokio::test]
async fn json_rule_checks_number_syntax_without_requiring_a_finite_float() {
    for (document, expected) in [
        ("1e400", true),
        (r#"{"numbers":[-1e400,1e-99999],"text":"\"1e400"}"#, true),
        ("1e", false),
        ("--1", false),
        ("01e400", false),
        (r#"[1e400,"\ud800"]"#, false),
        (r#"[1e400,"\uD834\uDD1E"]"#, true),
    ] {
        assert_eq!(
            validate(json!(document), "json").await,
            expected,
            "{document}"
        );
    }
    for (depth, expected) in [(127, true), (128, false)] {
        let document = format!("{}1e400{}", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(validate(json!(document), "json").await, expected);
    }
}

#[tokio::test]
async fn scalar_rules_follow_fixed_php_attribute_method_fixtures_and_empty_value_scheduling() {
    let fixture: Value =
        serde_json::from_str(include_str!("reference/validation-scalars.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 199);
    for case in cases {
        let value = case["value"].clone();
        let rule = case["rule"].as_str().unwrap();
        // 非隐式规则跳过空白字符串；夹具记录的是上游属性方法本身的返回值。
        let skipped = value.as_str().is_some_and(|value| {
            value
                .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
                .is_empty()
        });
        let expected = skipped || case["passes"].as_bool().unwrap();
        assert_eq!(
            validate(value.clone(), rule).await,
            expected,
            "{rule}: {value}"
        );
    }
}

#[tokio::test]
async fn date_format_rejects_a_null_byte_even_when_the_format_contains_it() {
    assert!(validate(json!("2026-11-27"), "date_format:Y/m/d,Y-m-d").await);
    assert!(!validate(json!("2026-11-27\u{0}"), "date_format:Y-m-d").await);
    assert!(!validate(json!("2026-11-27\u{0}"), "date_format:Y-m-d\0,Y-m-d").await);
    assert!(!validate(json!("2026-02-30"), "date_format:Y-m-d").await);
    assert!(validate(json!("01"), "date_format:j").await);
}

#[tokio::test]
async fn date_format_uses_php_patterns_without_carbon_iso_expansion() {
    let iso = "2024-02-29T13:00:00+00:00";
    assert!(!validate(json!(iso), "date_format:c").await);
    assert!(validate(json!(iso), r"date_format:c,Y-m-d\TH:i:sP").await);
    assert!(validate(json!("2024 c"), r"date_format:Y \c").await);
    assert!(!validate(json!("2024 c"), "date_format:Y c").await);
}

#[tokio::test]
async fn date_format_requires_padded_minutes_and_seconds() {
    for rule in ["date_format:i", "date_format:s"] {
        assert!(!validate(json!("7"), rule).await, "{rule}");
        assert!(validate(json!("07"), rule).await, "{rule}");
    }
}

#[tokio::test]
async fn date_format_reads_literals_after_numeric_timezone_offsets() {
    for (value, format, passes) in [
        (
            "2026-11-27T12:00:00+00:00LOCAL",
            r"Y-m-d\TH:i:sP\L\O\C\A\L",
            true,
        ),
        (
            "2026-11-27T12:00:00+00:00OTHER",
            r"Y-m-d\TH:i:sP\L\O\C\A\L",
            false,
        ),
        (
            "2026-11-27T12:00:00+00:00-12:00",
            r"Y-m-d\TH:i:sP-H:i",
            true,
        ),
        ("2026-11-27T12:00:00-0330T", r"Y-m-d\TH:i:sO\T", true),
    ] {
        assert_eq!(
            validate(json!(value), &format!("date_format:{format}")).await,
            passes,
            "{value}"
        );
    }
}

#[tokio::test]
async fn date_rule_checks_parsed_calendar_components_before_relative_normalization() {
    for (text, passes) in [
        ("2024-W01-3", true),
        ("2000-01", true),
        ("Jan 2024", true),
        ("31 Dec", false),
        ("2024-060", false),
        ("2024-01-01 24:00", true),
        ("2024-01-01 25:00", false),
        ("2024-01-01 12:00:60", true),
        ("2024-01-01 tomorrow", true),
        ("2024-02-30 -1 day", false),
        ("2024-01-01\0", true),
        ("2024-01-01\0junk", false),
        ("@-1", true),
        ("2024-01-01 UTC UTC", true),
        ("2024-01-01 GMT+0000", true),
        ("2024-01-01 12:00 Europe/Paris", true),
        ("2024-01-01 12:00:00,25", false),
        ("2024-01-01T120000Z", true),
        ("2024-01-01 10:00:00 UTC tomorrow", true),
        ("2024-01-01 today yesterday", true),
        ("2024-01-01 noon", true),
        ("2024-01-01 24:00:00.5", true),
        ("2024-01-01 12:30 p.m.", true),
        ("2024-01-01 UTC (UTC)", true),
        ("2024-W01", true),
    ] {
        assert_eq!(validate(json!(text), "date").await, passes, "{text:?}");
    }
    assert!(validate(json!(20240101), "date").await);
}

#[tokio::test]
async fn date_comparisons_use_each_fields_format_and_compare_fractional_instants() {
    for (value, rules, bound, bound_rule, expected) in [
        (
            "2024/12/30",
            "date_format:Y/m/d|before:bound",
            "31-12-2024",
            "date_format:d-m-Y",
            true,
        ),
        (
            "2024/12/30",
            "date_format:Y/m/d|after:bound",
            "31-12-2024",
            "date_format:d-m-Y",
            false,
        ),
        (
            "2024-12-31 00:00:00.100000",
            "date_format:Y-m-d H:i:s.u|before:bound",
            "2024-12-31 00:00:00.200000",
            "date_format:Y-m-d H:i:s.u",
            true,
        ),
        (
            "2024-12-31T09:00:00+09:00",
            r"date_format:Y-m-d\TH:i:sP|date_equals:bound",
            "2024-12-31T00:00:00+00:00",
            r"date_format:Y-m-d\TH:i:sP",
            true,
        ),
    ] {
        let mut validator = Factory::default()
            .make(
                Data::new(json!({"value":value, "bound":bound})).unwrap(),
                RuleSet::parse([("value", rules), ("bound", bound_rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(
            validator.passes().await.unwrap(),
            expected,
            "{rules}: {value}, {bound}"
        );
    }
}

#[tokio::test]
async fn date_comparison_wildcards_follow_each_rules_parameter_contract() {
    let rows = json!([
        {"start":"2024-06-01", "end":"2024-06-02"},
        {"start":"2024-03-01", "end":"2024-03-02"}
    ]);
    for (attribute, rule, expected) in [
        ("rows.*.end", "after:rows.*.start", true),
        ("rows.*.start", "date_equals:rows.*.start", false),
        ("rows.0.start", "date_equals:rows.0.start", true),
        ("rows.0.start", "date_equals:dates.*", true),
        ("rows.0.end", "after:dates.*", true),
        ("rows.0.start", "after:dates.*", false),
        ("rows.0.start", "after:missing.*", true),
    ] {
        let mut validator = Factory::default()
            .make(
                Data::new(json!({"rows":rows, "dates":{"*":"2024-06-01"}})).unwrap(),
                RuleSet::parse([(attribute, rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{rule}");
    }
}

#[tokio::test]
async fn ascii_and_scalar_rule_absence_nullable_and_required_follow_validation_lifecycle() {
    for (value, expected) in [
        (json!("hello"), true),
        (json!("a\u{0}b"), false),
        (json!("a\u{7f}b"), false),
        (json!("a\t\n\r\u{10}\u{13}b"), true),
        (json!("中文"), false),
        (json!(12), false),
        (json!(false), false),
        (Value::Null, false),
    ] {
        assert_eq!(validate(value, "ascii").await, expected);
    }
    for rule in [
        "ascii",
        "lowercase",
        "uppercase",
        "alpha",
        "alpha_dash:ascii",
        "alpha_num",
        "list",
        "ip",
        "ipv4",
        "ipv6",
        "mac_address",
        "json",
        "hex_color",
        "not_regex:/^foo/",
        "starts_with:foo",
        "ends_with:foo",
        "doesnt_start_with:foo",
        "doesnt_end_with:foo",
    ] {
        let mut missing = Factory::default()
            .make(
                Data::new(json!({})).unwrap(),
                RuleSet::parse([("value", rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        missing.validate().await.unwrap();
        assert!(
            validate(Value::Null, &format!("nullable|{rule}")).await,
            "{rule}"
        );
        assert!(
            !validate(json!(""), &format!("required|{rule}")).await,
            "{rule}"
        );
    }
}

#[tokio::test]
async fn alphabetic_rules_parse_the_ascii_option_from_the_first_csv_field() {
    for name in ["alpha", "alpha_dash", "alpha_num"] {
        for option in ["ascii", r#""ascii""#, r#""ascii","unused,option""#] {
            let rule = format!("{name}:{option}");
            assert!(validate(json!("abc"), &rule).await, "{rule}");
            assert!(!validate(json!("é"), &rule).await, "{rule}");
        }
        assert!(validate(json!("é"), &format!(r#"{name}:other,"ascii""#)).await);
    }
}

#[tokio::test]
async fn ulid_rule_accepts_only_the_fixed_alphabet_and_timestamp_prefix() {
    let alphabet = "0123456789ABCDEFGHJKMNPQRSTVWXYZabcdefghjkmnpqrstvwxyz";
    for byte in b'0'..=b'z' {
        let character = char::from(byte);
        let value = format!("0{character}{}", "0".repeat(24));
        assert_eq!(
            validate(json!(value), "ulid").await,
            alphabet.contains(character),
            "ULID 字符 {character:?}"
        );
    }

    for value in [
        json!("7ZZZZZZZZZZZZZZZZZZZZZZZZZ"),
        json!("00000000000000000000000000"),
    ] {
        assert!(validate(value, "ulid").await);
    }
    for value in [
        json!("80000000000000000000000000"),
        json!("A0000000000000000000000000"),
        json!("0".repeat(25)),
        json!("0".repeat(27)),
        json!(0),
    ] {
        assert!(!validate(value, "ulid").await);
    }
}

#[tokio::test]
async fn unexpected_collection_keys_fit_the_message_budget() {
    let mut validator = Factory::default()
        .make(
            Data::new(json!({"value": vec![false; 1000]})).unwrap(),
            RuleSet::parse([("value", "array_keys:0,1")]).unwrap(),
            [("value.array_keys".into(), ":unexpected".into())].into(),
            Default::default(),
        )
        .unwrap();
    assert!(!validator.passes().await.unwrap());
    let message = validator.errors().first(Some("value"), None);
    assert!(message.starts_with("2, 3, 4, "));
    assert!((4092..=4096).contains(&message.len()));
    assert!(!message.ends_with(", "));
}

#[tokio::test]
async fn array_rules_distinguish_key_presence_and_strict_value_exclusion() {
    for (value, rule, expected) in [
        (json!([null, false]), "array_keys:0,1", true),
        (json!([null, false]), "array_keys:0,0,2", false),
        (json!([null, false]), "required_array_keys:01", false),
        (json!([null, false]), "array_keys:0", false),
        (json!({"01": null}), "array_keys:1", false),
        (json!({"a.b": null}), "required_array_keys:a.b", true),
        (json!({"a":{"b":null}}), "required_array_keys:a.b", false),
        (json!({"01": null}), "in_array_keys:1,01", true),
        (json!({"01": null}), "in_array_keys:1", false),
        (json!({"01": null}), "in_array_keys", false),
        (json!([1]), "contains:01", true),
        (json!([1]), "doesnt_contain:1", true),
        (json!(["1", 2]), "doesnt_contain:1,2", false),
        (json!({"item": "1"}), "contains:1,2", false),
    ] {
        assert_eq!(
            validate(value.clone(), rule).await,
            expected,
            "{rule}: {value}"
        );
    }
}

#[tokio::test]
async fn same_and_different_use_strict_values_and_resolve_each_wildcard_row() {
    for (data, attribute, rule, expected) in [
        (json!({"value":null}), "value", "same:missing", true),
        (json!({"value":null}), "value", "different:missing", true),
        (
            json!({"value":null,"other":null}),
            "value",
            "different:other",
            false,
        ),
        (json!({"value":1,"other":1.0}), "value", "same:other", false),
        (
            json!({"value":1,"other":"1"}),
            "value",
            "different:other",
            true,
        ),
        (
            json!({"value":{"a":1,"b":2},"other":{"b":2,"a":1}}),
            "value",
            "same:other",
            false,
        ),
        (
            json!({"value":1,"other":1,"third":2}),
            "value",
            "same:other,third",
            true,
        ),
        (
            json!({"value":1,"other":1}),
            "value",
            "different:missing,other",
            false,
        ),
        (
            json!({"rows":[{"value":1,"other":1},{"value":2,"other":2}]}),
            "rows.*.value",
            "same:rows.*.other",
            true,
        ),
        (
            json!({"rows":[{"value":1,"other":1},{"value":2,"other":1}]}),
            "rows.*.value",
            "same:rows.*.other",
            false,
        ),
    ] {
        let mut validator = Factory::default()
            .make(
                Data::new(data.clone()).unwrap(),
                RuleSet::parse([(attribute, rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(
            validator.passes().await.unwrap(),
            expected,
            "{attribute} {rule}: {data}"
        );
    }

    let mut validator = Factory::default()
        .make(
            Data::new(json!({"value": 1, "first_choice": 2, "second_choice": 1})).unwrap(),
            RuleSet::parse([("value", "different:first_choice,second_choice")]).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert!(!validator.passes().await.unwrap());
    assert_eq!(
        validator.errors().first(Some("value"), None),
        "The value field and first choice must be different."
    );
}

#[tokio::test]
async fn in_array_distinguishes_escaped_literal_keys_from_nested_paths() {
    for (input, rule, expected) in [
        ("literal", r"in_array:allowed.a\.b", true),
        ("nested", r"in_array:allowed.a\.b", false),
        ("nested", "in_array:allowed.a.b", true),
        ("literal", "in_array:allowed.a.b", false),
        ("nested", "in_array:allowed.*.b", true),
        ("star", r"in_array:allowed.\*", true),
        ("nested", r"in_array:allowed.\*", false),
        ("selected", r"in_array:groups.*.a\.b", true),
        ("nested", r"in_array:groups.*.a\.b", false),
        ("star", r"in_array:groups.*.\*", true),
        ("selected", r"in_array:groups.*.\*", false),
    ] {
        let mut validator = Factory::default()
            .make(
                Data::new(json!({
                    "value": input,
                    "allowed": {"a.b": "literal", "a": {"b": "nested"}, "*": "star"},
                    "groups": [{"a.b": "selected", "a": {"b": "nested"}}, {"*": "star"}]
                }))
                .unwrap(),
                RuleSet::parse([("value", rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(
            validator.passes().await.unwrap(),
            expected,
            "{rule}: {input}"
        );
    }
}

#[tokio::test]
async fn in_array_uses_the_current_rows_index_and_requires_enough_wildcard_indices() {
    let data = Data::new(json!({
        "rows": [
            {"value": "first", "allowed": "first"},
            {"value": "first", "allowed": "second"}
        ]
    }))
    .unwrap();
    let mut validator = Factory::default()
        .make(
            data.clone(),
            RuleSet::parse([("rows.*.value", "in_array:rows.*.allowed")]).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert!(!validator.passes().await.unwrap());
    assert!(
        validator
            .errors()
            .first(Some("rows.0.value"), None)
            .is_empty()
    );
    assert!(
        !validator
            .errors()
            .first(Some("rows.1.value"), None)
            .is_empty()
    );

    let mut validator = Factory::default()
        .make(
            data,
            RuleSet::parse([("rows.*.value", "in_array:rows.*.allowed.*")]).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert!(matches!(
        validator.passes().await,
        Err(openrust::validation::ValidationError::InvalidPath)
    ));
}

#[tokio::test]
async fn distinct_keeps_literal_dot_keys_separate_from_nested_paths() {
    let data = Data::new(json!({
        "rows": [
            {"code.id": "duplicate", "code": {"id": "first"}},
            {"code.id": "duplicate", "code": {"id": "second"}}
        ]
    }))
    .unwrap();
    for (attribute, expected) in [(r"rows.*.code\.id", false), ("rows.*.code.id", true)] {
        let mut validator = Factory::default()
            .make(
                data.clone(),
                RuleSet::parse([(attribute, "distinct:strict")]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{attribute}");
    }
}

#[tokio::test]
async fn distinct_ignore_case_uses_string_matching_only_for_string_inputs() {
    let mut validator = Factory::default()
        .make(
            Data::new(json!({"rows": ["1", 1, "TRUE", true, "CAFÉ", "café", "a", "a\n"]})).unwrap(),
            RuleSet::parse([("rows.*", "distinct:strict,ignore_case")]).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();

    assert!(!validator.passes().await.unwrap());
    for (index, duplicate) in [true, false, false, false, true, true, true, false]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            validator.errors().has(format!("rows.{index}").as_str()),
            duplicate,
            "rows.{index}"
        );
    }
}

#[tokio::test]
async fn uuid_versions_use_the_fixed_uuid_codec_and_check_variant() {
    for (value, rule, expected) in [
        ("550e8400e29b41d4a716446655440000", "uuid", false),
        ("550e8400e29b41d4a716446655440000", "uuid:4", true),
        ("{550e8400-e29b-41d4-a716-446655440000}", "uuid:4", true),
        (
            "URN:UUID:550E8400-E29B-41D4-A716-446655440000",
            "uuid:4",
            true,
        ),
        ("550e8400e29b41d4a716446655440000", "uuid:7", false),
        ("550e8400e29b41d4c716446655440000", "uuid:4", false),
        ("00000000000000000000000000000000", "uuid:nil", true),
        ("{ffffffff-ffff-ffff-ffff-ffffffffffff}", "uuid:max", true),
        ("ffffffffffffffffffffffffffffffff", "uuid:0", false),
        ("550e8400-e29b-91d4-a716-446655440000", "uuid:9", false),
    ] {
        assert_eq!(
            validate(json!(value), rule).await,
            expected,
            "{rule}: {value}"
        );
    }
}

#[tokio::test]
async fn timezone_rules_distinguish_region_country_and_backward_compatible_identifiers() {
    for (identifier, rule, expected) in [
        ("UTC", "timezone", true),
        ("UTC", "timezone:utc", true),
        ("Etc/UTC", "timezone:utc", false),
        ("Etc/UTC", "timezone:all_with_bc", true),
        ("US/Eastern", "timezone", false),
        ("US/Eastern", "timezone:all_with_bc", true),
        ("America/New_York", "timezone:america", true),
        ("America/New_York", r#"timezone:"per_country","us""#, true),
        ("America/New_York", "timezone:per_country,ca", false),
        ("america/new_york", "timezone:america", false),
        ("America/Coyhaique", "timezone:per_country,cl", true),
        ("Europe/Paris", "timezone:america", false),
    ] {
        assert_eq!(
            validate(json!(identifier), rule).await,
            expected,
            "{rule}: {identifier}"
        );
    }
}

#[tokio::test]
async fn address_rules_check_mac_separators_and_ip_families() {
    for (value, rule, expected) in [
        ("00:11:22:aa:BB:55", "mac_address", true),
        ("00-11-22-aa-BB-55", "mac_address", true),
        ("0011.22aa.BB55", "mac_address", true),
        ("001122334455", "mac_address", false),
        ("00:11-22:33:44:55", "mac_address", false),
        ("00:11:22:33:44:55\n", "mac_address", false),
        (" 00:11:22:33:44:55", "mac_address", false),
        ("00:11:22:33:44:55:66:77", "mac_address", false),
        ("192.0.2.1", "ip", true),
        ("192.0.2.1", "ipv4", true),
        ("192.0.2.1", "ipv6", false),
        ("192.000.2.1", "ipv4", false),
        ("::ffff:192.0.2.1", "ip", true),
        ("::ffff:192.0.2.1", "ipv4", false),
        ("::ffff:192.0.2.1", "ipv6", true),
        ("fe80::1%3", "ip", false),
        ("[2001:db8::1]", "ipv6", false),
    ] {
        assert_eq!(
            validate(json!(value), rule).await,
            expected,
            "{rule}: {value:?}"
        );
    }
}

#[tokio::test]
async fn digit_message_parameters_and_json_recursion_limits_are_observable() {
    for (rule, message) in [
        ("digits:3", "The value field must be 3 digits."),
        (
            "starts_with:foo,bar",
            "The value field must start with one of the following: foo, bar.",
        ),
        (
            "ends_with:foo,bar",
            "The value field must end with one of the following: foo, bar.",
        ),
        (
            "digits_between:2,4",
            "The value field must be between 2 and 4 digits.",
        ),
        (
            "max_digits:3",
            "The value field must not have more than 3 digits.",
        ),
        (
            "min_digits:3",
            "The value field must have at least 3 digits.",
        ),
        (
            "decimal:1,3",
            "The value field must have 1-3 decimal places.",
        ),
    ] {
        let mut validator = Factory::default()
            .make(
                Data::new(json!({"value":"wrong"})).unwrap(),
                RuleSet::parse([("value", rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert!(validator.validate().await.is_err());
        assert_eq!(validator.errors().first(Some("value"), None), message);
    }
    assert!(
        validate(
            json!(format!("{}0{}", "[".repeat(127), "]".repeat(127))),
            "json"
        )
        .await
    );
    assert!(
        !validate(
            json!(format!("{}0{}", "[".repeat(128), "]".repeat(128))),
            "json"
        )
        .await
    );
    for rule in ["digits", "digits_between:1", "decimal:broken"] {
        assert!(RuleSet::parse([("value", rule)]).is_err());
    }
}

#[tokio::test]
async fn negative_pattern_and_affix_rules_preserve_messages_and_parameter_failures() {
    for (rule, input, message) in [
        (
            "not_regex:/foo/",
            "food",
            "The value field format is invalid.",
        ),
        (
            "doesnt_start_with:foo,bar",
            "food",
            "The value field must not start with one of the following: foo, bar.",
        ),
        (
            "doesnt_end_with:foo,bar",
            "afoo",
            "The value field must not end with one of the following: foo, bar.",
        ),
        ("lowercase", "FOO", "The value field must be lowercase."),
        ("uppercase", "foo", "The value field must be uppercase."),
    ] {
        let mut validator = Factory::default()
            .make(
                Data::new(json!({"value": input})).unwrap(),
                RuleSet::parse([("value", rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert!(validator.validate().await.is_err());
        assert_eq!(validator.errors().first(Some("value"), None), message);
    }
    for rule in ["not_regex", "not_regex:/[/", "not_regex:/foo/z"] {
        assert!(RuleSet::parse([("value", rule)]).is_err(), "{rule}");
    }
    // 管道分隔属于规则字符串语法；正则内部的管道通过独立 Rule 传入。
    let mut validator = Factory::default()
        .make(
            Data::new(json!({"value":"bar"})).unwrap(),
            RuleSet::new()
                .field(
                    "value",
                    [openrust::validation::Rule::parse("not_regex:/foo|bar/").unwrap()],
                )
                .unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert!(validator.validate().await.is_err());
}

#[tokio::test]
async fn numeric_divisor_guards_and_missing_parameters_fail_explicitly() {
    for rule in [
        "multiple_of",
        "date_format",
        "array_keys",
        "in_array",
        "same",
        "different",
        "before",
        "before_or_equal",
        "after",
        "after_or_equal",
        "date_equals",
        "gt",
        "lt",
        "gte",
        "lte",
        "timezone:invalid",
        "timezone:per_country",
        "timezone:per_country,USA",
    ] {
        assert!(RuleSet::parse([("value", rule)]).is_err(), "{rule}");
    }
    for (value, rule) in [("1e1001", "multiple_of:2"), ("2", "multiple_of:1e1001")] {
        let mut validator = Factory::default()
            .make(
                Data::new(json!({"value":value})).unwrap(),
                RuleSet::parse([("value", rule)]).unwrap(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert!(matches!(
            validator.validate().await,
            Err(openrust::validation::ValidationError::Execution { .. })
        ));
    }
}
