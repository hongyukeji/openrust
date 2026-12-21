//! 在同一会话内切换语言并修改字典，复查表单约束和历史记录。
use super::*;
fn locale(c: &Client, module: &str, index: usize) {
    let locale = ["en", "zh-Hans", "zh-Hant"][index];
    let suffix = format!("?locale={locale}");
    let (resource, ability, label) = match module {
        "blog" => (
            "blog-articles",
            "blog.article.view_any",
            ["Blog drafts", "博客草稿", "部落格草稿"][index],
        ),
        "forum" => (
            "forum-topics",
            "forum.topic.view_any",
            ["Forum topics", "论坛主题", "論壇主題"][index],
        ),
        _ => unreachable!(),
    };
    let menus = c.get(&format!("menus{suffix}"));
    assert_eq!(find(&menus, "resource", resource)["label"], label);
    assert_eq!(
        c.get(&format!("me{suffix}"))["permission_labels"][ability]["group"],
        label
    );
    assert_eq!(
        c.get(&format!("roles/scopes{suffix}"))["resources"][resource],
        label
    );
    let schema = c.get(&format!("schemas/{resource}{suffix}"));
    let fields = &schema["fields"];
    assert_eq!(
        find(fields, "name", "title")["label"],
        ["Title", "标题", "標題"][index]
    );
    if module == "blog" {
        let [change, restore, submit] = array(&schema["custom"]) else {
            panic!("博客操作目录不完整")
        };
        assert_eq!(change["name"], "move_category");
        assert_eq!(restore["name"], "restore");
        assert_eq!(submit["name"], "submit");
        assert_eq!(
            submit["label"],
            ["Submit for review", "提交审核", "提交審核"][index]
        );
        assert_eq!(submit["bulk"], false);
        assert_eq!(
            restore["label"],
            ["Restore draft", "恢复草稿", "還原草稿"][index]
        );
        assert_eq!(restore["icon"], "history");
        assert_eq!(restore["on_edit"], true);
        assert!(text(&restore["confirmation"]).contains(
            [
                "references stay unchanged",
                "参考资料保持不变",
                "參考資料保持不變"
            ][index]
        ));
        assert_eq!(
            restore["fields"][0]["label"],
            ["Source revision", "来源版本", "來源版本"][index]
        );
    } else {
        let options = [
            ["Question", "Discussion"],
            ["提问", "讨论"],
            ["提問", "討論"],
        ][index];
        assert_eq!(
            find(fields, "name", "kind")["options"],
            json!([["question", options[0]], ["discussion", options[1]]])
        );
        assert_eq!(
            schema["form"]["properties"]["kind"]["x-enum-labels"],
            json!(options)
        );
    }
}
const DICT: &str = "dashboard/dictionaries";
fn bindings(c: &Client) {
    let source = json!({"code":"forum_kind","label":"主题类型","en":"Topic kind","enabled":true});
    let id = c.insert(DICT, source.clone());
    let path = format!("{DICT}/{id}");
    let data = c.get(DICT);
    assert_eq!(
        data["bindings"]["forum_kind"]["references"],
        json!(["forum-topics.kind"])
    );
    let entries = array(&data["items"][0]["entries"]);
    let [question, discussion] = entries else {
        panic!("主题类型应有两个选项")
    };
    assert_eq!(question["value"], "question");
    assert_eq!(discussion["value"], "discussion");
    let mut other = entries.to_vec();
    other.push(json!({"value":"other","label":"Other","enabled":true}));
    c.write(
        "PUT",
        &path,
        422,
        updated(&source, json!({"revision":1,"entries":other})),
    );
    c.write("DELETE", &path, 409, json!({"revision":1}));
    let topic = "forum-topics";
    let sample = json!({"title":"Original","content":"Example","kind":"question"});
    let original = c.insert(topic, sample.clone());
    let q = updated(
        question,
        json!({"enabled":false,"label":"问答","en":"Questions","color":"#006688"}),
    );
    let d = updated(discussion, json!({"en":"Community discussion"}));
    c.write(
        "PUT",
        &path,
        200,
        updated(&source, json!({"revision":1,"entries":[d,q]})),
    );
    let schema = c.get("schemas/forum-topics");
    let kind = find(&schema["fields"], "name", "kind");
    assert_eq!(kind["disabled_options"], json!(["question"]));
    assert_eq!(kind["colors"]["question"], "#006688");
    assert_eq!(
        schema["form"]["properties"]["kind"]["enum"],
        json!(["discussion"])
    );
    assert_eq!(
        c.get("schemas/forum-topics?locale=en")["form"]["properties"]["kind"]["x-enum-labels"],
        json!(["Community discussion"])
    );
    assert_eq!(
        c.read("forum-topics?filter[kind]=question")["meta"]["total"],
        1
    );
    c.write("POST", topic, 422, sample);
    let path = format!("{topic}/{original}");
    c.write(
        "PATCH",
        &path,
        200,
        json!({"title":"Revised","versions":{(original.to_string()):1}}),
    );
    c.write(
        "DELETE",
        &path,
        200,
        json!({"versions":{(original.to_string()):2}}),
    );
    assert!(
        array(&c.get("audit?event=admin.api.dictionaries.update")["items"])
            .iter()
            .any(|r| r["record"] == id && r["status"] == 200)
    );
}
pub(super) fn check(c: &Client, context: &mut Value) {
    for module in c.host.mode.modules {
        for index in [0, 1, 2, 0] {
            locale(c, module, index);
        }
    }
    let pages = c.get("dashboard/pages");
    let index = |id| find(&pages, "id", id);
    assert_eq!(array(&pages).len(), 56);
    assert_eq!(
        array(&pages)
            .iter()
            .map(|p| text(&p["id"]))
            .collect::<std::collections::HashSet<_>>()
            .len(),
        56
    );
    assert_eq!(index("W01")["connected"], true);
    for (id, target) in [
        ("W01", ""),
        ("M02", "@queue"),
        ("U01", "@members"),
        ("U06", "@scopes"),
        ("S01", "@website"),
        ("S03", "@security"),
        ("S04", "@uploads"),
        ("S05", "@mail"),
        ("S06", "@parameters"),
        ("S07", "@dictionary-types"),
        ("S08", "@dictionary-items"),
    ] {
        assert_eq!(index(id)["target"], target);
    }
    assert_eq!(&c.get("dashboard/pages/U02"), index("U02"));
    let entry = json!({"value":"web","label":"网页","enabled":true});
    let labels = json!({"code":"channels","label":"渠道","enabled":true,"entries":[entry]});
    c.write(
        "POST",
        DICT,
        422,
        updated(&labels, json!({"entries":[entry,entry]})),
    );
    let path = format!("{DICT}/{}", c.insert(DICT, labels.clone()));
    c.write("POST", DICT, 409, labels.clone());
    c.write("DELETE", &path, 409, json!({"revision":1}));
    c.write(
        "PUT",
        &path,
        200,
        updated(&labels, json!({"revision":1,"entries":[]})),
    );
    c.write("PUT", &path, 409, updated(&labels, json!({"revision":1})));
    c.write("DELETE", &path, 204, json!({"revision":2}));
    if c.host.mode.modules.contains(&"forum") {
        bindings(c);
    }
    let site = "settings/website";
    let initial = c.get(site)["values"].take();
    for invalid in [
        json!({"icon":"//example.test/x.png"}),
        json!({"logo":"/../x.png"}),
        json!({"timezone":"Not/AZone"}),
        json!({"password":"secret"}),
    ] {
        c.write(
            "PATCH",
            site,
            422,
            json!({"original":initial,"values":invalid}),
        );
    }
    let change = json!({"original":initial,"values":{"name":"Editorial <demo>","icon":"/images/icon.png","description":"News","timezone":"Asia/Shanghai"}});
    c.write("PATCH", site, 204, change.clone());
    c.write("PATCH", site, 409, change);
    let saved = c.get(site)["values"].take();
    assert_eq!(saved["description"], "News");
    assert_eq!(saved["timezone"], "Asia/Shanghai");
    if !c.host.mode.api {
        let html = String::from_utf8(c.raw("GET", "/admin", &[200], Null, "")).unwrap();
        assert!(
            html.contains("content=\"Editorial &lt;demo&gt;\"")
                && html.contains("rel=\"icon\" href=\"/images/icon.png\"")
        );
    }
    c.write(
        "PATCH",
        site,
        204,
        json!({"original":saved,"values":{"description":""}}),
    );
    assert_eq!(c.get(site)["values"]["description"], "");
    context["website"] = json!(endpoint(site));
    context["initial"] = initial;
}
