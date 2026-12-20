use super::*;
const TOKEN: &str = "private-hive-visual-project-token";
const JOB: &str = "hive-image-task";
fn reply(mode: &str) -> Reply {
    let scores = json!([{"class":"general_nsfw","score":0.05},{"class":"gun_in_hand","score":0.1}]);
    let mut model = json!({"input":{"model_type":"CATEGORIZATION","project_id":48173,"id":JOB,"media":{"uri":VALUES["hive"]["PRIVATE"]}},
        "output":[{"time":0,"classes":scores}]});
    match mode{
        "frames"=>model["output"].as_array_mut().unwrap().extend([
            json!({"time":1,"classes":[{"class":"general_nsfw","score":0.91},{"class":"gun_in_hand","score":0.99}]}),
            json!({"time":2,"classes":[{"class":"gun_in_hand","score":0.95}]})
        ]),
        "wrong-project"=>model["input"]["project_id"]=VALUES["hive"]["PROJECT"].clone(),
        "wrong-model"=>model["input"]["model_type"]=json!("TEXT_CLASSIFICATION"),
        "bad-confidence"=>model["output"][0]["classes"][0]["score"]=json!(1.05),
        "duplicate"=>model["output"][0]["classes"].as_array_mut().unwrap().push(scores[0].clone()),
        "missing"=>model["output"]=json!([]),
        "still"=>model["input"]["media"]=json!({"uri":VALUES["hive"]["PRIVATE"],"type":"PHOTO","num_frames":1,"duration":0}),
        "unknown"=>return Reply{code:400,..Reply::json(json!({"error":VALUES["hive"]["PRIVATE"]}))},
        ""=>{}
        _=>panic!("未知测试场景 {mode}")
    }
    let status = if mode == "frames" {
        json!([{"status":{"code":"0"},"response":model}])
    } else {
        json!({"status":{"code":0},"response":model})
    };
    Reply::json(json!({"id":JOB,"code":200,"project_id":48173,"status":status}))
}
fn text(s: &ImageSession<'_>) {
    let values = &VALUES["hive"];
    let task = "hive-text-task";
    let project = &values["PROJECT"];
    let classes = values["CLASSES"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| json!({"class":name,"score":0}))
        .collect::<Vec<_>>();
    let reply = Reply::json(json!({"id":task,"code":200,"project_id":project,
    "status":[{"status":{"code":"0"},"response":{
        "input":{"id":task,"project_id":project,"model_type":"TEXT_CLASSIFICATION"},
        "language":"EN","moderated_classes":values["CLASSES"],"output":[{"classes":classes}]
    }}]}));
    let (out, reqs) = s.supplier.exchange(&[reply], || {
        s.app.send_body(
            "POST",
            "/api/drivers/moderation/hive",
            "application/json",
            [("X-Fixture-Profile", "hive-images")],
            "internal-visibility",
        )
    });
    let req = &reqs[0];
    assert_eq!(req.method, "POST");
    assert_eq!(req.uri, s.driver.uri);
    assert_eq!(
        req.headers["authorization"],
        format!("Token {}", values["CURRENT"].as_str().unwrap())
    );
    assert_eq!(
        req.headers["content-type"],
        "application/x-www-form-urlencoded"
    );
    assert_eq!(
        form(&req.body),
        Form::from([("text_data".into(), "internal-visibility".into())])
    );
    assert_eq!(out.status(), 200);
    assert!(!out.body.contains(s.driver.private));
    assert_eq!(
        serde_json::from_str::<Value>(&out.body).unwrap()["request_id"],
        task
    );
}
#[test]
fn project_isolation_and_frames() {
    let mut partial = json!({"decision":null,"combined":null,"labels":[],"request_id":JOB,"visual":"Partial","ocr":"Unavailable"});
    let driver = ImageDriver {
        name: "hive-image",
        uri: "/api/v2/task/sync",
        secrets: vec![
            ("FIXTURE_HIVE_IMAGE_TOKEN", TOKEN),
            (
                "FIXTURE_HIVE_TOKEN",
                VALUES["hive"]["CURRENT"].as_str().unwrap(),
            ),
        ],
        private: VALUES["hive"]["PRIVATE"].as_str().unwrap(),
        files: [
            include_bytes!("../../../../moderation/fixtures/hive0.png"),
            include_bytes!("../../../../moderation/fixtures/hive1.png"),
        ],
        reply,
    };
    driver.exercise(&partial.clone(), 11, |s| {
        let [original, changed] = driver.files;
        assert_eq!(s.inline("", original, 200), partial);
        assert_eq!(s.version(1), partial);
        s.invalid();
        text(s);
        let result = s.inline("frames", ANIMATION, 200);
        assert_eq!(result["decision"], "Review");
        assert_eq!(result["visual"], "Partial");
        let labels = result["labels"].as_array().unwrap();
        assert_eq!(labels.len(), 2);
        assert_eq!(
            labels
                .iter()
                .map(|v| (
                    v["provider"].as_str().unwrap(),
                    v["confidence"]["value"].as_f64().unwrap()
                ))
                .collect::<BTreeMap<_, _>>(),
            BTreeMap::from([("general_nsfw", 0.91), ("gun_in_hand", 0.99)])
        );
        for mode in [
            "wrong-project",
            "wrong-model",
            "bad-confidence",
            "duplicate",
        ] {
            assert_eq!(s.inline(mode, changed, 502), json!({"error":"Protocol"}));
        }
        partial["visual"] = json!("Unavailable");
        assert_eq!(s.inline("missing", changed, 200), partial);
        partial["visual"] = json!("Complete");
        partial["decision"] = json!("Allow");
        assert_eq!(s.inline("still", original, 200), partial);
        s.missing();
    });
}
