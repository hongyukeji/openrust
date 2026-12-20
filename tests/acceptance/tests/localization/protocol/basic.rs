use super::*;

#[test]
fn deepl_and_libretranslate() {
    let suite = Suite::new();
    let options = json!({"api_key_env":"TRANSLATE_TEST_KEY"});
    let deep = suite.profile("deepl", "/deep", patch(&options, json!({"plan":"free"})));
    let mut auto = Case::new(
        "/deep/v2/translate",
        json!({"text":[ORIGINAL],"target_lang":"EN-GB"}),
        json!({"translations":[{"text":TEXT,"detected_source_language":"FR"}]}),
    );
    auto.auth = Some(format!("DeepL-Auth-Key {KEY}"));
    let deep = Driver {
        target: "en-GB",
        ..Driver::new(&suite, deep, auto)
    };
    deep.auto(translated(Some("fr")));
    deep.request(
        &suite.profile("deepl", "/pro", patch(&options, json!({"plan":"pro"}))),
        Case {
            uri: "/pro/v2/translate",
            body: json!({"text":[ORIGINAL],"target_lang":"ZH-HANT","source_lang":"FR"}),
            ..deep.exchange.clone()
        },
        "zh-Hant",
        Some("fr"),
        Ok(translated(Some("fr"))),
    );
    deep.reject(&deep.profile, "en-AU", "UnsupportedLanguage");
    deep.reject(
        &patch(&deep.profile, json!({"base_url":"http://example.test"})),
        "en-GB",
        "InvalidConfiguration",
    );
    deep.error(200, json!({"translations":[]}), "InvalidResponse");
    deep.errors(&[
        (400, "Rejected"),
        (403, "Authentication"),
        (456, "Quota"),
        (429, "RateLimited"),
        (500, "Service"),
        (307, "Service"),
    ]);
    deep.timeout(140);

    let libre = Driver::new(
        &suite,
        suite.profile("libretranslate", "/libre", options),
        Case::new(
            "/libre/translate",
            json!({"q":ORIGINAL,"source":"auto","target":"zt","format":"text","api_key":KEY}),
            json!({"translatedText":TEXT,"detectedLanguage":{"language":"zh","confidence":99}}),
        ),
    );
    libre.auto(translated(Some("zh-Hans")));
    libre.request(
        &suite.profile("libretranslate", "/libre", json!({})),
        Case::new(
            "/libre/translate",
            json!({"q":ORIGINAL,"source":"fr","target":"pb","format":"text"}),
            json!({"translatedText":TEXT}),
        ),
        "pt-BR",
        Some("fr"),
        Ok(translated(None)),
    );
    libre.reject(&libre.profile, "pt-AO", "UnsupportedLanguage");
    libre.error(200, json!({"translatedText":[]}), "InvalidResponse");
    libre.errors(&[
        (400, "Rejected"),
        (403, "Authentication"),
        (429, "RateLimited"),
        (500, "Service"),
        (307, "Service"),
    ]);
    libre.timeout(140);
    suite.invoke(&libre.profile, &[], &["config:cache"], Ok(Value::Null), &[]);
    let config = fs::read_to_string(suite.app.path("config.json")).unwrap();
    assert!(config.contains("TRANSLATE_TEST_KEY") && !config.contains("SYNTHETIC_SECRET"));
    libre.request(
        &json!({"driver":"unknown"}),
        libre.exchange.clone(),
        "zh-Hant",
        None,
        Ok(translated(Some("zh-Hans"))),
    );
    suite.finish(
        40,
        "d4ff0efc6e4956d06bf5aca39ef18a54a974132d47a8e226fda1b312a930c32e",
    );
}
