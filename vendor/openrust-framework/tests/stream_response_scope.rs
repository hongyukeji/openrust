use std::{
    convert::Infallible,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    container::Inject,
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::configuration::Routing,
    http::{Body, ClientGone, HttpError, Response, Streamed, sse::EventStream},
    stream,
    support::facades::{App, Facade, Route, Url},
    testing::{MakesHttpRequests as _, TestApp},
};

struct ScopedResource(Arc<AtomicUsize>);

struct CancellationProbe(Arc<tokio::sync::Notify>);

impl Drop for CancellationProbe {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

#[tokio::test]
async fn dropping_channel_bodies_cancels_producers_and_closes_senders() {
    use std::{future::poll_fn, task::Poll};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::Notify;

    for (sse, tcp) in [(false, false), (true, false), (false, true), (true, true)] {
        let started = Arc::new(Notify::new());
        let cancelled = Arc::new(Notify::new());
        let running = Arc::clone(&started);
        let closed = Arc::new(Notify::new());
        let cleanup = Arc::clone(&closed);
        let dropped = Arc::clone(&cancelled);
        let fixture = TestApp::create(move |builder| {
            builder.with_route_files(Routing::default().api(move || {
                if sse {
                    Route::get("/cancel", move || {
                        let probe = CancellationProbe(Arc::clone(&dropped));
                        let running = Arc::clone(&running);
                        let cleanup = Arc::clone(&cleanup);
                        EventStream::channel(async move |sender| {
                            let _probe = probe;
                            sender.send("ready").await?;
                            let watcher = sender.clone();
                            tokio::spawn(async move {
                                watcher.closed().await;
                                assert!(matches!(
                                    watcher.send("late").await,
                                    Err(HttpError::ClientGone(ClientGone))
                                ));
                                cleanup.notify_one();
                            });
                            if !tcp {
                                for _ in 1..16 {
                                    sender.send("queued").await?;
                                }
                                let mut send = std::pin::pin!(sender.send("blocked"));
                                return poll_fn(|cx| {
                                    assert!(send.as_mut().poll(cx).is_pending());
                                    running.notify_one();
                                    Poll::Pending
                                })
                                .await;
                            }
                            running.notify_one();
                            std::future::pending().await
                        })
                    })?;
                } else {
                    Route::get("/cancel", move || {
                        let probe = CancellationProbe(Arc::clone(&dropped));
                        let running = Arc::clone(&running);
                        let cleanup = Arc::clone(&cleanup);
                        Streamed::channel(async move |sender| {
                            let _probe = probe;
                            sender.send("ready").await?;
                            let watcher = sender.clone();
                            tokio::spawn(async move {
                                watcher.closed().await;
                                assert!(matches!(
                                    watcher.send("late").await,
                                    Err(HttpError::ClientGone(ClientGone))
                                ));
                                cleanup.notify_one();
                            });
                            if !tcp {
                                for _ in 1..16 {
                                    sender.send("queued").await?;
                                }
                                let mut send = std::pin::pin!(sender.send("blocked"));
                                return poll_fn(|cx| {
                                    assert!(send.as_mut().poll(cx).is_pending());
                                    running.notify_one();
                                    Poll::Pending
                                })
                                .await;
                            }
                            running.notify_one();
                            std::future::pending().await
                        })
                    })?;
                }
                Ok(())
            }))
        })
        .unwrap();
        let mut kernel = fixture.http_kernel();
        kernel.bootstrap().await.unwrap();
        let kernel = Arc::new(kernel);
        if tcp {
            let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
                let kernel = Arc::clone(&kernel);
                async move { kernel.handle_transport(request).await }
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            tokio::time::timeout(Duration::from_secs(3), async {
                let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
                client
                    .write_all(b"GET /api/cancel HTTP/1.1\r\nHost: localhost\r\n\r\n")
                    .await
                    .unwrap();
                let mut received = Vec::new();
                let mut buffer = [0; 1024];
                while !received.windows(5).any(|bytes| bytes == b"ready") {
                    let count = client.read(&mut buffer).await.unwrap();
                    assert!(count > 0);
                    received.extend_from_slice(&buffer[..count]);
                }
                assert!(received.starts_with(b"HTTP/1.1 200"));
                started.notified().await;
                drop(client);
                tokio::join!(cancelled.notified(), closed.notified());
            })
            .await
            .unwrap();
            server.abort();
            assert!(server.await.unwrap_err().is_cancelled());
            continue;
        }
        let request = http::Request::builder()
            .uri("/api/cancel")
            .header(http::header::HOST, "localhost")
            .body(Body::empty())
            .unwrap();
        let response = kernel.handle_transport(request).await;
        assert_eq!(response.status(), http::StatusCode::OK);
        tokio::time::timeout(Duration::from_secs(2), started.notified())
            .await
            .unwrap();
        drop(response);
        tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(cancelled.notified(), closed.notified());
        })
        .await
        .unwrap();
    }
}

