use super::{Host, NUMBER, redacted};
use serde_json::json;
use std::fs;
impl Host {
    pub fn local(&self) {
        let p = &self.provider;
        let queue = format!("sms-additional-{}", self.backend);
        let env = self.queue(&queue);
        let cn = "13800138000";
        let mobile = "+8613800138000";
        let hk = "+85255550123";
        let text = "〖示例签名〗中文 + & 42";
        let vars = json!({"code":"42 + 中文 & 5"});
        let label = |profile: &str, market: &str| {
            if market == "mainland" {
                profile.to_owned()
            } else {
                format!("{profile}-global")
            }
        };
        let account = |profile: &str, market: &str, dispatch: bool| {
            let prefix = format!("SMS_{}", profile.to_uppercase());
            let name = label(profile, market);
            let secret = format!("{name}-worker-secret");
            env.with(&[
                (&format!("{prefix}_MARKET"), market),
                (
                    &format!("{prefix}_ENDPOINT"),
                    if dispatch {
                        "http://127.0.0.1:1"
                    } else {
                        &p.endpoint
                    },
                ),
                (
                    &format!("{prefix}_API_KEY"),
                    if dispatch {
                        "dispatch-only-credential"
                    } else {
                        &secret
                    },
                ),
                (&format!("{prefix}_USERNAME"), &format!("{name}-user")),
            ])
        };
        for (profile, market, to, message, template, error) in [
            (
                "smsbao",
                "mainland",
                hk,
                text,
                None,
                "Mainland China numbers only",
            ),
            (
                "smsbao",
                "international",
                mobile,
                text,
                None,
                "accepts international",
            ),
            (
                "smsbao",
                "mainland",
                cn,
                "{}",
                Some("12"),
                "requires the rendered",
            ),
            (
                "yunpian",
                "international",
                hk,
                "{}",
                Some("12"),
                "requires the rendered",
            ),
            (
                "yunpian",
                "mainland",
                cn,
                "{}",
                Some("invalid"),
                "positive integer",
            ),
            ("yunpian", "EU", hk, text, None, "market must be"),
        ] {
            let mut args = vec!["sms:demo", to, message, "--profile", profile, "--now"];
            if let Some(t) = template {
                args.extend(["--template", t]);
            }
            account(profile, market, false).fail(&args, error);
        }
        p.empty();
        for (profile, msg, reason) in [
            ("smsbao", "reject", "(30)"),
            ("smsbao", "redirect", "HTTP (307)"),
            ("yunpian", "reject", "(2)"),
            ("yunpian", "missing sid", "invalid submission result"),
        ] {
            account(profile, "mainland", false).fail(
                &["sms:demo", cn, msg, "--profile", profile, "--now"],
                reason,
            );
            assert_eq!(p.take().0, profile);
        }
        account("yunpian", "mainland", false).run(&[
            "sms:demo",
            mobile,
            text,
            "--profile",
            "yunpian",
            "--now",
        ]);
        p.expect("yunpian", json!({"mobile":cn,"text":text}));
        for profile in ["yunpian", "smsbao"] {
            let prefix = format!("SMS_{}", profile.to_uppercase());
            let shared = account(profile, "auto", false).with(&[
                (&format!("{prefix}_API_KEY"), "shared-worker-secret"),
                (&format!("{prefix}_USERNAME"), "shared-user"),
            ]);
            for (to, market) in [(mobile, "mainland"), (hk, "international")] {
                shared.run(&["sms:demo", to, text, "--profile", profile, "--now"]);
                assert_eq!(p.take().0, label(profile, market));
            }
        }
        let cases = [
            (
                "smsbao",
                "mainland",
                mobile,
                false,
                json!({"m":cn,"c":text}),
            ),
            (
                "smsbao",
                "international",
                hk,
                false,
                json!({"m":hk,"c":text}),
            ),
            (
                "yunpian",
                "mainland",
                cn,
                true,
                json!({"mobile":cn,"tpl_id":"12","tpl_value":{"#code#":vars["code"]}}),
            ),
            (
                "yunpian",
                "international",
                hk,
                false,
                json!({"mobile":hk,"text":text}),
            ),
        ];
        let data = vars.to_string();
        for (profile, market, to, template, _) in &cases {
            let mut args = vec![
                "sms:demo",
                *to,
                if *template { &data } else { text },
                "--profile",
                *profile,
            ];
            if *template {
                args.extend(["--template", "12"]);
            }
            account(profile, market, true).run(&args);
        }
        p.empty();
        let jobs = self.payloads(
            &queue,
            &[
                "smsbao-worker-secret",
                "smsbao-global-worker-secret",
                "yunpian-worker-secret",
                "yunpian-global-worker-secret",
                "dispatch-only-credential",
                &p.endpoint,
                "http://127.0.0.1:1",
            ],
        );
        assert_eq!(jobs.len(), cases.len());
        for (job, (profile, market, to, template, fields)) in jobs.into_iter().zip(cases) {
            let message = if template {
                json!({"to":to,"content":"","template":{"id":"12","parameters":vars}})
            } else {
                json!({"to":to,"content":text})
            };
            assert_eq!(job, json!({"profile":profile,"message":message}));
            account(profile, market, false).work(1);
            p.expect(&label(profile, market), fields);
        }
        p.empty();
    }
    pub fn named(&self) {
        let p = &self.provider;
        let q = format!("sms-named-{}", self.backend);
        let mobile = "+8613800138000";
        let plain = "〖示例签名〗具名账户";
        let expect = |name: &str| p.expect(name, json!({"mobile":&mobile[3..],"text":plain}));
        let base = self.queue(&q).with(&[
            ("SMS_DRIVER", "yunpian"),
            ("SMS_YUNPIAN_ENDPOINT", &p.endpoint),
            ("SMS_YUNPIAN_API_KEY", "yunpian-worker-secret"),
        ]);
        base.run(&["sms:demo", mobile, plain, "--now"]);
        expect("yunpian");
        let profiles = base.with(&[
            ("SMS_DRIVER", "orders_cn"),
            ("SMS_ORDERS_CN_ENDPOINT", &p.endpoint),
            ("SMS_ORDERS_CN_API_KEY", "orders-cn-worker-secret"),
        ]);
        profiles.run(&["sms:demo", mobile, plain, "--now"]);
        expect("orders_cn");
        profiles.run(&["sms:demo", mobile, plain, "--profile", "yunpian", "--now"]);
        expect("yunpian");
        let blocked = "http://127.0.0.1:1";
        let producer = profiles.with(&[
            ("SMS_YUNPIAN_ENDPOINT", blocked),
            ("SMS_ORDERS_CN_ENDPOINT", blocked),
            ("SMS_YUNPIAN_API_KEY", "base-dispatch-key"),
            ("SMS_ORDERS_CN_API_KEY", "orders-dispatch-key"),
        ]);
        producer.run(&["sms:demo", mobile, plain]);
        producer.run(&["sms:demo", mobile, plain, "--profile", "yunpian"]);
        let jobs = self.payloads(
            &q,
            &[
                "base-dispatch-key",
                "orders-dispatch-key",
                "orders-cn-worker-secret",
                "yunpian-worker-secret",
                blocked,
                &p.endpoint,
            ],
        );
        assert_eq!(
            jobs,
            ["orders_cn", "yunpian"]
                .map(|name| json!({"profile":name,"message":{"to":mobile,"content":plain}}))
        );
        p.empty();
        for (profile, default) in [("orders_cn", "yunpian"), ("yunpian", "orders_cn")] {
            profiles.with(&[("SMS_DRIVER", default)]).work(1);
            expect(profile);
        }
        p.empty();
    }
    pub fn log(&self) {
        let q = format!("sms-log-{}", self.backend);
        let config = self
            .queue(&q)
            .with(&[("LOG_CHANNEL", "single"), ("LOG_LEVEL", "info")]);
        let path = self.root.path().join("storage/logs/app.log");
        let before = fs::metadata(&path).map_or(0, |m| m.len() as usize);
        config.run(&["sms:demo", NUMBER, "private-debug-body", "--now"]);
        config.run(&[
            "sms:demo",
            NUMBER,
            r#"{"otp":"private-debug-otp"}"#,
            "--template",
            "private-template",
            "--named-template",
        ]);
        let jobs = self.payloads(&q, &[]);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["profile"], "log");
        config.with(&[("SMS_DRIVER", "aliyun")]).work(1);
        let logs = fs::read_to_string(path).unwrap();
        let lines: Vec<_> = logs[before..]
            .lines()
            .filter(|l| l.contains("SMS recorded by log driver."))
            .collect();
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.contains("0123")));
        assert!(lines[0].contains("text") && lines[1].contains("template"));
        redacted(
            &lines.join("\n"),
            &[
                NUMBER,
                "private-debug-body",
                "private-debug-otp",
                "private-template",
            ],
        );
    }
}
