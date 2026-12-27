use super::*;
const OTHER: &str = "another-tenant";
const REVIEW: &str = "webhook-server:review";
const LIMIT: (&str, &str) = ("x-fixture-limit", "1");
const AUTH: (&str, &str) = ("x-fixture-inspector", "fixture-operator");
const LOOKUP: &str = "--path=vendor/openrust-webhook-server/database/migrations/2026_12_27_000002_add_webhook_delivery_lookup_keys.rs";
fn exact(v: &Value, fields: &[&str]) {
    assert_eq!(v.as_object().unwrap().len(), fields.len());
    for key in fields {
        assert!(v.get(*key).is_some(), "{key}")
    }
}
impl Site {
    fn lookup(&self) {
        self.cli(&["migrate:rollback", LOOKUP, "--force"]);
        self.cli(&["migrate", LOOKUP, "--force"]);
        let query = |kind: &str, selector: &str, scope: &str, flags: &[&str]| {
            self.app
                .json(&[&[REVIEW, kind, selector, "--scope", scope][..], flags].concat())
        };
        let read = |kind: &str, selector: &str, status: u16, headers: &[(&str, &str)]| {
            let response = http::request(
                self.app.addr,
                "GET",
                &format!("/api/outbound-inspect/{SCOPE}/lookup-{kind}/{selector}"),
                "application/json",
                headers.iter().copied(),
                "",
                Duration::from_secs(20),
            )
            .unwrap();
            assert_eq!(response.status(), status);
            json(&response.body)
        };
        let empty = json!({"delivery_ids":[],"next_after":null});
        assert_eq!(query("message", "EXTERNAL-42", SCOPE, &[]), empty);
        assert_eq!(query("endpoint", "unknown", SCOPE, &[]), empty);
        self.fail(&[REVIEW, "endpoint", "--scope", SCOPE]);
        self.fail(&[REVIEW, "failed", "unused", "--scope", SCOPE]);
        self.fail(&[
            REVIEW,
            "message",
            "EXTERNAL-42",
            "--scope",
            SCOPE,
            "--after=invalid",
        ]);

        let mut direct = [
            self.submit("lookup-direct-a", "lookup-shared", BODY, 202),
            self.submit("lookup-direct-b", "lookup-shared", BODY, 202),
        ];
        direct.sort();
        let expected = json!({"delivery_ids":direct,"next_after":null});
        assert_eq!(query("message", "EXTERNAL-42", SCOPE, &[]), expected);
        assert_eq!(read("message", "EXTERNAL-42", 200, &[AUTH]), expected);
        assert_eq!(read("message", "EXTERNAL-42", 403, &[]), json!({}));
        assert_eq!(query("message", "external-42", SCOPE, &[]), empty);
        assert_eq!(query("message", "EXTERNAL-42", OTHER, &[]), empty);
        let first = json!({"delivery_ids":[&direct[0]],"next_after":&direct[0]});
        assert_eq!(
            query("message", "EXTERNAL-42", SCOPE, &["--limit=1"]),
            first
        );
        assert_eq!(read("message", "EXTERNAL-42", 200, &[AUTH, LIMIT]), first);
        let after = format!("--after={}", direct[0]);
        let second = json!({"delivery_ids":[&direct[1]],"next_after":null});
        assert_eq!(
            query("message", "EXTERNAL-42", SCOPE, &["--limit=1", &after]),
            second
        );
        assert_eq!(
            read(
                "message",
                "EXTERNAL-42",
                200,
                &[AUTH, LIMIT, ("x-fixture-after", &direct[0])]
            ),
            second
        );
        for id in &direct {
            self.expect_send(id, "succeeded");
        }
        self.captured("EXTERNAL-42", 2, &[]);
        self.update(&direct[0], "deadline=0");
        let pruned = self
            .app
            .json(&["webhook-server:prune", "--scope", SCOPE, "--days=1"]);
        assert_eq!(pruned["pruned"], 1);
        assert_eq!(query("message", "EXTERNAL-42", SCOPE, &[]), expected);

        self.admin(&["create", "lookup"]);
        let direct_endpoint = self.submit("lookup-endpoint-a", "endpoint-lookup", BODY, 202);
        self.expect_send(&direct_endpoint, "succeeded");
        self.admin(&["replace", "lookup", "--rotated"]);
        self.admin(&["subscribe", "lookup"]);
        let receipt = self.publish(
            "lookup-endpoint-publication",
            json!({"status":"paid"}),
            "publish",
            202,
        );
        let published_id = text(&receipt["delivery_ids"][0]);
        self.expect_send(published_id, "succeeded");
        let mut endpoints = [direct_endpoint.as_str(), published_id];
        endpoints.sort();
        let expected = json!({"delivery_ids":endpoints,"next_after":null});
        assert_eq!(query("endpoint", "lookup", SCOPE, &[]), expected);
        assert_eq!(read("endpoint", "lookup", 200, &[AUTH]), expected);
        assert_eq!(query("endpoint", "lookup", OTHER, &[]), empty);
        self.admin(&["delete", "lookup", "--revision=2"]);
        assert_eq!(query("endpoint", "lookup", SCOPE, &[]), expected);

        let key = "replay-failed-lookup";
        let source = self.submit(key, "fail-once", BODY, 202);
        self.expect_send(&source, "failed");
        let replay = parsed(&self.cli(&[
            REPLAY,
            &source,
            "--scope",
            SCOPE,
            "--actor=fixture-operator",
            "--reason=test-lookup",
        ]));
        let replay_id = text(&replay["delivery_id"]);
        self.expect_send(replay_id, "succeeded");
        let mut history = [source.as_str(), replay_id];
        history.sort();
        assert_eq!(
            query("message", key, SCOPE, &[]),
            json!({"delivery_ids":history,"next_after":null})
        );
        self.captured(key, 2, &[1]);
        assert!(
            self.fail(&["migrate:rollback", LOOKUP, "--force"])
                .contains("Webhook 投递查询记录仍存在")
        );
    }

