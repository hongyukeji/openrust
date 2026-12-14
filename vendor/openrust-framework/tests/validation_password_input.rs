use std::{sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::{http::Kernel as _, session::Session as _},
    foundation::{Application, configuration::Routing, http::Kernel},
    hash::{HashOptions, MAX_PASSWORD_BYTES, Password},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::RedirectOptions,
    support::facades::{Hash, Redirect, Route, Validator},
    validation::{Data, PasswordRule, Rule, Rules, Valid, ValidatesRequest},
};
use serde_json::{Value, json};

type Secret = Password;

#[openrust::input]
#[derive(Debug)]
struct MemberInput {
    #[serde(alias = "legacy")]
    credential: Secret,
    label: String,
}

#[openrust::input]
#[validate(anyone)]
#[derive(Debug)]
struct AccountInput {
    #[validate(required)]
    display: String,
    #[serde(rename = "pin.code", alias = "old_pin")]
    pin: Option<Box<Secret>>,
    #[validate(confirmed)]
    members: Vec<MemberInput>,
    teams: std::collections::BTreeMap<u32, MemberInput>,
    owners: std::collections::HashMap<uuid::Uuid, MemberInput>,
    slots: indexmap::IndexMap<std::num::NonZeroU32, MemberInput>,
    recovery_codes: std::collections::BTreeMap<String, Secret>,
    list: Vec<Secret>,
    #[validate(each(password(min = 1)))]
    extra: Vec<String>,
    #[validate(password(min = 1))]
    alternate: String,
}

#[openrust::input]
#[validate(anyone)]
struct CheckInput {
    #[validate(required)]
    key: Password,
    keys: Vec<Password>,
}

async fn check(Valid(input): Valid<CheckInput>) -> Result<Response, HttpError> {
    let hash = Hash::make(&input.key, &HashOptions::new()).await?;
    assert!(Hash::check(&input.key, &hash, &HashOptions::new()).await?);
    assert!(
        input
            .keys
            .iter()
            .all(|key| key.as_str().len() <= MAX_PASSWORD_BYTES)
    );
    Ok(Response::empty(StatusCode::NO_CONTENT))
}

fn form(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Response::json(
            StatusCode::OK,
            json!({"token":request.session()?.token(), "old":request.old(None)}),
        )
    })
}

#[openrust::query]
struct LinkQuery {
    #[serde(alias = "key")]
    token: Password,
    message: String,
}

fn flash_query(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let query: LinkQuery = request.query_as().await?;
        assert_eq!(query.token.as_str(), "fixture-query-token");
        assert_eq!(query.message, "fixture-message");
        request.flash().await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input: AccountInput = if request.route("mode") == Some("parse") {
            request.parse().await?
        } else {
            request.validate_input().await?
        };
        let debug = format!("{input:?}");
        if let Some(pin) = &input.pin {
            assert!(!debug.contains(pin.as_str()));
        }
        assert!(debug.contains("Password([redacted])"));
        assert_eq!(input.display, "Ada");
        assert_eq!(input.members[0].label, "team");
        assert_eq!(input.members[0].credential.as_str(), "nested-secret");
        assert_eq!(input.teams[&7].credential.as_str(), "team-secret");
        assert_eq!(
            input.owners[&uuid::Uuid::from_u128(10)].credential.as_str(),
            "owner-secret"
        );
        assert_eq!(
            input.slots[&std::num::NonZeroU32::new(2).unwrap()]
                .credential
                .as_str(),
            "slot-secret"
        );
        assert_eq!(input.recovery_codes["slot.1"].as_str(), "code-secret");
        assert_eq!(input.list[0].as_str(), "first-secret");
        assert_eq!(input.extra, ["typed-by-rule"]);
        assert_eq!(input.alternate, "custom-secret");
        assert!(!debug.contains("nested-secret") && !debug.contains("code-secret"));
        match request.route("mode") {
            Some("flash" | "parse") => {
                request.flash().await?;
                Ok(Response::empty(StatusCode::NO_CONTENT))
            }
            _ => {
                let redirect = Redirect::to("/form", RedirectOptions::default())?
                    .with_input(request, None)
                    .await?;
                Ok(mark_accepted(redirect.into()))
            }
        }
    })
}

