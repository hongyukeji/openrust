//! 直接使用 HTTP 和业务表验证表单约束。拒绝写入后检查保存的记录和修订号。
use super::{Host, Session};
use serde_json::{Value, Value::Null, json};
const PATH: &str = "blog-articles";
fn read(api: &mut Session, key: u64) -> Value {
    api.call("GET", &format!("{PATH}/{key}"), Null, 200)
}
fn update(api: &mut Session, key: u64, status: u16, mut body: Value) {
    let revision = read(api, key)["revision"].as_u64().unwrap();
    body["versions"] = json!({(key.to_string()):revision});
    api.call("PATCH", &format!("{PATH}/{key}"), body, status);
}
fn valid_update(api: &mut Session, key: u64, fields: Value) {
    update(api, key, 200, fields);
}
fn create(api: &mut Session) -> u64 {
    let data =
        json!({"title":"Typed","content":"sample","priority":true,"pieces":1,"formats":["pdf"]});
    for bad in [json!("web"), Null, json!(false), json!(["backoffice"])] {
        let mut post = data.clone();
        post["origin_code"] = bad;
        post["summary"] = json!("test");
        api.call("POST", PATH, post, 422);
    }
    let mut reference = json!({"kind":"book","title":"Intro","verified":true});
    for bad in [
        json!({}),
        json!({"priority":0}),
        json!({"priority":false,"pieces":20}),
        json!({"summary":"Expedite","references":[reference]}),
    ] {
        let mut post = data.clone();
        post.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        api.call("POST", PATH, post, 422);
    }
    reference["proof"] = json!("test");
    let mut post = data;
    post["references"] = json!([reference]);
    post["summary"] = json!("Expedite");
    let key = api.call("POST", PATH, post, 201)["id"].as_u64().unwrap();
    let item = read(api, key);
    assert_eq!(item["pieces"], 1);
    assert_eq!(item["$display"], json!({"pieces":"<b>Units 1</b>"}));
    assert_eq!(
        api.call("GET", PATH, Null, 200)[0]["$display"],
        item["$display"]
    );
    update(api, key, 422, json!({"$display":{"pieces":"bypass"}}));
    let item = read(api, key);
    assert_eq!(item["priority"], true);
    assert_eq!(item["references"][0]["verified"], true);
    key
}
fn reference(mut fields: Value) -> Value {
    let mut child = json!({"kind":"book","title":"Intro","verified":true,"proof":"test"});
    child
        .as_object_mut()
        .unwrap()
        .append(fields.as_object_mut().unwrap());
    child
}
fn invalid(api: &mut Session, key: u64, host: &Host) {
    assert_eq!(
        host.db.column(&format!(
            "SELECT origin_code FROM blog_articles WHERE id={key}"
        )),
        ["backoffice"]
    );
    assert!(read(api, key).get("origin_code").is_none());
    api.call("GET", "blog-articles?filter[region_code]=01", Null, 422);
    let unsupported = json!(["unknown",["cn","zj","hz"],1,{"id":"cn"}]);
    for (field, cases) in [
        ("visited_on", json!(["2025-02-29", "2024-2-9"])),
        ("alert_time", json!(["24:00:00", "10:00", 7200])),
        (
            "settings_text",
            json!(["{\"key\":}","[0,]",{"name":"admin"},100]),
        ),
        ("origin_code", json!(["backoffice", "web"])),
        (
            "password",
            json!(["", null, "short", "长".repeat(25), true, "invalid\0value"]),
        ),
        (
            "cellphone",
            json!([
                "+123456",
                "1234567890123456",
                "+12-34567",
                "１２３４５６７",
                1234567
            ]),
        ),
        (
            "citizen",
            json!([
                "990000200002290010",
                "99000020010229005X",
                "99000020000229001x",
                1234567,
                "X".repeat(18),
                "测".repeat(6)
            ]),
        ),
        (
            "region_code",
            json!(["01", "02", "0103", 101, ["01", "0101"]]),
        ),
        ("market", unsupported.clone()),
        ("catalog", unsupported.clone()),
        ("glyph", unsupported),
        (
            "shade",
            json!(["#abc", "#aabbccff", "1234567", "#ghijkl", 42]),
        ),
        ("weighting", json!([-11, 11, 1.5, "2", false])),
        ("cost", json!(["12.345", "12", "1e3", "12.5", 123, 0.5])),
        (
            "keywords",
            json!([
                ["abc", " abc"],
                "[]",
                {},
                [null],
                [false],
                [""],
                ["ab\tcd"],
                ["x", "x"],
                ["a", "b", "c"],
                ["测".repeat(101)]
            ]),
        ),
        (
            "instructions",
            json!([
                "[]",
                {},
                [null],
                [""],
                [false],
                ["plan", " plan "],
                ["a", "b", "c"],
                ["x".repeat(501)],
                ["a\tb"]
            ]),
        ),
        (
            "attributes",
            json!([{"k":"v"},["a"],[["k","v"],["k","2"]],[["a"]],[["b",123]],[["k","x".repeat(501)]]]),
        ),
        (
            "formats",
            json!([[], ["pdf", "pdf"], ["fake"], ["txt", "epub", "pdf"]]),
        ),
    ] {
        for value in cases.as_array().unwrap() {
            update(api, key, 422, json!({(field):value}));
        }
    }
    for (field, cases) in [
        (
            "verified_at",
            json!([
                "2024-02-29T09:10:00",
                "2024-02-29T09:10:00+01:00",
                "2024-02-29T09:10:00.010Z",
                "2025-02-29T09:10:00Z"
            ]),
        ),
        ("snippet", json!([["no"]])),
        ("stars", json!([0, 6, 2.5, "3", true, 5])),
        ("progress", json!(["100.01", "-0.01", "50", 90])),
        (
            "formats",
            json!([["pdf", "pdf"], ["fake"], ["txt", "epub", "pdf"]]),
        ),
    ] {
        for v in cases.as_array().unwrap() {
            let child = reference(json!({(field):v}));
            update(api, key, 422, json!({"references":[child]}));
        }
    }
    let first = reference(json!({"verified_at":"2024-02-29T09:00:00Z"}));
    let mut second = first.clone();
    second["expires_at"] = json!("2024-02-29T08:59:59Z");
    for fields in [
        json!({"references":[reference(json!({"stars":1,"commendation":"inactive"}))]}),
        json!({"alert_until":"09:00:00"}),
        json!({"alert_time":"23:59:59","alert_until":"00:00:00"}),
        json!({"references":[reference(json!({"proof":"ok","from_time":"08:00:00"})),reference(json!({"proof":"later","until_time":"09:00:00"}))]}),
        json!({"leaving_on":"2024-02-29"}),
        json!({"visited_on":"2024-03-01","leaving_on":"2024-02-29"}),
        json!({"references":[first,second]}),
    ] {
        update(api, key, 422, fields);
    }
    let saved = read(api, key);
    for field in ["catalog", "market"] {
        assert_eq!(saved.get(field), Some(&Null));
    }
    assert_eq!(saved["revision"], 1);
    assert_eq!(saved["references"].as_array().unwrap().len(), 1);
}
fn rich(api: &mut Session, key: u64) {
    let valid=json!({"ops":[{"insert":"测试","attributes":{"italic":true,"underline":true}},{"insert":"\n"}]}).to_string();
    valid_update(api, key, json!({"formatted":valid}));
    for bad in [
        json!([]),
        json!([{"insert":" "}]),
        json!([{"insert":" \n"}]),
        json!([{"insert":"missing newline"}]),
        json!([{"insert":"invalid\n","attributes":{"bold":true}}]),
        json!([{"insert":"invalid\n","attributes":{"link":"https://example.org"}}]),
        json!([{"insert":"invalid\n","attributes":{"bold":"true"}}]),
        json!([{"insert":"invalid\n","attributes":[]}]),
        json!([{"insert":"a\0\n"}]),
        json!([{"insert":"invalid\n","retain":1}]),
        json!([{"insert":"invalid\n","delete":1}]),
        json!([{"insert":{"image":"x"}},{"insert":"\n"}]),
        Value::Array(vec![json!({"insert":"ab\n"}); 1025]),
        json!([{"insert":format!("{}\n","字".repeat(22000))}]),
    ] {
        update(
            api,
            key,
            422,
            json!({"formatted":json!({"ops":bad}).to_string()}),
        );
    }
    for bad in [
        json!(r#"{"ops":[{"insert":"1","insert":"2\n"}]}"#),
        json!(r#"{"ops":[],"ops":[{"insert":"ok\n"}]}"#),
        json!(r#"[[{"insert":"ok\n"}]]"#),
        json!(r#"{"ops":[{"insert":"ok\n"}],"extra":true}"#),
        json!({"ops":[]}),
    ] {
        update(api, key, 422, json!({"formatted":bad}));
    }
    assert_eq!(read(api, key)["formatted"], valid);
    valid_update(api, key, json!({"formatted":null}));
    assert_eq!(read(api, key).get("formatted"), Some(&Null));
}
pub(super) fn check(api: &mut Session, host: &Host) {
    let key = create(api);
    invalid(api, key, host);
    let put = |client: &mut Session, data: Value| valid_update(client, key, data);
    let reject = |client: &mut Session, data: Value| update(client, key, 422, data);
    let steps = json!(["z".repeat(500), "a"]);
    put(
        api,
        json!({"visited_on":"2024-02-29","instructions":steps,"keywords":[" 测试 ","foo,bar"],"attributes":[["__proto__","safe"],["x",""]]}),
    );
    let saved = read(api, key);
    assert_eq!(saved["instructions"], steps);
    assert_eq!(
        saved["attributes"],
        json!([["__proto__", "safe"], ["x", null]])
    );
    assert_eq!(saved["keywords"], json!(["测试", "foo,bar"]));
    reject(api, json!({"leaving_on":"2024-02-28"}));
    put(api, json!({"leaving_on":"2024-02-29"}));
    reject(api, json!({"visited_on":null}));
    reject(api, json!({"visited_on":"2024-03-01"}));
    let saved = read(api, key);
    for field in ["visited_on", "leaving_on"] {
        assert_eq!(saved[field], "2024-02-29");
    }
    assert_eq!(saved["revision"], 3);
    let stored = || {
        host.db
            .column(&format!(
                "SELECT password FROM blog_articles WHERE id={key}"
            ))
            .remove(0)
    };
    put(api, json!({"password":"admin-session-fixture"}));
    let hashed = stored();
    assert!(!hashed.is_empty() && !hashed.contains("admin-session-fixture"));
    assert!(read(api, key).get("password").is_none());
    assert!(
        api.call("GET", PATH, Null, 200)[0]
            .get("password")
            .is_none()
    );
    put(api, json!({"password":"admin-session-fixture"}));
    assert_ne!(hashed, stored());
    put(
        api,
        json!({"cellphone":"+12025550121","citizen":"99000020000229001X"}),
    );
    let saved = read(api, key);
    assert_eq!(saved["citizen"], "99000020000229001X");
    assert_eq!(saved["cellphone"], "+12025550121");
    let list = api.call("GET", PATH, Null, 200);
    for name in ["cellphone", "citizen"] {
        assert!(list[0].get(name).is_none());
        api.call("GET", &format!("{PATH}?filter[{name}]=1234567"), Null, 422);
    }
    put(api, json!({"cellphone":null,"citizen":null}));
    let saved = read(api, key);
    for name in ["cellphone", "citizen"] {
        assert_eq!(saved.get(name), Some(&Null));
    }
    put(api, json!({"region_code":"0101"}));
    assert_eq!(read(api, key)["region_code"], "0101");
    let filtered = api.call("GET", "blog-articles?filter[region_code]=0101", Null, 200);
    assert_eq!(filtered.as_array().unwrap().len(), 1);
    assert_eq!(filtered[0]["id"], key);
    assert_eq!(
        api.call("GET", "blog-articles?filter[region_code]=0202", Null, 200),
        json!([])
    );
    put(api, json!({"region_code":null}));
    put(
        api,
        json!({"alert_time":"08:59:59","alert_until":"09:00:00"}),
    );
    for bad in [
        json!({"alert_time":"09:00:01"}),
        json!({"alert_time":null}),
        json!({"alert_until":"08:59:58"}),
    ] {
        reject(api, bad);
    }
    put(api, json!({"alert_until":"08:59:59"}));
    let saved = read(api, key);
    for field in ["alert_time", "alert_until"] {
        assert_eq!(saved[field], "08:59:59");
    }
    put(api, json!({"alert_time":null,"alert_until":null}));
    put(api, json!({"leaving_on":null}));
    assert_eq!(read(api, key)["instructions"], steps);
    put(
        api,
        json!({"visited_on":null,"keywords":null,"attributes":[],"instructions":[]}),
    );
    let saved = read(api, key);
    assert_eq!(saved["instructions"], json!([]));
    assert_eq!(saved.get("keywords"), Some(&Null));
    assert_eq!(saved["attributes"], json!([]));
    put(
        api,
        json!({"weighting":-10,"references":[reference(json!({"progress":"0.00","stars":1}))]}),
    );
    let saved = read(api, key);
    assert_eq!(saved["weighting"], -10);
    assert_eq!(saved["references"][0]["stars"], 1);
    assert_eq!(saved["references"][0]["progress"], "0.00");
    reject(api, json!({"priority":false}));
    reject(api, json!({"summary":null}));
    put(api, json!({"pieces":10}));
    put(api, json!({"priority":false}));
    reject(api, json!({"pieces":1}));
    put(api, json!({"pieces":1,"summary":null}));
    let saved = read(api, key);
    assert_eq!(saved["priority"], false);
    assert_eq!(saved.get("summary"), Some(&Null));
    rich(api, key);
}