    pub(super) fn diagnostics(&self) {
        let get = |scope: &str, kind: &str, id: &str, status: u16, headers: &[(&str, &str)]| {
            let reply = http::request(
                self.app.addr,
                "GET",
                &format!("/api/outbound-inspect/{scope}/{kind}/{id}"),
                "application/json",
                headers.iter().copied(),
                "",
                Duration::from_secs(20),
            )
            .unwrap();
            assert_eq!(reply.status(), status, "{kind} {id}");
            json(&reply.body)
        };
        let read = |kind: &str, id: &str| get(SCOPE, kind, id, 200, &[AUTH]);
        let private = "diagnostic-fixture-hidden-content";
        let id = self.submit("retry", "normal", private.as_bytes(), 202);
        let pending = read("delivery", &id);
        assert_eq!(pending, self.inspect(&id, &[]));
        assert_eq!(
            pending,
            self.inspect(&id, &[&format!("--database={}", self.driver)])
        );
        exact(
            &pending,
            &[
                "id",
                "state",
                "attempts",
                "maximum_tries",
                "available_at",
                "deadline",
                "lease_until",
            ],
        );
        assert_eq!(pending["state"], "pending");
        assert_eq!(pending["attempts"], 0);
        assert_eq!(pending["id"], id);
        assert!(pending["lease_until"].is_null());
        assert!(number(&pending["available_at"]) < number(&pending["deadline"]));
        let empty = json!({"data":[],"next_after":null});
        assert_eq!(read("attempts", &id), empty);
        assert!(self.app.json(&[INSPECT, &id, "--scope", OTHER]).is_null());
        let other = || {
            self.app
                .json(&[INSPECT, &id, "--scope", OTHER, "--attempts"])
        };
        assert_eq!(other(), empty);
        assert_eq!(get(SCOPE, "delivery", &id, 403, &[]), json!({}));
        assert_eq!(get(OTHER, "delivery", &id, 403, &[AUTH]), json!({}));
        assert_eq!(
            get(SCOPE, "delivery", &"0".repeat(64), 404, &[AUTH]),
            json!({})
        );
        assert_eq!(get(SCOPE, "delivery", "invalid", 422, &[AUTH]), json!({}));
        assert_eq!(
            get(
                SCOPE,
                "attempts",
                &id,
                422,
                &[AUTH, ("x-fixture-limit", "101")]
            ),
            json!({})
        );
        self.fail(&[INSPECT, &id, "--scope", SCOPE, "--attempts", "--limit=0"]);
        self.fail(&[INSPECT, &id, "--scope", SCOPE, "--after=1"]);
        self.enqueue(&id);
        self.work();
        assert_eq!(read("delivery", &id)["state"], "pending");
        self.update(&id, "available_at=0");
        self.enqueue(&id);
        self.work();
        let complete = read("delivery", &id);
        assert_eq!(complete, self.inspect(&id, &[]));
        assert_eq!(complete["state"], "succeeded");
        assert_eq!(complete["attempts"], 2);
        let first = get(SCOPE, "attempts", &id, 200, &[AUTH, LIMIT]);
        assert_eq!(first, self.inspect(&id, &["--attempts", "--limit=1"]));
        assert_eq!(first["next_after"], 1);
        assert_eq!(array(&first["data"]).len(), 1);
        let failed = &first["data"][0];
        exact(
            failed,
            &[
                "number",
                "outcome",
                "http_status",
                "started_at",
                "finished_at",
            ],
        );
        assert_eq!(failed["number"], 1);
        assert_eq!(failed["outcome"], "http_failure");
        assert_eq!(failed["http_status"], 503);
        assert!(number(&failed["finished_at"]) >= number(&failed["started_at"]));
        let second = get(
            SCOPE,
            "attempts",
            &id,
            200,
            &[AUTH, LIMIT, ("x-fixture-after", "1")],
        );
        assert_eq!(
            second,
            self.inspect(&id, &["--attempts", "--limit=1", "--after=1"])
        );
        assert_eq!(second.get("next_after"), Some(&Value::Null));
        assert_eq!(array(&second["data"]).len(), 1);
        assert_eq!(second["data"][0]["number"], 2);
        assert_eq!(second["data"][0]["http_status"], 204);
        for after in ["2", "4294967295"] {
            assert_eq!(
                get(
                    SCOPE,
                    "attempts",
                    &id,
                    200,
                    &[AUTH, ("x-fixture-after", after)]
                ),
                empty
            );
        }
        assert_eq!(other(), empty);
        let publish = |key: &str| self.publish(key, json!({"secret":private}), "publish", 202);
        let none = publish("diag-no-subs");
        self.subscribe("primary");
        let one = publish("diag-message");
        assert_eq!(array(&one["delivery_ids"]).len(), 1);
        for receipt in [&none, &one] {
            let mid = text(&receipt["message_id"]);
            let view = read("message", mid);
            assert_eq!(view, self.inspect(mid, &["--message"]));
            exact(
                &view,
                &[
                    "id",
                    "event_type",
                    "schema_version",
                    "created_at",
                    "delivery_ids",
                ],
            );
            assert_eq!(view["id"], mid);
            assert_eq!(view["delivery_ids"], receipt["delivery_ids"]);
            assert_eq!(view["event_type"], "invoice.paid");
            assert_eq!(view["schema_version"], 1);
            assert!(
                self.app
                    .json(&[INSPECT, mid, "--scope", OTHER, "--message"])
                    .is_null()
            );
            assert_eq!(get(SCOPE, "message", mid, 403, &[]), json!({}));
            assert!(!view.to_string().contains(private));
        }
        assert_eq!(
            read("delivery", text(&one["delivery_ids"][0]))["state"],
            "pending"
        );
        let no_ids = json!({"delivery_ids":[],"next_after":null});
        assert_eq!(read("failed", "first"), no_ids);
        assert_eq!(get(SCOPE, "unknown", "first", 403, &[]), json!({}));
        assert_eq!(get(SCOPE, "failed", "invalid", 422, &[AUTH]), json!({}));
        assert_eq!(
            get(
                SCOPE,
                "unknown",
                "first",
                422,
                &[AUTH, ("x-fixture-limit", "0")]
            ),
            json!({})
        );
        let mut ids = ["excluded", "exhausted"].map(|key| {
            let id = self.submit(key, "exclude-503", private.as_bytes(), 202);
            assert!(self.send(&[&id]).contains(r#""failed""#));
            id
        });
        ids.sort();
        let [low, high] = ids;
        assert_eq!(
            get(SCOPE, "failed", "first", 200, &[AUTH, LIMIT]),
            json!({"delivery_ids":[low],"next_after":low})
        );
        assert_eq!(
            get(SCOPE, "failed", &low, 200, &[AUTH, LIMIT]),
            json!({"delivery_ids":[high],"next_after":null})
        );
        let unknown = self.normal("transport-disconnected");
        self.send(&[&unknown]);
        assert_eq!(
            read("unknown", "first"),
            json!({"delivery_ids":[unknown],"next_after":null})
        );
        assert_eq!(
            self.app
                .json(&[REVIEW, "failed", "--scope", SCOPE, "--after", &low]),
            read("failed", &low)
        );
        assert_eq!(
            self.app.json(&[REVIEW, "unknown", "--scope", SCOPE]),
            read("unknown", "first")
        );
        for kind in ["failed", "unknown"] {
            assert_eq!(self.app.json(&[REVIEW, kind, "--scope", OTHER]), no_ids);
        }
        self.fail(&[REVIEW, "failed", "--scope", SCOPE, "--limit=101"]);
        self.fail(&[REVIEW, "unknown", "--scope", SCOPE, "--after=invalid"]);
        assert_eq!(self.attempts(&unknown), "1\tunknown\t0");
    }
}

#[test]
fn lookup_sqlite() {
    Site::scenario("sqlite", "FIXTURE_SEND_DIAGNOSTICS", false, Site::lookup);
}

#[test]
fn lookup_mysql() {
    db::isolated("send::diagnostics::lookup_mysql", "mysql", || {
        Site::scenario("mysql", "FIXTURE_SEND_DIAGNOSTICS", false, Site::lookup);
    });
}

#[test]
fn lookup_postgres() {
    db::isolated("send::diagnostics::lookup_postgres", "postgres", || {
        Site::scenario("pgsql", "FIXTURE_SEND_DIAGNOSTICS", false, Site::lookup);
    });
}
