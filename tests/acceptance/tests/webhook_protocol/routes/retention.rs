use super::*;
const PRUNE: &str = "webhook-client:prune";
const SCOPE_ARG: &str = "--scope=webhook-acceptance";
const POLICY: &str = "FIXTURE_PRUNE_POLICY";
const MODEL: &str = "openrust_webhook_client::models::WebhookCall";
const PATH: &str = "--path=vendor/openrust-webhook-client/src";
const MODEL_PRUNE: &str = "model:prune";
impl Host {
    fn intake(&self, body: &[u8], fields: &str, crash: Option<bool>) -> String {
        let before = self.ids();
        let sig = signature(SECRET, body);
        let response = http::request_bytes(
            self.app.addr,
            "POST",
            "/api/package/retention-digest",
            JSON,
            [("Signature", sig.as_str()), ("Content-Type", BINARY)],
            body,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(response.status(), 200, "{}", response.body);
        let id = self.new_id(&before);
        if let Some(crash) = crash {
            let mut cmd = self.app.cmd();
            cmd.env(OUTPUT, self.path(&format!("prune-{id}.json")));
            if crash {
                cmd.env("FIXTURE_LEASE_CRASH", "1");
            }
            self.exit_code(&mut cmd, &WORK[..4], 20, if crash { 79 } else { 0 });
        }
        self.change(&id, fields);
        id
    }
    pub(super) fn retention(&mut self) {
        self.app.vars.push(("DB_QUEUE_RETRY_AFTER", "90".into()));
        let server = self.launch("retention-http", &mut self.app.cmd());
        let oldest = self.intake(
            b"retention-first",
            "created_at=1, processed_at=1",
            Some(false),
        );
        let older = self.intake(
            b"retention-second",
            "created_at=2, processed_at=2",
            Some(false),
        );
        let recent = self.intake(b"retention-recent", "created_at=1", Some(false));
        let active = self.intake(b"leased-crash", "created_at=1", Some(true));
        let pending = self.intake(b"retention-pending", "created_at=1", None);
        let stopped=self.sql("SELECT id FROM webhook_calls WHERE name='deferred' AND processing_stopped_at IS NOT NULL ORDER BY id LIMIT 1");
        self.change(&stopped, "created_at=3,processing_stopped_at=3");
        let legacy =
            self.sql("SELECT id FROM webhook_calls WHERE name='spatie' ORDER BY id LIMIT 1");
        self.change(&legacy, "created_at=1");
        let peer = self
            .sql("SELECT id FROM webhook_calls WHERE scope='webhook-custom' ORDER BY id LIMIT 1");
        self.change(&peer, "created_at=1,processed_at=1");
        let kept = BTreeSet::from([recent, active, pending, legacy, peer]);
        let eligible = BTreeSet::from([oldest.clone(), older.clone(), stopped.clone()]);
        let intact = || {
            let ids = self.ids();
            assert!(kept.is_subset(&ids) && ids.contains(&older) && ids.contains(&stopped));
        };
        intact();
        assert!(eligible.is_subset(&self.ids()));
        self.reject(&mut self.app.cmd(), &[PRUNE], 15);
        self.reject(&mut self.app.cmd(), &[PRUNE, SCOPE_ARG, "--limit=501"], 15);
        self.reject(
            self.app.cmd().env(POLICY, r#""30""#),
            &[PRUNE, SCOPE_ARG],
            15,
        );
        assert!(
            self.app
                .run(
                    self.app.cmd().env(POLICY, "null"),
                    &[PRUNE, SCOPE_ARG],
                    true
                )
                .contains("已停用")
        );
        assert!(
            self.cli(&[PRUNE, SCOPE_ARG, "--limit=1", "--pretend"])
                .contains("可清理 1 条")
        );
        assert!(eligible.is_subset(&self.ids()));
        assert!(
            self.cli(&[PRUNE, SCOPE_ARG, "--limit=1"])
                .contains("已清理 1 条")
        );
        assert!(!self.ids().contains(&oldest));
        intact();
        let event_log = self.path("pruning-events.jsonl");
        let cmd = || {
            let mut c = self.app.cmd();
            c.env("FIXTURE_MODEL_PRUNING_EVENTS", &event_log)
                .env_remove("FIXTURE_SPATIE_SECRET")
                .env_remove("FIXTURE_STANDARD_SECRET");
            c
        };
        let cli = |args: &[&str]| self.app.run(&mut cmd(), args, true);
        let model = &format!("--model={MODEL}");
        let except = &format!("--except={MODEL}");
        assert!(cli(&[MODEL_PRUNE, "--pretend"]).contains("没有找到可清理模型"));
        assert!(cli(&[MODEL_PRUNE, PATH, except]).contains("没有找到可清理模型"));
        self.reject(&mut cmd(), &[MODEL_PRUNE, model, except], 15);
        assert!(cli(&[MODEL_PRUNE, PATH, "--pretend", "--chunk=1"]).contains("可清理 2 条"));
        assert!(
            self.app
                .run(
                    cmd().env("FIXTURE_OVERRIDE_DATABASE_STORE", "1"),
                    &[MODEL_PRUNE, model, "--pretend"],
                    true
                )
                .contains("可清理 0 条")
        );
        intact();
        assert!(!event_log.exists());
        cli(&["config:cache"]);
        assert!(cli(&[MODEL_PRUNE, model, "--chunk=1"]).contains("已清理 2 条"));
        cli(&["config:clear"]);
        assert_eq!(
            lines(&event_log),
            json!([
                ["starting", [MODEL]],
                ["pruned", MODEL, 1],
                ["pruned", MODEL, 2],
                ["finished", [MODEL]]
            ])
        );
        assert!(eligible.is_disjoint(&self.ids()) && kept.is_subset(&self.ids()));
        for table in ["webhook_event_receipts", "webhook_processing_attempts"] {
            let keys = self
                .app
                .db()
                .text_rows(&format!("SELECT call_id FROM {table}"));
            assert!(keys.iter().all(|k| !eligible.contains(k)));
        }
        self.jobs(2);
        drop(server);
        self.app.vars.pop();
    }
}
