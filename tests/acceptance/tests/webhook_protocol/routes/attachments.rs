use super::*;
const STORAGE: &str = "attachment-disk";
const LOCAL: &str = "FILESYSTEM_LOCAL_ROOT";
const MIME: &str = "multipart/form-data; boundary=disk";
const BODY:&[u8]=b"--disk\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\nstored\r\n--disk\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"../sample.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n\x00\xffsample\r\n--disk--\r\n";
const COUNT: &str = "SELECT COUNT(*) FROM webhook_attachment_staging";
const CALLS: &str = "SELECT COUNT(*) FROM webhook_calls";
const PRUNE: &str = "webhook-client:prune";
const ARG: &str = "--scope=webhook-acceptance";
const STAGING: &str = "--attachment-staging";
const SWEEP: &[&str] = &[PRUNE, STAGING, ARG];
const PREVIEW: &[&str] = &[PRUNE, STAGING, ARG, "--pretend"];
const MIGRATION: &str = "--path=vendor/openrust-webhook-client/database/migrations/2026_11_25_000011_create_webhook_attachment_staging_table.rs";
const MODEL: &[&str] = &[
    "model:prune",
    "--model=openrust_webhook_client::models::WebhookCall",
    "--chunk=1",
];
fn send(addr: SocketAddr, name: &str) -> std::io::Result<u16> {
    let sig = signature(SECRET, BODY);
    Ok(http::request_bytes(
        addr,
        "POST",
        &format!("/api/package/{name}"),
        JSON,
        [("Signature", sig.as_str()), ("Content-Type", MIME)],
        BODY,
        Duration::from_secs(10),
    )?
    .status())
}
fn objects(path: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    if path.exists() {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                found.extend(objects(&path));
            } else if path.extension().is_some_and(|x| x == "multipart") {
                found.insert(path);
            }
        }
    }
    found
}
#[cfg(windows)]
fn private(path: &Path) {
    let out = path.with_extension("acl");
    let status=run(Command::new("powershell.exe").args(["-NoProfile","-Command",r#"$ErrorActionPreference = 'Stop'
 $acl = [IO.FileInfo]::new($env:TEST_ATTACHMENT_PATH).GetAccessControl()
 if (-not $acl.AreAccessRulesProtected) { exit 1 }
 $acl.Access | ForEach-Object { $_.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value }"#]).env("TEST_ATTACHMENT_PATH",path).stdout(fs::File::create(&out).unwrap()),15);
    assert!(status.success());
    let text = fs::read_to_string(out).unwrap();
    let mut acl = text.split_whitespace().collect::<Vec<_>>();
    acl.sort();
    assert_eq!(acl, ["S-1-3-4", "S-1-5-18"]);
}
#[cfg(unix)]
fn private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
}
impl Host {
    fn failure_stdout(&self, args: &[&str], seconds: u64) -> String {
        let path = self.path("attachment-command.log");
        assert!(
            !run(
                self.app
                    .cmd()
                    .arg("artisan")
                    .args(args)
                    .stdout(fs::File::create(&path).unwrap())
                    .stderr(Stdio::null()),
                seconds
            )
            .success()
        );
        fs::read_to_string(path).unwrap()
    }
    fn attachment_id(&self, name: &str) -> String {
        let id = self.sql(&format!("SELECT id FROM webhook_calls WHERE name='{name}'"));
        valid_id(&id);
        id
    }
    fn attachment_worker(&self, name: &str, enabled: bool) {
        let marker = self.path(&format!("{name}.json"));
        self.app
            .run(self.app.cmd().env(OUTPUT, &marker), &WORK[..4], true);
        let record = read(&marker);
        assert_eq!(record["name"], name);
        assert_eq!(record["body"], json!(BODY));
        assert_eq!(record["payload"], json!({"message":"stored"}));
        let expected = if enabled {
            json!({"files":{"0":{"name":"sample.bin","mime":BINARY,"bytes":b"\x00\xffsample"}}})
        } else {
            Value::Null
        };
        assert_eq!(record.get("attachments"), Some(&expected));
    }
    fn guarded_rollback(&self) {
        self.reject(
            &mut self.app.cmd(),
            &["migrate:rollback", MIGRATION, "--force"],
            20,
        );
    }
    fn orphan(&self, disk: &Path) -> (PathBuf, usize) {
        let initial = self.sql(CALLS);
        for (log, k, v) in [
            ("missing-queue", "DB_QUEUE_TABLE", "missing_attachment_jobs"),
            ("broken-disk", LOCAL, "not-a-directory"),
        ] {
            fs::write(self.path("not-a-directory"), "sentinel").unwrap();
            let server = self.launch(log, self.app.cmd().env(k, v));
            assert_eq!(send(self.app.addr, STORAGE).unwrap(), 500);
            drop(server);
            assert_eq!(self.sql(CALLS), initial);
            self.jobs(0);
            assert!(objects(disk).is_empty());
            if log == "missing-queue" {
                assert_eq!(self.sql(COUNT), "0");
            }
        }
        let expected = self.sql(COUNT).parse::<usize>().unwrap() + 1;
        let mut server = self.launch(
            "attachment-crash",
            self.app.cmd().env("FIXTURE_ATOMIC_CRASH", "after-enqueue"),
        );
        assert!(matches!(
            send(self.app.addr, STORAGE).unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
        ));
        exited(&mut server, 78);
        drop(server);
        assert_eq!(self.sql(CALLS), initial);
        self.jobs(0);
        assert_eq!(self.sql(COUNT), expected.to_string());
        self.guarded_rollback();
        let mut files = objects(disk);
        assert_eq!(files.len(), 1);
        let orphan = files.pop_first().unwrap();
        assert!(self.cli(PREVIEW).contains("可清理 0 个"));
        assert!(orphan.exists());
        (orphan, expected)
    }
    fn sweep_orphan(&self, path: &Path) {
        let id = path.file_stem().unwrap().to_str().unwrap();
        valid_id(id);
        let held = path.with_extension("held");
        fs::rename(path, &held).unwrap();
        fs::create_dir(path).unwrap();
        assert!(self.failure_stdout(SWEEP, 20).contains("1 个待重试"));
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(cleanup_token) FROM webhook_attachment_staging WHERE id='{id}'"
            )),
            "1"
        );
        assert!(self.cli(PREVIEW).contains("可清理 0 个"));
        fs::remove_dir(path).unwrap();
        fs::rename(&held, path).unwrap();
        self.write(&format!(
            "UPDATE webhook_attachment_staging SET cleanup_until=0 WHERE id='{id}'"
        ));
        let mut counts = [(); 2]
            .map(|_| Child::spawn(&mut self.app.cmd(), SWEEP))
            .map(|mut c| {
                c.wait(45, true)
                    .split_once("已清理 ")
                    .unwrap()
                    .1
                    .split_once(" 个")
                    .unwrap()
                    .0
                    .parse::<usize>()
                    .unwrap()
            });
        counts.sort();
        assert_eq!(counts, [0, 1]);
        assert!(!path.exists());
        assert_eq!(self.sql(COUNT), "0");
    }
    pub(super) fn attachments(&mut self) {
        self.app.vars.push((LOCAL, STORAGE.into()));
        let disk = self.path(STORAGE);
        let (orphan, count) = self.orphan(&disk);
        let addr = self.app.addr;
        let server = self.launch("attachment-live", &mut self.app.cmd());
        thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(move || assert_eq!(send(addr, STORAGE).unwrap(), 200));
            }
        });
        let id = self.attachment_id(STORAGE);
        self.jobs(1);
        assert_eq!(self.sql(COUNT), count.to_string());
        let key = sha(SCOPE.as_bytes());
        let folder = disk.join("webhook-client").join(&key);
        let obj = folder.join(format!("{id}.multipart"));
        assert_eq!(
            objects(&disk),
            BTreeSet::from([orphan.clone(), obj.clone()])
        );
        assert_eq!(fs::read(&obj).unwrap(), BODY);
        private(&obj);
        assert_eq!(
            self.sql(&format!(
                "SELECT length(raw_body) FROM webhook_calls WHERE id='{id}'"
            )),
            "0"
        );
        assert_eq!(
            json(&self.sql(&format!(
                "SELECT attachment_reference FROM webhook_calls WHERE id='{id}'"
            ))),
            json!({"disk":"local","digest":sha(BODY),"length":BODY.len()})
        );
        let reject = |scope: &str| {
            assert!(
                !self
                    .failure_stdout(&["webhooks:record", &id, scope], 15)
                    .contains("sample.bin")
            )
        };
        reject("webhook-custom");
        let mut broken = BODY.to_vec();
        broken[0] = b'!';
        fs::write(&obj, broken).unwrap();
        reject(SCOPE);
        fs::write(&obj, BODY).unwrap();
        let held = obj.with_extension("held");
        fs::rename(&obj, &held).unwrap();
        reject(SCOPE);
        fs::rename(held, &obj).unwrap();
        self.attachment_worker(STORAGE, true);
        self.change(&id, "created_at=1,processed_at=1");
        let preview = || assert!(self.cli(&[PRUNE, ARG, "--pretend"]).contains("可清理 1 条"));
        preview();
        assert!(obj.exists());
        let plain = "attachment-plain";
        let off = "attachment-disabled";
        assert_eq!(send(addr, plain).unwrap(), 200);
        let ordinary = self.attachment_id(plain);
        let other = folder.join(format!("{ordinary}.multipart"));
        assert_eq!(fs::read(&other).unwrap(), BODY);
        self.change(&ordinary, "created_at=1");
        assert_eq!(send(addr, off).unwrap(), 200);
        let disabled = self.attachment_id(off);
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(attachment_reference) FROM webhook_calls WHERE id='{disabled}'"
            )),
            "0"
        );
        assert!(!folder.join(format!("{disabled}.multipart")).exists());
        preview();
        self.attachment_worker(plain, true);
        self.attachment_worker(off, false);
        self.jobs(0);
        self.write("UPDATE webhook_attachment_staging SET created_at=1");
        assert!(
            self.cli(&[PRUNE, STAGING, "--scope=webhook-custom", "--pretend"])
                .contains("可清理 0 个")
        );
        assert!(self.cli(PREVIEW).contains(&format!("可清理 {count} 个")));
        self.sweep_orphan(&orphan);
        self.guarded_rollback();
        assert!(
            self.cli(&["migrate:rollback", MIGRATION, "--pretend", "--force"])
                .contains("webhook_attachment_staging")
        );
        assert_eq!(self.record(&id, SCOPE)["body"], json!(BODY));
        self.write(&format!("INSERT INTO webhook_attachment_staging (id,scope_key,disk,created_at) VALUES ('{id}','{key}','local',1)"));
        self.reject(&mut self.app.cmd(), MODEL, 20);
        assert!(obj.exists());
        let query = &format!("SELECT COUNT(*) FROM webhook_calls WHERE id='{id}'");
        assert_eq!(self.sql(query), "1");
        self.write(&format!(
            "DELETE FROM webhook_attachment_staging WHERE id='{id}'"
        ));
        assert!(self.cli(MODEL).contains("已清理 1 条"));
        assert_eq!(self.sql(query), "0");
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(*) FROM webhook_attachment_staging WHERE id='{id}'"
            )),
            "1"
        );
        assert!(obj.exists());
        let disabled = |args: &[&str]| {
            self.app.run(
                self.app.cmd().env("FIXTURE_PRUNE_POLICY", "null"),
                args,
                true,
            )
        };
        assert!(disabled(&[PRUNE, ARG]).contains("保留期清理已停用"));
        assert!(disabled(SWEEP).contains("已清理 1 个 Webhook 附件对象，0 个待重试"));
        assert!(!obj.exists() && other.exists());
        self.change(&ordinary, "processed_at=1");
        assert!(self.cli(&[PRUNE, ARG]).contains("已清理 1 条"));
        assert!(self.cli(SWEEP).contains("已清理 1 个"));
        assert_eq!(self.sql(COUNT), "0");
        assert!(objects(&disk).is_empty());
        drop(server);
        self.app.vars.pop();
    }
}
