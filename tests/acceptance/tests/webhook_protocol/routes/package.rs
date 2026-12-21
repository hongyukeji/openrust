use super::*;
use regex::Regex;
use url::Url;
const TYPE: &str = "Content-Type";
const FAILURE: &str = "FIXTURE_WEBHOOK_FAILED_HOOK";
const METHODS: &str = "/api/package/methods";
const ALLOW: &str = "GET, HEAD, POST, PUT, PATCH, DELETE, QUERY";
const ATOMIC: &str = "/api/package/atomic";
const UNIQUE: &str = "FIXTURE_UNIQUE_ROUTES";
struct Case<'a> {
    path: &'a str,
    body: &'a [u8],
    name: Option<&'a str>,
    media: &'a str,
    method: &'a str,
    status: u16,
    invalid: bool,
    queued: bool,
    header: Option<(&'a str, &'a str)>,
    host: Option<&'a str>,
    retry: bool,
    terminal: bool,
}
impl<'a> Case<'a> {
    fn new(path: &'a str, body: &'a [u8]) -> Self {
        Self {
            path,
            body,
            name: Some("spatie"),
            media: BINARY,
            method: "POST",
            status: 200,
            invalid: false,
            queued: true,
            header: None,
            host: None,
            retry: false,
            terminal: false,
        }
    }
    fn reject(path: &'a str, body: &'a [u8], status: u16) -> Self {
        Self {
            status,
            name: None,
            ..Self::new(path, body)
        }
    }
}
struct Phase<'a> {
    host: &'a Host,
    phase: &'a str,
    requests: usize,
    workers: usize,
}
impl Phase<'_> {
    fn send(&mut self, case: Case<'_>) -> Value {
        let host = self.host;
        let before = host.ids();
        let Case {
            path,
            body,
            name,
            media,
            method,
            status,
            invalid,
            queued,
            header,
            host: domain,
            retry,
            terminal,
        } = case;
        let custom = name == Some("custom");
        let mut headers = vec![(TYPE, media)];
        let sign;
        let event;
        let time;
        if name == Some("standard") {
            event = format!("event-{}-{}", self.phase, self.requests);
            time = now().to_string();
            sign = standard(&event, &time, body);
            headers.extend([
                ("webhook-id", event.as_str()),
                ("webhook-timestamp", &time),
                ("webhook-signature", &sign),
            ]);
        } else {
            sign = if invalid {
                "0".repeat(64)
            } else {
                signature(SECRET, body)
            };
            headers.push((if custom { "X-Webhook" } else { "Signature" }, &sign));
        }
        if let Some(domain) = domain {
            headers.push(("Host", domain));
        }
        let length;
        let wire = if status == 413 {
            length = body.len().to_string();
            headers.extend([
                ("Content-Length", length.as_str()),
                ("Expect", "100-continue"),
            ]);
            &[][..]
        } else {
            body
        };
        let reply = http::request_bytes(
            host.app.addr,
            method,
            path,
            JSON,
            headers,
            wire,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(reply.status(), status, "{} {method} {path}", self.phase);
        assert!(!reply.body.contains(SECRET) && !reply.body.contains(STANDARD));
        if let Some((key, value)) = header {
            assert_eq!(reply.header(key), Some(value), "{path}");
        }
        if matches!(status, 200 | 202) && !matches!(method, "HEAD" | "OPTIONS") {
            assert_eq!(
                json(&reply.body),
                if custom {
                    json!({"profile":"custom"})
                } else {
                    json!({"message":"ok"})
                }
            );
        }
        self.requests += 1;
        let after = host.ids();
        let created: Vec<_> = after.difference(&before).collect();
        let Some(name) = name else {
            assert!(created.is_empty(), "{path}");
            host.jobs(0);
            return Value::Null;
        };
        assert_eq!(created.len(), 1, "{path}");
        let id = created[0];
        let scope = if custom { "webhook-custom" } else { SCOPE };
        let record = host.record(id, scope);
        assert_eq!(record["name"], name);
        assert_eq!(record["body"], json!(body));
        assert_eq!(record["method"], method);
        if let Some(domain) = domain {
            let url = Url::parse(text(&record["url"])).unwrap();
            assert_eq!(url.scheme(), "http");
            assert!(url.authority().eq_ignore_ascii_case(domain));
            assert_eq!(url.path(), path);
        } else {
            assert_eq!(record["url"], format!("http://{}{path}", host.app.addr));
        }
        if queued {
            self.worker(id, scope, name, &record, retry, terminal);
        } else {
            assert_eq!(
                record["exception"],
                json!({"code":0,"message":"Webhook 处理任务派发失败"})
            );
        }
        host.jobs(0);
        record
    }
    fn worker(
        &mut self,
        id: &str,
        scope: &str,
        name: &str,
        record: &Value,
        retry: bool,
        terminal: bool,
    ) {
        let host = self.host;
        let wire = host.sql("SELECT payload FROM jobs");
        assert!(!wire.contains(SECRET) && !wire.contains(STANDARD));
        let payload = json(&wire);
        assert!(text(&payload["name"]).starts_with("openrust_webhook_client::jobs::fixture"));
        assert_eq!(
            payload["data"],
            json!({"id":id,"scope":scope,"profile":name,"revision":record["revision"]})
        );
        assert_eq!(payload["options"]["max_tries"], 2);
        assert_eq!(payload["options"]["timeout"]["secs"], 12);
        assert_eq!(record.get("exception"), Some(&Value::Null));
        let marker = host.path(&format!("worker-{id}.json"));
        let failure = host.path(&format!("worker-{id}-failure.json"));
        let mut work = || {
            host.app.run(
                host.app
                    .cmd()
                    .env(OUTPUT, &marker)
                    .env(FAILURE, &failure)
                    .env("FIXTURE_SPATIE_SECRET", "other-worker-secret")
                    .env("FIXTURE_STANDARD_SECRET", "unused"),
                WORK,
                true,
            );
            self.workers += 1;
        };
        let error = json!({"code":0,"message":"Webhook 处理任务执行失败"});
        if retry || terminal {
            work();
            assert!(!marker.exists() && !failure.exists());
            host.jobs(1);
            assert_eq!(host.record(id, scope)["exception"], error);
            let diagnostic = host.app.json(&[INSPECT, id, "--scope", scope]);
            assert_eq!(diagnostic["state"], "failed");
            assert_eq!(diagnostic["has_exception"], true);
            assert!(diagnostic.get("exception").is_none());
        }
        work();
        if terminal {
            assert!(!marker.exists());
            assert_eq!(
                read(&failure),
                json!({"id":id,"scope":scope,"profile":name,"queue":"webhook-receipts","connection":"database","attempts":2,"failed_jobs":1,"exception":error,"redacted_error":true,"expected_body":true})
            );
            assert_eq!(host.record(id, scope)["exception"], error);
            assert!(
                !host
                    .sql("SELECT exception FROM failed_jobs")
                    .contains("private-business-error-sentinel")
            );
            assert_eq!(host.sql("SELECT COUNT(*) FROM failed_jobs"), "1");
        } else {
            assert_eq!(read(&marker), *record);
            assert!(!failure.exists());
        }
    }
    fn requests(&mut self) {
        let callback = "/callbacks/webhook";
        self.send(Case::new(callback, b"ungrouped"));
        self.send(Case {
            invalid: true,
            ..Case::reject(callback, b"wrong-signature", 500)
        });
        self.send(Case::reject("/api/callbacks/webhook", b"wrong-prefix", 404));
        self.send(Case {
            name: Some("default"),
            ..Case::new("/api/package/default", b"default")
        });
        self.send(Case {
            name: Some("atomic"),
            ..Case::new(ATOMIC, b"atomic-receipt")
        });
        for suffix in ["atomic-null", "atomic-foreign"] {
            self.send(Case::reject(
                &format!("/api/package/{suffix}"),
                suffix.as_bytes(),
                500,
            ));
        }
        self.send(Case {
            retry: true,
            ..Case::new(POST, b"retry-binary-receipt")
        });
        if self.phase == "unique" {
            self.send(Case {
                terminal: true,
                ..Case::new(POST, b"terminal-binary-receipt")
            });
        }
        self.send(Case::new(POST, b" post\0\xff\n"));
        let v = self.send(Case {
            media: JSON,
            ..Case::new(
                "/api/package/post?text=query&source=external",
                b" { \"text\": \"  keep  \", \"empty\": \"\" }\n",
            )
        });
        assert_eq!(
            v["payload"],
            json!({"text":"  keep  ","empty":"","source":"external"})
        );
        assert_eq!(v.get("attachments"), Some(&Value::Null));
        let old = json!({"attachments":[{"originalName":"旧版.bin","mimeType":BINARY,"size":3,"path":"/fixture/opaque/path/to/old-upload","error":0,"content":"AP9h"}]});
        let v = self.send(Case {
            media: JSON,
            ..Case::new(POST, old.to_string().as_bytes())
        });
        assert_eq!(v["payload"], old);
        assert_eq!(v.get("attachments"), Some(&Value::Null));
        let v = self.send(Case {
            media: "application/x-www-form-urlencoded",
            ..Case::new(POST, b"a=1&a=2&message=%20keep%20")
        });
        assert_eq!(v["payload"], json!({"a":"2","message":" keep "}));
        assert_eq!(v.get("attachments"), Some(&Value::Null));
        let form=b"--sample\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\nvalue\r\n--sample\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"../sample.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n\x00\xfffile\r\n--sample--\r\n";
        let media = "multipart/form-data; boundary=sample";
        let v = self.send(Case {
            media,
            ..Case::new(POST, form)
        });
        assert_eq!(v["payload"], json!({"message":"value"}));
        assert_eq!(
            v["attachments"],
            json!({"files":{"0":{"name":"sample.bin","mime":BINARY,"bytes":b"\x00\xfffile"}}})
        );
        let v = self.send(Case {
            media,
            name: Some("no-attachments"),
            ..Case::new("/api/package/no-attachments", form)
        });
        assert_eq!(v["payload"], json!({"message":"value"}));
        assert_eq!(v.get("attachments"), Some(&Value::Null));
        self.send(Case {
            invalid: true,
            ..Case::reject(POST, b"wrong-signature", 500)
        });
        self.send(Case::reject("/api/package/unknown", b"", 500));
        self.send(Case::reject("/api/package/ignored", b"ignored-valid", 200));
        for (name, body) in [
            ("discarded", "null-connection"),
            ("unregistered", "missing-handler"),
            ("factory-fails", "constructor-failure"),
        ] {
            self.send(Case {
                name: Some(name),
                queued: false,
                status: 500,
                ..Case::new(&format!("/api/package/{name}"), body.as_bytes())
            });
        }
        self.send(Case {
            name: Some("custom"),
            status: 202,
            ..Case::new("/api/package/custom", b"custom")
        });
        self.send(Case {
            name: Some("standard"),
            ..Case::new("/api/package/standard", "中文🙂".as_bytes())
        });
        for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "QUERY"] {
            self.send(Case {
                method,
                ..Case::new(
                    METHODS,
                    if matches!(method, "GET" | "HEAD") {
                        b""
                    } else {
                        method.as_bytes()
                    },
                )
            });
        }
        for (method, path, status, allow) in [
            ("GET", POST, 405, "POST"),
            ("OPTIONS", METHODS, 200, ALLOW),
            ("TRACE", METHODS, 405, ALLOW),
        ] {
            self.send(Case {
                method,
                header: Some(("Allow", allow)),
                ..Case::reject(path, b"", status)
            });
        }
        for (suffix, body) in [
            ("resolved", "router-current-name"),
            ("overlap", "configured-handler"),
            ("provider/standard?config=custom", r#"{"name":"standard"}"#),
            ("provider/%E4%B8%AD%E6%96%87?path=%2F", "encoded-path"),
            ("optional", "default-parameter"),
            ("optional/123", "constraint-valid"),
        ] {
            self.send(Case::new(
                &format!("/api/package/{suffix}"),
                body.as_bytes(),
            ));
        }
        let domain = "/api/package/domain/callback";
        self.send(Case {
            host: Some("Acme.WEBHOOK.test"),
            ..Case::new(domain, b"domain")
        });
        self.send(Case {
            host: Some("wrong.invalid"),
            ..Case::reject(domain, b"wrong-domain", 404)
        });
        self.send(Case {
            header: Some(("X-Webhook-Group", "preserved")),
            ..Case::new("/api/package/group/direct", b"group")
        });
        for suffix in ["optional/not-number", "must-not-register"] {
            self.send(Case::reject(&format!("/api/package/{suffix}"), b"", 404));
        }
        self.send(Case::reject(POST, &vec![b'x'; 1024 * 1024 + 1], 413));
        self.send(Case {
            media: JSON,
            ..Case::reject(
                POST,
                format!(r#"{{"text":"{}"}}"#, "x".repeat(1024 * 1024)).as_bytes(),
                413,
            )
        });
        self.send(Case::reject(
            "/webhook-web/protected",
            b"signed-but-no-csrf",
            403,
        ));
        self.send(Case::reject(
            "/webhook-web/ordinary",
            b"no-global-bypass",
            403,
        ));
        self.send(Case::new("/webhook-web/except", b"explicit-csrf-exception"));
    }
}
impl Host {
    pub(super) fn package(&mut self) {
        self.app.vars.push((UNIQUE, "false".into()));
        let names =
            Regex::new(r"^(?:(?:team|domain)\.)?webhook-client-[a-z-]+\.[A-Za-z0-9]{8}$").unwrap();
        let mut requests = 0;
        let mut workers = 0;
        for phase in ["plain", "cached", "unique"] {
            if phase == "unique" {
                self.app.vars.last_mut().unwrap().1 = "true".into();
                self.cli(&["config:clear"]);
                self.cli(&["route:clear"]);
            }
            if phase != "plain" {
                self.cli(&["config:cache"]);
                self.cli(&["route:cache"]);
                let cache = read(&self.path("routes.json"));
                assert_eq!(cache["version"], 1);
                assert!(cache.get("methods").is_some());
                assert_eq!(cache.as_object().unwrap().len(), 2);
            }
            let routes = self.app.json(&["route:list", "--json"]);
            assert!(
                array(&routes)
                    .iter()
                    .all(|r| !text(&r["uri"]).contains("must-not-register"))
            );
            let package: Vec<_> = array(&routes)
                .iter()
                .filter(|r| text(&r["action"]).contains("WebhookController::invoke"))
                .collect();
            let callbacks: Vec<_> = package
                .iter()
                .filter(|r| r["uri"] == "callbacks/webhook")
                .collect();
            assert_eq!(callbacks.len(), 1);
            assert_eq!(callbacks[0]["middleware"], json!(["Closure", "Closure"]));
            for route in package {
                let name = text(&route["name"]);
                if phase == "unique" {
                    assert!(names.is_match(name), "{name}");
                } else {
                    assert!(
                        [
                            "webhook-client-",
                            "team.webhook-client-",
                            "domain.webhook-client-"
                        ]
                        .iter()
                        .any(|prefix| name.starts_with(prefix))
                    );
                }
            }
            let _server = self.launch(phase, &mut self.app.cmd());
            let mut run = Phase {
                host: self,
                phase,
                requests,
                workers,
            };
            run.requests();
            requests = run.requests;
            workers = run.workers;
        }
        assert_eq!(self.sql("SELECT COUNT(*) FROM failed_jobs"), "1");
        let before = self.ids();
        for (point, code) in [("before-enqueue", 77), ("after-enqueue", 78)] {
            let mut server = self.launch(point, self.app.cmd().env("FIXTURE_ATOMIC_CRASH", point));
            let body = b"atomic-crash-probe";
            let result = http::request_bytes(
                server.address,
                "POST",
                ATOMIC,
                JSON,
                [(TYPE, BINARY), ("Signature", &signature(SECRET, body))],
                body,
                Duration::from_secs(10),
            );
            assert!(
                matches!(result,Err(e) if matches!(e.kind(),std::io::ErrorKind::UnexpectedEof|std::io::ErrorKind::ConnectionReset))
            );
            let start = Instant::now();
            while server.child.try_wait().unwrap().is_none() {
                assert!(start.elapsed() < Duration::from_secs(10));
                pause(10);
            }
            assert_eq!(server.child.wait().unwrap().code(), Some(code));
            requests += 1;
            assert_eq!(self.ids(), before);
            self.jobs(0);
        }
        self.app.vars.pop();
        self.cli(&["config:clear"]);
        {
            let server = self.launch(
                "missing-queue-table",
                self.app.cmd().env("DB_QUEUE_TABLE", "fixture_absent_jobs"),
            );
            let body = b"atomic-restart-probe";
            let r = http::request_bytes(
                server.address,
                "POST",
                ATOMIC,
                JSON,
                [(TYPE, BINARY), ("Signature", &signature(SECRET, body))],
                body,
                Duration::from_secs(10),
            )
            .unwrap();
            assert_eq!(r.status(), 500);
            requests += 1;
        }
        assert_eq!(self.ids(), before);
        self.jobs(0);
        eprintln!(
            "{} 公开路由与控制器 {requests} 次真实 HTTP、{workers} 次独立 Worker",
            self.driver
        );
    }
}
