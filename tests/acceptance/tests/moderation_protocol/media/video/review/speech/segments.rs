//! 长视频窗口、音轨证据与复合发布门禁。
use super::*;
pub(super) fn clips(root: &Path, bucket: &Bucket) -> [Clip; 3] {
    let paths = ["long.mp4", "head.mp4", "tail.mp4"].map(|file| root.join(file));
    ffmpeg(
        &paths[0],
        &[
            "-threads",
            "1",
            "-f",
            "lavfi",
            "-i",
            "color=navy:s=64x64:r=8:d=70",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:duration=70",
            "-shortest",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
        ],
        30,
    );
    for (i, start, duration) in [(1, "0", "40"), (2, "33", "37")] {
        ffmpeg(
            &paths[i],
            &[
                "-threads",
                "1",
                "-ss",
                start,
                "-i",
                paths[0].to_str().unwrap(),
                "-t",
                duration,
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ],
            30,
        );
    }
    let files = paths.map(|p| upload(bucket, &p));
    assert_eq!(files[0].ms, 70_000);
    assert!((33_001..60_000).contains(&files[1].ms));
    assert_eq!(33_000 + files[2].ms, files[0].ms);
    assert_eq!(files.each_ref().map(|f| f.tracks), [1; 3]);
    files
}
pub(super) fn timeline(files: &[Clip; 3]) -> Value {
    Value::Array(
        [1, 2]
            .map(|i| {
                json!({
                    "start_ms": if i == 1 { 0 } else { 33_000 },
                    "duration_ms": files[i].ms,
                    "version": files[i].version,
                    "audio_track_count": files[i].tracks,
                })
            })
            .into(),
    )
}
impl Speech<'_> {
    fn group(&self, headers: &[(&str, &str)], code: u16) -> Value {
        let reply = http::request(
            self.app.addr,
            "POST",
            "/api/drivers/moderation/group",
            "application/json",
            headers.iter().copied(),
            "",
            Duration::from_secs(20),
        )
        .unwrap();
        self.app.safe(&reply.body);
        assert_eq!(reply.status(), code, "{}", reply.body);
        serde_json::from_str(&reply.body).unwrap()
    }
    fn stage_segments(
        &self,
        name: &str,
        plan: &Value,
        total: u64,
        profile: &str,
        ok: bool,
    ) -> Value {
        let text = self.app.run(
            self.app
                .cmd()
                .env("MODERATION_FIXTURE_VIDEO_DURATION_MS", total.to_string())
                .env("MODERATION_FIXTURE_SEGMENT_PLAN", plan.to_string()),
            &[
                CMD,
                "stage-segments",
                "app",
                "tenant",
                name,
                &self.files[0].version,
                profile,
            ],
            ok,
        );
        if ok {
            serde_json::from_str(&text).unwrap()
        } else {
            Value::Null
        }
    }
    pub(super) fn segments(&self) {
        let [source, head, tail] = self.files;
        let plan = timeline(self.files);
        let db = &self.app.db;
        self.supplier.exchange(&[], || {
            for (index, changes) in [
                (1, json!({"start_ms":41000,"duration_ms":29000})),
                (1, json!({"version":head.version})),
                (0, json!({"duration_ms":60000})),
                (1, json!({"duration_ms":36999})),
                (1, json!({"start_ms":0})),
            ] {
                let mut bad = plan.clone();
                bad[index]
                    .as_object_mut()
                    .unwrap()
                    .extend(changes.as_object().unwrap().clone());
                self.stage_segments("bad-plan", &bad, source.ms, PRIMARY, false);
            }
            self.stage_segments("bad-profile", &plan, source.ms, VISUAL, false);
            assert_eq!(
                self.app
                    .single("SELECT COUNT(*) FROM moderation_review_groups"),
                "0"
            );
        });
        let group = self.group(
            &[
                ("X-Fixture-Segment-Plan", "1"),
                ("X-Fixture-Review-Intent", "segmented"),
                ("X-Fixture-Version", &source.version),
                ("X-Fixture-Profiles", PRIMARY),
            ],
            200,
        );
        assert_eq!(
            group,
            self.stage_segments("segmented", &plan, source.ms, PRIMARY, true)
        );
        assert_eq!(group["original_version"], source.version);
        assert_eq!(group["original_duration_ms"], source.ms);
        assert_eq!(
            group["segment_windows_ms"],
            json!([[0, head.ms], [33_000, 70_000]])
        );
        let lookup = ("X-Fixture-Group-Id", id(&group));
        let read = || self.group(&[lookup], 200);
        let publish = |revision, code| {
            self.group(
                &[
                    lookup,
                    ("X-Fixture-Operation", "publish"),
                    ("X-Fixture-Content-Revision", "content-v1"),
                    ("X-Fixture-Decision-Revision", revision),
                ],
                code,
            )
        };
        let clause = format!("WHERE id = '{}'", id(&group));
        let encoded = self.app.single(&format!(
            "SELECT segment_plan FROM moderation_review_groups {clause}"
        ));
        let replace = |s: &str| {
            db.fixture_write(&format!(
                "UPDATE moderation_review_groups SET segment_plan = '{}' {clause}",
                s.replace('\'', "''")
            ))
        };
        replace("{}");
        assert_eq!(self.group(&[lookup], 502)["error"], "ReviewStorage");
        replace(&encoded);
        assert_eq!(read(), group);
        let mut changed = plan.clone();
        changed[0]["duration_ms"] = json!(head.ms + 1);
        self.stage_segments("segmented", &changed, source.ms, PRIMARY, false);
        assert_eq!(
            self.group(&[lookup, ("X-Fixture-Tenant", "Tenant")], 404)["error"],
            "ReviewNotFound"
        );
        let checks = group["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0]["object_version"], head.version);
        assert_eq!(checks[1]["object_version"], tail.version);
        assert_eq!(self.send(1, "clean", true, &checks[0])["decision"], "allow");
        null(&read(), "decision");
        assert_eq!(publish("0", 403)["permitted"], false);
        assert_eq!(
            self.send(2, "findings", false, &checks[1])["decision"],
            "review"
        );
        let final_group = read();
        assert_eq!(final_group["state"], "Succeeded");
        assert_eq!(final_group["decision"], "review");
        let phone = final_group["checks"][1]["assessment"]["labels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["provider"] == "phone_number")
            .unwrap();
        assert_eq!(
            final_group["segment_windows_ms"][1][0].as_u64().unwrap()
                + phone["span_ms"][1].as_u64().unwrap(),
            33_980
        );
        assert_eq!(final_group, self.command("find-group", &group));
        let decision = self.group(
            &[
                lookup,
                ("X-Fixture-Operation", "record"),
                ("X-Fixture-Decision", "allow"),
                ("X-Fixture-Decision-Revision", "0"),
                ("X-Fixture-Actor", "moderator-test"),
            ],
            200,
        );
        assert_eq!(decision["revision"], 1);
        assert_eq!(publish("1", 200)["permitted"], true);

        for multi in [false, true] {
            let mut altered: Value = serde_json::from_str(&encoded).unwrap();
            if multi {
                altered["audio_track_count"] = json!(2);
            } else {
                altered
                    .as_object_mut()
                    .unwrap()
                    .remove("audio_track_count")
                    .unwrap();
            }
            replace(&altered.to_string());
            null(&read(), "decision");
            publish("1", 403);
        }
        replace(&encoded);
        assert_eq!(read(), final_group);
        let incomplete =
            self.stage_segments("incomplete-segments", &plan, source.ms, PRIMARY, true);
        assert_eq!(
            self.send(1, "clean", true, &incomplete["checks"][0])["decision"],
            "allow"
        );
        assert_eq!(
            self.send(2, "missing-track", true, &incomplete["checks"][1])["state"],
            "Failed"
        );
        null(
            &self.group(&[("X-Fixture-Group-Id", id(&incomplete))], 200),
            "decision",
        );
        let many:Vec<_>=(0..65).map(|n|json!({"start_ms":n*1000,"duration_ms":1000,"version":format!("stage-only-{n}")})).collect();
        let maximum =
            self.stage_segments("bounded-plan", &json!(&many[..64]), 64_000, PRIMARY, true);
        assert_eq!(maximum["checks"].as_array().unwrap().len(), 64);
        assert_eq!(
            maximum["segment_windows_ms"].as_array().unwrap().last(),
            Some(&json!([63_000, 64_000]))
        );
        self.stage_segments("too-many-segments", &json!(many), 65_000, PRIMARY, false);
        assert_eq!(
            self.app
                .single("SELECT COUNT(*) FROM moderation_review_groups"),
            "3"
        );
        assert_eq!(
            self.app.single("SELECT COUNT(*) FROM moderation_checks"),
            "68"
        );
        self.count(4);
    }
}
#[test]
fn sqlite() {
    exercise("sqlite", true);
}
#[test]
fn mysql() {
    db::isolated(
        "media::video::review::speech::segments::mysql",
        "mysql",
        || exercise("mysql", true),
    );
}
#[test]
fn postgres() {
    db::isolated(
        "media::video::review::speech::segments::postgres",
        "postgres",
        || exercise("pgsql", true),
    );
}
