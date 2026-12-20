use super::*;
use hmac::{Hmac, KeyInit, Mac};
use md5::Md5;

fn aliyun(source: &str, target: &str, temporary: bool, response: Value) -> Case {
    let mut case = Case::new(
        "/ali/",
        json!({"FormatType":"text","Scene":"general","SourceLanguage":source,
        "SourceText":ORIGINAL,"TargetLanguage":target}),
        response,
    );
    case.form = true;
    case.check = if temporary {
        |case, req, data| verify_acs(case, req, data, true)
    } else {
        |case, req, data| verify_acs(case, req, data, false)
    };
    case
}

fn verify_acs(case: &Case, req: &Request, data: &Value, temporary: bool) {
    assert_eq!(case.body, *data);
    let headers = &req.headers;
    assert_eq!(headers["x-acs-action"], "TranslateGeneral");
    assert_eq!(headers["x-acs-version"], "2018-10-12");
    assert_eq!(req.header("x-acs-security-token"), temporary.then_some(STS));
    assert!(headers["x-acs-date"].ends_with('Z'));
    assert!(!headers["x-acs-signature-nonce"].is_empty());
    let hashed = hex::encode(Sha256::digest(&req.body));
    assert_eq!(headers["x-acs-content-sha256"], hashed);
    let mut names = vec![
        "content-type",
        "host",
        "x-acs-action",
        "x-acs-content-sha256",
        "x-acs-date",
    ];
    if temporary {
        names.push("x-acs-security-token");
    }
    names.extend(["x-acs-signature-nonce", "x-acs-version"]);
    let signed = names.join(";");
    let fields = names
        .iter()
        .map(|&name| format!("{name}:{}\n", headers[name]))
        .collect::<String>();
    let canonical = format!("POST\n/ali/\n\n{fields}\n{signed}\n{hashed}");
    let input = format!(
        "ACS3-HMAC-SHA256\n{}",
        hex::encode(Sha256::digest(canonical))
    );
    let mut mac = Hmac::<Sha256>::new_from_slice(KEY.as_bytes()).unwrap();
    mac.update(input.as_bytes());
    let signature = hex::encode(mac.finalize().into_bytes());
    assert_eq!(
        headers["authorization"],
        format!(
            "ACS3-HMAC-SHA256 Credential={ACCOUNT},SignedHeaders={signed},Signature={signature}"
        )
    );
}

fn baidu(source: &str, target: &str, response: Value) -> Case {
    let mut case = Case::new(
        "/baidu/api/trans/vip/translate",
        json!({"q":ORIGINAL,"from":source,"to":target,"appid":APP_ID}),
        response,
    );
    case.form = true;
    case.check = |case, req, data| {
        assert_eq!(
            patch(&case.body, json!({"salt":data["salt"],"sign":data["sign"]})),
            *data
        );
        assert!(req.header("authorization").is_none());
        let salt = data["salt"].as_str().unwrap();
        assert!(!salt.is_empty() && salt.bytes().all(|c| c.is_ascii_digit()));
        let material = format!("{APP_ID}{ORIGINAL}{salt}{KEY}");
        assert_eq!(data["sign"], hex::encode(Md5::digest(material)));
    };
    case
}

