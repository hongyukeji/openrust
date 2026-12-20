//! 浏览器只发送检查点。独立 Rust 会话验证数据库、原始响应、导出、授权及并发更新。
use super::{Host, Session, export, fixture, http};
use acceptance::{run, source};
use serde_json::{Value, Value::Null, json};
use std::{process::Command, sync::Mutex};
const RESOURCE: &str = "blog-articles";
fn article(api: &mut Session, id: u64) -> Value {
    api.call("GET", &format!("{RESOURCE}/{id}"), Null, 200)
}
fn created(host: &Host, api: &mut Session) -> (u64, String) {
    let found = api.call("GET", "blog-articles?search=browser", Null, 200);
    let [draft] = found.as_array().unwrap().as_slice() else {
        panic!("预期唯一草稿")
    };
    let key = draft["id"].as_u64().unwrap();
    let item = article(api, key);
    for record in [draft, &item] {
        assert!(record.get("password").is_none() && record.get("origin_code").is_none());
    }
    let password = host
        .db
        .column(&format!(
            "SELECT password FROM blog_articles WHERE id={key}"
        ))
        .remove(0);
    assert!(!password.is_empty() && !password.contains("admin-session-fixture"));
    assert_eq!(
        host.db.column(&format!(
            "SELECT origin_code FROM blog_articles WHERE id={key}"
        )),
        ["backoffice"]
    );
    host.db.fixture_write(&format!(
        "UPDATE blog_articles SET origin_code='external' WHERE id={key}"
    ));
    let ops: Value = serde_json::from_str(item["formatted"].as_str().unwrap()).unwrap();
    assert_eq!(
        ops["ops"][0],
        json!({"insert":"Test","attributes":{"bold":true}})
    );
    assert_eq!(
        ops["ops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|op| op["insert"].as_str().unwrap())
            .collect::<String>(),
        "Test\n<img src=x>\n"
    );
    let mut formats = item["formats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect::<Vec<_>>();
    formats.sort_unstable();
    assert_eq!(formats, ["epub", "pdf"]);
    fields(
        &item,
        json!({
        "summary":"memo","settings_text":r#"{"big":900719925474099312345,"unit":"two  spaces"}"#,
        "instructions":["Review, check","发布"],"keywords":["OpenRust","foo,bar"],"attributes":[["lang","简体中文"],["mime","a,b"]],
        "glyph":"settings","citizen":"99000020000229001X","cellphone":"+12025550121","region_code":"0101","market":"hz","catalog":"design","shade":"#fF12ab",
        "weighting":10,"cost":"900719925474099312345.60","weight":"-0.12340","visited_on":"2024-02-29","alert_time":"08:45:00"
        }),
    );
    fields(
        &item["references"][0],
        json!({"proof":"Review","verified_at":"2024-03-10T02:30:05Z","formats":["pdf","epub"],"commendation":"useful","stars":5,"snippet":"<img src=x onerror=\"window.injected=true\">\n# example","progress":"100.00"}),
    );
    (key, password)
}
fn fields(row: &Value, expected: Value) {
    for (k, v) in expected.as_object().unwrap() {
        assert_eq!(row.get(k), Some(v), "{k}");
    }
}
fn ranges(api: &mut Session) {
    for query in [
        "min[visited_on]=2024-02-30",
        "max[visited_on]=0000-01-01",
        "min[visited_on]=2024-03-01&max[visited_on]=2024-02-29",
    ] {
        api.call("GET", &format!("{RESOURCE}?{query}"), Null, 422);
    }
    let data = export::grid(
        api,
        RESOURCE,
        "?min[visited_on]=2024-02-29&max[visited_on]=2024-02-29",
    );
    for text in [
        "foo,bar",
        "简体中文",
        "Typed browser",
        "900719925474099312345.60",
        "-0.12340",
    ] {
        assert!(data.contains(text));
    }
    assert!(!export::grid(api, RESOURCE, "?min[visited_on]=2024-03-01").contains("Typed browser"));
}
fn edited(host: &Host, api: &mut Session, key: u64, original: &str) {
    let row = article(api, key);
    fields(
        &row,
        json!({"weighting":0,"instructions":["发布"],"keywords":["OpenRust"],"attributes":[["mime","a,b"]],
 "shade":null,"formats":["pdf"],"glyph":null,"region_code":"0202","market":"zj","catalog":"journal","pieces":0,"summary":null,
 "cost":null,"weight":"-0.12340","leaving_on":null,"visited_on":null,"alert_time":"00:00:01"}),
    );
    fields(
        &row["references"][0],
        json!({"commendation":null,"stars":null,"formats":["pdf"],"verified":false,"proof":null,
 "progress":"100.00","expires_at":"2024-11-03T01:30:01Z","verified_at":"2024-11-03T01:30:00Z"}),
    );
    assert!(row.get("password").is_none());
    assert_eq!(
        host.db.column(&format!(
            "SELECT password FROM blog_articles WHERE id={key}"
        )),
        [original]
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT origin_code FROM blog_articles WHERE id={key}"
        )),
        ["external"]
    );
}
fn reject(api: &mut Session, key: u64) -> u64 {
    let rev = article(api, key)["revision"].as_u64().unwrap();
    for extra in [
        json!({}),
        json!({"notify":true}),
        json!({"notify":false,"reason":"hidden"}),
        json!({"notify":0}),
    ] {
        let mut payload =
            json!({"versions":{(key.to_string()):rev},"source_revision":1,"channel":"local"});
        payload
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        api.call(
            "POST",
            &format!("{RESOURCE}/{key}/actions/restore"),
            payload,
            422,
        );
    }
    assert_eq!(article(api, key)["revision"], rev);
    rev
}
fn pair(api: &mut Session, keys: [u64; 2]) -> [Value; 2] {
    keys.map(|key| {
        let row = article(api, key);
        json!([row["title"], row["revision"]])
    })
}
fn setup(api: &mut Session) -> [u64; 2] {
    let keys = ["First", "Second"].map(|name| {
        let id = api.call(
            "POST",
            RESOURCE,
            json!({"title":name,"content":"Version one","formats":["pdf"]}),
            201,
        )["id"]
            .as_u64()
            .unwrap();
        api.call(
            "PATCH",
            &format!("{RESOURCE}/{id}"),
            json!({"title":format!("{name} edited"),"versions":{(id.to_string()):1}}),
            200,
        );
        id
    });
    let [a, b] = keys;
    api.call(
        "PATCH",
        &format!("{RESOURCE}/{a}"),
        json!({"title":"First again","versions":{(a.to_string()):2}}),
        200,
    );
    for (revision, version, status) in [(2, 2, 422), (1, 1, 409)] {
        let body = json!({"notify":false,"channel":"local","ids":keys,"versions":{(a.to_string()):3,(b.to_string()):version},"source_revision":revision});
        api.call("POST", "blog-articles/bulk/restore", body, status);
        assert_eq!(
            pair(api, keys),
            [json!(["First again", 3]), json!(["Second edited", 2])]
        );
    }
    keys
}
fn reader(server: &http::Server, host: &Host, api: &mut Session, source: u64) -> u64 {
    host.db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT 'Reader','reader@example.test',password FROM blog_articles WHERE id={source}"));
    let id = host
        .db
        .column("SELECT id FROM users WHERE email='reader@example.test'")[0]
        .parse::<u64>()
        .unwrap();
    let read = ["admin.access", "blog.article.view_any", "blog.article.view"];
    let role_data = |extra: &[&str]| json!({"name":"Reader","abilities":read.iter().chain(extra).collect::<Vec<_>>()});
    let role = api.call("POST", "roles", role_data(&["blog.article.create"]), 201)["id"]
        .as_u64()
        .unwrap();
    api.call("PUT", &format!("roles/{role}/users/{id}"), json!({}), 204);
    let mut user = Session::login(server, "reader");
    let mine = user.call(
        "POST",
        RESOURCE,
        json!({"title":"Read only","content":"Body","priority":false,"formats":["pdf"]}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    host.db.fixture_write(&format!("UPDATE blog_articles SET citizen='99000020000229001X',cellphone='+12025550121' WHERE id={mine}"));
    let before = article(&mut user, mine);
    assert!(before.get("citizen").is_none() && before.get("cellphone").is_none());
    api.call(
        "PUT",
        &format!("roles/{role}"),
        role_data(&["blog.article.update", "blog.article.fields.citizen.read"]),
        200,
    );
    let visible = article(&mut user, mine);
    assert_eq!(visible["citizen"], "99000020000229001X");
    assert!(visible.get("cellphone").is_none());
    let denied = |user: &mut Session, mut change: Value| {
        change["versions"] = json!({(mine.to_string()):1});
        user.call("PATCH", &format!("{RESOURCE}/{mine}"), change, 403);
    };
    denied(&mut user, json!({"citizen":null}));
    denied(&mut user, json!({"password":"unauthorized"}));
    api.call("PUT", &format!("roles/{role}"), role_data(&[]), 200);
    assert_eq!(visible["$display"]["citizen"], "Restricted");
    let current = article(&mut user, mine);
    assert!(current.get("citizen").is_none() && current["$display"].get("citizen").is_none());
    denied(&mut user, json!({"priority":true}));
    mine
}
pub(super) fn check(host: &Host, server: &http::Server, admin: Session<'_>) {
    let zone = match host.db.driver {
        "sqlite" => "America/New_York",
        "mysql" => "Asia/Shanghai",
        "pgsql" => "Pacific/Auckland",
        _ => unreachable!(),
    };
    let bridge = fixture::Fixture::new();
    let state = Mutex::new((admin, 0, String::new(), 0, [0; 2]));
    let stages = [
        "/created", "/ranges", "/edited", "/reject", "/restore", "/bulk", "/stale", "/trash",
        "/reader",
    ];
    let (status,_)=bridge.respond(stages.len(),|step,r|{
 assert_eq!(r.method,"POST");assert_eq!(r.uri,stages[step]);
 let mut lock=state.lock().unwrap();
 let (api,key,password,revision,keys)=&mut *lock;
 let mut data=json!({});
 match r.uri.as_str(){
 "/created"=>{(*key,*password)=created(host,api);data=json!({"key":*key});}
 "/ranges"=>ranges(api),
 "/edited"=>edited(host,api,*key,password),
 "/reject"=>{*revision=reject(api,*key);data=json!({"rev":*revision});}
 "/restore"=>{
 assert_eq!(article(api,*key)["revision"],*revision+1);
 *keys=setup(api);data=json!({"records":keys});
 }
 "/bulk"=>{
 let history=keys.map(|key|api.envelope("GET",&format!("{RESOURCE}/{key}?blocks=1"),Null,200)["history"][0].clone());
 assert_eq!(history[0],history[1]);
 assert_eq!(history[0]["action"],"restore");assert!(history[0].get("ids").is_none());
 assert_eq!(pair(api,*keys),[json!(["First",4]),json!(["Second",3])]);
 }
 "/stale"=>{
 assert_eq!(article(api,keys[0])["revision"],4);
 api.call("PATCH",&format!("{RESOURCE}/{}",keys[0]),json!({"pieces":10,"summary":"Ready","versions":{(keys[0].to_string()):4}}),200);
 }
 "/trash"=>{
 fields(&article(api,keys[0]),json!({"revision":7,"priority":false,"summary":"Ready"}));
 api.call("DELETE",&format!("{RESOURCE}/{}",keys[0]),json!({"versions":{(keys[0].to_string()):7}}),200);
 }
 "/reader"=>data=json!({"mine":reader(server,host,api,*key)}),
 _=>unreachable!()
 }
 fixture::Reply::json(data)
 },||run(Command::new("node").current_dir(source()).arg("tests/admin/fields.mjs")
 .arg(format!("http://localhost:{}/admin",server.address.port())).arg(bridge.url()).arg(zone).arg(std::env::temp_dir().join(format!("typed-{}.png",host.db.driver))),300));
    assert!(status.success());
}
