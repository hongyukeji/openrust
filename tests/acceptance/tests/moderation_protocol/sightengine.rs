use super::*;
const ID: &str = "sightengine-reference";
const ML: &str = "sightengine-ml";
fn private() -> &'static str {
    VALUES["sightengine"]["PRIVATE"].as_str().unwrap()
}

fn verify(req: &Request, text: &str, language: &str, profile: &str, secret: &str) {
    let form = text_form(req, "text", text);
    let mut expected = BTreeMap::from([
        ("api_user".into(), "local-user".into()),
        ("api_secret".into(), secret.into()),
    ]);
    let fields = if profile == ML {
        [
            ("mode", "ml"),
            ("models", "general,self-harm"),
            ("lang", "en"),
        ]
    } else {
        [
            ("mode", "rules"),
            ("categories", "profanity,personal"),
            ("lang", if language == "zh-Hant" { "zh" } else { "en,zh" }),
        ]
    };
    for (key, value) in fields {
        expected.insert(key.into(), value.into());
    }
    assert_eq!(form, expected);
}
fn reply(text: &str, _: &str, profile: &str) -> Reply {
    assert!(text.chars().count() <= 10000);
    let mut body = json!({"status":"success","request":{"id":ID}});
    if profile == ML {
        let classes = [
            "sexual",
            "discriminatory",
            "insulting",
            "violent",
            "toxic",
            "self-harm",
        ];
        let mut values = json!({"available":classes});
        for key in classes {
            values[key] = json!(0.01);
        }
        match text {
            "hit" => values["toxic"] = json!(0.8),
            "partial" => {
                values.as_object_mut().unwrap().remove("toxic");
            }
            "bad-score" => values["toxic"] = json!(1.1),
            "unknown-class" => {
                values["available"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("new"));
                values["new"] = json!(0.6);
            }
            _ => {}
        }
        body["moderation_classes"] = values;
    } else {
        body["personal"] = json!({"matches":[]});
        body["profanity"] = json!({"matches":[]});
        match text {
            "hit" => {
                body["profanity"]["matches"] =
                    json!([{"type":"insult","match":private(),"intensity":"low"}])
            }
            "partial" => {
                body.as_object_mut().unwrap().remove("personal");
            }
            "malformed" => body["personal"]["matches"] = json!(false),
            "invalid-label" => {
                body["personal"]["matches"] = json!([{"type":format!("{} as content",private())}])
            }
            _ => {}
        }
    }
    let code = match text {
        "unauthorized" => 401,
        "rate" => 429,
        "server" => 503,
        "redirect" => 302,
        _ => 200,
    };
    if code != 200 || text == "failed-success" {
        body = json!({"status":"failure","request":{"id":"failure"},"error":{"message":private()}});
    }
    let mut reply = Reply::json(body);
    reply.code = code;
    if text == "timeout" {
        reply.delay = Duration::from_millis(650);
    }
    reply
}
#[test]
fn text() {
    let driver = Driver {
        name: "sightengine",
        key: "FIXTURE_SIGHTENGINE_SECRET",
        secret: VALUES["sightengine"]["SECRET"].as_str().unwrap(),
        rotated: "sightengine-rotated-only-secret+/",
        private: private(),
        original: "测试原文 + & / 🙂",
        id: ID,
        uri: "/1.0/text/check.json",
        reply,
        verify,
    };
    driver.exercise(19,|s|{
        let clean=driver.allowed();
        assert_eq!(s.post(driver.original,"zh-Hant","",200,true),clean);
        assert_eq!(s.request(&"🙂".repeat(10000),200),clean);
        s.invalid(&"🙂".repeat(10001),"","");
        s.invalid(driver.original,"ru","");
        let mut hit=clean.clone();
        hit["decision"]=json!("Review");
        hit["labels"]=json!([{"category":"profanity","provider":"profanity/insult"}]);
        assert_eq!(s.request("hit",200),hit);
        assert_eq!(s.request("partial",200).get("decision"),Some(&Value::Null));
        s.errors(&[("malformed",502,"Protocol"),("invalid-label",502,"Protocol"),
            ("unauthorized",401,"Unauthorized"),("rate",429,"Throttled"),("server",502,"ServiceUnavailable"),
            ("redirect",400,"Rejected"),("timeout",504,"Timeout"),("failed-success",502,"Protocol")]);
        assert_eq!(s.post("hello","en-US",ML,200,true),clean);
        s.invalid(driver.original,"zh-Hans",ML);
        hit["labels"]=json!([{"category":"harassment","provider":"toxic","confidence":{"value":0.8,"maximum":1}}]);
        assert_eq!(s.post("hit","",ML,200,true),hit);
        for text in ["partial","unknown-class"]{assert_eq!(s.post(text,"",ML,200,true).get("decision"),Some(&Value::Null));}
        assert_eq!(s.post("bad-score","",ML,502,true),json!({"error":"Protocol"}));
        assert!(s.post("hello","","sightengine-bad-ml",502,false)["error"].as_str().unwrap().starts_with("InvalidConfiguration"));
    });
}