#[test]
fn tencent_aliyun_and_baidu() {
    let suite = Suite::new();
    let profile = suite.profile(
        "tencent",
        "/tencent",
        json!({"model":"hy-mt3-plus","api_key_env":"TRANSLATE_TEST_KEY"}),
    );
    let mut auto = Case::new(
        "/tencent/v1/api/translations",
        json!({"text":ORIGINAL,"model":"hy-mt3-plus","target":"zh-TR","stream":false}),
        json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":TEXT}}],"source":"zh"}),
    );
    auto.auth = Some(format!("Bearer {KEY}"));
    let tencent = Driver::new(&suite, profile, auto);
    tencent.auto(translated(Some("zh-Hans")));
    let mut explicit = tencent.exchange.clone();
    explicit.body["source"] = json!("fr");
    explicit.body["target"] = json!("en");
    explicit.reply.body["source"] = json!("fr");
    tencent.request(
        &tencent.profile,
        explicit,
        "en",
        Some("fr"),
        Ok(translated(Some("fr"))),
    );
    tencent.reject(&tencent.profile, "en-GB", "UnsupportedLanguage");
    tencent.error(200, json!({"choices":[]}), "InvalidResponse");
    tencent.error(
        200,
        json!({"choices":[{"finish_reason":"sensitive","message":{"content":""}}]}),
        "Rejected",
    );
    tencent.errors(&[
        (400, "Rejected"),
        (401, "Authentication"),
        (402, "Quota"),
        (429, "RateLimited"),
        (500, "Service"),
        (307, "Service"),
    ]);
    tencent.timeout(140);

    let profile=suite.profile("aliyun","/ali",json!({"region":"cn-hangzhou","access_key_id_env":"TRANSLATE_TEST_AK","access_key_secret_env":"TRANSLATE_TEST_KEY"}));
    let ali = Driver::new(
        &suite,
        patch(&profile, json!({"security_token_env":"TRANSLATE_TEST_STS"})),
        aliyun(
            "auto",
            "zh-tw",
            true,
            json!({"Code":200,"Message":"success","Data":{"Translated":TEXT,"DetectedLanguage":"zh"}}),
        ),
    );
    ali.auto(translated(Some("zh-Hans")));
    ali.request(
        &profile,
        aliyun(
            "fr",
            "en",
            false,
            json!({"Code":"200","Data":{"Translated":TEXT}}),
        ),
        "en",
        Some("fr"),
        Ok(translated(None)),
    );
    ali.reject(&ali.profile, "en-GB", "UnsupportedLanguage");
    ali.error(200, json!({"Code":200}), "InvalidResponse");
    for (code, category) in [
        (10005, "UnsupportedLanguage"),
        (10013, "Quota"),
        (10001, "Timeout"),
    ] {
        ali.error(200, patch(&error_body(), json!({"Code":code})), category);
    }
    ali.error(
        400,
        patch(&error_body(), json!({"Code":"Throttling.Api"})),
        "RateLimited",
    );
    ali.errors(&[
        (403, "Authentication"),
        (429, "RateLimited"),
        (500, "Service"),
        (307, "Service"),
    ]);
    ali.timeout(140);

    let bd = Driver::new(
        &suite,
        suite.profile(
            "baidu",
            "/baidu",
            json!({"api_key_env":"TRANSLATE_TEST_KEY","app_id_env":"TRANSLATE_TEST_APP_ID"}),
        ),
        baidu(
            "auto",
            "cht",
            json!({"from":"fra","to":"cht","trans_result":[{"dst":TEXT},{"dst":"第二段"}]}),
        ),
    );
    bd.auto(json!({"text":format!("{TEXT}\n第二段"),"source":"fr"}));
    bd.request(
        &bd.profile,
        baidu(
            "jp",
            "kor",
            json!({"from":"jp","trans_result":[{"dst":TEXT}]}),
        ),
        "ko",
        Some("ja"),
        Ok(translated(Some("ja"))),
    );
    bd.reject(&bd.profile, "en-AU", "UnsupportedLanguage");
    bd.error(200, json!({"trans_result":[]}), "InvalidResponse");
    for (code, category) in [
        (json!("54001"), "Authentication"),
        (json!("54003"), "RateLimited"),
        (json!("54004"), "Quota"),
        (json!("58001"), "UnsupportedLanguage"),
        (json!(52001), "Timeout"),
    ] {
        bd.error(
            200,
            patch(&error_body(), json!({"error_code":code})),
            category,
        );
    }
    bd.errors(&[(429, "RateLimited"), (500, "Service"), (307, "Service")]);
    bd.timeout(140);
    suite.finish(
        70,
        "abbbff4cd47171250afbcdc44c35cadac0358b6300350ca4c99d0fad5ffcf9cb",
    );
}
