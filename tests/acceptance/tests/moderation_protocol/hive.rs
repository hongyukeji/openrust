use super::*;
const ID: &str = "fixture-task-v2";
fn values() -> &'static Value {
    &VALUES["hive"]
}

fn verify(req: &Request, text: &str, language: &str, _: &str, secret: &str) {
    let mut form = text_form(req, "text_data", text);
    assert_eq!(req.headers["authorization"], format!("Token {secret}"));
    let opts: Value =
        serde_json::from_str(&form.remove("options").unwrap_or_else(|| "{}".into())).unwrap();
    assert!(form.is_empty());
    assert_eq!(
        opts,
        if language.is_empty() {
            json!({})
        } else {
            json!({"input_language":"es"})
        }
    );
}

fn reply(text: &str, language: &str, _: &str) -> Reply {
    assert!(text.encode_utf16().count() <= 1024);
    let v = values();
    let project = v["PROJECT"].as_u64().unwrap();
    let private = v["PRIVATE"].as_str().unwrap();
    let classes = |scores: [i32; 3]| {
        v["CLASSES"]
            .as_array()
            .unwrap()
            .iter()
            .zip(scores)
            .map(|(name, score)| json!({"class":name,"score":score}))
            .collect::<Vec<_>>()
    };
    let mut content = json!({
        "input":{"id":ID,"model_type":"TEXT_CLASSIFICATION","project_id":project,"text":private},
        "language":if language.is_empty(){"EN"}else{"ES"},
        "moderated_classes":v["CLASSES"],"output":[{"classes":classes([0;3])}]
    });
    match text {
        "risk" => {
            content["output"]
                .as_array_mut()
                .unwrap()
                .push(json!({"classes":classes([3,0,2])}));
            content["text_filters"] = json!([{"value":private,"type":"profanity"}]);
            content["pii_entities"] =
                json!([{"value":format!("{private}@example.invalid"),"type":"email"}]);
            content["custom_classes"] = json!([{"value":private,"class":private}]);
        }
        "unsupported" | "bad-score" => {
            content["output"][0]["classes"][0]["score"] =
                json!(if text == "bad-score" { 4 } else { -1 })
        }
        "incomplete" => {
            content["output"][0]["classes"]
                .as_array_mut()
                .unwrap()
                .pop();
        }
        "duplicate" => content["output"][0]["classes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"class":"hate","score":0})),
        "wrong-language" => content["language"] = json!("XX"),
        "wrong-model" => content["input"]["model_type"] = json!("VISUAL_CLASSIFICATION"),
        "wrong-task" => content["input"]["id"] = json!("another-task"),
        "wrong-inner-project" => content["input"]["project_id"] = json!(project + 1),
        _ => {}
    }
    let item = if text == "rejected" {
        json!({"status":{"code":"1","message":private},"response":null})
    } else {
        json!({"status":{"code":"0","message":"SUCCESS"},"response":content})
    };
    let mut reply = Reply::json(
        json!({"id":ID,"code":200,"project_id":project+u64::from(text=="wrong-project"),"status":[item]}),
    );
    reply.code = match text {
        "unauthorized" => 401,
        "rate" => 429,
        "redirect" => 302,
        _ => 200,
    };
    reply
}

#[test]
fn text() {
    let driver = Driver {
        name: "hive",
        key: "FIXTURE_HIVE_TOKEN",
        secret: values()["CURRENT"].as_str().unwrap(),
        rotated: "hive-rotated-test-token",
        private: values()["PRIVATE"].as_str().unwrap(),
        original: "中文 + & / 🙂",
        id: ID,
        uri: "/api/v2/task/sync",
        reply,
        verify,
    };
    driver.exercise(18, |s| {
        let mut allowed = driver.allowed();
        assert_eq!(s.post(driver.original, "es-MX", "", 200, true), allowed);
        assert_eq!(s.request(&"🙂".repeat(512), 200), allowed);
        s.invalid(&format!("{}a", "🙂".repeat(512)), "", "");
        s.invalid(driver.original, "zh-Hant", "");
        let risk = s.request("risk", 200);
        assert_eq!(risk["decision"], "Review");
        let mut labels = BTreeMap::new();
        for label in risk["labels"].as_array().unwrap() {
            let score = label
                .get("confidence")
                .map(|c| c["value"].as_f64().unwrap());
            assert!(
                labels
                    .insert(label["provider"].as_str().unwrap(), score)
                    .is_none()
            );
        }
        assert_eq!(
            labels,
            BTreeMap::from([
                ("hate", Some(3.)),
                ("violence", Some(2.)),
                ("text_filters", None),
                ("pii_entities", None),
                ("custom_classes", None)
            ])
        );
        allowed["decision"] = Value::Null;
        for text in ["unsupported", "incomplete"] {
            assert_eq!(s.request(text, 200), allowed);
        }
        assert_eq!(s.post("wrong-language", "es", "", 200, true), allowed);
        for text in [
            "bad-score",
            "duplicate",
            "wrong-model",
            "wrong-project",
            "wrong-task",
            "wrong-inner-project",
        ] {
            assert_eq!(s.request(text, 502), json!({"error":"Protocol"}));
        }
        s.errors(&[
            ("rejected", 400, "Rejected"),
            ("unauthorized", 401, "Unauthorized"),
            ("rate", 429, "Throttled"),
            ("redirect", 400, "Rejected"),
        ]);
    });
}
