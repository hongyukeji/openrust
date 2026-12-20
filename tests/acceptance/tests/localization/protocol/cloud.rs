use super::*;
const ACCESS: &str = "SYNTHETIC_SECRET_ACCESS";
const RENEWED: &str = "SYNTHETIC_SECRET_RENEWED";

fn azure(regional: bool, response: Value) -> Case {
    let uri = if regional {
        "/azure/translate?api-version=3.0&to=zh-Hant"
    } else {
        "/azure/translate?api-version=3.0&to=en&from=fr"
    };
    let mut case = Case::new(uri, json!([{"Text":ORIGINAL}]), response);
    case.check = |case, req, data| {
        case.verify_payload(req, data);
        assert_eq!(req.header("ocp-apim-subscription-key"), Some(KEY));
        assert_eq!(
            req.header("ocp-apim-subscription-region"),
            case.uri.ends_with("zh-Hant").then_some("eastus")
        );
    };
    case
}

fn token(value: &str, expires: u64) -> Case {
    Case::new(
        "/oauth2/token",
        json!({"grant_type":"refresh_token","client_id":"fixture-client",
        "client_secret":"SYNTHETIC_SECRET_OAUTH","refresh_token":"SYNTHETIC_SECRET_REFRESH",
        "scope":"https://www.googleapis.com/auth/cloud-translation"}),
        json!({"access_token":value,"expires_in":expires,"token_type":"Bearer"}),
    )
}

fn google(global: bool, access: &str) -> Case {
    let mut case = if global {
        Case::new(
            "/google/v3/projects/test-project/locations/global:translateText",
            json!({"contents":[ORIGINAL],"targetLanguageCode":"en","mimeType":"text/plain","sourceLanguageCode":"fr"}),
            json!({"translations":[{"translatedText":TEXT}]}),
        )
    } else {
        Case::new(
            "/google/v3/projects/test-project/locations/us-central1:translateText",
            json!({"contents":[ORIGINAL],"targetLanguageCode":"zh-TW","mimeType":"text/plain"}),
            json!({"translations":[{"translatedText":TEXT,"detectedLanguageCode":"zh-CN"}]}),
        )
    };
    case.auth = Some(format!("Bearer {access}"));
    case.check = |case, req, data| {
        case.verify_payload(req, data);
        assert_eq!(req.header("x-goog-user-project"), Some("fixture-quota"));
    };
    case
}

#[test]
fn azure_and_google() {
    let mut suite = Suite::new();
    let profile = suite.profile(
        "azure",
        "/azure",
        json!({"api_key_env":"TRANSLATE_TEST_KEY"}),
    );
    let az = Driver::new(
        &suite,
        patch(&profile, json!({"region":"eastus"})),
        azure(
            true,
            json!([{"detectedLanguage":{"language":"en","score":0.99},"translations":[{"text":TEXT,"to":"zh-Hant"}]}]),
        ),
    );
    az.auto(translated(Some("en")));
    az.request(
        &profile,
        azure(false, json!([{"translations":[{"text":TEXT,"to":"en"}]}])),
        "en",
        Some("fr"),
        Ok(translated(None)),
    );
    az.reject(&az.profile, "en-AU", "UnsupportedLanguage");
    az.error(200, json!([{"translations":[]}]), "InvalidResponse");
    for (http, code, category) in [
        (400, 400019, "UnsupportedLanguage"),
        (401, 401000, "Authentication"),
        (403, 403001, "Quota"),
        (429, 429001, "RateLimited"),
        (500, 500000, "Service"),
        (307, 307000, "Service"),
    ] {
        az.error(
            http,
            json!({"error":patch(&error_body(),json!({"code":code}))}),
            category,
        );
    }
    az.timeout(140);

    let credentials = suite.app.path("adc.json");
    fs::write(
        &credentials,
        json!({"type":"authorized_user","client_id":"fixture-client",
        "client_secret":"SYNTHETIC_SECRET_OAUTH","refresh_token":"SYNTHETIC_SECRET_REFRESH",
        "quota_project_id":"fixture-quota","token_uri":format!("{}/oauth2/token",suite.http.url())})
        .to_string(),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&credentials, fs::Permissions::from_mode(0o600)).unwrap();
    }
    suite.app.settings.extend([
        (
            "GOOGLE_APPLICATION_CREDENTIALS",
            credentials.to_str().unwrap().into(),
        ),
        ("GOOGLE_CLOUD_QUOTA_PROJECT", "fixture-quota".into()),
    ]);
    let profile = suite.profile(
        "google",
        "/google",
        json!({"project":"test-project","location":"us-central1"}),
    );
    let g = Driver {
        oauth: Some(token(ACCESS, 3600)),
        ..Driver::new(&suite, profile, google(false, ACCESS))
    };
    g.auto(translated(Some("zh-Hans")));
    g.request(
        &patch(&g.profile, json!({"location":"global"})),
        google(true, ACCESS),
        "en",
        Some("fr"),
        Ok(translated(None)),
    );
    g.reject(&g.profile, "en-AU", "UnsupportedLanguage");
    suite.invoke(
        &g.profile,
        &[token(ACCESS, 3600).response(400, json!({"error":"invalid_grant"}))],
        &["translate:request", ORIGINAL, "zh-Hant"],
        Err("Authentication"),
        &[],
    );
    g.error(200, json!({"translations":[]}), "InvalidResponse");
    for (code, reason, category) in [
        (401, "INVALID_CREDENTIALS", "Authentication"),
        (403, "QUOTA_EXCEEDED", "Quota"),
        (429, "RATE_LIMIT_EXCEEDED", "RateLimited"),
        (500, "BACKEND_ERROR", "Service"),
        (307, "REDIRECTED", "Service"),
    ] {
        g.error(
            code,
            json!({"error":patch(&error_body(),json!({"details":[{"reason":reason}]}))}),
            category,
        );
    }
    g.timeout(180);
    // SDK 在到期前四分钟刷新，第二次调用分别覆盖刷新与复用。
    for (delay, cases) in [
        (
            "--repeat-after-ms=2600",
            vec![
                token(ACCESS, 242),
                google(false, ACCESS),
                token(RENEWED, 3600),
                google(false, RENEWED),
            ],
        ),
        (
            "--repeat-after-ms=25",
            vec![
                token(ACCESS, 3600),
                google(false, ACCESS),
                google(false, ACCESS),
            ],
        ),
    ] {
        let output = translated(Some("zh-Hans"));
        suite.invoke(
            &g.profile,
            &cases,
            &["translate:request", delay, ORIGINAL, "zh-Hant"],
            Ok(json!([output, output])),
            &["request", "response", "request", "response"],
        );
    }
    suite.finish(
        46,
        "bce6518397fe9609873f91c4a6213de592fed36aa344b3ea501eef02d6ad562b",
    );
}
