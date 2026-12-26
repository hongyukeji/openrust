//! 外部实现仅使用公开契约；具名解析及所有存储入口不依赖框架私有类型。
use openrust::{
    config::Repository,
    filesystem::{FilesystemAdapter, FilesystemError, FilesystemManager, Visibility},
};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

#[path = "../../../tests/support/driver_extensions/storage.rs"]
mod external;
use external::External;

mod paging {
    use super::*;
    use openrust::{
        contracts::filesystem::{Cloud, FileStream, Filesystem},
        filesystem::{FilesystemFuture, FilesystemResult, WriteOptions},
        http::UploadedFile,
        storage,
        stream::{BoxStream, StreamExt, TryStreamExt},
        support::facades::Storage,
        testing::TestApp,
    };

    struct Paged {
        disk: Arc<FilesystemAdapter>,
        writes: Arc<AtomicUsize>,
        pages: Arc<AtomicUsize>,
        reported_size: Option<u64>,
    }

    impl Cloud for Paged {
        fn url(&self, path: &str) -> FilesystemResult<String> {
            self.disk.url(path)
        }
    }

    impl Filesystem for Paged {
        external::external_operations!();

        fn list_entries<'a>(
            &'a self,
            directory: &'a str,
            recursive: bool,
            directories: bool,
        ) -> BoxStream<'a, FilesystemResult<String>> {
            Box::pin(async_stream::try_stream! {
                let name = if directories { "images" } else { "logo.png" };
                self.pages.fetch_add(1, Ordering::SeqCst);
                yield format!("{directory}/{name}");
                yield format!("{directory}/old-{name}");
                self.pages.fetch_add(1, Ordering::SeqCst);
                if directory == "broken" {
                    Err(FilesystemError::UnsupportedOperation)?;
                }
                if recursive {
                    yield format!("{directory}/archive/{name}");
                }
            })
        }
    }

    #[tokio::test]
    async fn native_listing_pulls_pages_on_demand_and_preserves_legacy_drivers()
    -> openrust::Result<()> {
        let mut app = TestApp::create(|builder| {
            builder.with_config(|_, _| {
                Ok([(
                    "filesystems".into(),
                    json!({"default":"paged","disks":{
                        "base":{"driver":"local","root":"base","throw":true},
                        "paged":{"driver":"paged"},"legacy":{"driver":"legacy"}
                    }}),
                )]
                .into())
            })
        })
        .unwrap();
        app.boot().await.unwrap();
        app.app()
            .scope(async {
                let pages = Arc::new(AtomicUsize::new(0));
                let counter = pages.clone();
                Storage::extend("paged", move |manager, _| {
                    Ok(Arc::new(FilesystemAdapter::custom(
                        Arc::new(Paged {
                            disk: manager.disk(Some("base"))?,
                            writes: Arc::default(),
                            pages: counter.clone(),
                            reported_size: None,
                        }),
                        true,
                        false,
                        None,
                    )))
                })?;
                let disk = storage::default_disk()?;
                let mut stream = disk.all_files("assets");
                assert_eq!(pages.load(Ordering::SeqCst), 0);
                assert_eq!(stream.try_next().await?.as_deref(), Some("assets/logo.png"));
                drop(stream);
                assert_eq!(pages.swap(0, Ordering::SeqCst), 1);
                for (stream, name, recursive) in [
                    (disk.files("assets"), "logo.png", false),
                    (disk.all_files("assets//./"), "logo.png", true),
                    (disk.directories("assets"), "images", false),
                    (disk.all_directories("assets"), "images", true),
                ] {
                    let mut expected = vec![format!("assets/{name}"), format!("assets/old-{name}")];
                    if recursive {
                        expected.push(format!("assets/archive/{name}"));
                    }
                    assert_eq!(stream.try_collect::<Vec<_>>().await?, expected);
                    assert_eq!(pages.swap(0, Ordering::SeqCst), 2);
                }
                let mut broken = disk.files("broken");
                assert_eq!(broken.try_next().await?.as_deref(), Some("broken/logo.png"));
                assert_eq!(
                    broken.try_next().await?.as_deref(),
                    Some("broken/old-logo.png")
                );
                assert_eq!(pages.load(Ordering::SeqCst), 1);
                let error = broken.try_next().await.unwrap_err();
                assert!(matches!(
                    error.downcast_ref::<FilesystemError>(),
                    Some(FilesystemError::UnsupportedOperation)
                ));
                assert!(broken.next().await.is_none());
                assert_eq!(pages.load(Ordering::SeqCst), 2);

                Storage::extend("legacy", |manager, _| {
                    Ok(Arc::new(FilesystemAdapter::custom(
                        Arc::new(External {
                            disk: manager.disk(Some("base"))?,
                            writes: Arc::default(),
                            reported_size: None,
                        }),
                        true,
                        false,
                        None,
                    )))
                })?;
                let legacy = storage::disk("legacy")?;
                Storage::disk(Some("base"))?
                    .put("a/b/c/file", b"body")
                    .await?;
                assert!(legacy.files("a").try_next().await?.is_none());
                assert_eq!(
                    legacy.all_files("a").try_collect::<Vec<_>>().await?,
                    ["a/b/c/file"]
                );
                assert_eq!(
                    legacy.directories("a").try_collect::<Vec<_>>().await?,
                    ["a/b"]
                );
                assert_eq!(
                    legacy.all_directories("a").try_collect::<Vec<_>>().await?,
                    ["a/b", "a/b/c"]
                );
                Ok(())
            })
            .await
    }
}

