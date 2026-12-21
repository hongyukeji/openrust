//! 仅从公开接口注册，记录多钩子顺序、事务失败及提交后的事件。
use super::*;
use module_cms::extensions::{Draft, DraftField, DraftHook, Registry, RevisionSaved};
use openrust::{
    foundation::Application,
    http::{HttpError, HttpFuture},
    support::{ProviderResult, ServiceProvider},
};
use std::sync::{Arc, Mutex};

struct Policy(&'static str);
impl DraftHook for Policy {
    fn normalize(
        &self,
        editor: i64,
        field: DraftField,
        text: &mut String,
    ) -> Result<(), HttpError> {
        assert_eq!(editor, 1);
        if field == DraftField::Title {
            text.push_str(self.0);
        } else {
            *text = text.trim().into();
        }
        Ok(())
    }

    fn validate(&self, draft: &Draft<'_>) -> Result<(), HttpError> {
        assert_eq!(draft.editor_id, 1);
        assert!(draft.title.ends_with("ABC"));
        if draft.content == "reject" {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Editorial(Arc<Mutex<Vec<RevisionSaved>>>);
impl ServiceProvider for Editorial {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        let seen = self.0.clone();
        Box::pin(async move {
            app.register_services(move |services| {
                services
                    .events()
                    .listen(move |event: openrust::event::Event<RevisionSaved>| {
                        let seen = seen.clone();
                        async move {
                            assert!(!openrust::database::Db::has_active_transaction().unwrap());
                            seen.lock().unwrap().push((*event).clone());
                        }
                    });
            })
            .await
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let registry = app.make::<Registry>().await?;
            registry.register_hook("second", 20, Policy("C"))?;
            registry.register_hook("first", 20, Policy("B"))?;
            registry.register_hook("third", 10, Policy("A"))?;
            assert!(registry.register_hook("third", 15, Policy("X")).is_err());
            assert!(registry.register_hook("bad.key", 10, Policy("X")).is_err());
            Ok(())
        })
    }
}

#[tokio::test]
async fn draft_hooks_revalidate_normalized_input_and_publish_only_committed_revisions() {
    let observer = Editorial::default();
    let mut app = Box::pin(test_site::<false>(vec![Box::new(observer.clone())])).await;
    let author = editor(&mut app).await;
    let model=create(&mut app,&author,"cms-models",json!({"title":"Stories","handle":"stories","attributes":[{"handle":"note","kind":"text","label":"Note"}]})).await;
    let input = |title: &str, content: &str| json!({"title":title,"content":content,"model_id":model,"attributes":[{"handle":"note","field_value":"Private"}]});
    for (body, code) in [
        (input(&"x".repeat(158), "ok"), 422),
        (input("Entry", "    "), 422),
        (input("Entry", " reject "), 409),
    ] {
        app.call(author.request("POST", "cms-entries", body))
            .await
            .unwrap()
            .assert_status(code);
    }
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for table in ["cms_entries", "cms_entry_values", "cms_entry_revisions"] {
        assert_eq!(db.table(table).count().await.unwrap(), 0);
    }
    assert!(observer.0.lock().unwrap().is_empty());
    let id = create(&mut app, &author, "cms-entries", input("Entry", " ok ")).await;
    let get = || author.request("GET", &format!("cms-entries/{id}"), json!({}));
    let saved = app.call(get()).await.unwrap().json()["data"].clone();
    assert_eq!(saved["title"], "EntryABC");
    assert_eq!(saved["content"], "ok");
    let patch = |content: &str| {
        author.request(
            "PATCH",
            &format!("cms-entries/{id}"),
            json!({"versions":{id.to_string():1},"content":content}),
        )
    };
    app.call(patch("reject")).await.unwrap().assert_status(409);
    assert_eq!(app.call(get()).await.unwrap().json()["data"], saved);
    app.call(patch(" next ")).await.unwrap().assert_ok();
    app.call(patch("late")).await.unwrap().assert_status(409);
    app.call(author.request(
        "POST",
        &format!("cms-entries/{id}/actions/restore"),
        json!({"source_revision":1,"versions":{id.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(author.request(
        "POST",
        &format!("cms-entries/{id}/actions/submit"),
        json!({"versions":{id.to_string():3}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    assert_eq!(db.table("cms_entry_revisions").count().await.unwrap(), 4);
    let events = observer.0.lock().unwrap();
    assert_eq!(
        events
            .iter()
            .map(|e| (e.entry_id, e.editor_id, e.revision, e.restored_from))
            .collect::<Vec<_>>(),
        [
            (id, 1, 1, None),
            (id, 1, 2, None),
            (id, 1, 3, Some(1)),
            (id, 1, 4, None)
        ]
    );
}
