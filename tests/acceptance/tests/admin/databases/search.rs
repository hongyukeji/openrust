use super::*;
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let resource = "blog-articles";
    db.fixture_write("INSERT INTO blog_articles(author_id,title,summary,content) VALUES (2,'Outside author','Needle347','Other body'),(1,'Body only',NULL,'Needle347')");
    let [a, b] = ["First", "Needle347"].map(|title| {
        insert(
            client,
            resource,
            json!({"title":title,"summary":"Needle347","content":"Body"}),
        )
    });
    let path = "?search=needle347&sort=id";
    let list =
        |actor: &mut Session, q: &str| actor.envelope("GET", &format!("{resource}{q}"), Null, 200);
    let query = |actor: &mut Session, q: &str| ids(&list(actor, q)["data"]);
    let rows = list(peer, path);
    assert_eq!(rows["meta"]["total"], 2);
    assert_eq!(ids(&rows["data"]), [a, b]);
    assert_eq!(query(peer, &format!("{path}&per_page=1&page=2")), [b]);
    let narrow = format!("{path}&match[summary]=NeedLe&match[title]=irs");
    let result = list(peer, &narrow);
    assert_eq!(result["meta"]["total"], 1);
    assert_eq!(ids(&result["data"]), [a]);
    assert!(query(peer, &format!("{narrow}&min[id]={b}")).is_empty());
    assert_eq!(query(peer, "?match[title]=needle347"), [b]);
    assert_eq!(list(peer, "?match[summary]=needle347")["meta"]["total"], 2);
    assert!(
        !export::grid(peer, resource, &format!("{path}&match[title]=needle347")).contains("First")
    );
    assert_eq!(
        list(peer, &format!("{narrow}&match_mode=all"))["meta"]["total"],
        1
    );
    let either = format!("{narrow}&match_mode=any");
    assert_eq!(query(peer, &either), [a, b]);
    assert_eq!(query(peer, &format!("{either}&min[id]={b}")), [b]);
    assert!(
        query(
            peer,
            &either.replace("search=needle347", "search=absent-347")
        )
        .is_empty()
    );
    let check_sheet = |actor: &Session, q: &str| {
        let sheet = export::grid(actor, resource, q);
        assert!(
            sheet.contains("First")
                && !sheet.contains("Outside author")
                && !sheet.contains("Body only")
        );
    };
    check_sheet(peer, &either);
    for invalid in [
        "match_mode=any",
        "match_mode[any]=1&match[title]=irs",
        "match_mode=or&match[title]=irs",
        "match_mode=any&match[title]=irs&match[content]=Body",
        "match=bad",
        "match[title][]=x",
        "match[content]=Body",
        &format!("match[summary]={}", "a".repeat(513)),
        "match[id]=1",
    ] {
        peer.call("GET", &format!("{resource}?{invalid}"), Null, 422);
    }
    let bounds = format!("&min[id]={b}&max[id]={b}");
    let exact = list(peer, &format!("{path}{bounds}"));
    assert_eq!(exact["meta"]["total"], 1);
    assert_eq!(ids(&exact["data"]), [b]);
    assert!(!export::grid(peer, resource, &format!("{path}{bounds}")).contains("First"));
    assert_eq!(query(peer, &format!("{path}&max[id]={a}")), [a]);
    assert!(query(peer, "?min[id]=9223372036854775807").is_empty());
    for invalid in [
        "max[id]=9223372036854775808",
        "max[id]=01",
        "min[id]=0.1",
        "min=1",
        "min[title]=1",
        "max[id][]=1",
        "min[id]=5&max[id]=4",
        "max[revision]=3",
    ] {
        peer.call("GET", &format!("{resource}?{invalid}"), Null, 422);
    }
    check_sheet(peer, path);
    client.call("DELETE", &format!("{resource}/{a}"), revision(a, 1), 200);
    for q in [path, &either] {
        assert_eq!(query(peer, q), [b]);
        assert_eq!(query(peer, &format!("/trash{q}")), [a]);
    }
    assert!(query(peer, &format!("/trash{path}{bounds}")).is_empty());
    assert_eq!(query(peer, &format!("/trash{narrow}")), [a]);
    assert!(query(peer, &narrow).is_empty());
    client.call("GET", &format!("{resource}?search[]=bad"), Null, 422);
}