fn manager(root: &std::path::Path) -> FilesystemManager {
    let repo = Repository::new(std::collections::BTreeMap::from([(
        "filesystems".into(),
        json!({"default":"remote", "disks":{
         "base":{"driver":"local", "root":"base", "throw":true},
         "remote":{"driver":"external", "root":"ignored", "serve":true},
         "other":{"driver":"external", "backing":"other_base", "url":"https://cdn.example/assets"},
            "other_base":{"driver":"local", "root":"other", "throw":true}
        }}),
    )]));
    FilesystemManager::new(Arc::new(repo), root.into())
}
fn register(manager: &FilesystemManager, writes: Arc<AtomicUsize>, builds: Arc<AtomicUsize>) {
    manager.extend("external", move |manager, config| {
        builds.fetch_add(1, Ordering::SeqCst);
        // 工厂解析另一磁盘，验证管理器没有持有全局缓存锁。
        let disk = manager.disk(Some(config["backing"].as_str().unwrap_or("base")))?;
        Ok(Arc::new(FilesystemAdapter::custom(
            Arc::new(External {
                disk,
                writes: writes.clone(),
                reported_size: config["reported_size"].as_u64(),
            }),
            true,
            false,
            config["url"].as_str().map(str::to_owned),
        )))
    });
}