impl Drop for ScopedResource {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

fn current_resource() -> Arc<ScopedResource> {
    App::get_facade_root().unwrap().container().make().unwrap()
}

#[tokio::test]
async fn streaming_body_reuses_the_handler_scope_and_releases_it_on_completion() {
    let drops = Arc::new(AtomicUsize::new(0));
    let observe = Arc::clone(&drops);
    let mut fixture = TestApp::create(|builder| {
        builder
            .registered(move |app| {
                app.container()
                    .scoped(move |_| Ok(Arc::new(ScopedResource(Arc::clone(&observe)))))?;
                Ok(())
            })
            .with_route_files(Routing::default().api(|| {
                Route::get(
                    "/scoped-body",
                    |resource: Inject<ScopedResource>| async move {
                        let body = stream::once(async move {
                            assert!(std::ptr::eq(&*resource, &*current_resource()));
                            assert!(Url::current().unwrap().ends_with("/api/scoped-body"));
                            Ok::<_, Infallible>("retained raw body scope")
                        });
                        Response::from(http::Response::new(Body::from_stream(body)))
                    },
                )?;
                Route::get(
                    "/scoped-producer",
                    |resource: Inject<ScopedResource>| async move {
                        Streamed::channel(move |sender| async move {
                            assert!(std::ptr::eq(&*resource, &*current_resource()));
                            sender.send("retained producer scope").await
                        })
                    },
                )?;
                Ok(())
            }))
    })
    .unwrap();

    fixture
        .get("/api/scoped-body")
        .await
        .unwrap()
        .assert_content("retained raw body scope");
    assert_eq!(drops.load(Ordering::Relaxed), 1);
    fixture
        .get("/api/scoped-producer")
        .await
        .unwrap()
        .assert_content("retained producer scope");
    tokio::time::timeout(Duration::from_secs(1), async {
        while drops.load(Ordering::Relaxed) != 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    fixture
        .app()
        .head("/api/scoped-body")
        .await
        .assert_ok()
        .assert_content("");
    assert_eq!(drops.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn real_http_disconnect_drops_the_tower_layered_body_inside_its_original_scope() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct BodyObserver(Arc<ScopedResource>, Arc<AtomicUsize>);

    impl Drop for BodyObserver {
        fn drop(&mut self) {
            assert!(Arc::ptr_eq(&self.0, &current_resource()));
            self.1.fetch_add(1, Ordering::Relaxed);
        }
    }

    let resources = Arc::new(AtomicUsize::new(0));
    let bodies = Arc::new(AtomicUsize::new(0));
    let resources_for_app = Arc::clone(&resources);
    let bodies_for_app = Arc::clone(&bodies);
    let fixture = TestApp::create(move |builder| {
        builder
            .registered(move |app| {
                app.container().scoped(move |_| {
                    Ok(Arc::new(ScopedResource(Arc::clone(&resources_for_app))))
                })?;
                Ok(())
            })
            .with_route_files(Routing::default().api(move || {
                let bodies = Arc::clone(&bodies_for_app);
                Route::get("/hold", move |resource: Inject<ScopedResource>| {
                    let observer = BodyObserver(resource.into(), Arc::clone(&bodies));
                    async move {
                        let body = futures_util::stream::unfold(
                            (observer, true),
                            |(observer, first)| async move {
                                if !first {
                                    std::future::pending::<()>().await;
                                }
                                assert!(Arc::ptr_eq(&observer.0, &current_resource()));
                                Some(("scope retained", (observer, false)))
                            },
                        );
                        Streamed::new(body)
                    }
                })?
                .middleware(openrust::http::layer(axum::middleware::from_fn(
                    |request: axum::extract::Request, next: axum::middleware::Next| async move {
                        let mut response = next.run(request).await;
                        response
                            .headers_mut()
                            .insert("x-tower-stream", http::HeaderValue::from_static("ready"));
                        response
                    },
                )))?;
                Ok(())
            }))
    })
    .unwrap();

    let mut kernel = fixture.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let kernel = Arc::clone(&kernel);
        async move { kernel.handle_transport(request).await }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    tokio::time::timeout(Duration::from_secs(5), async {
        let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET /api/hold HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .await
            .unwrap();
        let mut received = Vec::new();
        let mut buffer = [0; 1024];
        while !received.windows(14).any(|bytes| bytes == b"scope retained") {
            let count = client.read(&mut buffer).await.unwrap();
            assert!(count > 0);
            received.extend_from_slice(&buffer[..count]);
        }
        assert!(received.starts_with(b"HTTP/1.1 200"));
        assert!(String::from_utf8_lossy(&received).contains("x-tower-stream: ready\r\n"));
        assert_eq!(bodies.load(Ordering::Relaxed), 0);
        assert_eq!(resources.load(Ordering::Relaxed), 0);
        drop(client);
        while bodies.load(Ordering::Relaxed) != 1 || resources.load(Ordering::Relaxed) != 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn another_http_handler_cannot_supply_its_request_to_the_stream() {
    use std::sync::{OnceLock, Weak};

    let kernel = Arc::new(OnceLock::<Weak<openrust::foundation::http::Kernel>>::new());
    let transport = Arc::clone(&kernel);
    let mut fixture = TestApp::create(move |builder| {
        builder.with_route_files(Routing::default().api(move || {
            Route::get("/inner", || {
                Streamed::new(stream::once(async { Url::current().unwrap() }))
            })?;
            let transport = Arc::clone(&transport);
            Route::get("/outer", move || {
                let kernel = transport.get().unwrap().upgrade().unwrap();
                async move {
                    let request = http::Request::builder()
                        .uri("/api/inner")
                        .header(http::header::HOST, "localhost")
                        .body(Body::empty())
                        .unwrap();
                    let response = kernel.handle_transport(request).await;
                    assert_eq!(response.status(), http::StatusCode::OK);
                    let body = axum::body::to_bytes(response.into_body(), 4096)
                        .await
                        .unwrap();
                    assert!(Url::current().unwrap().ends_with("/api/outer"));
                    String::from_utf8(body.to_vec()).unwrap()
                }
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let mut inner = fixture.http_kernel();
    inner.bootstrap().await.unwrap();
    let inner = Arc::new(inner);
    assert!(kernel.set(Arc::downgrade(&inner)).is_ok());

    fixture
        .get("/api/outer")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("/api/inner")
        .assert_dont_see_html("/api/outer");
}