fn dynamic_update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut rules = Rules::new().field("display", [Rule::required()]);
        if request.route("mode") != Some("plain") {
            rules = rules
                .field("access", [Rule::password()])
                .alias("access", "old_key")
                .alias("access", "spare.key")
                .field("profiles.*.access", [PasswordRule::min(1)])
                .alias("profiles", "legacy_profiles")
                .alias("profiles.0.access", "old_data");
        }
        let mut validator = Validator::make(Data::from_request(request).await?, rules.try_into()?)?;
        validator.stop_on_first_failure(true);
        validator.validate_request(request).await?;
        let redirect = Redirect::to("/form", RedirectOptions::default())?
            .with_input(request, None)
            .await?;
        Ok(mark_accepted(redirect.into()))
    })
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, openrust::prelude::Enum)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Email,
    Phone,
}

#[openrust::input]
struct ChannelSettings {
    primary: Channel,
}

#[openrust::input]
struct RecoveryInput {
    settings: Option<ChannelSettings>,
    #[serde(default)]
    channels: Vec<Channel>,
    quantity: u32,
    access: Option<String>,
    mode: String,
}

impl ValidatesRequest for RecoveryInput {
    async fn authorize(_: &mut Request) -> Result<bool, HttpError> {
        Ok(true)
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        if self.mode == "service-error" {
            return Err(openrust::http::abort(
                StatusCode::SERVICE_UNAVAILABLE,
                "rules unavailable",
                Default::default(),
            ));
        }
        if self.mode == "protected" {
            Ok(rules
                .field("access", [Rule::password()])
                .alias("access", "alias_access")
                .field("computed", [Rule::required()]))
        } else {
            Ok(rules)
        }
    }
}

async fn recovery(input: Valid<RecoveryInput>) -> Result<Response, HttpError> {
    let RecoveryInput {
        quantity, access, ..
    } = input.into_inner();
    Response::json(
        StatusCode::OK,
        json!({"quantity": quantity, "has_access": access.is_some()}),
    )
}

