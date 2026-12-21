use super::{Host, NUMBER};
use serde_json::json;
impl Host {
    pub fn aliyun(&self) {
        let p = &self.provider;
        let endpoint = p.endpoint.as_str();
        let queue = format!("sms-aliyun-{}", self.backend);
        let env = self.queue(&queue).with(&[
            ("SMS_ALIYUN_ENDPOINT", endpoint),
            ("SMS_ALIYUN_ACCESS_KEY_ID", "cn-worker-id"),
            ("SMS_ALIYUN_ACCESS_KEY_SECRET", "cn-worker-secret"),
            ("SMS_ALIYUN_SIGN_NAME", "示例 + 签名"),
            ("SMS_ALERTS_GLOBAL_ENDPOINT", endpoint),
            ("SMS_ALERTS_GLOBAL_ACCESS_KEY_ID", "intl-worker-id"),
            ("SMS_ALERTS_GLOBAL_ACCESS_KEY_SECRET", "intl-worker-secret"),
            ("SMS_ALERTS_GLOBAL_SENDER_ID", "Fixture123"),
            ("SMS_ALERTS_GLOBAL_MESSAGE_TYPE", "NOTIFY"),
        ]);
        let china = env.with(&[("SMS_DRIVER", "aliyun"), ("SMS_ALIYUN_MARKET", "mainland")]);
        let overseas = env.with(&[("SMS_DRIVER", "alerts_global")]);
        let single = env.with(&[
            ("SMS_DRIVER", "aliyun"),
            ("SMS_ALIYUN_MARKET", "international"),
            ("SMS_ALIYUN_ACCESS_KEY_ID", "intl-worker-id"),
            ("SMS_ALIYUN_ACCESS_KEY_SECRET", "intl-worker-secret"),
            ("SMS_ALIYUN_SENDER_ID", "Fixture123"),
            ("SMS_ALIYUN_MESSAGE_TYPE", "NOTIFY"),
        ]);
        let mainland = "+8613800138000";
        let params = json!({"code":"A + 中文"});
        let data = params.to_string();
        let body = "Hello + 港澳台";
        let hk = "+85255550123";
        let intl = |to: &str, text: &str| {
            p.expect(
                "alerts_global",
                json!({"To":&to[1..],"From":"Fixture123","Type":"NOTIFY","Message":text}),
            )
        };
        let template = || {
            p.expect("aliyun",json!({"PhoneNumbers":"13800138000","SignName":"示例 + 签名","TemplateCode":"SMS_1","TemplateParam":data}))
        };
        overseas.fail(
            &["sms:demo", mainland, body, "--now"],
            "accepts international",
        );
        let unsupported = ["sms:demo", hk, &data, "--template", "SMS_1", "--now"];
        china.fail(&unsupported, "accepts Mainland China numbers only");
        overseas.fail(&unsupported, "requires a text body");
        china.fail(
            &["sms:demo", "13800138000", body, "--now"],
            "requires an approved template",
        );
        p.empty();
        single.run(&["sms:demo", hk, body, "--now"]);
        intl(hk, body);
        for number in [hk, "+85366123456", "+886912345678", NUMBER] {
            china.run(&[
                "sms:demo",
                number,
                body,
                "--profile",
                "alerts_global",
                "--now",
            ]);
            intl(number, body);
        }
        for text in ["reject", "missing id"] {
            overseas.fail(&["sms:demo", hk, text, "--now"], "did not accept");
            intl(hk, text);
        }
        let shared = env.with(&[
            ("SMS_DRIVER", "aliyun"),
            ("SMS_ALIYUN_SENDER_ID", "Fixture123"),
            ("SMS_ALIYUN_MESSAGE_TYPE", "NOTIFY"),
        ]);
        shared.run(&["sms:demo", hk, "shared-credentials", "--now"]);
        intl(hk, "shared-credentials");
        shared.run(&[
            "sms:demo",
            mainland,
            &data,
            "--template",
            "login_code",
            "--named-template",
            "--now",
        ]);
        template();
        let auto = env.with(&[("SMS_DRIVER", "aliyun"), ("SMS_TEST_SPLIT_MARKETS", "1")]);
        auto.run(&["sms:demo", hk, body, "--now"]);
        intl(hk, body);
        auto.run(&[
            "sms:demo",
            hk,
            r#"{"code":"A1024"}"#,
            "--template",
            "login_code",
            "--named-template",
            "--now",
        ]);
        intl(hk, "Order A1024 is ready.");
        auto.fail(
            &["sms:demo", &NUMBER[1..], body, "--now"],
            "+ country calling code",
        );
        auto.run(&[
            "sms:demo",
            mainland,
            &data,
            "--template",
            "login_code",
            "--named-template",
            "--profile",
            "aliyun",
            "--now",
        ]);
        template();
        auto.fail(
            &[
                "sms:demo",
                mainland,
                &data,
                "--template",
                "unknown",
                "--named-template",
                "--now",
            ],
            "template is not configured",
        );
        p.empty();
        let marker = "dispatcher-credential";
        let blocked = "http://127.0.0.1:1";
        let producer = env.with(&[
            ("SMS_DRIVER", "aliyun"),
            ("SMS_ALIYUN_ENDPOINT", blocked),
            ("SMS_ALERTS_GLOBAL_ENDPOINT", blocked),
            ("SMS_ALIYUN_ACCESS_KEY_ID", marker),
            ("SMS_ALIYUN_ACCESS_KEY_SECRET", marker),
            ("SMS_ALERTS_GLOBAL_ACCESS_KEY_ID", marker),
            ("SMS_ALERTS_GLOBAL_ACCESS_KEY_SECRET", marker),
        ]);
        producer.run(&["sms:demo", mainland, &data, "--template", "SMS_1"]);
        producer.run(&["sms:demo", hk, body, "--profile", "aliyun"]);
        producer.run(&[
            "sms:demo",
            mainland,
            &data,
            "--template",
            "login_code",
            "--named-template",
        ]);
        p.empty();
        let deliveries = self.payloads(
            &queue,
            &[
                marker,
                "cn-worker-id",
                "intl-worker-id",
                "cn-worker-secret",
                "intl-worker-secret",
                endpoint,
                blocked,
                "Fixture123",
            ],
        );
        assert_eq!(
            json!(deliveries),
            json!([
            {"profile":"aliyun","message":{"to":mainland,"content":"","template":{"id":"SMS_1","parameters":params}}},
            {"profile":"aliyun","message":{"to":hk,"content":body}},
            {"profile":"aliyun","message":{"to":mainland,"content":"","template_name":"login_code","template":{"id":"login_code","parameters":params}}}
            ])
        );
        overseas.work(1);
        template();
        auto.with(&[("SMS_DRIVER", "log")]).work(1);
        intl(hk, body);
        auto.work(1);
        template();
        p.empty();
        self.clear_queue(&queue);
    }
    pub fn vonage(&self) {
        let p = &self.provider;
        let queue = format!("sms-vonage-{}", self.backend);
        let limited = format!("rate-limited-vonage-{}", self.backend);
        let worker = self.queue(&queue).with(&[
            ("SMS_DRIVER", "vonage"),
            ("SMS_VONAGE_API_KEY", "vonage-worker-key"),
            ("SMS_VONAGE_API_SECRET", "vonage-worker-secret"),
            ("SMS_VONAGE_FROM", "FixtureBrand"),
            ("SMS_VONAGE_ENDPOINT", &format!("{}/vonage", p.endpoint)),
            ("SMS_VONAGE_CLIENT_REFERENCE", "fixture-reference"),
            (
                "SMS_VONAGE_STATUS_CALLBACK",
                "https://example.test/sms-status",
            ),
        ]);
        let dispatch = worker.with(&[
            ("SMS_VONAGE_API_KEY", "dispatcher-key"),
            ("SMS_VONAGE_API_SECRET", "dispatcher-secret"),
            ("SMS_VONAGE_ENDPOINT", "http://127.0.0.1:9/dispatch-only"),
            ("SMS_VONAGE_FROM", "DispatcherBrand"),
        ]);
        let receipt = |text: &str| {
            (
                "vonage",
                json!({"to":&NUMBER[1..],"from":"FixtureBrand","text":text,"type":if text.contains("中文"){"unicode"}else{"text"},"client-ref":"fixture-reference","callback":"https://example.test/sms-status"}),
            )
        };
        for text in ["Price €5", "中文 + & 42"] {
            worker.run(&["sms:demo", NUMBER, text, "--now"]);
            assert_eq!(p.take(), receipt(text));
        }
        for (text, error) in [
            ("redirect", "HTTP"),
            ("reject", "rejected"),
            ("malformed", "no message results"),
            ("mixed", "rejected"),
            ("missing-id", "no message identifier"),
            ("invalid-status", "invalid message status"),
        ] {
            worker.fail(&["sms:demo", NUMBER, text, "--now"], error);
            assert_eq!(p.take(), receipt(text));
        }
        worker.fail(
            &["sms:demo", "not-a-number", "plain", "--now"],
            "international phone number",
        );
        worker.fail(
            &["sms:demo", NUMBER, "{}", "--template", "unused", "--now"],
            "requires text content",
        );
        p.empty();
        for text in ["queued 中文", &limited, "mixed"] {
            dispatch.run(&["sms:demo", NUMBER, text]);
        }
        let payloads = self.payloads(
            &queue,
            &[
                "dispatcher-secret",
                "vonage-worker-secret",
                "dispatch-only",
                "FixtureBrand",
                "sms-status",
            ],
        );
        assert_eq!(payloads.len(), 3);
        assert!(payloads.iter().all(|m| m["profile"] == "vonage"));
        let log = worker.with(&[("SMS_DRIVER", "log")]);
        for _ in 0..4 {
            log.work(2);
        }
        let received: Vec<_> = (0..4).map(|_| p.take()).collect();
        for (text, n) in [("queued 中文", 1), (&limited, 2), ("mixed", 1)] {
            assert_eq!(received.iter().filter(|r| **r == receipt(text)).count(), n);
        }
        p.empty();
        let failed = self.failed(&queue);
        assert_eq!(failed.len(), 1);
        log.run(&["queue:retry", &failed[0]]);
        log.work(2);
        p.empty();
    }
}