#[tokio::test]
async fn invalid_external_stream_lengths_preserve_source_and_destination() {
    use openrust::{
        config::filesystems::ReadThroughDisk,
        contracts::{container::Container as _, foundation::Application as _},
        foundation::configuration::{ReportDecision, Routing},
        http::{Body, StatusCode},
        storage,
        stream::TryStreamExt as _,
        support::facades::Route,
        testing::TestApp,
    };
    use std::io::{Error as IoError, ErrorKind};

    let reports = Arc::new(AtomicUsize::new(0));
    let reported = reports.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "filesystems".into(),
                    json!({"default":"short","disks":{
                        "base":{"driver":"local","root":"source","throw":true},
                        "target":{"driver":"local","root":"destination","throw":true},
                        "short":{"driver":"external","reported_size":8},
                        "long":{"driver":"external","reported_size":3},
                        "reject":{"driver":"external","backing":"target"}
                    }}),
                )]
                .into())
            })
            .with_exceptions(move |exceptions| {
                exceptions.report::<FilesystemError>(move |error| {
                    assert!(matches!(error, FilesystemError::UnsupportedOperation));
                    reported.fetch_add(1, Ordering::SeqCst);
                    ReportDecision::Stop
                });
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/short", || async { storage::response("data") })?;
                Route::get("/promote", || async {
                    storage::build(ReadThroughDisk::new("target", "base"))?.response("data")
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let manager = app.app().container().make::<FilesystemManager>().unwrap();
    let writes = Arc::new(AtomicUsize::new(0));
    register(&manager, writes.clone(), Arc::default());
    let temporary = app.app().base_path().join("target/tmp");

    app.app()
        .scope(async {
            let base = storage::disk("base").unwrap();
            let target = storage::disk("target").unwrap();
            base.put("data", b"abcdef").await.unwrap();
            target.put("existing", b"keep").await.unwrap();
            for (name, kind) in [
                ("short", ErrorKind::UnexpectedEof),
                ("long", ErrorKind::InvalidData),
            ] {
                let source = storage::disk(name).unwrap();
                let read = source.read_stream("data").await.unwrap();
                let result = read.stream.try_collect::<Vec<_>>().await;
                let moved = source.move_to_disk_as(&target, "data", "existing").await;
                let migration = storage::build(ReadThroughDisk::new("reject", name)).unwrap();
                let promoted = migration.get("data").await;
                for error in [
                    result.unwrap_err(),
                    moved.unwrap_err(),
                    promoted.unwrap_err(),
                ] {
                    assert_eq!(
                        error.downcast_ref::<IoError>().map(IoError::kind),
                        Some(kind),
                        "{error:?}"
                    );
                }
                assert_eq!(base.get("data").await.unwrap(), &b"abcdef"[..]);
                assert_eq!(target.get("existing").await.unwrap(), &b"keep"[..]);
                assert!(!target.exists("data").await.unwrap());
                assert_eq!(writes.load(Ordering::SeqCst), 0);
                assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
            }

            base.put("early", b"valid backup").await.unwrap();
            let optional = storage::build(ReadThroughDisk::new("reject", "base")).unwrap();
            std::fs::remove_dir(&temporary).unwrap();
            let oversized = optional.get_with_limit("early", 4).await.unwrap_err();
            assert_eq!(
                oversized
                    .downcast_ref::<storage::TooLarge>()
                    .map(storage::TooLarge::limit),
                Some(4)
            );
            assert!(!temporary.exists());
            assert_eq!(writes.load(Ordering::SeqCst), 0);
            assert_eq!(reports.load(Ordering::SeqCst), 0);
            assert_eq!(
                optional.get_with_limit("early", 12).await.unwrap(),
                &b"valid backup"[..]
            );
            assert_eq!(reports.load(Ordering::SeqCst), 1);
            let required =
                storage::build(ReadThroughDisk::new("reject", "base").throw_on_promotion_failure())
                    .unwrap();
            let error = required.get("early").await.unwrap_err();
            assert!(matches!(
                error.downcast_ref::<FilesystemError>(),
                Some(FilesystemError::UnsupportedOperation)
            ));
            assert_eq!(writes.load(Ordering::SeqCst), 2);
            assert_eq!(base.get("early").await.unwrap(), &b"valid backup"[..]);
            assert!(!target.exists("early").await.unwrap());
            let rejected = storage::disk("reject").unwrap();
            let error = base
                .move_to_disk_as(&rejected, "early", "early")
                .await
                .unwrap_err();
            assert!(matches!(
                error.downcast_ref::<FilesystemError>(),
                Some(FilesystemError::UnsupportedOperation)
            ));
            assert_eq!(base.get("early").await.unwrap(), &b"valid backup"[..]);
            assert!(!target.exists("early").await.unwrap());
            assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
        })
        .await;

    let request = |range| {
        http::Request::get("/api/short")
            .header("range", range)
            .body(Body::empty())
            .unwrap()
    };
    app.call(request("bytes=2-3"))
        .await
        .unwrap()
        .assert_status(StatusCode::PARTIAL_CONTENT)
        .assert_header("content-range", "bytes 2-3/8")
        .assert_content("cd");
    app.with_body_failure_capture(true)
        .call(request("bytes=2-7"))
        .await
        .unwrap()
        .assert_status(StatusCode::PARTIAL_CONTENT)
        .assert_header("content-range", "bytes 2-7/8")
        .assert_header("content-length", "6")
        .assert_content("cdef")
        .assert_body_failed();
    let promotion = http::Request::get("/api/promote")
        .header("range", "bytes=2-3")
        .body(Body::empty())
        .unwrap();
    app.call(promotion)
        .await
        .unwrap()
        .assert_status(StatusCode::PARTIAL_CONTENT)
        .assert_header("content-range", "bytes 2-3/6")
        .assert_content("cd");
    app.app()
        .scope(async {
            let target = storage::disk("target").unwrap();
            assert_eq!(target.get("data").await.unwrap(), &b"abcdef"[..]);
        })
        .await;
    assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
}
#[tokio::test]
async fn external_backend_streams_metadata_paths_and_operations_use_public_contracts() {
    let root = tempfile::tempdir().unwrap();
    let manager = manager(root.path());
    let writes = Arc::new(AtomicUsize::new(0));
    let builds = Arc::new(AtomicUsize::new(0));
    register(&manager, writes.clone(), builds.clone());
    let disk = manager.disk(None).unwrap();
    assert!(Arc::ptr_eq(&disk, &manager.disk(None).unwrap()));
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    assert_eq!(disk.path("a.txt").unwrap().to_str(), Some("external/a.txt"));
    assert_eq!(disk.url("a.txt").unwrap(), "https://external.example/a.txt");
    let data = vec![b'a'; 200_003];
    assert!(disk.put("folder///a.txt", &data).await.unwrap());
    assert_eq!(disk.get("folder/a.txt").await.unwrap().unwrap(), data);
    assert_eq!(disk.size("folder/a.txt").await.unwrap(), 200_003);
    assert!(disk.last_modified("folder/a.txt").await.is_ok());
    assert_eq!(
        disk.mime_type("folder/a.txt").await.unwrap().as_deref(),
        Some("text/plain")
    );
    assert_eq!(
        disk.checksum("folder/a.txt").await.unwrap().unwrap(),
        "50ff0764172d0bc5fc75874abe30dfbb"
    );
    assert!(disk.file_exists("folder/a.txt").await.unwrap());
    assert!(!disk.directory_exists("folder/a.txt").await.unwrap());
    assert!(disk.directory_exists("folder").await.unwrap());
    assert!(disk.copy("folder/a.txt", "folder/b.txt").await.unwrap());
    assert!(disk.r#move("folder/b.txt", "folder/c.txt").await.unwrap());
    assert_eq!(
        disk.all_files(Some("folder")).await.unwrap(),
        vec!["folder/a.txt", "folder/c.txt"]
    );
    assert_eq!(disk.directories(None).await.unwrap(), vec!["folder"]);
    assert!(disk.make_directory("empty").await.unwrap());
    assert!(disk.delete_directory("empty").await.unwrap());
    let visibility = disk
        .set_visibility("folder/a.txt", Visibility::Public)
        .await;
    #[cfg(unix)]
    {
        assert!(visibility.unwrap());
        assert_eq!(
            disk.get_visibility("folder/a.txt").await.unwrap(),
            Visibility::Public
        );
    }
    #[cfg(not(unix))]
    assert!(matches!(
        visibility,
        Err(FilesystemError::UnsupportedOperation)
    ));
    let response = disk
        .download("folder/a.txt", None, Default::default())
        .await
        .unwrap();
    assert_eq!(
        axum::body::to_bytes(response.into_parts().1, 300_000)
            .await
            .unwrap()
            .as_ref(),
        data
    );
    for path in ["../x", "/x", "x/../y", "x\\y", "x/.storage-write-bad", ""] {
        assert!(matches!(
            disk.put(path, b"x").await,
            Err(FilesystemError::InvalidPath)
        ));
    }
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    assert!(disk.delete("folder/a.txt").await.unwrap());
    assert!(disk.delete_directory("folder").await.unwrap());
    assert!(disk.files(None).await.unwrap().is_empty());
    assert!(!disk.provides_temporary_urls());
    disk.build_temporary_urls_using(|path, _, _| {
        Box::pin(async move { Ok(format!("https://signed.example/{path}")) })
    });
    assert!(disk.provides_temporary_urls());
    assert_eq!(
        disk.temporary_url("a.txt", SystemTime::now())
            .await
            .unwrap(),
        "https://signed.example/a.txt"
    );
    assert_eq!(
        manager.disk(Some("other")).unwrap().url("a.txt").unwrap(),
        "https://cdn.example/assets/a.txt"
    );
    let other = manager.disk(Some("other")).unwrap();
    other.put("profile-only", b"other-profile").await.unwrap();
    assert!(matches!(
        disk.get("profile-only").await,
        Err(FilesystemError::NotFound)
    ));
    assert_eq!(
        other.get("profile-only").await.unwrap().unwrap(),
        b"other-profile"
    );
}

#[test]
fn failed_factory_retry_replacement_cache_and_application_isolation() {
    let root = tempfile::tempdir().unwrap();
    let manager = manager(root.path());
    assert!(matches!(
        manager.disk(None),
        Err(FilesystemError::UnsupportedOperation)
    ));
    manager.extend("external", |_, _| {
        Err(FilesystemError::InvalidConfiguration)
    });
    assert!(matches!(
        manager.disk(None),
        Err(FilesystemError::InvalidConfiguration)
    ));
    register(&manager, Arc::default(), Arc::default());
    let old = manager.disk(None).unwrap();
    manager.extend("external", |manager, _| manager.disk(Some("base")));
    assert!(Arc::ptr_eq(&old, &manager.disk(None).unwrap()));
    manager.forget_disk("remote");
    assert!(!Arc::ptr_eq(&old, &manager.disk(None).unwrap()));
    assert!(matches!(
        self::manager(root.path()).disk(None),
        Err(FilesystemError::UnsupportedOperation)
    ));
    let a = manager
        .build_from_config(json!({"driver":"external"}))
        .unwrap();
    assert!(Arc::ptr_eq(&a, &manager.disk(Some("base")).unwrap()));
    assert!(matches!(
        manager.build_from_config(json!({})),
        Err(FilesystemError::InvalidConfiguration)
    ));
}

#[tokio::test]
async fn external_stream_failure_early_return_and_error_policy_do_not_publish_partial_data() {
    use openrust::{
        contracts::filesystem::Filesystem, filesystem::WriteOptions, http::UploadedFile,
    };
    use std::{
        io,
        pin::Pin,
        task::{Context, Poll},
    };
    use tokio::io::{AsyncRead, ReadBuf};
    struct Pending;
    impl AsyncRead for Pending {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Pending
        }
    }
    struct Failed;
    impl AsyncRead for Failed {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Ready(Err(io::Error::other("源数据读取失败")))
        }
    }
    let root = tempfile::tempdir().unwrap();
    let manager = manager(root.path());
    register(&manager, Arc::default(), Arc::default());
    let disk = manager.disk(None).unwrap();
    disk.put("existing", b"original").await.unwrap();
    assert!(disk.write_stream("existing", &mut Failed).await.is_err());
    assert_eq!(disk.get("existing").await.unwrap().unwrap(), b"original");
    assert!(matches!(
        disk.get("absent").await,
        Err(FilesystemError::NotFound)
    ));
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        disk.write_stream("early", &mut Pending),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(FilesystemError::UnsupportedOperation)));
    let data = vec![1; 400_000];
    let result = tokio::time::timeout(std::time::Duration::from_secs(2), disk.put("early", &data))
        .await
        .unwrap();
    assert!(matches!(result, Err(FilesystemError::UnsupportedOperation)));
    let quiet = FilesystemAdapter::custom(manager.disk(Some("base")).unwrap(), false, false, None);
    assert!(quiet.get("absent").await.unwrap().is_none());
    assert!(!quiet.write_stream("absent", &mut Failed).await.unwrap());
    assert!(matches!(
        quiet.put("../outside", b"x").await,
        Err(FilesystemError::InvalidPath)
    ));

    let quiet_external = FilesystemAdapter::custom(
        Arc::new(External {
            disk: manager.disk(Some("base")).unwrap(),
            writes: Arc::default(),
            reported_size: None,
        }),
        false,
        false,
        None,
    );
    let mut file = UploadedFile::from_bytes("client.txt".into(), None, data.into());
    let path = quiet_external
        .put_file_as("new//./", &file, "upload.txt")
        .await
        .unwrap();
    assert_eq!(path, "new/upload.txt");
    assert_eq!(quiet_external.size(&path).await.unwrap(), file.size());
    let error = quiet_external
        .put_file_as("", &file, "early")
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<FilesystemError>(),
        Some(FilesystemError::UnsupportedOperation)
    ));
    assert_eq!(
        Filesystem::put_file_as(
            &quiet_external,
            "",
            &mut file,
            "early",
            &WriteOptions::default()
        )
        .await
        .unwrap(),
        None
    );
    assert!(!quiet_external.exists("early").await.unwrap());
}

#[test]
fn concurrent_resolution_builds_only_once_per_disk() {
    let root = tempfile::tempdir().unwrap();
    let manager = Arc::new(manager(root.path()));
    let builds = Arc::new(AtomicUsize::new(0));
    register(&manager, Arc::default(), builds.clone());
    let barrier = std::sync::Barrier::new(12);
    std::thread::scope(|scope| {
        for _ in 0..12 {
            let barrier = &barrier;
            let manager = &manager;
            scope.spawn(move || {
                barrier.wait();
                manager.disk(None).unwrap();
            });
        }
    });
    assert_eq!(builds.load(Ordering::SeqCst), 1);
}