fn mark_accepted(response: Response) -> Response {
    response.header(
        http::HeaderName::from_static("x-validator-accepted"),
        http::HeaderValue::from_static("yes"),
    )
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn get_form(client: &reqwest::Client, base: &str, session: Option<&str>) -> (String, Value) {
    let mut request = client.get(format!("{base}/form"));
    if let Some(cookie) = session {
        request = request.header("cookie", cookie);
    }
    let response = request.send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = session_cookie(&response);
    (cookie, response.json::<Value>().await.unwrap())
}

fn session_cookie(response: &reqwest::Response) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("test_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn typed_passwords_reach_hashing_and_never_enter_old_input() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure(root.path().into())
        .with_config(|_, _| {
            Ok([
                (
                    "app".into(),
                    json!({"locale":"en","fallback_locale":"en","key":"a".repeat(32)}),
                ),
                (
                    "session".into(),
                    json!({"driver":"array","cookie":"test_session","lottery":[0,100]}),
                ),
                (
                    "hashing".into(),
                    json!({"driver":"bcrypt","bcrypt":{"rounds":4}}),
                ),
            ]
            .into())
        })
        .with_routing(
            Routing::default()
                .web(|| {
                    Route::get("/form", form)?;
                    Route::get("/flash-query", flash_query)?;
                    Route::post("/update/{mode}", update)?;
                    Route::post("/dynamic/{mode}", dynamic_update)?;
                    Route::post("/typed-recovery", recovery)?;
                    Ok(())
                })
                .api(|| {
                    Route::post("/check", check)?;
                    Ok(())
                }),
        )
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();

    let limit = "é".repeat(36);
    let too_long = "é".repeat(37);
    for (secret, member, expected) in [
        (limit.clone(), limit.clone(), None),
        (too_long.clone(), limit.clone(), Some("key")),
        (limit, too_long, Some("keys.0")),
    ] {
        let response = client
            .post(format!("{base}/api/check"))
            .header("accept", "application/json")
            .json(&json!({"key":secret,"keys":[member]}))
            .send()
            .await
            .unwrap();
        if let Some(key) = expected {
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let body = response.json::<Value>().await.unwrap();
            assert!(
                body["errors"][key][0]
                    .as_str()
                    .unwrap()
                    .contains("72 bytes"),
                "{body}"
            );
        } else {
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
        }
    }

    let owner = "00000000-0000-0000-0000-00000000000A";
    let payload = json!({
        "display":"Ada", "old_pin":"a-secret", "old_pin_confirmation":"a-secret",
        "members":[{"legacy":"nested-secret","legacy_confirmation":"nested-secret","label":"team"}],
        "members_confirmation":[{"credential":"nested-secret","label":"team"}],
        "teams":{"7":{"legacy":"team-secret","legacy_confirmation":"team-secret","label":"group"}},
        "owners":{(owner):{"legacy":"owner-secret","legacy_confirmation":"owner-secret","label":"owner"}},
        "slots":{"2":{"legacy":"slot-secret","legacy_confirmation":"slot-secret","label":"second"}},
        "recovery_codes":{"slot.1":"code-secret"},
        "list":["first-secret", "second-secret"],
        "extra":["typed-by-rule"],
        "alternate":"custom-secret", "alternate_confirmation":"custom-secret"
    });
    let encoded = [
        ("display", "Ada"),
        ("old_pin", "a-secret"),
        ("old_pin_confirmation", "a-secret"),
        ("members[0][legacy]", "nested-secret"),
        ("members[0][legacy_confirmation]", "nested-secret"),
        ("members[0][label]", "team"),
        ("members_confirmation[0][credential]", "nested-secret"),
        ("members_confirmation[0][label]", "team"),
        ("teams[7][legacy]", "team-secret"),
        ("teams[7][legacy_confirmation]", "team-secret"),
        ("teams[7][label]", "group"),
        (
            "owners[00000000-0000-0000-0000-00000000000A][legacy]",
            "owner-secret",
        ),
        (
            "owners[00000000-0000-0000-0000-00000000000A][legacy_confirmation]",
            "owner-secret",
        ),
        (
            "owners[00000000-0000-0000-0000-00000000000A][label]",
            "owner",
        ),
        ("slots[2][legacy]", "slot-secret"),
        ("slots[2][legacy_confirmation]", "slot-secret"),
        ("slots[2][label]", "second"),
        ("recovery_codes[slot.1]", "code-secret"),
        ("list[]", "first-secret"),
        ("list[]", "second-secret"),
        ("extra[]", "typed-by-rule"),
        ("alternate", "custom-secret"),
        ("alternate_confirmation", "custom-secret"),
    ];
    for as_form in [false, true] {
        let (cookie, form) = get_form(&client, &base, None).await;
        let request = client
            .post(format!("{base}/update/redirect"))
            .header("accept", "application/json")
            .header("cookie", &cookie)
            .header("x-csrf-token", form["token"].as_str().unwrap());
        let request = if as_form {
            let mut entries = encoded.to_vec();
            entries.extend([
                (
                    "owners[00000000-0000-0000-0000-00000000000a][legacy]",
                    "owner-secret",
                ),
                (
                    "owners[00000000-0000-0000-0000-00000000000a][label]",
                    "second",
                ),
            ]);
            request.form(&entries)
        } else {
            let mut data = payload.clone();
            data["owners"][owner.to_lowercase()] =
                json!({"legacy":"owner-secret","label":"second"});
            request.json(&data)
        };
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = response.json::<Value>().await.unwrap();
        assert_eq!(
            body["errors"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["owners"]
        );
    }
    for (field, key, label) in [
        ("teams", "invalid", json!("group")),
        ("teams", "7", json!(false)),
        ("owners", "bad-uuid", json!("owner")),
        ("slots", "0", json!("second")),
    ] {
        let (cookie, form) = get_form(&client, &base, None).await;
        let mut data = payload.clone();
        data[field] = json!({(key): {
            "legacy":"team-secret","legacy_confirmation":"team-secret","label":label
        }});
        let response = client
            .post(format!("{base}/update/redirect"))
            .header("accept", "text/html")
            .header("referer", format!("{base}/form"))
            .header("cookie", &cookie)
            .header("x-csrf-token", form["token"].as_str().unwrap())
            .json(&data)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FOUND);
        assert!(!response.headers().contains_key("x-validator-accepted"));
        let cookie = session_cookie(&response);
        let (_, form) = get_form(&client, &base, Some(&cookie)).await;
        assert_eq!(form["old"][field][key], json!({"label":label}));
    }
    for (path, data, status, form_encoded) in [
        ("redirect", payload.clone(), 302, false),
        ("redirect", payload.clone(), 302, true),
        ("flash", payload.clone(), 204, false),
        ("parse", payload.clone(), 204, false),
        (
            "redirect",
            {
                let mut input = payload.clone();
                input["display"] = "".into();
                input["members_confirmation"][0]["credential"] = "different-secret".into();
                input["members_confirmation"][0]["legacy"] = "duplicate-secret".into();
                input["pin.code"] = "duplicate-secret".into();
                input["pin.code_confirmation"] = "duplicate-secret".into();
                input
            },
            302,
            false,
        ),
    ] {
        let (cookie, form) = get_form(&client, &base, None).await;
        let request = client
            .post(format!("{base}/update/{path}"))
            .header("accept", "text/html")
            .header("referer", format!("{base}/form"))
            .header("cookie", &cookie)
            .header("x-csrf-token", form["token"].as_str().unwrap());
        let request = if form_encoded {
            request.form(&encoded)
        } else {
            request.json(&data)
        };
        let response = request.send().await.unwrap();
        assert_eq!(response.status().as_u16(), status);
        if status == 302 {
            assert_eq!(
                response.headers().contains_key("x-validator-accepted"),
                data["display"] == "Ada"
            );
        }
        let cookie = session_cookie(&response);
        let (_, form) = get_form(&client, &base, Some(&cookie)).await;
        let old = &form["old"];
        assert_eq!(old["members"][0], json!({"label":"team"}));
        assert_eq!(old["members_confirmation"][0], json!({"label":"team"}));
        assert_eq!(old["teams"]["7"], json!({"label":"group"}));
        assert_eq!(old["owners"][owner], json!({"label":"owner"}));
        assert_eq!(old["slots"]["2"], json!({"label":"second"}));
        assert_eq!(old["recovery_codes"], json!({}));
        assert_eq!(old["list"], json!([null, null]));
        assert_eq!(old["extra"], json!([null]));
        assert!(
            old.as_object().unwrap().keys().all(|key| ![
                "pin.code",
                "pin.code_confirmation",
                "old_pin",
                "old_pin_confirmation",
                "alternate",
                "alternate_confirmation",
            ]
            .contains(&key.as_str())),
            "{old}"
        );
        assert!(!old.to_string().contains("secret"));
    }

    let (cookie, _) = get_form(&client, &base, None).await;
    let response = client
        .get(format!("{base}/flash-query"))
        .header("cookie", cookie)
        .query(&[
            ("key", "fixture-query-token"),
            ("key_confirmation", "fixture-query-token"),
            ("message", "fixture-message"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let cookie = session_cookie(&response);
    let (_, form) = get_form(&client, &base, Some(&cookie)).await;
    assert_eq!(form["old"], json!({"message":"fixture-message"}));

    let dynamic = json!({
        "display": "Ada",
        "old_key": "dynamic-secret",
        "old_key_confirmation": "dynamic-secret",
        "spare.key": "unused-secret",
        "spare.key_confirmation": "unused-secret",
        "profiles": [{"old_data":"member-secret", "old_data_confirmation":"member-secret", "label":"main"}],
        "legacy_profiles": [{"access":"legacy-secret", "old_data":"alias-secret", "label":"previous"}]
    });
    for (mode, name, check_redaction) in [
        ("password", "Ada", true),
        ("password", "", true),
        ("plain", "Ada", false),
    ] {
        let (cookie, form) = get_form(&client, &base, None).await;
        let mut data = dynamic.clone();
        data["display"] = name.into();
        let response = client
            .post(format!("{base}/dynamic/{mode}"))
            .header("accept", "text/html")
            .header("referer", format!("{base}/form"))
            .header("cookie", &cookie)
            .header("x-csrf-token", form["token"].as_str().unwrap())
            .json(&data)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FOUND);
        assert_eq!(
            response.headers().contains_key("x-validator-accepted"),
            name == "Ada"
        );
        let cookie = session_cookie(&response);
        let (_, form) = get_form(&client, &base, Some(&cookie)).await;
        let old = &form["old"];
        if check_redaction {
            assert!(!old.to_string().contains("secret"), "{old}");
            assert_eq!(old["profiles"], json!([{"label":"main"}]));
            assert_eq!(old["legacy_profiles"], json!([{"label":"previous"}]));
        } else {
            assert_eq!(old, &dynamic);
        }
    }

    for (body, status, hide_secret) in [
        (
            json!({"quantity":5,"settings":{},"alias_access":"fixture-value",
               "alias_access_confirmation":"fixture-value","mode":"protected"}),
            302,
            true,
        ),
        (
            json!({"quantity":5,"channels":["email","unknown"],"alias_access":"fixture-value",
               "alias_access_confirmation":"fixture-value","mode":"protected"}),
            302,
            true,
        ),
        (
            json!({"quantity":"invalid","alias_access":"fixture-value",
               "alias_access_confirmation":"fixture-value","mode":"protected"}),
            302,
            true,
        ),
        (
            json!({"alias_access":"fixture-value",
               "alias_access_confirmation":"fixture-value","mode":"protected"}),
            302,
            true,
        ),
        (
            json!({"quantity":"invalid","alias_access":"fixture-value","mode":"plain"}),
            302,
            false,
        ),
        (
            json!({"quantity":"invalid","mode":"service-error"}),
            302,
            false,
        ),
        (json!({"quantity":5,"mode":"service-error"}), 503, false),
    ] {
        let (cookie, form) = get_form(&client, &base, None).await;
        let response = client
            .post(format!("{base}/typed-recovery"))
            .header("accept", "text/html")
            .header("referer", format!("{base}/form"))
            .header("cookie", &cookie)
            .header("x-csrf-token", form["token"].as_str().unwrap())
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        if status == 302 {
            let cookie = session_cookie(&response);
            let (_, form) = get_form(&client, &base, Some(&cookie)).await;
            let old = form["old"].as_object().unwrap();
            assert_eq!(old.get("mode"), body.get("mode"));
            assert_eq!(old.get("quantity"), body.get("quantity"));
            assert_eq!(old.get("channels"), body.get("channels"));
            assert_eq!(old.get("settings"), body.get("settings"));
            if body["alias_access"].is_string() {
                assert_eq!(old.contains_key("alias_access"), !hide_secret);
            }
            if hide_secret {
                assert!(!old.contains_key("alias_access_confirmation"));
            }
        }
    }

    let (cookie, form) = get_form(&client, &base, None).await;
    let response = client
        .post(format!("{base}/typed-recovery"))
        .header("accept", "text/html")
        .header("referer", format!("{base}/form"))
        .header("cookie", &cookie)
        .header("x-csrf-token", form["token"].as_str().unwrap())
        .form(&[
            ("quantity", "invalid"),
            ("channels[0]", "unknown"),
            ("mode", "protected"),
            ("alias_access", "fixture-value"),
            ("alias_access_confirmation", "fixture-value"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    let cookie = session_cookie(&response);
    let (_, form) = get_form(&client, &base, Some(&cookie)).await;
    assert_eq!(
        form["old"],
        json!({"quantity":"invalid","mode":"protected","channels":["unknown"]})
    );

    let (cookie, form) = get_form(&client, &base, None).await;
    let endpoint = format!("{base}/typed-recovery");
    let submit_json = |input: Value| {
        client
            .post(&endpoint)
            .header("accept", "application/json")
            .header("cookie", &cookie)
            .header("x-csrf-token", form["token"].as_str().unwrap())
            .json(&input)
    };
    let response = submit_json(json!({"quantity":5,"mode":"protected","channels":["unknown"]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let invalid = response.json::<Value>().await.unwrap();
    assert_eq!(
        invalid["errors"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["channels.0"]
    );
    let response = submit_json(json!({"quantity":"invalid","mode":"protected"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let invalid = response.json::<Value>().await.unwrap();
    assert_eq!(
        invalid["errors"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["quantity"]
    );
    let response = submit_json(json!({"quantity":5,"mode":"protected","computed":"yes"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"quantity":5,"has_access":false})
    );

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[test]
fn password_is_a_string_with_redacted_debug() {
    let password: Password = serde_json::from_str(r#""private-value""#).unwrap();
    assert_eq!(password.as_str(), "private-value");
    assert_eq!(password, Password::from("private-value"));
    assert_eq!(format!("{password:?}"), "Password([redacted])");
    assert!(serde_json::from_str::<Password>("42").is_err());
}

#[tokio::test]
async fn native_password_policy_enforces_the_byte_limit_and_legacy_stays_compatible() {
    use openrust::validation::{PasswordRule, Rule, Rules, rules};

    let input = json!({"secret": "é".repeat(37)});
    let input = input.as_object().unwrap();
    for policy in [Rule::password(), PasswordRule::min(8).into()] {
        let failure = Rules::new()
            .field("secret", [policy])
            .validate(input)
            .await
            .unwrap_err();
        assert!(format!("{failure:?}").contains("72 bytes"));
    }
    assert!(
        Rules::new()
            .field("secret", [Rule::from(rules::Password::min(8))])
            .validate(input)
            .await
            .is_ok()
    );
}
