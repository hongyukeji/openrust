use super::*;
const EVENTS: &str = "FIXTURE_MODEL_PRUNING_EVENTS";
const PRUNE: &str = "model:prune";
impl Host {
    pub(super) fn instances(&self) {
        self.app.db().fixture_schema("CREATE TABLE fixture_cleanup_entries (id INTEGER PRIMARY KEY, eligible INTEGER NOT NULL, deleted_at VARCHAR(40))");
        self.write("INSERT INTO fixture_cleanup_entries (id,eligible,deleted_at) VALUES (1,1,NULL), (2,1,'2025-01-01 00:00:00'), (3,1,NULL), (4,0,NULL), (5,0,NULL), (6,1,NULL)");
        let model = "fixture::CleanupEntry";
        let events = self.path("instance-pruning-events.jsonl");
        let hooks = self.path("instance-pruning-hook.log");
        let command = |args: &[&str]| {
            self.app.run(
                self.app
                    .cmd()
                    .env(EVENTS, &events)
                    .env("FIXTURE_INSTANCE_PRUNE_LOG", &hooks),
                args,
                true,
            )
        };
        assert!(command(&[PRUNE, "--pretend"]).contains("可清理 4 条"));
        assert!(!hooks.exists() && !events.exists());
        assert!(
            command(&[PRUNE, &format!("--model={model}"), "--chunk=9"]).contains("已处理 3 条")
        );
        let log = || fs::read_to_string(&hooks).unwrap();
        assert_eq!(
            log().lines().collect::<Vec<_>>(),
            [
                "hook 1",
                "reported 1",
                "hook 2",
                "deleted 2",
                "hook 3",
                "deleted 3",
                "hook 6",
                "veto 6"
            ]
        );
        assert_eq!(
            lines(&events),
            json!([
                ["starting", [model]],
                ["pruned", model, 0],
                ["pruned", model, 1],
                ["pruned", model, 2],
                ["pruned", model, 3],
                ["finished", [model]]
            ])
        );
        let rows = || self.sql("SELECT id FROM fixture_cleanup_entries ORDER BY id");
        assert_eq!(rows(), "1\n4\n5\n6");
        command(&["webhooks:prune-instance"]);
        assert!(log().ends_with("hook 4\ndeleted 4\n"));
        command(&["webhooks:prune-instance", "--plain"]);
        assert_eq!(log().lines().last(), Some("hook 5"));
        assert_eq!(rows(), "1\n6");
        fs::remove_file(&events).unwrap();
        assert!(command(&["webhooks:prune-instances"]).contains("清理计数 1"));
        let values = lines(&events);
        let name = text(&values[0][1]);
        assert!(name.contains("::model_pruning::CleanupEntry"));
        assert_eq!(values, json!([["pruned", name, 0], ["pruned", name, 1]]));
    }
    pub(super) fn mass(&self) {
        let ddl = "CREATE TABLE fixture_mass_entries (id INTEGER PRIMARY KEY, eligible INTEGER NOT NULL, kind INTEGER NOT NULL, visible INTEGER NOT NULL, deleted_at VARCHAR(40))";
        let db = self.app.db();
        if self.driver == "pgsql" {
            db.fixture_schema(&format!("{ddl} PARTITION BY RANGE (id)"));
            db.fixture_schema("CREATE TABLE fixture_mass_first PARTITION OF fixture_mass_entries FOR VALUES FROM (MINVALUE) TO (6)");
            db.fixture_schema("CREATE TABLE fixture_mass_second PARTITION OF fixture_mass_entries FOR VALUES FROM (6) TO (MAXVALUE)");
        } else {
            db.fixture_schema(ddl);
        }
        self.write("INSERT INTO fixture_mass_entries (id,eligible,kind,visible,deleted_at) VALUES (1,1,0,1,NULL), (2,1,0,1,NULL), (3,1,0,1,NULL), (4,1,0,0,NULL), (5,0,0,1,NULL), (6,1,1,1,'2025-01-01 00:00:00'), (7,1,1,0,NULL), (8,0,1,1,NULL)");
        if self.driver == "pgsql" {
            assert_eq!(self.sql("SELECT COUNT(DISTINCT ctid), COUNT(DISTINCT tableoid) FROM fixture_mass_entries WHERE id IN (1,6)"),"1\t2");
        }
        let events = self.path("mass-pruning-events.jsonl");
        let hard = "fixture::MassEntry";
        let soft = "fixture::SoftMassEntry";
        let args = [
            PRUNE,
            &format!("--model={hard}"),
            &format!("--model={soft}"),
            "--chunk=1",
        ];
        let all = "SELECT * FROM fixture_mass_entries ORDER BY id";
        let rows = self.sql(all);
        let count = "SELECT COUNT(*) FROM fixture_mass_entries";
        let flag = "FIXTURE_MASS_PRUNE";
        assert!(
            self.app
                .run(
                    self.app.cmd().env(flag, "1"),
                    &["webhooks:mass-prune-rollback"],
                    true
                )
                .contains("已回滚批量清理")
        );
        assert_eq!(self.sql(all), rows);
        let command = || {
            let mut cmd = self.app.cmd();
            cmd.env(flag, "1").env(EVENTS, &events);
            cmd
        };
        let preview = self
            .app
            .run(&mut command(), &[&args[..], &["--pretend"]].concat(), true);
        assert!(
            preview.contains(&format!("[{hard}] 可清理 3 条"))
                && preview.contains(&format!("[{soft}] 可清理 1 条"))
        );
        assert!(!events.exists());
        assert_eq!(self.sql(count), "8");
        self.app.run(
            command().env("FIXTURE_MASS_PRUNE_ZERO_CALLBACK", "1"),
            &args,
            false,
        );
        assert_eq!(self.sql(count), "8");
        assert_eq!(lines(&events), json!([["starting", [hard, soft]]]));
        fs::remove_file(&events).unwrap();
        let output = self.app.run(&mut command(), &args, true);
        assert!(
            output.contains(&format!("[{hard}] 已清理 3 条"))
                && output.contains(&format!("[{soft}] 已清理 2 条"))
        );
        assert_eq!(
            lines(&events),
            json!([
                ["starting", [hard, soft]],
                ["pruned", hard, 2],
                ["pruned", hard, 3],
                ["pruned", soft, 1],
                ["pruned", soft, 2],
                ["finished", [hard, soft]]
            ])
        );
        let ids = || self.sql("SELECT id FROM fixture_mass_entries ORDER BY id");
        assert_eq!(ids(), "4\n5\n8");
        fs::remove_file(&events).unwrap();
        assert!(
            self.app
                .run(&mut command(), &args, true)
                .contains("无记录可清理")
        );
        assert_eq!(
            lines(&events),
            json!([["starting", [hard, soft]], ["finished", [hard, soft]]])
        );
        self.write("INSERT INTO fixture_mass_entries (id,eligible,kind,visible) VALUES (9,1,1,1)");
        fs::remove_file(&events).unwrap();
        assert!(
            self.app
                .run(
                    command().env("FIXTURE_MASS_PRUNE_ZERO_LIMIT", "1"),
                    &["webhooks:mass-prune"],
                    true
                )
                .contains("批量清理 1 条")
        );
        let values = lines(&events);
        let source = text(&values[0][1]);
        assert!(source.contains("::mass_pruning::MassEntry"));
        assert_eq!(values, json!([["pruned", source, 1]]));
        assert_eq!(ids(), "4\n5\n8");
    }
}
