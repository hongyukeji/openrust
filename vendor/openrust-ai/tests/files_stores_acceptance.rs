use openrust::{foundation::configuration::Routing, support::facades::Route, testing::TestApp};
use openrust_ai::{AiError, FileUpload, Files, StoreOptions, Stores};
use serde_json::{Map, json};

#[tokio::test]
async fn file_and_store_fakes_preserve_connection_and_member_scope()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/file-store", || async {
                    assert!(!Files::is_faked().unwrap());
                    assert!(!Stores::is_faked().unwrap());
                    Stores::fake_with(|name| Ok(Stores::fake_id(name))).unwrap();
                    assert!(Files::is_faked().unwrap());
                    assert!(Stores::is_faked().unwrap());

                    let primary = Some("primary");
                    let secondary = Some("secondary");
                    let first = Files::put(
                        FileUpload::from_bytes("first", "same.txt").unwrap(),
                        primary,
                    )
                    .await
                    .unwrap();
                    let other = Files::put(
                        FileUpload::from_bytes("other", "same.txt").unwrap(),
                        secondary,
                    )
                    .await
                    .unwrap();
                    let second = Files::put(
                        FileUpload::from_bytes("second", "second.txt").unwrap(),
                        primary,
                    )
                    .await
                    .unwrap();
                    assert_eq!(first.id(), Files::fake_id("same.txt"));
                    assert_eq!(first.id(), other.id());
                    assert_eq!(
                        first.refresh().await.unwrap().contents().await.unwrap(),
                        "first"
                    );
                    assert_eq!(other.contents().await.unwrap(), "other");
                    Files::assert_stored(|upload| {
                        upload.provider == "primary" && upload.content == "first"
                    })
                    .unwrap();
                    let page = Files::list(None, 1, primary).await.unwrap();
                    let next = Files::list(page.next_cursor.as_deref(), 1, primary)
                        .await
                        .unwrap();
                    assert_ne!(page.files[0].id(), next.files[0].id());

                    let options = StoreOptions {
                        description: Some("documents"),
                        ..Default::default()
                    };
                    let store = Stores::create_with("vectors", options, primary)
                        .await
                        .unwrap();
                    let other_store = Stores::create("vectors", secondary).await.unwrap();
                    assert_eq!(store.id(), other_store.id());
                    assert_eq!(
                        store.refresh().await.unwrap().id(),
                        Stores::fake_id("vectors")
                    );
                    Stores::assert_created_where(|created| {
                        created.provider == "primary"
                            && created.description.as_deref() == Some("documents")
                    })
                    .unwrap();
                    let attributes = Map::new();
                    assert!(matches!(
                        store.add(&other, &attributes).await,
                        Err(AiError::ResourceScopeMismatch)
                    ));
                    let member = store.add(&first, &attributes).await.unwrap();
                    store.add_file_id(second.id(), &attributes).await.unwrap();
                    assert!(matches!(
                        other_store.remove(&member, true).await,
                        Err(AiError::ResourceScopeMismatch)
                    ));
                    assert!(other_store.files(None, 10).await.unwrap().files.is_empty());
                    let members = store.files(None, 1).await.unwrap();
                    let next = store
                        .files(members.next_cursor.as_deref(), 1)
                        .await
                        .unwrap();
                    assert_ne!(members.files[0].id(), next.files[0].id());
                    assert_eq!(member.file_id(), Some(first.id()));
                    assert!(store.remove(&member, true).await.unwrap());
                    Files::assert_deleted_where(|deleted| {
                        deleted.provider == "primary" && deleted.id == first.id()
                    })
                    .unwrap();
                    assert!(matches!(
                        first.contents().await,
                        Err(AiError::ProviderStatus(404))
                    ));
                    assert_eq!(
                        Files::get(other.id(), secondary)
                            .await
                            .unwrap()
                            .contents()
                            .await
                            .unwrap(),
                        "other"
                    );
                    assert_eq!(store.files(None, 10).await.unwrap().files.len(), 1);
                    assert!(Stores::delete(store.id(), primary).await.unwrap());
                    Stores::assert_deleted_where(|deleted| {
                        deleted.provider == "primary" && deleted.id == store.id()
                    })
                    .unwrap();
                    assert!(
                        Stores::list(None, 10, primary)
                            .await
                            .unwrap()
                            .stores
                            .is_empty()
                    );
                    assert_eq!(
                        Stores::list(None, 10, secondary)
                            .await
                            .unwrap()
                            .stores
                            .len(),
                        1
                    );
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    app.get("/file-store").await?.assert_ok();
    Ok(())
}
