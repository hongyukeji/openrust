use std::{
    ffi::OsString,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use openrust::{
    broadcasting::{BroadcastChannel, PrivateChannel},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    container::Callback,
    contracts::{
        config::Repository,
        container::Container as _,
        events::Dispatcher as _,
        events::{Event as PayloadEvent, Listener},
        foundation::Application as _,
        http::Kernel as _,
        mail::Attachable,
    },
    database::{DatabaseManager, Db, Value},
    events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::{HttpError, HttpFuture, Request, Response},
    mail::{
        Email, MailFuture, MailResult, Mailable, MessageCustomization, SentMessage,
        events::{MessageSending, MessageSent},
        mailables::{
            Address, Attachment, AttachmentSource, Content, Envelope, Headers, InlineAttachment,
        },
        transport::Transport,
    },
    notifications::{
        ChannelManager, DatabaseKey, DatabaseNotification, DatabaseRoute, Notifiable,
        Notification as Notice, NotificationError, NotificationEvent, NotificationFuture,
        NotificationQueueGuard, NotificationResult, NotificationRoute, NotificationTarget,
        SendQueuedNotifications,
        messages::{BroadcastMessage, DatabaseMessage, MailDelivery, MailMessage},
        slack::{EventMetadata, SlackMessage, SlackRoute},
    },
    queue::{DispatchOptions, JobOptions, Payload, QueueManager, middleware::Skip},
    support::{
        Date, ProviderResult, ServiceProvider,
        facades::{Artisan, Config, Date as Clock, Event, Facade, Lang, Mail, Notification, Route},
    },
};
use serde_json::{Value as Json, json};

#[path = "mail_notifications/registrar.rs"]
mod registrar;

#[test]
fn mail_and_sms_spans_report_each_stage_without_message_data() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "notification_span_subscriber_fixture",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[tokio::test]
#[ignore = "由独立进程安装全局追踪订阅器"]
async fn notification_span_subscriber_fixture() {
    use std::{collections::BTreeMap, fmt::Debug};
    use tokio::io::AsyncWriteExt as _;
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, metadata: &Metadata<'_>) -> bool {
            matches!(metadata.target(), "mail" | "sms")
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            assert_eq!(attributes.metadata().level(), &tracing::Level::DEBUG);
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    struct MissingView;
    impl Mailable for MissingView {
        fn envelope(&self) -> MailResult<Envelope> {
            Receipt.envelope()
        }

        fn content(&self) -> MailResult<Content> {
            Ok(Content {
                view: Some("private-missing-view".into()),
                ..Default::default()
            })
        }
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let router = axum::Router::new().route(
        "/v2/messages",
        axum::routing::post(|axum::Json(message): axum::Json<Json>| async move {
            if message["text"] == "private-rejected-sms" {
                return (axum::http::StatusCode::BAD_REQUEST, axum::Json(json!({})));
            }
            (
                axum::http::StatusCode::OK,
                axum::Json(json!({"data":{"id":"test-message"}})),
            )
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let smtp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let root = fixture(None, None, Some(smtp.local_addr().unwrap().port()));
    let smtp_rejection = tokio::spawn(async move {
        let (mut stream, _) = smtp.accept().await.unwrap();
        stream
            .write_all(b"421 fixture unavailable\r\n")
            .await
            .unwrap();
    });
    let mut application = app_builder(&root.0)
        .with_providers(vec![Box::new(openrust_sms::SmsServiceProvider)])
        .create();
    application.boot().await.unwrap();
    application.config().unwrap().set("sms", json!({
        "default":"tele",
        "drivers":{"tele":{"driver":"telnyx","key":"private-api-key","from":"+15555550199","endpoint":endpoint}}
    })).unwrap();
    let spans = Collector::default();
    tracing::subscriber::set_global_default(spans.clone()).unwrap();
    application
        .scope(async {
            assert!(Mail::render(&Receipt).await.is_ok());
            assert!(Mail::render(&MissingView).await.is_err());
            let recipient = "private-mail@example.test";
            assert!(
                Mail::to(recipient)
                    .unwrap()
                    .send_now(&NamedReceipt("array", false))
                    .await
                    .unwrap()
                    .is_some()
            );
            assert!(
                Mail::to(recipient)
                    .unwrap()
                    .send_now(&NamedReceipt("smtp", false))
                    .await
                    .is_err()
            );
            let sms = openrust_sms::sms::to("+15555550123")
                .send("private-sent-sms")
                .await
                .unwrap();
            assert_eq!(sms.id(), Some("test-message"));
            assert!(
                openrust_sms::sms::to("+15555550123")
                    .send("private-rejected-sms")
                    .await
                    .is_err()
            );
        })
        .await;
    tokio::time::timeout(Duration::from_secs(2), smtp_rejection)
        .await
        .unwrap()
        .unwrap();
    server.abort();
    let _ = server.await;

    let spans = spans.0.lock().unwrap();
    let actual: Vec<_> = spans
        .iter()
        .map(|span| &span.0)
        .filter(|fields| fields.contains_key("sentry.op"))
        .collect();
    let expected = [
        ("mail.render", None, None),
        ("mail.render", None, Some("ERROR")),
        ("mail.render", None, None),
        ("mail.send", Some("array"), None),
        ("mail.render", None, None),
        ("mail.send", Some("smtp"), Some("ERROR")),
        ("sms.send", Some("tele"), None),
        ("sms.send", Some("tele"), Some("ERROR")),
    ];
    assert_eq!(actual.len(), expected.len());
    for (fields, (operation, sender, status)) in actual.into_iter().zip(expected) {
        assert_eq!(fields["sentry.name"], operation);
        assert_eq!(fields["sentry.op"], operation);
        assert_eq!(
            fields
                .get("mail.mailer")
                .or_else(|| fields.get("sms.sender"))
                .map(String::as_str),
            sender,
        );
        assert_eq!(fields.get("otel.status_code").map(String::as_str), status);
        assert!(
            fields
                .values()
                .all(|value| !value.contains("private-") && !value.starts_with("+1555"))
        );
    }
}

struct Receipt;
impl Mailable for Receipt {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            subject: "Order receipt".into(),
            tags: vec!["receipt".into()],
            metadata: [("order-id".into(), "R123".into())].into(),
            ..Default::default()
        })
    }
    fn content(&self) -> MailResult<Content> {
        Ok(Content {
            text: Some("plain receipt".into()),
            view: Some("receipt".into()),
            with: [("name".into(), json!("<Sam>").into())]
                .into_iter()
                .collect(),
            ..Default::default()
        })
    }
    fn headers(&self) -> MailResult<Headers> {
        Ok(Headers {
            text: [("X-Receipt".into(), "R123".into())].into(),
            ..Default::default()
        })
    }
    fn attachments(&self) -> MailResult<Vec<Attachment>> {
        Ok(vec![Attachment {
            name: "receipt.txt".into(),
            mime: "text/plain".into(),
            bytes: b"file receipt".to_vec(),
        }])
    }
}

struct AttachmentReceipt {
    path: PathBuf,
    subject: &'static str,
}

struct RemoteReport(String);

impl Attachable for RemoteReport {
    fn to_mail_attachment(&self) -> MailResult<AttachmentSource> {
        Attachment::from_url(&self.0)
    }
}

impl Mailable for AttachmentReceipt {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            subject: self.subject.into(),
            tags: vec!["receipt".into(), "shipment".into()],
            using: vec![
                MessageCustomization::new("fixture.marker", json!({"value":"tracking-123"})),
                MessageCustomization::new("fixture.append", Json::Null),
            ],
            ..Receipt.envelope()?
        })
    }

    fn content(&self) -> MailResult<Content> {
        Receipt.content()
    }

    fn attachments(&self) -> MailResult<Vec<Attachment>> {
        Receipt.attachments()
    }

    fn attachment_sources(&self) -> MailResult<Vec<AttachmentSource>> {
        Ok(vec![
            Attachment::from_path(&self.path),
            Attachment::from_storage("exports/default.csv"),
            Attachment::from_storage_disk("archive", "data.bin")
                .r#as("archive-record.bin")
                .with_mime("application/x-attachment-fixture"),
            Attachment::from_cloud_storage("nested/object.bin")?,
            Attachment::from_data(vec![0, 255, 1], "generated.bin"),
            RemoteReport(Config::string("fixture.attachment_url").unwrap()).to_mail_attachment()?,
        ])
    }
}

struct UploadedReceipt(AttachmentSource);

impl Mailable for UploadedReceipt {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            subject: "Uploaded attachment HTTP".into(),
            ..Default::default()
        })
    }

    fn content(&self) -> MailResult<Content> {
        Receipt.content()
    }

    fn attachment_sources(&self) -> MailResult<Vec<AttachmentSource>> {
        Ok(vec![self.0.clone()])
    }
}

fn uploaded_mail_from_http(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let queued = request.uri().query() == Some("queued=1");
        let file = request.file("upload").await?.expect("fixture upload");
        let receipt = UploadedReceipt(Attachment::from_uploaded_file(&file));
        let mail = Mail::to("to@example.test").unwrap();
        let result = if queued {
            mail.queue(
                &receipt,
                DispatchOptions {
                    connection: Some("redis".into()),
                    queue: Some("attachment-sources".into()),
                    ..Default::default()
                },
                None,
            )
            .await
            .map(|_| ())
        } else {
            mail.send_now(&receipt).await.map(|_| ())
        };
        result?;
        Response::json(http::StatusCode::OK, json!({"accepted":true}))
    })
}

fn attachment_mail_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let file = Config::string("fixture.attachment_file").unwrap();
        Mail::to("to@example.test")
            .unwrap()
            .send_now(&AttachmentReceipt {
                path: file.into(),
                subject: "Source attachments HTTP",
            })
            .await?;
        Response::json(http::StatusCode::OK, json!({"accepted":true}))
    })
}

struct MarkdownReceipt {
    plain_view: bool,
    options_fixture: bool,
    theme: Option<String>,
    inline: bool,
}

fn inline_logo() -> InlineAttachment {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    InlineAttachment::new("logo@images.example.test", Attachment {
        name: "logo.png".into(),
        mime: "image/png".into(),
        bytes: STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aWioAAAAASUVORK5CYII=").unwrap(),
    })
}

impl Mailable for MarkdownReceipt {
    fn attachments(&self) -> MailResult<Vec<Attachment>> {
        if self.inline {
            Receipt.attachments()
        } else {
            Ok(Vec::new())
        }
    }

    fn inline_attachments(&self) -> MailResult<Vec<InlineAttachment>> {
        Ok(if self.inline {
            vec![inline_logo()]
        } else {
            vec![]
        })
    }

    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            subject: if self.options_fixture {
                "Markdown options fixture"
            } else {
                "Markdown receipt fixture"
            }
            .into(),
            ..Default::default()
        })
    }

    fn content(&self) -> MailResult<Content> {
        Ok(Content {
            markdown: Some("markdown-receipt".into()),
            theme: self.theme.clone(),
            text_view: self.plain_view.then(|| "plain-receipt".into()),
            with: [
                ("name".into(), json!("<Sam>")),
                (
                    "markdown_text".into(),
                    json!("[Literal](https://example.test/local) *marks*"),
                ),
                ("blocked_url".into(), json!("javascript:alert(1)")),
                (
                    "portal".into(),
                    json!("https://example.test/review?step=1&code=2"),
                ),
                ("logo".into(), json!("cid:logo@images.example.test")),
            ]
            .into_iter()
            .map(|(key, value)| (key, value.into()))
            .collect(),
            ..Default::default()
        })
    }
}

struct NamedReceipt<'a>(&'a str, bool);
impl Mailable for NamedReceipt<'_> {
    fn mailer(&self) -> Option<&str> {
        Some(self.0)
    }
    fn envelope(&self) -> MailResult<Envelope> {
        let mut envelope = Receipt.envelope()?;
        if self.1 {
            if self.0 == "postmark" {
                envelope.using.extend([
                    MessageCustomization::new("fixture.marker", json!({"value":"api-456"})),
                    MessageCustomization::new("fixture.append", Json::Null),
                ]);
            } else {
                envelope.tags.push("shipment".into());
            }
        }
        Ok(envelope)
    }
    fn content(&self) -> MailResult<Content> {
        let mut content = Receipt.content()?;
        if self.1 {
            content.view = None;
            content.html = Some(format!(
                "<img src=\"{}\" alt=\"Receipt logo\">",
                inline_logo().cid()
            ));
        }
        Ok(content)
    }
    fn headers(&self) -> MailResult<Headers> {
        Receipt.headers()
    }
    fn attachments(&self) -> MailResult<Vec<Attachment>> {
        Receipt.attachments()
    }
    fn inline_attachments(&self) -> MailResult<Vec<InlineAttachment>> {
        Ok(self.1.then(inline_logo).into_iter().collect())
    }
}

struct User {
    address: &'static str,
    route: DatabaseRoute,
}
impl Notifiable for User {
    fn route_notification_for(
        &self,
        channel: &str,
        _: &dyn Notice,
    ) -> NotificationResult<Option<NotificationRoute>> {
        Ok(match channel {
            "mail" => Some(NotificationRoute::Mail(vec![self.address.into()])),
            "database" => Some(NotificationRoute::Database(self.route.clone())),
            _ => None,
        })
    }
    fn preferred_locale(&self) -> Option<&str> {
        Some("fr")
    }
}

struct Payment {
    queued: bool,
}
impl Notice for Payment {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["mail".into(), "database".into()])
    }

    fn to_mail(&self, _: &dyn Notifiable) -> NotificationResult<Option<MailDelivery>> {
        Ok(Some(MailDelivery::Message(Box::new(
            MailMessage::new()
                .subject(format!(
                    "Payment confirmation ({})",
                    Lang::get_locale().unwrap()
                ))
                .line("Payment received")
                .action("View payment", "https://example.test/payments/1")
                .line("Thank you for your payment"),
        ))))
    }

    fn to_array(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage::new(json!({"paid":true}))))
    }

    fn queue_options(&self, _: &dyn Notifiable, channel: &str) -> Option<DispatchOptions> {
        self.queued.then(|| DispatchOptions {
            queue: Some(channel.into()),
            after_commit: Some(true),
            ..Default::default()
        })
    }

    fn should_send(&self, _: &dyn Notifiable, channel: &str) -> bool {
        channel != "blocked"
    }

    fn fake_data(&self) -> Json {
        json!({"paid":true})
    }

    fn kind(&self) -> &str {
        "payment.received"
    }
}

struct RoutedNotice;

struct DelayedPayment(openrust::queue::Delay);

impl Notice for DelayedPayment {
    fn via(&self, recipient: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Payment { queued: true }.via(recipient)
    }

    fn to_mail(&self, recipient: &dyn Notifiable) -> NotificationResult<Option<MailDelivery>> {
        Payment { queued: true }.to_mail(recipient)
    }

    fn to_array(&self, recipient: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Payment { queued: true }.to_array(recipient)
    }

    fn queue_options(&self, recipient: &dyn Notifiable, channel: &str) -> Option<DispatchOptions> {
        Payment { queued: true }
            .queue_options(recipient, channel)
            .map(|options| options.delay(self.0))
    }

    fn kind(&self) -> &str {
        "payment.received"
    }
}

impl Notice for RoutedNotice {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["mail".into(), "database".into(), "broadcast".into()])
    }

    fn to_mail(&self, recipient: &dyn Notifiable) -> NotificationResult<Option<MailDelivery>> {
        Payment { queued: false }.to_mail(recipient)
    }

    fn to_broadcast(&self, _: &dyn Notifiable) -> NotificationResult<Option<BroadcastMessage>> {
        let mut message =
            BroadcastMessage::new([("payment".into(), json!(42))].into_iter().collect());
        message.connection = Some("database".into());
        message.queue = Some("broadcast-notifications".into());
        Ok(Some(message))
    }

    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec![BroadcastChannel::Private(PrivateChannel {
            name: "notice-fallback".into(),
        })]
    }

    fn broadcast_as(&self) -> Option<&str> {
        Some("payment.notification")
    }

    fn broadcast_type(&self) -> &str {
        "payment.accepted"
    }
}

fn notify_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let target = Notification::route(
            "mail",
            NotificationRoute::Mail(vec!["ondemand@example.test".into()]),
        )
        .unwrap()
        .route(
            "broadcast",
            NotificationRoute::Broadcast(vec![BroadcastChannel::Private(PrivateChannel {
                name: "payment.42".into(),
            })]),
        )
        .unwrap();
        target.notify_now(&RoutedNotice, None).await?;
        Response::json(http::StatusCode::OK, json!({"accepted":true}))
    })
}

struct GuardedNotice {
    flag: PathBuf,
    id: &'static str,
}

impl Notice for GuardedNotice {
    fn id(&self) -> Option<&str> {
        Some(self.id)
    }

    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }

    fn to_array(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage::new(json!({"paid":true}))))
    }

    fn queue_options(&self, _: &dyn Notifiable, _: &str) -> Option<DispatchOptions> {
        Some(DispatchOptions {
            queue: Some("guarded".into()),
            ..Default::default()
        })
    }

    fn should_send(&self, _: &dyn Notifiable, _: &str) -> bool {
        self.flag.is_file()
    }

    fn queue_middleware(&self, _: &dyn Notifiable, _: &str) -> Option<&str> {
        (self.id == SKIP_NOTICE).then_some("skip")
    }

    fn queue_job_options(&self, _: &dyn Notifiable, _: &str) -> JobOptions {
        JobOptions {
            max_tries: Some(2),
            ..Default::default()
        }
    }

    fn queue_guard(
        &self,
        _: &dyn Notifiable,
        _: &str,
    ) -> NotificationResult<Option<NotificationQueueGuard>> {
        Ok(Some(NotificationQueueGuard {
            name: "fixture.delivery-flag".into(),
            data: json!(self.flag),
        }))
    }
}

const ALLOW_NOTICE: &str = "e6ed5cc9-ce3a-45cc-9010-c2f77a23f289";
const DENY_NOTICE: &str = "16ee6ea2-59b9-424f-9cab-2ea7bab6026a";
const SKIP_NOTICE: &str = "a308ce32-a693-4367-ab13-bd99cc4179b0";

fn guarded_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let root = PathBuf::from(Config::string("fixture.guard_path").unwrap());
        for (file, id) in [
            ("allow", ALLOW_NOTICE),
            ("deny", DENY_NOTICE),
            ("allow", SKIP_NOTICE),
        ] {
            user()
                .notify(&GuardedNotice {
                    flag: root.join(file),
                    id,
                })
                .await?;
        }
        Response::json(http::StatusCode::ACCEPTED, json!({"queued":true}))
    })
}

fn guard_file(data: &Json) -> NotificationFuture<'_, NotificationResult<bool>> {
    Box::pin(async move {
        let flag = data.as_str().expect("serialized flag path");
        assert_eq!(Lang::get_locale().unwrap(), "fr");
        tokio::fs::try_exists(flag)
            .await
            .map_err(|source| NotificationError::Delivery {
                source: Box::new(source),
            })
    })
}

struct FixtureGuardProvider;

impl ServiceProvider for FixtureGuardProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .make::<ChannelManager>()?
                .extend_queue_guard("fixture.delivery-flag", guard_file);
            let queue = app.container().make::<QueueManager>()?;
            SendQueuedNotifications::register_middleware(
                &queue,
                "skip",
                vec![Arc::new(Skip::when(true))],
            )?;
            Ok(())
        })
    }
}

struct FixtureMailTransport(PathBuf);

struct FixtureMimeTransport(PathBuf);

impl Transport for FixtureMimeTransport {
    fn send<'a>(&'a self, email: &'a Email) -> MailFuture<'a, MailResult<SentMessage>> {
        Box::pin(async move {
            let attachments: Vec<_> = email
                .attachments()
                .iter()
                .map(|part| (part.file_name(), part.content_id(), part.url().is_some()))
                .collect();
            let mime = String::from_utf8(email.to_mime().await.unwrap()).unwrap();
            std::fs::write(
                &self.0,
                json!({"attachments":attachments,"mime":mime}).to_string(),
            )
            .unwrap();
            Ok(SentMessage::new("fixture-mime"))
        })
    }
}

fn record_mail(path: &Path, stage: &str, message: &Email) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{stage} {}", message.recipients()[0]).unwrap();
}

impl Transport for FixtureMailTransport {
    fn send<'a>(&'a self, message: &'a Email) -> MailFuture<'a, MailResult<SentMessage>> {
        Box::pin(async move {
            record_mail(&self.0, "transport", message);
            Ok(SentMessage::new("recorded"))
        })
    }
}

struct MailLifecycleProbe(PathBuf);

impl Listener for MailLifecycleProbe {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(sending) = event.downcast_ref::<MessageSending>() {
                assert_eq!(sending.mailer, "fixture");
                record_mail(&self.0, "sending", &sending.message);
                let blocked = sending.message.recipients()[0] == "blocked@example.test";
                return Ok(blocked.then_some(ListenerResponse::Value(Box::new(false))));
            }
            let received = event.downcast_ref::<MessageSent>().unwrap();
            assert_eq!(received.mailer, "fixture");
            record_mail(&self.0, "sent", &received.sent.message);
            Ok(None)
        })
    }
}

struct FixtureMailProvider;

struct LocaleTransport(PathBuf);
impl Transport for LocaleTransport {
    fn send<'a>(&'a self, message: &'a Email) -> MailFuture<'a, MailResult<SentMessage>> {
        Box::pin(async move {
            let record = json!({
                "locale": Lang::get_locale().unwrap(),
                "app_locale": openrust::support::facades::App::current_locale().unwrap(),
                "html": message.get_html_body(),
                "subject": message.envelope().subject,
            });
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.0)
                .unwrap();
            writeln!(file, "{record}").unwrap();
            Ok(SentMessage::default())
        })
    }
}

impl ServiceProvider for FixtureMailProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            let configuration = container.make::<dyn Repository>()?;
            if let Some(port) = configuration.get("fixture.attachment_port") {
                let port = u16::try_from(port.as_u64().unwrap()).unwrap();
                // 附件校验使用 HTTPS 地址，只有夹具的本地端口转到回环 HTTP 服务。
                container
                    .make::<openrust::http::client::Factory>()?
                    .global_request_middleware(move |request| {
                        let url = request.url_mut();
                        if url.host_str() == Some("127.0.0.1")
                            && url.port() == Some(port)
                            && url.path().starts_with("/reports/")
                        {
                            url.set_scheme("http").unwrap();
                        }
                        Ok(())
                    });
            }
            if configuration.has("fixture.locale_records") {
                container
                    .make::<openrust::mail::MailManager>()?
                    .extend("locale", |config| {
                        Ok(Arc::new(LocaleTransport(PathBuf::from(
                            config["path"].as_str().unwrap(),
                        ))))
                    });
            }
            if configuration.has("mail.mailers.mime.path") {
                container
                    .make::<openrust::mail::MailManager>()?
                    .extend("fixture-mime", |config| {
                        Ok(Arc::new(FixtureMimeTransport(PathBuf::from(
                            config["path"].as_str().unwrap(),
                        ))))
                    });
            }
            if let Some(path) = configuration.get("fixture.mail_customizer_marker") {
                use openrust::mail::{MailError, MailManager};
                let fail = |message: &'static str| MailError::Composition {
                    source: message.into(),
                };
                let marker = PathBuf::from(path.as_str().unwrap());
                let manager = container.make::<MailManager>()?;
                manager.register_message_customizer("fixture.marker", move |draft, data| {
                    if !marker.is_file() {
                        return Err(fail("Mail customizer marker is missing."));
                    }
                    let value = data["value"]
                        .as_str()
                        .ok_or_else(|| fail("Marker value is required."))?;
                    draft
                        .headers
                        .text
                        .insert("X-Custom-Marker".into(), value.into());
                    Ok(())
                })?;
                manager.register_message_customizer("fixture.append", move |draft, _| {
                    if !draft.headers.text.contains_key("X-Custom-Marker") {
                        return Err(fail("Mail customizers ran out of order."));
                    }
                    let text = draft
                        .text
                        .as_mut()
                        .ok_or_else(|| fail("Rendered text is required."))?;
                    text.push_str(" - customized body");
                    draft.attachment_sources.push(
                        Attachment::from_data(b"customizer bytes".as_slice(), "customized.txt")
                            .with_mime("text/plain"),
                    );
                    Ok(())
                })?;
            }
            let Some(log) = configuration.get("fixture.mail_events_path") else {
                return Ok(());
            };
            let path = PathBuf::from(log.as_str().unwrap());
            let dispatcher = container.make::<openrust::events::Dispatcher>()?;
            let listener = Arc::new(MailLifecycleProbe(path));
            dispatcher.listen("MessageSending", listener.clone(), Delivery::Sync)?;
            dispatcher.listen("MessageSent", listener, Delivery::Sync)?;
            container
                .make::<openrust::mail::MailManager>()?
                .extend("fixture", |config| {
                    Ok(Arc::new(FixtureMailTransport(PathBuf::from(
                        config["path"].as_str().unwrap(),
                    ))))
                });
            Ok(())
        })
    }
}

fn mail_events_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let send = |recipient: &'static str| async move {
            Mail::to(recipient)
                .unwrap()
                .send(&NamedReceipt("fixture", false))
                .await
        };
        let delivered = send("http@example.test").await?.is_some();
        let blocked = send("blocked@example.test").await?.is_none();
        let forced = Mail::to("blocked@example.test")
            .unwrap()
            .send_now(&NamedReceipt("fixture", false))
            .await;
        let forced_blocked = forced.unwrap().is_none();
        Response::json(
            http::StatusCode::OK,
            json!({"delivered":delivered,"blocked":blocked,"forced_blocked":forced_blocked}),
        )
    })
}

struct AssertionMail(Content);

impl Mailable for AssertionMail {
    fn envelope(&self) -> MailResult<Envelope> {
        use openrust::mail::mailables::Address;
        Ok(Envelope {
            subject: "Receipt for Sam".into(),
            from: Some(Address {
                address: "sales@example.test".into(),
                name: Some("Sales".into()),
            }),
            to: vec!["sam@example.test".into()],
            cc: vec!["copy@example.test".into()],
            bcc: vec!["audit@example.test".into()],
            reply_to: vec!["support@example.test".into()],
            using: vec![MessageCustomization::new(
                "unregistered.fixture",
                Json::Null,
            )],
            ..Default::default()
        })
    }

    fn content(&self) -> MailResult<Content> {
        let mut content = self.0.clone();
        content
            .with
            .insert("locale".into(), json!(Lang::get_locale().unwrap()).into());
        Ok(content)
    }

    fn locale(&self) -> Option<&str> {
        Some("fr")
    }

    fn attachment_sources(&self) -> MailResult<Vec<AttachmentSource>> {
        panic!("message assertions must not read attachment sources")
    }
}

fn mail_assertions_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use futures_util::FutureExt as _;
        use std::panic::AssertUnwindSafe;

        struct BuiltMail;
        impl Mailable for BuiltMail {
            fn build(&self) -> openrust::Result<openrust::mail::Message> {
                Ok(openrust::mail::Message::new()
                    .subject("Built")
                    .text("Built body"))
            }
        }
        BuiltMail
            .assert_has_subject("Built")
            .assert_see_in_text("Built body")
            .await;
        assert!(BuiltMail.render().await.unwrap().contains("Built body"));
        let mail = AssertionMail(Content {
            view: Some("assertion-html".into()),
            text_view: Some("assertion-text".into()),
            with: [("name".into(), json!("A & <Sam>").into())]
                .into_iter()
                .collect(),
            ..Default::default()
        });
        mail.assert_from("sales@example.test", Some("Sales"))
            .assert_to("sam@example.test", None)
            .assert_has_to("sam@example.test", None)
            .assert_has_cc("copy@example.test", None)
            .assert_has_bcc("audit@example.test", None)
            .assert_has_reply_to("support@example.test", None)
            .assert_has_subject("Receipt for Sam")
            .assert_see_in_html("A & <Sam>", true)
            .await
            .assert_see_in_html("<span>", false)
            .await
            .assert_dont_see_in_html("private-note", false)
            .await
            .assert_see_in_order_in_html(&["fr", "A & <Sam>", "café", "final"], true)
            .await
            .assert_see_in_text("Plain fr")
            .await
            .assert_dont_see_in_text("<span>")
            .await
            .assert_see_in_order_in_text(&["Plain", "fr", "receipt"])
            .await;
        assert!(
            !mail
                .has_from("sales@example.test", Some("Support"))
                .unwrap()
        );
        assert!(!mail.has_to("other@example.test", None).unwrap());
        assert!(!mail.has_subject("Different subject").unwrap());
        for assertion in [
            mail.assert_see_in_html("A & <Sam>", false),
            mail.assert_dont_see_in_text("Plain fr"),
            mail.assert_see_in_order_in_html(&["final", "fr"], false),
            mail.assert_see_in_order_in_text(&["receipt", "receipt"]),
        ] {
            assert!(AssertUnwindSafe(assertion).catch_unwind().await.is_err());
        }
        AssertionMail(Content {
            text: Some("Only text".into()),
            ..Default::default()
        })
        .assert_see_in_html("Only text", false)
        .await;
        AssertionMail(Content {
            markdown: Some("assertion-markdown".into()),
            ..Default::default()
        })
        .assert_see_in_text("Markdown proof")
        .await;
        assert_eq!(Lang::get_locale().unwrap(), "en");
        assert!(Mail::mailer(None).unwrap().sent().unwrap().is_empty());
        Response::json(http::StatusCode::OK, json!({"asserted":true}))
    })
}

struct DeliveryNotice(Option<&'static str>);

impl Notice for DeliveryNotice {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["mail".into()])
    }

    fn to_mail(&self, _: &dyn Notifiable) -> NotificationResult<Option<MailDelivery>> {
        let message = MailMessage::new()
            .mailer("smtp")
            .subject(format!(
                "Notification envelope {}",
                self.0.unwrap_or("http")
            ))
            .priority(match self.0 {
                None => -1,
                Some("redis") => 8,
                _ => 3,
            })
            .from(Address {
                address: "finance@example.test".into(),
                name: Some("Finance Team".into()),
            })
            .reply_to("support@example.test")
            .cc("team@example.test")
            .bcc("audit@example.test")
            .line("Notice body")
            .attach_many([
                Attachment::from_path(Config::string("fixture.notice_path").unwrap())
                    .r#as("notice.txt")
                    .with_mime("text/plain"),
            ])
            .attach_data(b"memory bytes".as_slice(), "memory.txt", Some("text/plain"))
            .attach_from_storage("report.txt", Some("default-report.txt"), Some("text/plain"))
            .attach_from_storage_disk(
                "archive",
                "report.txt",
                Some("archive-report.txt"),
                Some("text/plain"),
            )
            .tag("payment")
            .metadata("case", "notification")
            .with_message(MessageCustomization::new(
                "fixture.marker",
                json!({"value":"notification-marked"}),
            ))
            .with_message(MessageCustomization::new("fixture.append", Json::Null));
        message
            .assert_has_bcc("audit@example.test", None)
            .assert_has_attached_data(b"memory bytes", "memory.txt", Some("text/plain"));
        Ok(Some(MailDelivery::Message(Box::new(message))))
    }

    fn queue_options(&self, _: &dyn Notifiable, _: &str) -> Option<DispatchOptions> {
        self.0.map(|connection| DispatchOptions {
            connection: Some(connection.into()),
            queue: Some("notification-envelope".into()),
            ..Default::default()
        })
    }
}

fn notification_envelope_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Notification::route(
            "mail",
            NotificationRoute::Mail(vec![Address {
                address: "reader@example.test".into(),
                name: Some("Notice Reader".into()),
            }]),
        )
        .unwrap()
        .notify_now(&DeliveryNotice(None), None)
        .await?;
        Response::json(http::StatusCode::OK, json!({"sent":true}))
    })
}

struct SlackNotice {
    mode: String,
    connection: Option<&'static str>,
}

impl Notice for SlackNotice {
    fn queue_job_options(&self, _: &dyn Notifiable, _: &str) -> JobOptions {
        if self.mode == "single-try" {
            JobOptions::default().tries(1)
        } else {
            JobOptions::default()
        }
    }

    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["slack".into()])
    }

    fn to_slack(&self, _: &dyn Notifiable) -> NotificationResult<Option<SlackMessage>> {
        if self.mode == "legacy-bot" {
            return Ok(None);
        }
        if self.mode == "invalid" {
            return SlackMessage::new().using_block_kit_template("[]").map(Some);
        }
        if self.mode == "invalid-image" {
            return Ok(Some(
                SlackMessage::new().image_block_with("https://example.test/chart.png", |_| {}),
            ));
        }
        if self.mode == "invalid-menu" {
            return SlackMessage::new()
                .try_actions_block(|block| {
                    block
                        .static_select("Choose an option")
                        .initial_option("missing")?;
                    Ok(())
                })
                .map(Some);
        }
        let mut message = SlackMessage::new().text(&self.mode);
        if self.mode == "blocks" {
            message = message
                .to("ignored-message-channel")
                .header_block_with("Invoice Paid", |header| {
                    header.id("invoice-heading").text().emoji();
                })
                .context_block(|block| {
                    block.text("Customer 42");
                    block.image_with("https://example.test/avatar.png", |image| {
                        image.alt("Customer avatar");
                    });
                })
                .section_block(|block| {
                    block.text("Payment received");
                    block.field("*Amount:* 42").markdown();
                })
                .divider_block_with(|divider| {
                    divider.id("invoice-divider");
                })
                .actions_block(|block| {
                    block.button("Acknowledge Invoice").primary().confirm(
                        "Confirm payment?",
                        |dialog| {
                            dialog.confirm("Continue").deny("Cancel");
                        },
                    );
                })
                .using_block_kit_template(r#"{"blocks":[{"type":"divider"}]}"#)?
                .with_metadata(invoice_slack_metadata())
                .thread_timestamp("1710000000.001")
                .broadcast_reply(false)
                .unfurl_links(false);
            let preview = message.to_block_kit_builder_url()?;
            let (_, fragment) = preview.split_once('#').unwrap();
            let json: Json = serde_json::from_str(
                &percent_encoding::percent_decode_str(fragment)
                    .decode_utf8()
                    .unwrap(),
            )
            .unwrap();
            assert!(json.get("channel").is_none() && json.get("text").is_none());
            assert_eq!(json["blocks"].as_array().unwrap().len(), 6);
            assert_eq!(
                json["metadata"],
                Json::Object(invoice_slack_metadata().to_array())
            );
            assert_eq!(json["thread_ts"], "1710000000.001");
            assert_eq!(json["reply_broadcast"], false);
        } else if self.mode == "message" {
            message = message.to("message-channel");
        } else if self.mode.starts_with("webhook-") {
            message = message
                .header_block("Webhook notice")
                .metadata("webhook_notice", Default::default())
                .thread_timestamp("1710000000.000007");
        }
        if self.mode == "database" {
            message = message
                .with_metadata(invoice_slack_metadata())
                .thread_timestamp("1710000000.000007")
                .broadcast_reply(true);
        } else if self.mode == "redis" {
            message = message
                .with_metadata(invoice_slack_metadata())
                .thread_timestamp("1710000000.000008")
                .broadcast_reply(true)
                .clear_thread_timestamp()
                .broadcast_reply(None);
        }
        if matches!(self.mode.as_str(), "blocks" | "database" | "redis") {
            message = message
                .image_block_with("https://example.test/chart.png", |image| {
                    image.id("invoice-chart").alt("Invoice chart");
                    image.title("February invoices").emoji();
                })
                .try_actions_block(|block| {
                    block
                        .static_select("Choose a status")
                        .id("invoice-status")
                        .add_option("Old", "Needs Review")
                        .add_option("Paid", "Paid")
                        .add_option("Review", "Needs Review")
                        .initial_option("Needs Review")?
                        .focus(false);
                    Ok(())
                })?
                .section_block(|block| {
                    block.text("Assign invoice");
                    block.users_select("Select a teammate").initial_user("U123");
                });
        }
        Ok(Some(message))
    }

    fn to_legacy_slack(
        &self,
        _: &dyn Notifiable,
    ) -> NotificationResult<Option<openrust::notifications::messages::SlackMessage>> {
        if self.mode != "legacy-bot" && !self.mode.starts_with("webhook-legacy") {
            return Ok(None);
        }
        use openrust::notifications::messages::SlackMessage as LegacyMessage;

        Ok(Some(
            LegacyMessage::new()
                .error()
                .content(&self.mode)
                .from("Billing", Some(":moneybag:"))
                .from("Accounting", None)
                .link_names()
                .unfurl_links(false)
                .unfurl_media(true)
                .attachment(|attachment| {
                    attachment
                        .title("Invoice", Some("https://example.test/invoices/42"))
                        .pretext("Payment status")
                        .content("*Pending*")
                        .fallback("Invoice pending")
                        .field("Status", "old")
                        .field_with(|field| {
                            field.title("Details").content("Payment pending").long();
                        })
                        .field("Status", "pending")
                        .markdown(&["text"])
                        .image("https://example.test/invoice.png")
                        .thumb("https://example.test/thumb.png")
                        .author("Billing", Some("https://example.test"), None)
                        .footer("Billing service")
                        .footer_icon("https://example.test/footer.png")
                        .action("Review", "https://example.test/invoices/42", None)
                        .timestamp(jiff::Timestamp::new(1_710_000_000, 0).unwrap())
                        .callback_id("invoice_status");
                })
                .attachment(|attachment| {
                    attachment.color("#123456");
                }),
        ))
    }

    fn queue_options(&self, _: &dyn Notifiable, _: &str) -> Option<DispatchOptions> {
        self.connection.map(|connection| DispatchOptions {
            connection: Some(connection.into()),
            queue: Some("slack-test".into()),
            ..Default::default()
        })
    }
}

fn invoice_slack_metadata() -> EventMetadata {
    EventMetadata::make(
        "invoice_created",
        [(
            "invoice".into(),
            json!({"id": 42, "paid": false, "tags": ["new"]}),
        )]
        .into_iter()
        .collect(),
    )
}

fn slack_from_http(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let mode = request.route("mode").unwrap().to_owned();
    Box::pin(async move {
        let notice = SlackNotice {
            mode,
            connection: None,
        };
        let result = if notice.mode.starts_with("webhook-") {
            let base = Config::get("fixture.slack_webhook").unwrap().unwrap();
            let base = base.as_str().unwrap();
            let webhook = if notice.mode == "webhook-invalid" {
                format!("{base}/route-secret?invalid=1")
            } else {
                format!("{base}/route-secret")
            };
            Notification::route("slack", NotificationRoute::Slack(webhook.into()))
                .unwrap()
                .notify_now(&notice, None)
                .await
        } else if notice.mode == "blocks" {
            Notification::route("slack", NotificationRoute::Slack("override-channel".into()))
                .unwrap()
                .notify_now(&notice, None)
                .await
        } else {
            Notification::send_now(
                &[&openrust::notifications::AnonymousNotifiable::default()],
                &notice,
                None,
            )
            .await
        };
        result?;
        Response::json(http::StatusCode::OK, json!({"processed":true}))
    })
}

fn notification_preview_from_http(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    let kind = request.route("kind").map(str::to_owned);
    Box::pin(async move {
        let data = || {
            [("customer".into(), json!("Acme").into())]
                .into_iter()
                .collect()
        };
        let message = MailMessage::new()
            .mailer("missing-mailer")
            .attach(Attachment::from_path("missing-attachment"))
            .with_message(MessageCustomization::new("missing-customizer", Json::Null));
        let message = match kind.as_deref() {
            Some("html") => {
                let mail = message
                    .markdown("missing", Default::default())
                    .view("notice-html", data())
                    .text(
                        "notice-text",
                        [("customer".into(), json!("Beta").into())]
                            .into_iter()
                            .collect(),
                    )
                    .template("missing");
                mail.assert_see_in_text("Text Beta").await;
                mail
            }
            Some("text") => {
                let mail = message
                    .markdown("missing", Default::default())
                    .text("notice-text", data());
                assert_eq!(mail.render().await.unwrap(), "Text Acme");
                mail
            }
            Some("markdown") => {
                let mail = message
                    .view("missing", Default::default())
                    .text("missing", Default::default())
                    .markdown("notice-markdown", data())
                    .theme("notice-accent");
                mail.assert_see_in_text("Markdown Acme").await;
                mail
            }
            Some("template") => message.template("notice-template"),
            _ => message.view("missing", data()),
        };
        let response = message.to_response().await?;
        assert!(Mail::mailer(None).unwrap().sent().unwrap().is_empty());
        Ok(response)
    })
}

struct InvoicePaid<T>(std::marker::PhantomData<T>);

impl<T: Send + Sync> Notice for InvoicePaid<T> {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["mail".into()])
    }

    fn to_mail(&self, _: &dyn Notifiable) -> NotificationResult<Option<MailDelivery>> {
        Ok(Some(MailDelivery::Message(Box::new(
            MailMessage::new().line("Invoice received"),
        ))))
    }
}

fn notification_format_from_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let mail = MailMessage::new()
            .error()
            .greeting("Hello <Sam>")
            .line(" First line \r\n continued ")
            .line_if(false, "hidden")
            .lines_if(true, ["Second line", "Third line"])
            .action(
                "View invoice",
                "https://example.test/invoice?src=mail&ref=1",
            )
            .lines(["After action", "Final line"])
            .salutation("Sincerely, Finance");
        let html = Mail::render(&mail).await.unwrap();
        mail.assert_see_in_order_in_text(&[
            "Hello <Sam>",
            "First line continued",
            "Second line",
            "Third line",
            "View invoice",
            "After action",
            "Final line",
            "Sincerely, Finance",
            "https://example.test/invoice?src=mail&ref=1",
        ])
        .await;
        Notification::route(
            "mail",
            NotificationRoute::Mail(vec!["reader@example.test".into()]),
        )
        .unwrap()
        .notify_now(&InvoicePaid(std::marker::PhantomData::<Envelope>), None)
        .await
        .unwrap();
        let sent = Mail::mailer(None).unwrap().sent().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].message.envelope().subject, "Invoice Paid");
        let error_html = Lang::with_locale("fr", Mail::render(&MailMessage::new().error()))
            .await
            .unwrap()
            .unwrap();
        let success_html = Mail::render(
            &MailMessage::new()
                .success()
                .action("Details", "https://example.test/details"),
        )
        .await
        .unwrap();
        Response::json(
            http::StatusCode::OK,
            json!({ "html": html, "localized": error_html, "success": success_html }),
        )
    })
}

type EventRecord = (String, String, String);

struct ListenerProbe {
    records: Arc<Mutex<Vec<EventRecord>>>,
    deny: bool,
}
impl Listener for ListenerProbe {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let delivery = event.downcast_ref::<NotificationEvent>().unwrap();
            self.records.lock().unwrap().push((
                event.name().into(),
                delivery.channel.clone(),
                delivery.id.clone(),
            ));
            Ok(
                (self.deny && event.name() == "NotificationSending" && delivery.channel == "mail")
                    .then_some(ListenerResponse::Stop),
            )
        })
    }
}

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn fixture(redis: Option<u16>, mysql: Option<&str>, smtp: Option<u16>) -> Root {
    let id = format!("{:016x}", fastrand::u64(..));
    let root = Root(std::env::temp_dir().join(format!("mail-render-{id}")));
    std::fs::create_dir_all(root.0.join("resources/views")).unwrap();
    std::fs::File::create(root.0.join("fixture.sqlite")).unwrap();
    std::fs::write(
        root.0.join("resources/views/receipt.blade.html"),
        "<p>Receipt for {{ $name }}</p>",
    )
    .unwrap();
    let db = mysql.map_or_else(
        || json!({"driver":"sqlite","database":"fixture.sqlite"}),
        |url| json!({"url":url,"prefix":format!("mail_{id}_")}),
    );
    let config = json!({
        "app":{"locale":"en","key":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
        "mail":{"default":if smtp.is_some() {"smtp"} else {"array"},
            "from":{"address":"sender@example.test","name":"Fixture Sender"},
            "mailers":{"array":{"transport":"array"},
                "log":{"transport":"log"},
                "smtp":{"transport":"smtp","url":format!("smtp://127.0.0.1:{}",smtp.unwrap_or(1)), "timeout":2},
                "invalid":{"transport":"smtp","host":"127.0.0.1","url":"not a url secret-marker"}}},
        "database":{"default":"delivery","connections":{"delivery":db},
            "redis":{"options":{"prefix":format!("openrust-mail:{id}:")},"default":{"port":redis.unwrap_or(6379)}}},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "queue":{"default":if redis.is_some() {"redis"} else {"database"},
            "connections":{"redis":{"driver":"redis","retry_after":30}, "database":{"driver":"database","retry_after":30}},
            "failed":{"driver":"database-uuids","database":"delivery","table":"failed_jobs"}}
    });
    std::fs::write(root.0.join("config.json"), config.to_string()).unwrap();
    root
}

struct SendFixture(CommandDefinition);

impl Command for SendFixture {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let name = input.matches().get_one::<String>("mailer").unwrap();
            let named = NamedReceipt(name, input.matches().get_flag("inline-image"));
            let markdown = MarkdownReceipt {
                plain_view: input.matches().get_flag("plain-view"),
                options_fixture: input.matches().get_flag("markdown-options"),
                theme: None,
                inline: false,
            };
            let mailable: &dyn Mailable = if input.matches().get_flag("markdown") {
                &markdown
            } else {
                &named
            };
            let sent = Mail::to("to@example.test")
                .unwrap()
                .bcc("blind@example.test")
                .send_now(mailable)
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            let mime = String::from_utf8(sent.expect("邮件未被取消").message.formatted()).unwrap();
            output.comment(
                mime.lines()
                    .find(|line| line.starts_with("X-Message-ID:"))
                    .unwrap_or("accepted"),
            );
            Ok(0)
        })
    }
}

struct AssertFakes(CommandDefinition);

impl Command for AssertFakes {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let cached_mailer = Mail::mailer(None).unwrap();
            let mail = Mail::fake().unwrap();
            let notifications = Notification::fake().unwrap();
            let kind = Receipt.kind();
            mail.assert_nothing_outgoing();
            notifications.assert_nothing_sent();

            let named = Mail::mailer(Some("unconfigured-provider")).unwrap();
            let queued = Mail::to("queue@example.test")
                .unwrap()
                .locale("fr")
                .queue(
                    &Receipt,
                    DispatchOptions {
                        queue: Some("mail".into()),
                        ..Default::default()
                    },
                    None,
                )
                .await
                .unwrap();
            assert!(queued.is_none());
            Mail::to("sent@example.test")
                .unwrap()
                .send_now(&Receipt)
                .await
                .unwrap();
            named.send_now(&AddressedReceipt).await.unwrap();
            cached_mailer.send_now(&AddressedReceipt).await.unwrap();
            mail.assert_sent_once(kind)
                .assert_queued_once(kind)
                .assert_outgoing_count(4)
                .assert_not_outgoing("unused")
                .assert_sent_matching(kind, |entry| {
                    entry.envelope.to[0].address == "sent@example.test"
                })
                .assert_queued_matching(kind, |entry| {
                    entry.locale.as_deref() == Some("fr")
                        && entry.queue.as_ref().unwrap().queue.as_deref() == Some("mail")
                });
            assert!(cached_mailer.sent().unwrap().is_empty());

            let queued_notice = Payment { queued: true };
            let model = user();
            let target = NotificationTarget::from(model.route.clone());
            model
                .notify_now(&queued_notice, Some(&["mail", "blocked"]))
                .await
                .unwrap();
            Notification::route(
                "mail",
                NotificationRoute::Mail(vec!["ondemand@example.test".into()]),
            )
            .unwrap()
            .notify(&queued_notice)
            .await
            .unwrap();
            notifications
                .assert_sent_to_once(&target, queued_notice.kind())
                .assert_sent_to_matching(&target, queued_notice.kind(), |entry| {
                    entry.channels == ["mail"]
                        && entry.locale.as_deref() == Some("fr")
                        && entry.data == json!({"paid":true})
                })
                .assert_sent_on_demand_once(queued_notice.kind())
                .assert_sent_on_demand_matching(queued_notice.kind(), |entry| {
                    entry.channels == ["mail"]
                        && matches!(entry.target, NotificationTarget::OnDemand(_))
                })
                .assert_sent_times(queued_notice.kind(), 2)
                .assert_count(2);
            mail.assert_outgoing_count(4);
            output.comment("mail and notification fakes verified");
            Ok(0)
        })
    }
}

struct AddressedReceipt;

impl Mailable for AddressedReceipt {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            to: vec!["cached@example.test".into()],
            ..Receipt.envelope()?
        })
    }

    fn content(&self) -> MailResult<Content> {
        Receipt.content()
    }
}

fn mail_routes() -> Result<(), ConsoleError> {
    Artisan::add(Box::new(AssertFakes(CommandDefinition::new(
        clap::Command::new("fixture:assert-fakes"),
    ))))?;
    Artisan::add(Box::new(SendFixture(CommandDefinition::new(
        clap::Command::new("fixture:send-mail")
            .arg(clap::Arg::new("mailer").required(true))
            .arg(
                clap::Arg::new("inline-image")
                    .long("inline-image")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                clap::Arg::new("markdown")
                    .long("markdown")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                clap::Arg::new("markdown-options")
                    .long("markdown-options")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                clap::Arg::new("plain-view")
                    .long("plain-view")
                    .action(clap::ArgAction::SetTrue),
            ),
    ))))
}

fn app_builder(root: &Path) -> ApplicationBuilder {
    Application::configure_at(root.into())
        .with_services(registrar::register_worker_driver)
        .with_config(|base, _| {
            let config: serde_json::Map<String, Json> =
                serde_json::from_slice(&std::fs::read(base.join("config.json")).unwrap()).unwrap();
            Ok(config.into_iter().collect())
        })
        .with_route_files(Routing::default().commands(mail_routes).web(|| {
            Route::get("/notify", notify_from_http)?;
            Route::get("/guarded-notify", guarded_from_http)?;
            Route::get("/attachment-mail", attachment_mail_from_http)?;
            Route::post("/attachment-upload", uploaded_mail_from_http)?;
            Route::get("/mail-assertions", mail_assertions_from_http)?;
            Route::get("/notification-format", notification_format_from_http)?;
            Route::get("/notification-envelope", notification_envelope_from_http)?;
            Route::get("/slack/{mode}", slack_from_http)?;
            Route::get(
                "/notification-preview/{kind}",
                notification_preview_from_http,
            )?;
            Route::get("/mail-events", mail_events_from_http)?;
            Ok(())
        }))
        .with_providers(vec![
            Box::new(FixtureGuardProvider),
            Box::new(FixtureMailProvider),
        ])
}

fn app(root: &Path) -> Application {
    app_builder(root).create()
}

#[tokio::test]
async fn mail_rejects_invalid_final_configuration_in_boot_and_artisan() {
    use openrust::{foundation::BootstrapError, testing::TestApp};

    for (value, diagnostic) in [
        (json!(false), "mail 必须为配置映射"),
        (Json::Null, "mail 必须为配置映射"),
        (json!({"default":"missing-mailer"}), "missing-mailer"),
        (json!({"queue_connection":"missing-queue"}), "missing-queue"),
    ] {
        let application = || {
            let value = value.clone();
            TestApp::create(|builder| {
                builder.booted_sync(move |app| {
                    app.config()?.set("mail", value)?;
                    Ok(())
                })
            })
            .unwrap()
        };
        let mut app = application();
        let error = app.boot().await.expect_err("最终邮件配置无效，应启动失败");
        assert!(
            matches!(&error, BootstrapError::Mail(message) if message.contains(diagnostic)),
            "{error:?}"
        );
        let worker = application()
            .artisan(["queue:work", "--once", "--sleep=0"])
            .await;
        worker.assert_exit_code(1);
        assert!(
            worker.stderr.contains("邮件配置无效") && worker.stderr.contains(diagnostic),
            "{worker:?}"
        );
    }
}

#[tokio::test]
async fn mail_uses_the_transport_registered_in_booted_on_the_first_http_request() {
    use openrust::{mail::MailManager, testing::TestApp};

    let mut app = TestApp::create(|builder| {
        builder
            .booting(|app| {
                app.config()?.set("mail.default", json!("before-booted"))?;
                Ok(())
            })
            .booted_sync(|app| {
                let log = app.base_path().join("booted-mail.log");
                app.container()
                    .make::<MailManager>()?
                    .extend("late", move |_| {
                        Ok(Arc::new(FixtureMailTransport(log.clone())))
                    });
                app.config()?.set(
                    "mail",
                    json!({"default":"late", "mailers":{"late":{"transport":"late"}},
                           "from":{"address":"sender@example.test"}}),
                )?;
                Ok(())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/booted-mail", || async {
                    let message = openrust::mail::Message::new()
                        .subject("Booted mail")
                        .text("Ready");
                    let sent = Mail::to("recipient@example.test")
                        .unwrap()
                        .send_now(&message)
                        .await
                        .unwrap()
                        .unwrap();
                    sent.id().unwrap().to_owned()
                })?;
                Ok(())
            }))
    })
    .unwrap();
    let log = app.root().join("booted-mail.log");
    app.boot().await.unwrap();
    assert!(!log.exists());
    app.get("/booted-mail")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("recorded");
    assert_eq!(
        std::fs::read_to_string(log).unwrap(),
        "transport recipient@example.test\n"
    );
}

#[tokio::test]
async fn ses_transports_resolve_independently_without_credentials_or_network_access() {
    use openrust::mail::{MailError, MailManager};
    let root = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let mut app = Application::configure_at(root.path().into()).create();
    app.boot().await.unwrap();
    let manager = app.make::<MailManager>().await.unwrap();
    for (kind, enabled) in [
        ("ses", cfg!(feature = "ses")),
        ("ses-v2", cfg!(feature = "sesv2")),
    ] {
        app.config()
            .unwrap()
            .set(
                &format!("mail.mailers.{kind}"),
                json!({"transport":kind,"endpoint":endpoint}),
            )
            .unwrap();
        match manager.mailer(Some(kind)) {
            Ok(_) => assert!(enabled, "{kind}"),
            Err(MailError::Transport { source }) if !enabled => {
                assert!(
                    source.to_string().contains("未编译")
                        || source.to_string().contains("Unsupported mail transport"),
                    "{kind}: {source}"
                );
            }
            Err(error) => panic!("{kind}: {error:?}"),
        }
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn resend_keeps_content_ids_for_plain_text_and_queued_templates() {
    use openrust::mail::{self, Message, resend};

    let requests = Arc::new(Mutex::new(Vec::new()));
    let server_requests = requests.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let remote = format!("https://{address}/hosted/remote.png");
    let router = axum::Router::new().route(
        "/emails",
        axum::routing::post(move |axum::Json(payload): axum::Json<Json>| {
            let requests = server_requests.clone();
            async move {
                requests.lock().unwrap().push(payload);
                axum::Json(json!({"id":"attachment-receipt"}))
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let root = fixture(None, None, None);
    std::fs::write(root.0.join("hosted.png"), b"hosted local bytes").unwrap();
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["services"]["resend"]["key"] = json!("fixture-resend-key");
    config["mail"]["mailers"]["resend"] = json!({
        "transport":"resend",
        "endpoint":format!("http://{address}/emails")
    });
    std::fs::write(config_path, config.to_string()).unwrap();
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    let worker_remote = remote.clone();
    let (recorded_id, mime) = application
        .call(
            Callback::new(&[], move |_| {
                let remote = worker_remote.clone();
                async move {
                    let delivered = Mail::mailer(Some("resend"))
                        .unwrap()
                        .send_now(
                            &Message::new()
                                .to("recipient@example.test")
                                .subject("Plain attachment")
                                .text("Plain text")
                                .attach(mail::Attachment::from_bytes(
                                    b"before".as_slice(),
                                    "before.txt",
                                ))
                                .embed(
                                    "plain-image",
                                    mail::Attachment::from_bytes(
                                        b"local image".as_slice(),
                                        "plain.png",
                                    ),
                                )
                                .attach(mail::Attachment::from_bytes(
                                    b"after".as_slice(),
                                    "after.txt",
                                )),
                        )
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(delivered.id(), Some("attachment-receipt"));
                    let recorded_id = delivered.message.attachments()[1]
                        .content_id()
                        .map(str::to_owned);
                    let mime =
                        String::from_utf8(delivered.message.to_mime().await.unwrap()).unwrap();

                    let international = Message::new()
                        .subject("International recipients")
                        .text("Address normalization")
                        .to("Reader@bücher.example")
                        .cc("Café@bücher.example")
                        .bcc("Blind@xn--bcher-kva.example");
                    let sent = Mail::mailer(Some("resend"))
                        .unwrap()
                        .send_now(&international)
                        .await
                        .unwrap()
                        .unwrap();
                    let email = sent.message;
                    assert!(email.has_to("READER@XN--BCHER-KVA.EXAMPLE"));
                    assert!(email.has_to("reader@bücher.example"));
                    assert!(email.has_cc("CAFé@xn--bcher-kva.example"));
                    assert!(!email.has_cc("CAFÉ@bücher.example"));
                    assert!(email.has_bcc("blind@bücher.example"));
                    assert!(!email.has_to("blind@bücher.example"));
                    assert!(!email.has_bcc("reader@bücher.example"));
                    let international_mime = String::from_utf8(email.formatted()).unwrap();
                    assert!(international_mime.contains("Reader@xn--bcher-kva.example"));
                    assert!(international_mime.contains("Café@xn--bcher-kva.example"));
                    assert!(!international_mime.contains("Blind@xn--bcher-kva.example"));

                    mail::mailer("resend")
                        .to("recipient@example.test")
                        .queue(
                            Message::new()
                                .with(
                                    resend::Template::new("hosted-template")
                                        .variable("TITLE", "Fixture"),
                                )
                                .embed("local-image", mail::Attachment::from_path("hosted.png"))
                                .embed("remote-image", mail::Attachment::from_url(remote)),
                        )
                        .on_queue("resend-attachment-ids")
                        .await
                        .unwrap();
                    Ok((recorded_id, mime))
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();

    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=resend-attachment-ids",
            "--once",
        ],
    )
    .await;
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);

    assert!(mime.contains("multipart/mixed"));
    assert!(!mime.contains("multipart/related") && !mime.contains("Content-ID:"));
    let positions = ["before.txt", "plain.png", "after.txt"].map(|name| mime.find(name).unwrap());
    assert!(positions[0] < positions[1] && positions[1] < positions[2]);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let plain = &requests[0];
    assert_eq!(plain["text"], "Plain text");
    assert_eq!(plain["attachments"][1]["filename"], "plain.png");
    let international = &requests[1];
    assert_eq!(international["subject"], "International recipients");
    assert_eq!(international["to"], json!(["Reader@xn--bcher-kva.example"]));
    assert_eq!(international["cc"], json!(["Café@xn--bcher-kva.example"]));
    assert_eq!(international["bcc"], json!(["Blind@xn--bcher-kva.example"]));
    let template = &requests[2];
    assert_eq!(
        template["template"],
        json!({"id":"hosted-template","variables":{"TITLE":"Fixture"}})
    );
    assert!(template.get("text").is_none() && template.get("html").is_none());
    let embedded = template["attachments"].as_array().unwrap();
    assert_eq!(embedded.len(), 2);
    assert_eq!(embedded[0]["filename"], "hosted.png");
    assert_eq!(embedded[0]["content"], "aG9zdGVkIGxvY2FsIGJ5dGVz");
    assert!(embedded[0].get("path").is_none());
    assert_eq!(embedded[1]["filename"], "remote.png");
    assert_eq!(embedded[1]["path"], remote);
    assert!(embedded[1].get("content").is_none());
    assert_eq!(
        [
            json!(recorded_id),
            plain["attachments"][1]["content_id"].clone(),
            embedded[0]["content_id"].clone(),
            embedded[1]["content_id"].clone()
        ],
        [
            json!("plain-image"),
            json!("plain-image"),
            json!("local-image"),
            json!("remote-image")
        ]
    );
    server.abort();
}

#[tokio::test]
async fn mixed_mail_attachments_keep_order_through_preview_worker_and_fallback() {
    use openrust::mail::{self, Message};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const EXPECTED: [(&str, Option<&str>, bool); 4] = [
        ("same.txt", None, true),
        ("same.png", Some("local-image"), false),
        ("same.txt", None, false),
        ("same.png", Some("remote-image"), true),
    ];

    fn assert_attachments(email: &Email) {
        let parts: Vec<_> = email
            .attachments()
            .iter()
            .map(|part| (part.file_name(), part.content_id(), part.url().is_some()))
            .collect();
        assert_eq!(parts, EXPECTED);
    }

    fn assert_mime(mime: &[u8]) {
        let mime = std::str::from_utf8(mime).unwrap();
        let mut position = 0;
        for fragment in [
            "multipart/mixed",
            "multipart/alternative",
            "multipart/related",
            "Content-ID: <local-image>",
            "Content-ID: <remote-image>",
            "Content-Type: application/x-remote-report",
            "Content-Type: application/x-local-report",
        ] {
            position += mime[position..]
                .find(fragment)
                .unwrap_or_else(|| panic!("{fragment} appears out of order in {mime}"))
                + fragment.len();
        }
        assert_eq!(mime.matches("filename=\"same.txt\"").count(), 2, "{mime}");
        assert_eq!(mime.matches("filename=\"same.png\"").count(), 2, "{mime}");
    }

    let smtp = std::env::var("TEST_SMTP_PORT")
        .ok()
        .zip(std::env::var("TEST_SMTP_HTTP_PORT").ok());
    let root = fixture(
        None,
        None,
        smtp.as_ref().map(|(port, _)| port.parse().unwrap()),
    );
    std::fs::write(root.0.join("local.png"), [0, 1, 2]).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let remote_report = format!("https://{address}/reports/remote.txt?key=fixture");
    let remote_image = format!("https://{address}/reports/remote.png?key=fixture");
    let posts = Arc::new(Mutex::new(Vec::new()));
    let downloads = Arc::new(AtomicUsize::new(0));
    let server = axum::Router::new()
        .route(
            "/{action}",
            axum::routing::post({
                let posts = posts.clone();
                move |axum::extract::Path(action): axum::extract::Path<String>,
                      axum::Json(payload): axum::Json<Json>| {
                    let posts = posts.clone();
                    async move {
                        posts.lock().unwrap().push(payload);
                        let status = if action == "reject" {
                            http::StatusCode::SERVICE_UNAVAILABLE
                        } else {
                            http::StatusCode::OK
                        };
                        (status, axum::Json(json!({"id":"fixture-resend"})))
                    }
                }
            }),
        )
        .route(
            "/reports/{file}",
            axum::routing::get({
                let downloads = downloads.clone();
                move |axum::extract::Path(file): axum::extract::Path<String>| {
                    let downloads = downloads.clone();
                    async move {
                        downloads.fetch_add(1, Ordering::Relaxed);
                        let mime = if file == "remote.png" {
                            "image/png"
                        } else {
                            "application/x-remote-report"
                        };
                        ([(http::header::CONTENT_TYPE, mime)], [3_u8, 4, 5])
                    }
                }
            }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"]["attachment_port"] = json!(address.port());
    config["services"]["resend"]["key"] = json!("fixture-resend-key");
    for name in ["emails", "reject"] {
        config["mail"]["mailers"][name] = json!({
            "transport":"resend", "endpoint":format!("http://{address}/{name}")
        });
    }
    let mime_record = root.0.join("fallback-mime.json");
    config["mail"]["mailers"]["mime"] = json!({"transport":"fixture-mime", "path":mime_record});
    config["mail"]["mailers"]["failover"] = json!({
        "transport":"failover", "mailers":["reject", "mime"]
    });
    if smtp.is_some() {
        config["mail"]["mailers"]["smtp-failover"] = json!({
            "transport":"failover", "mailers":["reject", "smtp"]
        });
    }
    std::fs::write(config_path, config.to_string()).unwrap();
    let mut app = app(&root.0);
    app.boot().await.unwrap();
    let db = setup(&app).await;
    let message = Message::new()
        .subject("Mixed attachment order")
        .text("Plain text")
        .html("<img src='cid:local-image'><img src='cid:remote-image'>")
        .attach(mail::Attachment::from_url(&remote_report).name("same.txt"))
        .embed(
            "local-image",
            mail::Attachment::from_path("local.png").name("same.png"),
        )
        .attach(
            mail::Attachment::from_bytes(b"local".as_slice(), "same.txt")
                .content_type("application/x-local-report"),
        )
        .embed(
            "remote-image",
            mail::Attachment::from_url(&remote_image).name("same.png"),
        );

    let verify_downloads = downloads.clone();
    let queued_db = db.clone();
    let mailpit = smtp.as_ref().map(|(_, port)| port.clone());
    app.call(
        Callback::new(&[], move |_| {
            let message = message.clone();
            let downloads = verify_downloads.clone();
            let db = queued_db.clone();
            let mailpit = mailpit.clone();
            async move {
                let preview_at = Date::from_utc(
                    "1969-12-31T23:59:59Z".parse().unwrap(),
                    jiff::tz::TimeZone::UTC,
                );
                let preview = Clock::with_test_now(Some(preview_at), async {
                    mail::render(message.clone()).unwrap()
                })
                .await
                .unwrap();
                assert!(preview.recipients().is_empty());
                assert_attachments(&preview);
                assert_eq!(downloads.load(Ordering::Relaxed), 0);
                let preview_mime = preview.to_mime().await.unwrap();
                assert_eq!(mime_date(&preview_mime), "Wed, 31 Dec 1969 23:59:59 +0000");
                assert_mime(&preview_mime);

                let message = message.to("recipient@example.test");
                mail::mailer("emails")
                    .queue(message.clone())
                    .on_queue("ordered-mail")
                    .await
                    .unwrap();
                let Value::Text(payload) = db.table("jobs").value_untyped("payload").await.unwrap()
                else {
                    panic!("expected the encrypted queue payload");
                };
                let serialized: Payload = serde_json::from_str(&payload).unwrap();
                assert!(!payload.contains("local.png") && !payload.contains("key=fixture"));
                let decrypted =
                    Email::decrypt(serialized.data()["email"].as_str().unwrap()).unwrap();
                assert_attachments(&decrypted);
                assert_eq!(downloads.load(Ordering::Relaxed), 2);
                assert_mime(&decrypted.to_mime().await.unwrap());

                let sent = Mail::mailer(Some("failover"))
                    .unwrap()
                    .send_now(&message)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(sent.id(), Some("fixture-mime"));
                assert_eq!(downloads.load(Ordering::Relaxed), 6);

                let sent = Mail::mailer(Some("emails"))
                    .unwrap()
                    .send_now(&message)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(sent.id(), Some("fixture-resend"));
                assert_eq!(downloads.load(Ordering::Relaxed), 6);
                let short_mime = String::from_utf8(sent.message.formatted()).unwrap();
                let full_mime = sent.message.to_mime().await.unwrap();
                assert_mime(&full_mime);
                let full_mime = String::from_utf8(full_mime).unwrap();
                let message_id = format!("Message-ID: <{}@example.test>", sent.message.id());
                for mime in [&short_mime, &full_mime] {
                    assert!(mime.lines().any(|line| line == message_id));
                    assert!(
                        mime.lines()
                            .any(|line| line == "X-Resend-Email-ID: fixture-resend"),
                        "MIME 缺少 Resend 回执头"
                    );
                }
                assert_eq!(downloads.load(Ordering::Relaxed), 8);
                if let Some(port) = mailpit {
                    let subject = format!("Mixed attachments SMTP {}", uuid::Uuid::new_v4());
                    let sent = Mail::mailer(Some("smtp-failover"))
                        .unwrap()
                        .send_now(&message.subject(&subject))
                        .await
                        .unwrap()
                        .unwrap();
                    let api = format!("http://127.0.0.1:{port}/api/v1");
                    let listing: Json = reqwest::get(format!("{api}/messages"))
                        .await
                        .unwrap()
                        .error_for_status()
                        .unwrap()
                        .json()
                        .await
                        .unwrap();
                    let received = listing["messages"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|row| row["Subject"] == subject)
                        .expect("SMTP 收件人读到故障转移后的邮件");
                    let id = received["ID"].as_str().unwrap();
                    let mime = reqwest::get(format!("{api}/message/{id}/raw"))
                        .await
                        .unwrap()
                        .error_for_status()
                        .unwrap()
                        .text()
                        .await
                        .unwrap();
                    assert_mime(mime.as_bytes());
                    let message_id = format!("Message-ID: <{}@example.test>", sent.message.id());
                    assert!(mime.lines().any(|line| line == message_id));
                }
                Ok(())
            }
        }),
        Default::default(),
    )
    .await
    .unwrap();
    let captured: Json = serde_json::from_slice(&std::fs::read(mime_record).unwrap()).unwrap();
    assert_eq!(captured["attachments"], json!(EXPECTED));
    assert_mime(captured["mime"].as_str().unwrap().as_bytes());
    artisan(
        &root.0,
        &["queue:work", "database", "--queue=ordered-mail", "--once"],
    )
    .await;
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    let smtp_deliveries = usize::from(smtp.is_some());
    assert_eq!(downloads.load(Ordering::Relaxed), 8 + 2 * smtp_deliveries);
    let posts = posts.lock().unwrap();
    assert_eq!(posts.len(), 3 + smtp_deliveries);
    for payload in posts.iter() {
        assert_eq!(
            payload["attachments"],
            json!([
                {"filename":"same.txt", "content_type":"text/plain", "path":remote_report},
                {"filename":"same.png", "content_type":"image/png", "content":"AAEC", "content_id":"local-image"},
                {"filename":"same.txt", "content_type":"application/x-local-report", "content":"bG9jYWw="},
                {"filename":"same.png", "content_type":"image/png", "path":remote_image, "content_id":"remote-image"},
            ])
        );
    }
    server.abort();
}

#[tokio::test]
async fn queued_mail_identifiers_survive_resend_retry() {
    const MESSAGE_ID: &str = "<stable-receipt@example.test>";

    struct IdentifiedReceipt;

    impl Mailable for IdentifiedReceipt {
        fn envelope(&self) -> MailResult<Envelope> {
            Receipt.envelope()
        }

        fn content(&self) -> MailResult<Content> {
            Receipt.content()
        }

        fn headers(&self) -> MailResult<Headers> {
            Ok(Headers {
                message_id: Some(MESSAGE_ID.into()),
                ..Headers::default()
            })
        }
    }

    let attempts = Arc::new(Mutex::new(Vec::new()));
    let provider = axum::Router::new().route(
        "/emails",
        axum::routing::post({
            let attempts = Arc::clone(&attempts);
            move |headers: http::HeaderMap, axum::Json(body): axum::Json<Json>| {
                let attempts = Arc::clone(&attempts);
                async move {
                    let mut attempts = attempts.lock().unwrap();
                    attempts.push((
                        headers["idempotency-key"].to_str().unwrap().to_owned(),
                        body["headers"]["Message-ID"].as_str().unwrap().to_owned(),
                    ));
                    let status = if attempts.len() == 1 {
                        http::StatusCode::SERVICE_UNAVAILABLE
                    } else {
                        http::StatusCode::OK
                    };
                    (status, axum::Json(json!({"id":"fixture-resend"})))
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/emails", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["mail"]["default"] = json!("resend");
    config["mail"]["mailers"]["resend"] = json!({"transport":"resend", "endpoint":endpoint});
    config["services"]["resend"]["key"] = json!("fixture-resend-key");
    std::fs::write(config_path, config.to_string()).unwrap();

    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    application
        .call(
            Callback::new(&[], |_| async {
                let sent = Mail::to("recipient@example.test")
                    .unwrap()
                    .mailer("array")
                    .send_now(&IdentifiedReceipt)
                    .await
                    .unwrap()
                    .unwrap();
                let mime = String::from_utf8(sent.message.formatted()).unwrap();
                let explicit = format!("Message-ID: {MESSAGE_ID}");
                let mut identifiers = mime.lines().filter(|line| line.starts_with("Message-ID:"));
                assert_eq!(identifiers.next(), Some(explicit.as_str()));
                assert_eq!(identifiers.next(), None);
                for queue in ["retry-identifier", "independent-identifier"] {
                    Mail::to("recipient@example.test")
                        .unwrap()
                        .queue(
                            &IdentifiedReceipt,
                            DispatchOptions {
                                queue: Some(queue.into()),
                                ..Default::default()
                            },
                            None,
                        )
                        .await
                        .unwrap();
                }
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();

    let retry = [
        "queue:work",
        "database",
        "--queue=retry-identifier",
        "--once",
    ];
    artisan(&root.0, &retry).await;
    advance_delivery_retry(&db, "retry-identifier", 1).await;
    artisan(&root.0, &retry).await;
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=independent-identifier",
            "--once",
        ],
    )
    .await;
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    let attempts = attempts.lock().unwrap();
    assert_eq!(attempts.len(), 3);
    assert!(!attempts[0].0.is_empty() && !attempts[2].0.is_empty());
    assert_eq!(attempts[0], attempts[1]);
    assert_ne!(attempts[0].0, attempts[2].0);
    assert!(
        attempts
            .iter()
            .all(|(_, message_id)| message_id == MESSAGE_ID)
    );
    server.abort();
}

#[tokio::test]
async fn mail_mime_dates_follow_the_application_clock_over_http() {
    fn mime_dates(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        let instant = match request.path() {
            "/mime-date/historical" => "1969-12-31T23:59:59Z",
            _ => "2030-01-01T01:00:00Z",
        };
        let time = Date::from_utc(instant.parse().unwrap(), jiff::tz::TimeZone::UTC);
        Box::pin(async move {
            Clock::with_test_now(Some(time), async {
                let message = openrust::mail::Message::new().subject("Dated").text("Mail");
                let preview = openrust::mail::render(message.clone()).unwrap();
                let sent = Mail::mailer(Some("array"))
                    .unwrap()
                    .send_now(&message.to("recipient@example.test"))
                    .await
                    .unwrap()
                    .unwrap();
                Response::json(
                    http::StatusCode::OK,
                    json!({
                        "preview": mime_date(&preview.to_mime().await.unwrap()),
                        "sent": mime_date(&sent.message.formatted()),
                    }),
                )
            })
            .await
            .unwrap()
        })
    }

    let root = fixture(None, None, None);
    let mut kernel = Kernel::new(
        app_builder(&root.0)
            .with_route_files(Routing::default().web(|| {
                Route::get("/mime-date/historical", mime_dates)?;
                Route::get("/mime-date/future", mime_dates)?;
                Ok(())
            }))
            .create(),
    );
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "mime-date").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (path, date) in [
        ("historical", "Wed, 31 Dec 1969 23:59:59 +0000"),
        ("future", "Tue, 01 Jan 2030 01:00:00 +0000"),
    ] {
        let response = client.get(format!("{url}/{path}")).send().await.unwrap();
        assert_eq!(response.status(), http::StatusCode::OK);
        assert_eq!(
            response.json::<Json>().await.unwrap(),
            json!({"preview":date,"sent":date})
        );
    }
    server.abort();
}

fn mime_date(mime: &[u8]) -> &str {
    let (headers, _) = std::str::from_utf8(mime)
        .unwrap()
        .split_once("\r\n\r\n")
        .unwrap();
    let mut dates = headers
        .lines()
        .filter_map(|line| line.strip_prefix("Date: "));
    let date = dates.next().expect("邮件缺少 Date 头");
    assert!(dates.next().is_none(), "邮件含重复的 Date 头");
    date
}

#[tokio::test]
async fn typed_mail_fakes_record_only_committed_messages_and_defer_attachment_reads() {
    use openrust::{
        mail::{self, Message},
        time::ToSpan,
    };

    struct Statement {
        number: u64,
        file: PathBuf,
    }

    impl Mailable for Statement {
        fn build(&self) -> openrust::Result<Message> {
            Ok(Message::new()
                .to("recipient@example.test")
                .subject(format!("Statement {}", self.number))
                .text("Summary")
                .attach(mail::Attachment::from_path(&self.file)))
        }
    }

    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .scope(async {
            // 文件直到投递才需要存在。替身应记录来源，不得在入队时读取内容。
            let statement = |number| Statement {
                number,
                file: root.0.join("missing.pdf"),
            };
            let outer = mail::fake();
            drop(mail::send(statement(0)));
            outer.assert_nothing_sent();
            {
                let inner = mail::fake();
                mail::send(statement(1)).await.unwrap();
                inner.assert_sent_times::<Statement>(1);
                assert_eq!(inner.sent::<Statement>()[0].mailable().number, 1);
                outer.assert_nothing_sent();
            }
            mail::send(statement(2)).await.unwrap();
            outer.assert_sent_times::<Statement>(1);
            assert_eq!(outer.sent::<Statement>()[0].subject(), "Statement 2");
            assert!(
                mail::queue(statement(3))
                    .on_connection("missing")
                    .await
                    .is_err()
            );
            for commit in [false, true] {
                let mut transaction = Db::begin_transaction().await.unwrap();
                let message = statement(if commit { 5 } else { 4 });
                transaction
                    .scope_boxed(move |_| {
                        Box::pin(async move {
                            mail::queue(message)
                                .on_queue("reports")
                                .delay(3.seconds())
                                .await
                                .unwrap();
                            Ok(())
                        })
                    })
                    .await
                    .unwrap();
                outer.assert_queued_times::<Statement>(0);
                if commit {
                    transaction.commit().await.unwrap();
                } else {
                    transaction.roll_back(None).await.unwrap();
                }
            }
            outer.assert_queued_times::<Statement>(1);
            let queued = outer.queued::<Statement>();
            assert_eq!(queued[0].mailable().number, 5);
            assert_eq!(queued[0].connection(), "database");
            assert_eq!(queued[0].queue(), "reports");
            assert_eq!(*queued[0].delay(), Duration::from_secs(3));
            assert_eq!(queued[0].attachments()[0].file_name(), "missing.pdf");
        })
        .await;
}

#[tokio::test]
async fn synchronous_mail_previews_render_over_http_without_resolving_a_transport() {
    use openrust::mail::{self, MailManager, Message};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct LocalizedPreview(Arc<AtomicUsize>);

    impl Mailable for LocalizedPreview {
        fn locale(&self) -> Option<&str> {
            Some("fr")
        }

        fn build(&self) -> openrust::Result<Message> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Message::new()
                .subject("Aperçu")
                .html(format!("<p>{}</p>", Lang::get_locale()?))
                .text("fallback"))
        }
    }

    #[derive(Mailable)]
    #[mail(subject = "Receipt {id}", view = "receipt", text = "receipt-text")]
    struct Invoice {
        id: u64,
        name: String,
        #[mail(to)]
        recipients: Vec<String>,
        #[mail(attach)]
        document: mail::Attachment,
    }

    fn invoice() -> Invoice {
        Invoice {
            id: 42,
            name: "<Sam>".into(),
            recipients: vec!["first@example.test".into(), "second@example.test".into()],
            document: mail::Attachment::from_bytes("paid", "receipt.txt"),
        }
    }

    let root = fixture(None, None, None);
    std::fs::write(
        root.0.join("resources/views/receipt-text.blade.html"),
        "Receipt {{ $id }}",
    )
    .unwrap();
    let resolutions = Arc::new(AtomicUsize::new(0));
    let mut kernel = Kernel::new(
        app_builder(&root.0)
            .booted_sync({
                let resolutions = resolutions.clone();
                move |app| {
                    let log = app.base_path().join("preview.log");
                    app.container()
                        .make::<MailManager>()?
                        .extend("probe", move |_| {
                            resolutions.fetch_add(1, Ordering::SeqCst);
                            Ok(Arc::new(FixtureMailTransport(log.clone())))
                        });
                    app.config()?.set("mail.default", json!("probe"))?;
                    app.config()?
                        .set("mail.mailers.probe", json!({"transport":"probe"}))?;
                    Ok(())
                }
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/preview/html", || async {
                    let calls = Arc::new(AtomicUsize::new(0));
                    let email = mail::render(LocalizedPreview(calls.clone()))?;
                    assert_eq!(calls.load(Ordering::SeqCst), 1);
                    assert_eq!(Lang::get_locale().unwrap(), "en");
                    assert_eq!(email.from().address, "sender@example.test");
                    assert!(email.formatted().is_empty());
                    assert_eq!(email.text(), Some("fallback"));
                    Ok::<_, openrust::Error>(email)
                })?;
                Route::get("/preview/text", || async {
                    mail::render(Message::new().text("text only"))
                })?;
                Route::get("/preview/empty", || async {
                    assert!(mail::render(Message::new().to("invalid")).is_err());
                    mail::render(Message::new().subject("empty"))
                })?;
                Route::get("/preview/derived", || async {
                    let item = invoice();
                    item.assert_has_subject("Receipt 42")
                        .assert_has_to("second@example.test", None)
                        .assert_has_attachment(&item.document);
                    let email = mail::render(invoice()).unwrap();
                    assert_eq!(
                        email.recipients(),
                        ["first@example.test", "second@example.test"]
                    );
                    assert_eq!(email.attachments()[0].file_name(), "receipt.txt");
                    assert_eq!(email.text(), Some("Receipt 42"));
                    item
                })?;
                Route::get("/preview/legacy", || async { mail::render(Receipt) })?;
                Ok(())
            }))
            .create(),
    );
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "preview").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (path, content_type, expected) in [
        ("html", "text/html", "<p>fr</p>"),
        ("text", "text/plain", "text only"),
        ("empty", "text/html", ""),
        ("derived", "text/html", "<p>Receipt for &lt;Sam&gt;</p>"),
        ("legacy", "text/html", "<p>Receipt for &lt;Sam&gt;</p>"),
    ] {
        let response = client.get(format!("{url}/{path}")).send().await.unwrap();
        assert_eq!(response.status(), http::StatusCode::OK, "{path}");
        assert_eq!(
            response.headers()["content-type"],
            format!("{content_type}; charset=utf-8")
        );
        assert_eq!(response.text().await.unwrap(), expected, "{path}");
    }
    assert_eq!(resolutions.load(Ordering::SeqCst), 0);
    server.abort();
}

#[tokio::test]
async fn mail_preview_without_recipients_exports_headers_and_keeps_bcc_private() {
    use openrust::mail::{self, Message};

    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], |_| async {
                let message = Message::new()
                    .from("sender@example.test")
                    .subject("Preview without recipients")
                    .reply_to(["first@example.test", "second@example.test"])
                    .header("X-Preview", "fixture");
                let preview = mail::render(message.clone()).unwrap();
                assert!(preview.formatted().is_empty());
                assert!(preview.html().is_none() && preview.text().is_none());
                let mime = String::from_utf8(preview.to_mime().await.unwrap()).unwrap();
                let (headers, body) = mime.split_once("\r\n\r\n").unwrap();
                for header in [
                    "Subject: Preview without recipients",
                    "From: sender@example.test",
                    "Reply-To: first@example.test, second@example.test",
                    "X-Preview: fixture",
                    "MIME-Version: 1.0",
                    "Content-Type: text/plain; charset=utf-8",
                ] {
                    assert!(
                        headers
                            .lines()
                            .any(|line| line.eq_ignore_ascii_case(header)),
                        "{mime}"
                    );
                }
                assert!(body.trim().is_empty() && !headers.contains("\r\nTo:"));

                let mailer = Mail::mailer(Some("array")).unwrap();
                let message = message.text("Message for a blind recipient");
                let error = mailer.send_now(&message).await.err().unwrap();
                assert!(error.to_string().contains("邮件至少需要一个收件人"));
                let delivered = mailer
                    .send_now(&message.bcc("hidden@example.test"))
                    .await
                    .unwrap()
                    .unwrap();
                assert!(delivered.message.has_bcc("hidden@example.test"));
                assert_eq!(delivered.message.recipients(), ["hidden@example.test"]);
                let mime = String::from_utf8(delivered.message.to_mime().await.unwrap()).unwrap();
                assert!(!mime.contains("hidden@example.test") && !mime.contains("\r\nBcc:"));
                assert!(mime.contains("Reply-To: first@example.test, second@example.test"));
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
#[cfg(feature = "ses")]
async fn mail_provider_adapters_and_composites_use_the_configured_transports() {
    use axum::{Router, extract::State, http::HeaderMap, response::IntoResponse, routing::post};
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    type Requests = Arc<Mutex<Vec<(String, HeaderMap, String)>>>;
    async fn record(
        State(requests): State<Requests>,
        uri: http::Uri,
        headers: HeaderMap,
        body: String,
    ) -> axum::response::Response {
        let path = uri.path().to_owned();
        requests.lock().unwrap().push((path.clone(), headers, body));
        match path.as_str() {
            "/postmark" => ([("Content-Type", "application/json")], r#"{"ErrorCode":0,"MessageID":"postmark-id"}"#).into_response(),
            "/resend" => ([("Content-Type", "application/json")], r#"{"id":"resend-id"}"#).into_response(),
            "/" => ([("Content-Type", "text/xml")],
                r#"<SendRawEmailResponse xmlns="http://email.amazonaws.com/doc/2010-12-01/"><SendRawEmailResult><MessageId>ses-id</MessageId></SendRawEmailResult><ResponseMetadata><RequestId>request-1</RequestId></ResponseMetadata></SendRawEmailResponse>"#)
                .into_response(),
            _ => (http::StatusCode::UNAUTHORIZED, "fixture credential marker").into_response(),
        }
    }

    let requests = Requests::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        axum::serve(
            listener,
            Router::new()
                .route("/", post(record))
                .route("/{provider}", post(record))
                .with_state(requests.clone()),
        )
        .into_future(),
    );
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["services"] = json!({"postmark":{"token":"test-postmark"},"resend":{"key":"test-resend"},
        "ses":{"region":"us-east-1","key":"test-key","secret":"test-secret","token":"test-session"}});
    let marker = root.0.join("customization-enabled");
    std::fs::write(&marker, b"enabled").unwrap();
    config["fixture"]["mail_customizer_marker"] = json!(marker);
    config["mail"]["mailers"] = json!({
        "array":{"transport":"array"},
        "postmark":{"transport":"postmark","endpoint":format!("{base}/postmark"),"message_stream_id":"transactional"},
        "resend":{"transport":"resend","endpoint":format!("{base}/resend")},
        "ses":{"transport":"ses","endpoint":base,"options":{"ConfigurationSetName":"fixture","Tags":[{"Name":"kind","Value":"test"}]}},
        "reject":{"transport":"postmark","token":"fixture-override","endpoint":format!("{base}/reject")},
        "failover":{"transport":"failover","mailers":["reject","resend"],"retry_after":60},
        "roundrobin":{"transport":"roundrobin","mailers":["postmark","resend"]},

    });
    std::fs::write(config_path, config.to_string()).unwrap();
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], |_| async {
                Config::set(
                    "mail.mailers.cycle",
                    json!({"transport":"failover","mailers":["cycle"]}),
                )
                .unwrap();
                Receipt
                    .assert_has_tag("receipt")
                    .assert_has_metadata("order-id", "R123");
                assert!(!Receipt.has_metadata("order-id", "other").unwrap());
                let mut envelope = Receipt.envelope().unwrap();
                envelope.to = vec!["to@example.test".into()];
                envelope.tags.push("shipment".into());
                struct TrackingFixture(Envelope);
                impl Mailable for TrackingFixture {
                    fn content(&self) -> MailResult<Content> {
                        Receipt.content()
                    }
                    fn envelope(&self) -> MailResult<Envelope> {
                        Ok(self.0.clone())
                    }
                }
                let postmark = Mail::mailer(Some("postmark")).unwrap();
                assert!(
                    postmark
                        .send_now(&TrackingFixture(envelope.clone()))
                        .await
                        .err()
                        .unwrap()
                        .to_string()
                        .contains("single tag")
                );
                let mut invalid = envelope.clone();
                invalid
                    .metadata
                    .insert("key\r\nInjected".into(), "value".into());
                assert!(
                    postmark
                        .send_now(&TrackingFixture(invalid))
                        .await
                        .err()
                        .unwrap()
                        .to_string()
                        .contains("tracking header name")
                );
                envelope.tags = vec!["receipt\nInjected: value".into()];
                assert!(
                    postmark
                        .send_now(&TrackingFixture(envelope))
                        .await
                        .err()
                        .unwrap()
                        .to_string()
                        .contains("control characters")
                );
                let send = |name: &'static str, inline| async move {
                    Mail::to("to@example.test")
                        .unwrap()
                        .bcc("blind@example.test")
                        .send_now(&NamedReceipt(name, inline))
                        .await
                };
                let ses = send("ses", false).await.unwrap();
                assert!(
                    String::from_utf8(ses.expect("邮件未被取消").message.formatted())
                        .unwrap()
                        .contains("X-SES-Message-ID: ses-id")
                );
                for name in ["failover", "failover", "roundrobin", "roundrobin"] {
                    send(name, false).await.unwrap();
                }
                let rejected = send("reject", false).await.err().unwrap().to_string();
                assert!(rejected.contains("401") && !rejected.contains("marker"));
                for name in ["postmark", "resend"] {
                    send(name, true).await.unwrap();
                }
                assert!(
                    Mail::mailer(Some("cycle"))
                        .err()
                        .unwrap()
                        .to_string()
                        .contains("Circular")
                );
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 9);
    let paths: Vec<_> = requests.iter().map(|(path, _, _)| path.as_str()).collect();
    assert_eq!(&paths[..4], ["/", "/reject", "/resend", "/resend"]);
    assert!(matches!(
        &paths[4..6],
        ["/postmark", "/resend"] | ["/resend", "/postmark"]
    ));
    assert_eq!(paths[6], "/reject");
    let (_, headers, ses) = &requests[0];
    assert_eq!(headers["x-amz-security-token"], "test-session");
    assert!(
        headers["authorization"]
            .to_str()
            .unwrap()
            .contains("Credential=test-key/")
    );
    let fields: std::collections::HashMap<_, _> = url::form_urlencoded::parse(ses.as_bytes())
        .into_owned()
        .collect();
    assert_eq!(fields["Action"], "SendRawEmail");
    assert_eq!(fields["ConfigurationSetName"], "fixture");
    assert_eq!(fields["Tags.member.1.Name"], "kind");
    assert_eq!(fields["Tags.member.2.Name"], "order-id");
    assert_eq!(fields["Tags.member.2.Value"], "R123");
    assert!(fields.values().any(|value| value == "blind@example.test"));
    let mime = String::from_utf8(STANDARD.decode(&fields["RawMessage.Data"]).unwrap()).unwrap();
    assert!(mime.contains("Order receipt") && !mime.contains("blind@example.test"));
    let (_, headers, resend) = &requests[2];
    assert_eq!(headers["authorization"], "Bearer test-resend");
    let resend: Json = serde_json::from_str(resend).unwrap();
    assert_eq!(resend["bcc"], json!(["blind@example.test"]));
    assert_eq!(resend["tags"], json!([{"name":"X-Tag","value":"receipt"}]));
    assert_eq!(resend["headers"]["X-Metadata-order-id"], "R123");
    assert_eq!(
        resend["attachments"][0]["content"],
        STANDARD.encode(b"file receipt")
    );
    let (_, headers, postmark) = requests
        .iter()
        .find(|(path, _, _)| path == "/postmark")
        .unwrap();
    assert_eq!(headers["x-postmark-server-token"], "test-postmark");
    let postmark: Json = serde_json::from_str(postmark).unwrap();
    assert_eq!(postmark["MessageStream"], "transactional");
    assert_eq!(postmark["Tag"], "receipt");
    assert_eq!(postmark["Metadata"], json!({"order-id":"R123"}));
    assert_eq!(postmark["Headers"][0]["Name"], "X-Receipt");
    assert_eq!(&paths[7..], ["/postmark", "/resend"]);
    let image = inline_logo();
    let image_base64 = STANDARD.encode(&image.attachment.bytes);
    let postmark_inline: Json = serde_json::from_str(&requests[7].2).unwrap();
    assert!(
        postmark_inline["Headers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|header| header["Name"] == "X-Custom-Marker" && header["Value"] == "api-456")
    );
    assert_eq!(
        postmark_inline["TextBody"],
        "plain receipt - customized body"
    );
    assert!(
        postmark_inline["HtmlBody"]
            .as_str()
            .unwrap()
            .contains(&image.cid())
    );
    assert_eq!(postmark_inline["Attachments"][0]["Name"], "customized.txt");
    assert_eq!(
        postmark_inline["Attachments"][0]["Content"],
        STANDARD.encode(b"customizer bytes")
    );
    assert!(postmark_inline["Attachments"][1].get("ContentID").is_none());
    assert_eq!(postmark_inline["Attachments"][2]["ContentID"], image.cid());
    assert_eq!(postmark_inline["Attachments"][2]["Content"], image_base64);
    let resend_inline: Json = serde_json::from_str(&requests[8].2).unwrap();
    assert_eq!(
        resend_inline["tags"],
        json!([
            {"name":"X-Tag","value":"receipt"}, {"name":"X-Tag","value":"shipment"}
        ])
    );
    assert!(
        resend_inline["html"]
            .as_str()
            .unwrap()
            .contains(&image.cid())
    );
    assert!(resend_inline["attachments"][0].get("content_id").is_none());
    assert_eq!(
        resend_inline["attachments"][1]["content_id"],
        image.content_id
    );
    assert_eq!(resend_inline["attachments"][1]["content"], image_base64);
    server.abort();
}

#[tokio::test]
#[cfg(feature = "sesv2")]
async fn artisan_delivers_through_ses_v2_mailgun_and_cloudflare() {
    use axum::{
        Router, body::Bytes, extract::State, http::HeaderMap, response::IntoResponse, routing::post,
    };
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use openrust::mail::Message;

    type Requests = Arc<Mutex<Vec<(String, HeaderMap, Bytes)>>>;
    async fn record(
        State(requests): State<Requests>,
        uri: http::Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> axum::response::Response {
        let path = uri.path().to_owned();
        requests.lock().unwrap().push((path.clone(), headers, body));
        let reply = match path.as_str() {
            "/v2/email/outbound-emails" => json!({"MessageId":"ses-v2-id"}),
            "/v3/mg.example.test/messages" | "/v3/mg.example.test/messages.mime" => {
                json!({"id":"mailgun-id","message":"Queued"})
            }
            "/cloudflare" => json!({"success":true, "result":{"delivered":["to@example.test"]}}),
            _ => return http::StatusCode::NOT_FOUND.into_response(),
        };
        ([("Content-Type", "application/json")], reply.to_string()).into_response()
    }

    let requests = Requests::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        axum::serve(
            listener,
            Router::new()
                .fallback(post(record))
                .with_state(requests.clone()),
        )
        .into_future(),
    );
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["services"] = json!({
        "ses":{"region":"us-east-1","key":"test-key","secret":"test-secret","token":"test-session"},
        "mailgun":{"secret":"test-mailgun","domain":"mg.example.test","endpoint":base},
        "cloudflare":{"token":"test-cloudflare","account_id":"fixture-account"},
    });
    config["mail"]["return_path"] = json!({"address":"bounce@example.test"});
    config["mail"]["mailers"] = json!({
        "array":{"transport":"array"},
        "ses-v2":{"transport":"ses-v2","endpoint":base,"options":{
            "ConfigurationSetName":"ses-config", "EmailTags":[{"Name":"kind","Value":"receipt"}],
            "FromEmailAddressIdentityArn":"arn:aws:ses:us-east-1:123456789012:identity/example.test",
            "ListManagementOptions":{"ContactListName":"fixture-list"},"TenantName":"fixture-tenant"}},
        "mailgun":{"transport":"mailgun"},
        "mailgun-api":{"transport":"mailgun","scheme":"api","secret":"test-mailgun","domain":"mg.example.test","endpoint":base},
        "cloudflare":{"transport":"cloudflare","endpoint":format!("{base}/cloudflare")},
    });
    std::fs::write(config_path, config.to_string()).unwrap();
    for (name, receipt) in [
        ("ses-v2", "ses-v2-id"),
        ("mailgun", "mailgun-id"),
        ("mailgun-api", "mailgun-id"),
        ("cloudflare", "accepted"),
    ] {
        assert!(
            artisan(&root.0, &["fixture:send-mail", name])
                .await
                .contains(receipt)
        );
    }
    for name in ["mailgun-api", "cloudflare"] {
        artisan(&root.0, &["fixture:send-mail", name, "--inline-image"]).await;
    }
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .scope(async {
            let message = Message::new()
                .to("to@example.test")
                .subject("SES v2 header overrides")
                .text("Synthetic mail fixture")
                .header("x-ses-tenant-name", "message-tenant")
                .header(
                    "x-ses-list-management-options",
                    "contactListName=message-list; topicName=message-topic",
                );
            let result = Mail::mailer(Some("ses-v2"))
                .unwrap()
                .send_now(&message)
                .await
                .unwrap();
            assert!(result.is_some());
        })
        .await;
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 7);
    let (path, headers, body) = &requests[0];
    assert_eq!(path, "/v2/email/outbound-emails");
    assert_eq!(headers["x-amz-security-token"], "test-session");
    assert!(
        headers["authorization"]
            .to_str()
            .unwrap()
            .contains("Credential=test-key/")
    );
    let ses: Json = serde_json::from_slice(body).unwrap();
    assert_eq!(
        ses["Destination"]["ToAddresses"],
        json!(["to@example.test", "blind@example.test"])
    );
    assert_eq!(ses["FeedbackForwardingEmailAddress"], "bounce@example.test");
    assert!(ses.get("FromEmailAddress").is_none());
    assert_eq!(
        ses["FromEmailAddressIdentityArn"],
        "arn:aws:ses:us-east-1:123456789012:identity/example.test"
    );
    assert_eq!(ses["ConfigurationSetName"], "ses-config");
    assert_eq!(
        ses["ListManagementOptions"]["ContactListName"],
        "fixture-list"
    );
    assert_eq!(ses["EmailTags"][0]["Name"], "kind");
    assert_eq!(
        ses["EmailTags"][1],
        json!({"Name":"order-id","Value":"R123"})
    );
    assert_eq!(ses["TenantName"], "fixture-tenant");
    let mime = String::from_utf8(
        STANDARD
            .decode(ses["Content"]["Raw"]["Data"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    let headers = mime.split_once("\r\n\r\n").unwrap().0;
    let mut senders = headers
        .lines()
        .filter_map(|line| line.strip_prefix("From: "));
    let sender: lettre::message::Mailbox = senders.next().unwrap().parse().unwrap();
    assert_eq!(sender.name.as_deref(), Some("Fixture Sender"));
    assert_eq!(sender.email.to_string(), "sender@example.test");
    assert!(senders.next().is_none());
    assert!(mime.contains("Order receipt") && !mime.contains("blind@example.test"));
    let (path, headers, raw) = &requests[1];
    let raw = std::str::from_utf8(raw).unwrap();
    assert_eq!(path, "/v3/mg.example.test/messages.mime");
    assert!(raw.contains("X-Tag: receipt\r\n") && raw.contains("X-Metadata-order-id: R123\r\n"));
    assert_eq!(
        headers["authorization"],
        format!("Basic {}", STANDARD.encode("api:test-mailgun"))
    );
    assert!(
        raw.contains("filename=\"message.mime\"")
            && raw.contains("to@example.test,blind@example.test")
    );
    assert!(
        !raw.split_once("Subject:")
            .unwrap()
            .1
            .contains("blind@example.test")
    );
    let (path, _, body) = &requests[2];
    assert_eq!(path, "/v3/mg.example.test/messages");
    let body = std::str::from_utf8(body).unwrap();
    assert!(body.contains("filename=\"receipt.txt\"") && body.contains("name=\"bcc\""));
    assert!(body.contains("name=\"o:tag\"\r\n\r\nreceipt\r\n"));
    assert!(body.contains("name=\"v:order-id\"\r\n\r\nR123\r\n"));
    let (path, headers, body) = &requests[3];
    assert_eq!(path, "/cloudflare");
    assert_eq!(headers["authorization"], "Bearer test-cloudflare");
    let cloudflare: Json = serde_json::from_slice(body).unwrap();
    assert_eq!(cloudflare["from"]["address"], "sender@example.test");
    assert_eq!(cloudflare["bcc"], json!(["blind@example.test"]));
    assert_eq!(cloudflare["headers"]["X-Tag"], "receipt");
    assert_eq!(cloudflare["headers"]["X-Metadata-order-id"], "R123");
    assert_eq!(
        cloudflare["attachments"][0]["content"],
        STANDARD.encode(b"file receipt")
    );
    let image = inline_logo();
    let (path, _, mailgun_inline) = &requests[4];
    assert_eq!(path, "/v3/mg.example.test/messages");
    for field in [
        format!("name=\"inline\"; filename=\"{}\"", image.content_id),
        format!("src=\"{}\"", image.cid()),
        "name=\"attachment\"; filename=\"receipt.txt\"".into(),
    ] {
        assert!(
            mailgun_inline
                .windows(field.len())
                .any(|part| part == field.as_bytes())
        );
    }
    assert!(
        mailgun_inline
            .windows(image.attachment.bytes.len())
            .any(|part| part == image.attachment.bytes.as_slice())
    );
    let (path, _, cloudflare_inline) = &requests[5];
    assert_eq!(path, "/cloudflare");
    let cloudflare_inline: Json = serde_json::from_slice(cloudflare_inline).unwrap();
    assert_eq!(cloudflare_inline["headers"]["X-Tag"], "shipment");
    assert!(
        cloudflare_inline["html"]
            .as_str()
            .unwrap()
            .contains(&image.cid())
    );
    assert_eq!(
        cloudflare_inline["attachments"][0]["disposition"],
        "attachment"
    );
    assert!(
        cloudflare_inline["attachments"][0]
            .get("content_id")
            .is_none()
    );
    assert_eq!(
        cloudflare_inline["attachments"][1],
        json!({
            "filename":"logo.png", "type":"image/png", "disposition":"inline",
            "content_id":image.content_id, "content":STANDARD.encode(&image.attachment.bytes),
        })
    );
    let (path, _, body) = &requests[6];
    assert_eq!(path, "/v2/email/outbound-emails");
    let override_request: Json = serde_json::from_slice(body).unwrap();
    assert_eq!(override_request["TenantName"], "message-tenant");
    assert_eq!(
        override_request["ListManagementOptions"],
        json!({"ContactListName":"message-list","TopicName":"message-topic"}),
    );
    server.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn sendmail_uses_a_process_envelope_and_preserves_smtp_acceptance() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = fixture(None, None, None);
    let script = root.0.join("send mail");
    let transcript = root.0.join("transcript");
    std::fs::write(
        &script,
        r#"#!/bin/sh
transcript=$1
shift
if [ "$1" = "-bs" ]; then
    printf '220 local ESMTP\r\n'
    while IFS= read -r line; do
        printf '%s\n' "$line" >> "$transcript"
        case "$line" in
            EHLO*) printf '250-local\r\n250 OK\r\n' ;;
            'MAIL FROM:'*|'RCPT TO:'*) printf '250 OK\r\n' ;;
            DATA*) printf '354 Start mail input\r\n' ;;
            ".$(printf '\r')") printf '250 accepted\r\n' ;;
            QUIT*) exit 0 ;;
        esac
    done
else
    printf '%s\n' "$@" > "$transcript"
    cat >> "$transcript"
fi
"#,
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let config_path = root.0.join("config.json");
    for mode in ["-t", "-bs"] {
        let mut config: Json =
            serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
        config["mail"]["default"] = json!("sendmail");
        config["mail"]["mailers"]["sendmail"] = json!({
            "transport":"sendmail",
            "path": format!("\"{}\" \"{}\" {mode}", script.display(), transcript.display())
        });
        std::fs::write(&config_path, config.to_string()).unwrap();
        let mut application = app(&root.0);
        application.boot().await.unwrap();
        application
            .call(
                Callback::new(&[], |_| async {
                    Mail::to("to@example.test")
                        .unwrap()
                        .bcc("blind@example.test")
                        .send_now(&Receipt)
                        .await
                        .unwrap();
                    Ok(())
                }),
                Default::default(),
            )
            .await
            .unwrap();
        let delivered = std::fs::read_to_string(&transcript).unwrap();
        if mode == "-bs" {
            let (_, mime) = delivered.split_once("DATA\r\n").unwrap();
            assert!(delivered.contains("RCPT TO:<blind@example.test>"));
            assert!(!mime.contains("blind@example.test"));
        } else {
            let (envelope, mime) = delivered.split_once("Subject:").unwrap();
            assert!(envelope.contains("--\nto@example.test\nblind@example.test"));
            assert!(!mime.contains("blind@example.test"));
            std::fs::remove_file(&transcript).unwrap();
        }
        assert!(delivered.contains("Order receipt"));
    }
}

#[tokio::test]
async fn artisan_sends_themed_markdown_mail_through_smtp() {
    let ports = std::env::var("TEST_SMTP_PORT")
        .ok()
        .zip(std::env::var("TEST_SMTP_HTTP_PORT").ok());
    let Some((smtp, http)) = ports else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let root = fixture(None, None, Some(smtp.parse().unwrap()));
    let path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let theme_path = root.0.join("resources/views/vendor/mail");
    let publish = ["vendor:publish", "--tag=mail-views"];
    artisan(&root.0, &publish).await;
    let html_layout = theme_path.join("html/layout.blade.html");
    let text_layout = theme_path.join("text/layout.blade.html");
    let default_theme = theme_path.join("html/themes/default.css");
    let published_panel = theme_path.join("html/panel.blade.html");
    let published_footer = theme_path.join("html/footer.blade.html");
    let stock = std::fs::read_to_string(&html_layout).unwrap();
    for component in [
        "message", "button", "panel", "table", "header", "footer", "subcopy",
    ] {
        for format in ["html", "text"] {
            assert!(
                theme_path
                    .join(format)
                    .join(format!("{component}.blade.html"))
                    .is_file()
            );
        }
    }
    assert!(default_theme.is_file() && text_layout.is_file());
    std::fs::write(
        &published_panel,
        "<aside>Published panel {!! $slot !!}</aside>",
    )
    .unwrap();
    std::fs::write(
        &published_footer,
        "<footer data-custom=\"yes\">{!! $slot !!}</footer>",
    )
    .unwrap();
    let override_html = "<html><body><header>Published layout</header>{!! $slot !!}</body></html>";
    std::fs::write(&html_layout, override_html).unwrap();
    std::fs::write(&text_layout, "Published text\n{!! $slot !!}").unwrap();
    artisan(&root.0, &publish).await;
    assert_eq!(
        std::fs::read_to_string(&html_layout).unwrap(),
        override_html
    );
    std::fs::write(
        theme_path.join("html/themes/receipt.css"),
        "h1 { color: #126789; }",
    )
    .unwrap();
    config["mail"]["markdown"] = json!({"theme":"receipt"});
    config["app"]["name"] = json!("Mail Components");
    config["app"]["url"] = json!("https://origin.example.test");
    config["app"]["timezone"] = json!("America/Los_Angeles");
    config["app"]["locale"] = json!("fr");
    std::fs::create_dir_all(root.0.join("lang")).unwrap();
    std::fs::write(
        root.0.join("lang/fr.json"),
        json!({"All rights reserved.": "Tous droits réservés."}).to_string(),
    )
    .unwrap();
    std::fs::write(&path, config.to_string()).unwrap();
    std::fs::write(
        root.0.join("resources/views/markdown-receipt.blade.html"),
        "<x-mail::message>
# Receipt for {{ $name }}

[Open portal](https://example.test)

[Unsafe](javascript:alert%281%29)

<x-mail::button :url=\"$portal\" color=\"success\" align=\"right\">Review order</x-mail::button>

<x-mail::button url=\"javascript:alert(1)\">Untrusted action</x-mail::button>

<x-mail::panel>**Please read** the receipt.</x-mail::panel>

<x-mail::header url=\"https://help.example.test\">Support team</x-mail::header>

<x-mail::footer>**Regional** office</x-mail::footer>

<x-mail::subcopy>**Standalone** note</x-mail::subcopy>

<x-mail::table>
| Item | Price |
| --- | --- |
| Subscription | $42 |
</x-mail::table>

<script>alert(1)</script>

<x-slot:subcopy>Keep this receipt.</x-slot:subcopy>
</x-mail::message>",
    )
    .unwrap();
    assert!(
        artisan(&root.0, &["fixture:send-mail", "smtp", "--markdown"])
            .await
            .contains("accepted")
    );

    let url = format!("http://127.0.0.1:{http}/api/v1");
    let index: Json = reqwest::get(format!("{url}/messages"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let summary = index["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["Subject"] == "Markdown receipt fixture")
        .unwrap();
    let id = summary["ID"].as_str().unwrap();
    let receipt: Json = reqwest::get(format!("{url}/message/{id}"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let html = receipt["HTML"].as_str().unwrap();
    let text = receipt["Text"].as_str().unwrap();
    for expected in [
        "<h1",
        "#126789",
        "&lt;Sam&gt;",
        "<table",
        "Subscription",
        "Published layout",
        "Mail Components",
        "https://origin.example.test",
        "button-success",
        "step=1&amp;code=2",
        "Published panel",
        "<strong>Please read</strong>",
        "Keep this receipt.",
        "© 2029 Mail Components. Tous droits réservés.",
        "https://help.example.test",
        "<strong>Regional</strong> office",
        "<strong>Standalone</strong> note",
    ] {
        assert!(html.contains(expected), "{html}");
    }
    assert!(!html.contains("<script>") && !html.contains("javascript:"));
    assert!(!html.contains("mail-render-"));
    assert_eq!(html.matches("data-custom=\"yes\"").count(), 2);
    assert!(text.starts_with("Published text"), "{text}");
    assert!(
        text.contains("Receipt for <Sam>") && text.contains("Open portal (https://example.test)"),
        "{text}"
    );
    assert!(
        text.contains("Review order: https://example.test/review?step=1&code=2"),
        "{text}"
    );
    assert!(
        text.contains("Keep this receipt.") && text.contains("Please read"),
        "{text}"
    );
    assert!(!text.contains("Published panel") && !text.contains("button-success"));
    assert!(!text.contains("Subscription"));
    for expected in [
        "Mail Components: https://origin.example.test",
        "Support team: https://help.example.test",
        "Regional office",
        "Standalone note",
        "© 2029 Mail Components. Tous droits réservés.",
    ] {
        assert!(text.contains(expected), "{text}");
    }

    let custom = root.0.join("custom-mail/html");
    std::fs::create_dir_all(custom.join("themes")).unwrap();
    std::fs::write(
        custom.join("layout.blade.html"),
        "<html><body><header>Configured layout</header>{!! $slot !!}</body></html>",
    )
    .unwrap();
    std::fs::write(custom.join("themes/default.css"), "h1 { color: #654321; }").unwrap();
    config["mail"]["markdown"] = json!({"paths":["custom-mail"]});
    config["app"]["locale"] = json!("en");
    std::fs::write(&path, config.to_string()).unwrap();
    std::fs::write(&text_layout, [0xff]).unwrap();
    std::fs::write(
        root.0.join("resources/views/plain-receipt.blade.html"),
        "Explicit plain text",
    )
    .unwrap();
    artisan(
        &root.0,
        &["fixture:send-mail", "smtp", "--markdown", "--plain-view"],
    )
    .await;

    let next: Json = reqwest::get(format!("{url}/messages"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let new_id = next["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["Subject"] == "Markdown receipt fixture" && message["ID"] != id)
        .unwrap()["ID"]
        .as_str()
        .unwrap();
    let configured: Json = reqwest::get(format!("{url}/message/{new_id}"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let html = configured["HTML"].as_str().unwrap();
    assert!(
        html.contains("Configured layout") && html.contains("#654321"),
        "{html}"
    );
    assert!(
        html.contains("© 2029 Mail Components. All rights reserved."),
        "{html}"
    );
    assert!(
        configured["Text"]
            .as_str()
            .unwrap()
            .starts_with("Explicit plain text")
    );

    artisan(&root.0, &["vendor:publish", "--tag=mail-views", "--force"]).await;
    assert_eq!(std::fs::read_to_string(&html_layout).unwrap(), stock);
    assert!(
        !std::fs::read_to_string(&published_panel)
            .unwrap()
            .contains("Published panel")
    );
    assert!(
        !std::fs::read_to_string(&text_layout)
            .unwrap()
            .contains("Published text")
    );
    config["mail"]["markdown"] = json!({"theme":"default"});
    config["app"]["locale"] = json!("fr");
    std::fs::write(&path, config.to_string()).unwrap();
    let markdown_view = root.0.join("resources/views/markdown-receipt.blade.html");
    std::fs::write(
        &markdown_view,
        r#"<x-mail::layout>
<x-slot:head><meta name="mail-layout-fixture" content="{{ $name }}"></x-slot:head>
<x-slot:header><x-mail::header :url="$portal">Account header</x-mail::header></x-slot:header>

# Layout receipt

<x-mail::button :url="$portal" color="green">View receipt</x-mail::button>

<x-slot:subcopy><x-mail::subcopy>Delivery terms.</x-mail::subcopy></x-slot:subcopy>
<x-slot:footer><x-mail::footer>Account footer</x-mail::footer></x-slot:footer>
</x-mail::layout>"#,
    )
    .unwrap();
    artisan(&root.0, &["fixture:send-mail", "smtp", "--markdown"]).await;
    let index: Json = reqwest::get(format!("{url}/messages"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let layout_id = index["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| {
            message["Subject"] == "Markdown receipt fixture"
                && message["ID"] != id
                && message["ID"] != new_id
        })
        .unwrap()["ID"]
        .as_str()
        .unwrap();
    let layout: Json = reqwest::get(format!("{url}/message/{layout_id}"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let html = layout["HTML"].as_str().unwrap();
    for expected in [
        "<html lang=\"fr\"",
        "<title>Mail Components</title>",
        "mail-layout-fixture",
        "content=\"<Sam>\"",
        "max-width: 600px",
        "max-width: 500px",
        "class=\"inner-body\"",
        "width=\"570\"",
        "#16a34a",
        "box-sizing: border-box",
        "Account header",
        "Layout receipt",
        "Delivery terms.",
        "Account footer",
    ] {
        assert!(html.contains(expected), "missing {expected}: {html}");
    }
    assert_eq!(html.matches("<html").count(), 1, "{html}");
    assert!(!html.contains("mail-render-"));
    let text = layout["Text"].as_str().unwrap();
    let sections = [
        "Account header",
        "Layout receipt",
        "Delivery terms.",
        "Account footer",
    ];
    assert!(
        sections
            .windows(2)
            .all(|pair| { text.find(pair[0]).unwrap() < text.find(pair[1]).unwrap() }),
        "{text}"
    );
    assert!(!text.contains("mail-layout-fixture"));

    std::fs::write(
        &markdown_view,
        "Outside\n\n<x-mail::layout>Inside</x-mail::layout>",
    )
    .unwrap();
    let mut fixture = openrust::testing::TestApp::create(|_| app_builder(&root.0)).unwrap();
    let result = fixture
        .artisan(["fixture:send-mail", "smtp", "--markdown"])
        .await;
    result.assert_exit_code(1);
    assert!(
        result
            .stderr
            .contains("The mail layout must wrap the entire view."),
        "{result:?}"
    );
}

#[tokio::test]
async fn artisan_mail_markdown_extensions_and_secured_echo_are_application_local() {
    let ports = std::env::var("TEST_SMTP_PORT")
        .ok()
        .zip(std::env::var("TEST_SMTP_HTTP_PORT").ok());
    let Some((smtp, http)) = ports else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let smtp = smtp.parse().unwrap();
    for secured in [true, false] {
        let root = fixture(None, None, Some(smtp));
        let path = root.0.join("config.json");
        let mut config: Json = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if secured {
            config["mail"]["markdown"] = json!({
                "secured_encoding":true,
                "extensions":["strikethrough","task_lists","footnotes","smart_punctuation"]
            });
        }
        std::fs::write(&path, config.to_string()).unwrap();
        let label = if secured {
            "Secured echo"
        } else {
            "Default echo"
        };
        let view = root.0.join("resources/views/markdown-receipt.blade.html");
        std::fs::write(
            &view,
            format!(
                r#"<x-mail::layout>
<x-slot:head><meta name="markdown-secured" content="{{{{ $name }}}}"></x-slot:head>

# {label}

{{{{ $markdown_text }}}}

`{{{{ $markdown_text }}}}`

"Quoted" ~~obsolete~~ [Open]({{{{ $portal }}}}) [Blocked]({{{{ $blocked_url }}}})[^terms]

- [x] Completed

[^terms]: Terms apply.
</x-mail::layout>"#
            ),
        )
        .unwrap();
        let mut fixture = openrust::testing::TestApp::create(|_| app_builder(&root.0)).unwrap();
        fixture
            .artisan([
                "fixture:send-mail",
                "smtp",
                "--markdown",
                "--markdown-options",
            ])
            .await
            .assert_successful();
    }
    let client = reqwest::Client::new();
    let api = format!("http://127.0.0.1:{http}/api/v1");
    let listing: Json = client
        .get(format!("{api}/messages"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut verified = 0;
    for row in listing["messages"].as_array().unwrap() {
        if row["Subject"] != "Markdown options fixture" {
            continue;
        }
        let id = row["ID"].as_str().unwrap();
        let receipt: Json = client
            .get(format!("{api}/message/{id}"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let html = receipt["HTML"].as_str().unwrap();
        let text = receipt["Text"].as_str().unwrap();
        if html.contains("Secured echo") {
            assert_eq!(
                html.matches("[Literal](https://example.test/local) *marks*")
                    .count(),
                2
            );
            assert!(!html.contains("href=\"https://example.test/local"));
            assert!(html.contains("<del") && html.contains("obsolete"));
            assert!(html.contains("checkbox") && html.contains("footnote-reference"));
            assert!(html.contains("“Quoted”") && html.contains("step=1&amp;code=2"));
            assert!(html.contains("content=\"<Sam>\"") && !html.contains("orecho"));
            assert!(text.contains("[Literal](https://example.test/local) *marks*"));
            assert!(text.contains("[x] Completed") && text.contains("[^terms]: Terms apply."));
        } else if html.contains("Default echo") {
            assert!(html.contains("href=\"https://example.test/local"));
            assert!(html.contains("~~obsolete~~") && !html.contains("checkbox"));
            assert!(html.contains("[^terms]") && !html.contains("footnote-reference"));
        } else {
            continue;
        }
        assert!(!html.contains("javascript:"));
        verified += 1;
    }
    assert_eq!(verified, 2);

    let root = fixture(None, None, None);
    let path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["mail"]["markdown"] = json!({"extensions":["unknown"]});
    std::fs::write(&path, config.to_string()).unwrap();
    let mut fixture = openrust::testing::TestApp::create(|_| app_builder(&root.0)).unwrap();
    let result = fixture
        .artisan(["fixture:send-mail", "array", "--markdown"])
        .await;
    result.assert_exit_code(1);
    assert!(
        result
            .stderr
            .contains("Unsupported mail.markdown.extensions"),
        "{result:?}"
    );
}

#[tokio::test]
async fn markdown_mailable_selects_theme_for_immediate_and_queued_delivery() {
    let services = (
        std::env::var("TEST_DELIVERY_MYSQL_URL"),
        std::env::var("TEST_REDIS_PORT"),
        std::env::var("TEST_SMTP_PORT"),
        std::env::var("TEST_SMTP_HTTP_PORT"),
    );
    let (Ok(mysql), Ok(redis), Ok(smtp), Ok(http)) = services else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let root = fixture(
        Some(redis.parse().unwrap()),
        Some(&mysql),
        Some(smtp.parse().unwrap()),
    );
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["mail"]["markdown"] = json!({"theme":"application"});
    std::fs::write(&config_path, config.to_string()).unwrap();
    let theme_directory = root.0.join("resources/views/vendor/mail/html/themes");
    std::fs::create_dir_all(&theme_directory).unwrap();
    for (name, color) in [("application", "#179abc"), ("receipt", "#8934ab")] {
        std::fs::write(
            theme_directory.join(format!("{name}.css")),
            format!("h1 {{color: {color}}}"),
        )
        .unwrap();
    }
    std::fs::write(
        root.0.join("resources/views/markdown-receipt.blade.html"),
        "# Mailable theme contract\n\n![Receipt logo]({{ $logo }})",
    )
    .unwrap();
    std::fs::write(
        root.0.join("resources/views/plain-receipt.blade.html"),
        "Unstyled receipt text",
    )
    .unwrap();
    let mut app = app(&root.0);
    app.boot().await.unwrap();
    let db = setup(&app).await;
    let queue = app.container().make::<QueueManager>().unwrap();
    let connections = ["database", "redis"];
    app.call(
        Callback::new(&[], move |_| async move {
            for theme in [Some("receipt"), None, Some("")] {
                Mail::to("theme@example.test")
                    .unwrap()
                    .send_now(&MarkdownReceipt {
                        plain_view: true,
                        options_fixture: true,
                        theme: theme.map(str::to_owned),
                        inline: true,
                    })
                    .await
                    .unwrap();
            }
            let missing = Mail::to("theme@example.test")
                .unwrap()
                .send_now(&MarkdownReceipt {
                    plain_view: true,
                    options_fixture: true,
                    theme: Some("missing".into()),
                    inline: true,
                })
                .await
                .err()
                .unwrap();
            assert!(
                missing
                    .to_string()
                    .contains("Markdown mail theme was not found")
            );
            for connection in connections {
                let dispatch = Mail::to("theme@example.test")
                    .unwrap()
                    .queue(
                        &MarkdownReceipt {
                            plain_view: true,
                            options_fixture: true,
                            theme: Some("receipt".into()),
                            inline: true,
                        },
                        DispatchOptions {
                            connection: Some(connection.into()),
                            queue: Some("mail-theme".into()),
                            ..Default::default()
                        },
                        None,
                    )
                    .await
                    .unwrap();
                assert!(dispatch.is_some());
            }
            Ok(())
        }),
        Default::default(),
    )
    .await
    .unwrap();
    for connection in connections {
        let connection_queue = queue.connection(Some(connection)).unwrap();
        assert_eq!(connection_queue.size(Some("mail-theme")).await.unwrap(), 1);
        artisan(
            &root.0,
            &[
                "queue:work",
                connection,
                "--queue=mail-theme",
                "--stop-when-empty",
                "--sleep=0",
            ],
        )
        .await;
        assert_eq!(connection_queue.size(Some("mail-theme")).await.unwrap(), 0);
    }
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);

    let api = format!("http://127.0.0.1:{http}/api/v1");
    let listing: Json = reqwest::get(format!("{api}/messages"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut overrides = 0;
    let mut defaults = 0;
    for row in listing["messages"].as_array().unwrap() {
        if row["Subject"] != "Markdown options fixture" {
            continue;
        }
        let id = row["ID"].as_str().unwrap();
        let message: Json = reqwest::get(format!("{api}/message/{id}"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let html = message["HTML"].as_str().unwrap();
        if !html.contains("Mailable theme contract") {
            continue;
        }
        let raw = reqwest::get(format!("{api}/message/{id}/raw"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        for marker in [
            "multipart/mixed",
            "multipart/alternative",
            "multipart/related",
            "Content-ID: <logo@images.example.test>",
            "Content-Disposition: inline",
            "image/png",
            "cid:logo@images.example.test",
            "receipt.txt",
        ] {
            assert!(raw.contains(marker), "{marker}: {raw}");
        }
        assert_eq!(
            message["Text"].as_str().unwrap().trim(),
            "Unstyled receipt text"
        );
        match (html.contains("#8934ab"), html.contains("#179abc")) {
            (true, false) => overrides += 1,
            (false, true) => defaults += 1,
            _ => panic!("Expected exactly one theme: {html}"),
        }
    }
    assert_eq!((overrides, defaults), (3, 2));
    drop_delivery_tables(&db).await;
}

#[tokio::test]
async fn notification_templates_preview_over_http_without_delivering() {
    let root = fixture(None, None, None);
    let views = root.0.join("resources/views");
    for (name, body) in [
        ("notice-html", "<strong>HTML {{ $customer }}</strong>"),
        ("notice-text", "Text {{ $customer }}"),
        ("notice-markdown", "# Markdown {{ $customer }}"),
        ("notice-template", "# Custom template"),
    ] {
        std::fs::write(views.join(format!("{name}.blade.html")), body).unwrap();
    }
    let themes = views.join("mail");
    std::fs::create_dir_all(&themes).unwrap();
    std::fs::write(
        themes.join("notice-accent.blade.html"),
        "h1 { color: #123abc; }",
    )
    .unwrap();
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "notification-preview").await;
    for (kind, media_type, body) in [
        (
            "html",
            "text/html; charset=utf-8",
            "<strong>HTML Beta</strong>",
        ),
        ("text", "text/plain; charset=utf-8", "Text Acme"),
        ("markdown", "text/html; charset=utf-8", "Markdown Acme"),
        ("template", "text/html; charset=utf-8", "Custom template"),
    ] {
        let response = reqwest::get(format!("{url}/{kind}"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(response.headers()[http::header::CONTENT_TYPE], media_type);
        let rendered = response.text().await.unwrap();
        assert!(rendered.contains(body), "{rendered}");
        if kind == "markdown" {
            assert!(rendered.contains("#123abc"), "{rendered}");
        }
    }
    assert_eq!(
        reqwest::get(format!("{url}/missing"))
            .await
            .unwrap()
            .status(),
        http::StatusCode::INTERNAL_SERVER_ERROR
    );
    server.abort();
}

#[tokio::test]
async fn formatted_notification_mail_renders_over_http_and_publishes_the_view() {
    let root = fixture(None, None, None);
    std::fs::create_dir_all(root.0.join("lang")).unwrap();
    std::fs::write(
        root.0.join("lang/fr.json"),
        r#"{"Whoops!":"Oups !","Regards,":"Cordialement,"}"#,
    )
    .unwrap();
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "notification-format").await;
    let values: Json = reqwest::get(url)
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let html = values["html"].as_str().unwrap();
    for marker in [
        "Hello &lt;Sam&gt;",
        "First line continued",
        "button-error",
        "https://example.test/invoice?src=mail&amp;ref=1",
        "If you're having trouble",
        "Sincerely, Finance",
    ] {
        assert!(html.contains(marker), "{marker}: {html}");
    }
    assert!(!html.contains("hidden"));
    let localized = values["localized"].as_str().unwrap();
    assert!(localized.contains("Oups !") && localized.contains("Cordialement,"));
    assert!(!localized.contains("&lt;br&gt;"));
    assert!(
        values["success"]
            .as_str()
            .unwrap()
            .contains("button-success")
    );
    server.abort();

    let published = root
        .0
        .join("resources/views/vendor/notifications/email.blade.html");
    assert!(!published.exists());
    artisan(&root.0, &["vendor:publish", "--tag=notification-views"]).await;
    assert!(
        std::fs::read_to_string(&published)
            .unwrap()
            .contains("$introLines")
    );
    std::fs::write(&published, "# Overridden notification email").unwrap();
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], |_| async {
                let html = Mail::render(&MailMessage::new()).await.unwrap();
                assert!(html.contains("Overridden notification email"));
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn mailable_content_assertions_render_without_delivering_mail() {
    let root = fixture(None, None, None);
    let views = root.0.join("resources/views");
    for (name, body) in [
        (
            "assertion-html",
            "<span>{{ $locale }}</span> {{ $name }} caf&eacute; final",
        ),
        ("assertion-text", "Plain {{ $locale }} receipt"),
        ("assertion-markdown", "# Markdown proof"),
    ] {
        std::fs::write(views.join(format!("{name}.blade.html")), body).unwrap();
    }
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "mail-assertions").await;
    let response = reqwest::get(url).await.unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert!(status.is_success(), "{status} {body}");
    assert_eq!(
        serde_json::from_str::<Json>(&body).unwrap(),
        json!({"asserted":true})
    );
    server.abort();
}

#[tokio::test]
async fn mailable_preview_renders_body_over_http_without_resolving_delivery() {
    struct PreviewMail(Content);

    impl Mailable for PreviewMail {
        fn inline_attachments(&self) -> MailResult<Vec<InlineAttachment>> {
            assert!(self.0.view.is_some() || self.0.markdown.is_some() || self.0.html.is_some());
            Ok(vec![inline_logo()])
        }

        fn envelope(&self) -> MailResult<Envelope> {
            panic!("Preview must not prepare an envelope");
        }

        fn content(&self) -> MailResult<Content> {
            assert_eq!(Lang::get_locale().unwrap(), "fr");
            Ok(self.0.clone())
        }

        fn locale(&self) -> Option<&str> {
            Some("fr")
        }
    }

    fn markdown() -> PreviewMail {
        PreviewMail(Content {
            markdown: Some("preview".into()),
            text_view: Some("unavailable-text-view".into()),
            theme: Some("preview".into()),
            with: [("name".into(), json!("<Client>").into())]
                .into_iter()
                .collect(),
            ..Default::default()
        })
    }

    fn html_preview(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { markdown().to_response().await })
    }

    fn text_preview(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            PreviewMail(Content {
                text: Some("<Client>".into()),
                ..Default::default()
            })
            .to_response()
            .await
        })
    }

    fn html_cid_preview(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            PreviewMail(Content {
                html: Some(concat!(
                    "<!-- <img src='cid:logo@images.example.test'> -->",
                    "<textarea><img src='cid:logo@images.example.test'></textarea>",
                    "<img alt=logo data-src='cid:logo@images.example.test' SRC=CID:logo@images.example.test>",
                    "<img alt=missing src='cid:missing@images.example.test'>",
                ).into()),
                ..Default::default()
            }).to_response().await
        })
    }

    fn missing_preview(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            PreviewMail(Content {
                view: Some("unavailable-view".into()),
                ..Default::default()
            })
            .to_response()
            .await
        })
    }

    let root = fixture(None, None, None);
    let path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["mail"]["default"] = json!("invalid");
    std::fs::write(path, config.to_string()).unwrap();
    std::fs::create_dir(root.0.join("lang")).unwrap();
    std::fs::write(
        root.0.join("lang/fr.json"),
        r#"{"All rights reserved.":"Tous droits réservés."}"#,
    )
    .unwrap();
    let themes = root.0.join("resources/views/vendor/mail/html/themes");
    std::fs::create_dir_all(&themes).unwrap();
    std::fs::write(themes.join("preview.css"), "h1 { color: #217a4b; }").unwrap();
    std::fs::write(
        root.0.join("resources/views/preview.blade.html"),
        "<x-mail::message>\n# Preview {{ $name }}\n\n![Preview logo](cid:logo@images.example.test)\n</x-mail::message>",
    )
    .unwrap();
    let mut kernel = Kernel::new(
        app_builder(&root.0)
            .with_route_files(Routing::default().web(|| {
                Route::get("/preview", html_preview)?;
                Route::get("/preview-text", text_preview)?;
                Route::get("/preview-cid", html_cid_preview)?;
                Route::get("/preview-missing", missing_preview)?;
                Ok(())
            }))
            .create(),
    );
    kernel.bootstrap().await.unwrap();
    kernel
        .get_application()
        .call(
            Callback::new(&[], |_| async {
                let html = markdown().render().await.unwrap();
                assert!(html.contains("Tous droits réservés."));
                assert_eq!(Lang::get_locale().unwrap(), "en");
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();

    let (url, server) = serve_fixture_http(kernel, "preview").await;
    let html = reqwest::get(&url)
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        html.headers()[http::header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let html = html.text().await.unwrap();
    for expected in [
        "lang=\"fr\"",
        "#217a4b",
        "&lt;Client&gt;",
        "Tous droits réservés.",
        "src=\"data:image/png;base64,iVBORw0KGgo",
    ] {
        assert!(html.contains(expected), "{html}");
    }
    let text = reqwest::get(format!("{url}-text"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        text.headers()[http::header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    assert_eq!(text.text().await.unwrap(), "<Client>");
    let cid_preview = reqwest::get(format!("{url}-cid"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(cid_preview.matches("data:image/png;base64,").count(), 1);
    assert!(cid_preview.contains("SRC=\"data:image/png;base64,"));
    assert!(cid_preview.contains("data-src='cid:logo@images.example.test'"));
    assert!(cid_preview.contains("src='cid:missing@images.example.test'"));
    let missing = reqwest::get(format!("{url}-missing")).await.unwrap();
    assert_eq!(missing.status(), 500);
    server.abort();
}

#[tokio::test]
async fn mailable_preview_resolves_only_referenced_typed_images() {
    use openrust::mail::{Attachment as TypedAttachment, Message};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LOCAL_CID: &str = "<img src='cid:local'>";
    const LOCAL_DATA: &str = "<img src='data:image/png;base64,AAEC'>";

    struct BuiltPreview;

    impl Mailable for BuiltPreview {
        fn build(&self) -> openrust::Result<Message> {
            Ok(Message::new()
                .html(LOCAL_CID)
                .embed("local", TypedAttachment::from_path("preview.png")))
        }
    }

    fn preview(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        let path = request.path();
        let remote = Config::string("fixture.attachment_url").unwrap();
        let message = match path {
            "/typed-preview" => Message::new()
                .html(concat!(
                    "<img src='cid:local'><img src='cid:remote'>",
                    "<img data-src='cid:unused' src='cid:undeclared'>",
                    "<!-- <img src='cid:unused'> -->",
                ))
                .attach(TypedAttachment::from_path("missing-regular.txt"))
                .embed("local", TypedAttachment::from_path("preview.png"))
                .embed("remote", TypedAttachment::from_url(remote))
                .embed("unused", TypedAttachment::from_path("missing-image.png")),
            "/typed-preview-duplicate" => Message::new()
                .html("<img src=\"cid:duplicate\">")
                .embed("duplicate", TypedAttachment::from_path("preview.png"))
                .embed("duplicate", TypedAttachment::from_path("preview.png")),
            "/typed-preview-missing" => Message::new()
                .html("<img src=\"cid:missing\">")
                .embed("missing", TypedAttachment::from_path("missing-image.png")),
            _ => Message::new()
                .text("cid:missing")
                .embed("missing", TypedAttachment::from_path("missing-image.png")),
        };
        Box::pin(async move { message.to_response().await })
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let downloads = Arc::new(AtomicUsize::new(0));
    let images = axum::Router::new().route(
        "/reports/preview.png",
        axum::routing::get({
            let downloads = downloads.clone();
            move || async move {
                downloads.fetch_add(1, Ordering::Relaxed);
                ([(http::header::CONTENT_TYPE, "image/png")], [3, 4, 5])
            }
        }),
    );
    let image_server = tokio::spawn(async move { axum::serve(listener, images).await });
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"]["attachment_port"] = json!(address.port());
    config["fixture"]["attachment_url"] = json!(format!("https://{address}/reports/preview.png"));
    config["mail"]["default"] = json!("invalid");
    std::fs::write(config_path, config.to_string()).unwrap();
    std::fs::write(root.0.join("preview.png"), [0, 1, 2]).unwrap();

    let mut kernel = Kernel::new(
        app_builder(&root.0)
            .with_route_files(Routing::default().web(|| {
                for route in [
                    "/typed-preview",
                    "/typed-preview-duplicate",
                    "/typed-preview-missing",
                    "/typed-preview-text",
                ] {
                    Route::get(route, preview)?;
                }
                Ok(())
            }))
            .create(),
    );
    kernel.bootstrap().await.unwrap();
    kernel
        .get_application()
        .call(
            Callback::new(&[], |_| async {
                assert_eq!(BuiltPreview.render().await.unwrap(), LOCAL_DATA);
                BuiltPreview.assert_see_in_html(LOCAL_DATA, false).await;
                assert_eq!(
                    openrust::mail::render(BuiltPreview).unwrap().html(),
                    Some(LOCAL_CID)
                );
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    let (url, server) = serve_fixture_http(kernel, "typed-preview").await;
    let response = reqwest::get(&url)
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        response.headers()[http::header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let html = response.text().await.unwrap();
    for fragment in [
        LOCAL_DATA,
        "<img src='data:image/png;base64,AwQF'>",
        "<img data-src='cid:unused' src='cid:undeclared'>",
        "<!-- <img src='cid:unused'> -->",
    ] {
        assert!(html.contains(fragment), "{fragment}: {html}");
    }
    assert_eq!(downloads.load(Ordering::Relaxed), 1);

    let text = reqwest::get(format!("{url}-text"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        text.headers()[http::header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    assert_eq!(text.text().await.unwrap(), "cid:missing");
    for suffix in ["-duplicate", "-missing"] {
        let response = reqwest::get(format!("{url}{suffix}")).await.unwrap();
        assert_eq!(response.status(), 500, "{suffix}");
    }
    server.abort();
    image_server.abort();
}

struct ExplicitSenderReceipt;

impl Mailable for ExplicitSenderReceipt {
    fn envelope(&self) -> MailResult<Envelope> {
        Ok(Envelope {
            from: Some(Address::new("explicit@example.test").with_name("Order Desk")),
            ..Receipt.envelope()?
        })
    }

    fn content(&self) -> MailResult<Content> {
        Receipt.content()
    }
}

#[test]
fn typed_mail_sender_uses_the_environment_and_preserves_overrides() {
    use openrust::config::{Environment, mail::Mail as MailConfig};

    let env = Environment::from_iter([("APP_NAME", "Receipt Portal")]);
    assert_eq!(
        MailConfig::from_env(&env).from.name(),
        Some("Receipt Portal")
    );

    let env = Environment::from_iter([
        ("APP_NAME", "Receipt Portal"),
        ("MAIL_FROM_NAME", "Billing Desk"),
    ]);
    assert_eq!(MailConfig::from_env(&env).from.name(), Some("Billing Desk"));

    for missing in ["", "null", "(EMPTY)", "\"\""] {
        let env = Environment::from_iter([
            ("APP_NAME", "\"Receipt Portal\""),
            ("MAIL_FROM_NAME", missing),
            ("MAIL_FROM_ADDRESS", missing),
        ]);
        let sender = MailConfig::from_env(&env).from;
        assert_eq!(sender.name(), Some("Receipt Portal"));
        assert_eq!(sender.email(), "hello@example.com");
    }
}

#[tokio::test]
#[ignore = "Requires a dedicated SMTP server configured for this test"]
async fn smtp_delivery_fixture() {
    let url = std::env::var("SMTP_FIXTURE_URL").expect("SMTP fixture URL");
    let rejection = std::env::var_os("SMTP_FIXTURE_REJECT").is_some();
    let expected_error = std::env::var("SMTP_FIXTURE_ERROR")
        .unwrap_or_else(|_| "SMTP connection or protocol failed".into());
    let root = fixture(None, None, None);
    let path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["app"]["name"] = json!("Receipt Portal");
    let mail_env = [("APP_NAME", "Receipt Portal".to_owned())]
        .into_iter()
        .chain(
            std::env::var("SMTP_FIXTURE_FROM_NAME")
                .ok()
                .map(|name| ("MAIL_FROM_NAME", name)),
        )
        .collect();
    config["mail"]["from"]["name"] =
        json!(openrust::config::mail::Mail::from_env(&mail_env).from.name);
    let explicit = std::env::var_os("SMTP_FIXTURE_EXPLICIT_FROM").is_some();
    config["mail"]["default"] = json!("smtp");
    config["mail"]["mailers"]["smtp"] = json!({"transport":"smtp","url":url,"timeout":3});
    std::fs::write(&path, config.to_string()).unwrap();
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], move |_| async move {
                let message: &dyn Mailable = if explicit {
                    &ExplicitSenderReceipt
                } else {
                    &Receipt
                };
                let result = Mail::to("recipient@example.test")
                    .unwrap()
                    .send_now(message)
                    .await;
                if rejection {
                    let error = result
                        .err()
                        .expect("SMTP delivery must be rejected")
                        .to_string();
                    assert!(error.contains(&expected_error), "{error}");
                    assert!(!error.contains("fixture-secret"));
                } else {
                    result.unwrap();
                }
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Spawned by the notification queue tests"]
async fn artisan_mail_fixture() {
    let root = PathBuf::from(std::env::var_os("MAIL_TEST_ROOT").unwrap());
    let args: Vec<String> =
        serde_json::from_str(&std::env::var("MAIL_TEST_ARGS").unwrap()).unwrap();
    let markdown = args.iter().any(|arg| arg == "--markdown");
    let args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
    if markdown {
        let mut fixture = openrust::testing::TestApp::create(|_| app_builder(&root)).unwrap();
        fixture.travel_to(Date::from_utc(
            "2030-01-01T01:00:00Z".parse().unwrap(),
            jiff::tz::TimeZone::UTC,
        ));
        let result = fixture.artisan(args).await;
        result.assert_successful();
        print!("{}", result.stdout);
    } else {
        assert_eq!(app(&root).handle_command(&args).await.unwrap(), 0);
    }
}

async fn artisan(root: &Path, args: &[&str]) -> String {
    let output = tokio::time::timeout(
        Duration::from_secs(15),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "artisan_mail_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("MAIL_TEST_ROOT", root)
            .env("MAIL_TEST_ARGS", serde_json::to_string(args).unwrap())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn user() -> User {
    User {
        address: "notify@example.test",
        route: DatabaseRoute {
            connection: None,
            model_type: "users".into(),
            key: DatabaseKey::String("01-user".into()),
        },
    }
}

async fn drop_delivery_tables(db: &openrust::database::Connection) {
    for table in ["notifications", "jobs", "failed_jobs"] {
        db.get_schema_builder().drop_if_exists(table).await.unwrap();
    }
}

fn delivery_mysql() -> Option<String> {
    std::env::var("TEST_DELIVERY_MYSQL_URL").ok()
}

async fn setup(app: &Application) -> openrust::database::Connection {
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    drop_delivery_tables(&db).await;
    let mut schema = db.get_schema_builder();
    schema
        .create("notifications", |table| {
            DatabaseNotification::schema(table, |table| {
                table.string("notifiable_id", 100);
            })
        })
        .await
        .unwrap();
    schema
        .create("jobs", |table| {
            table.id();
            table.string("queue", 255).index();
            table.long_text("payload");
            table.unsigned_integer("attempts");
            table.unsigned_integer("reserved_at").nullable();
            table.unsigned_integer("available_at");
            table.unsigned_integer("created_at");
        })
        .await
        .unwrap();
    schema
        .create("failed_jobs", |table| {
            table.id();
            table.string("uuid", 255).unique();
            for column in ["connection", "queue", "payload", "exception"] {
                table.long_text(column);
            }
            table.timestamp("failed_at", 0);
        })
        .await
        .unwrap();
    db
}

#[tokio::test]
async fn mail_composes_views_mime_headers_and_keeps_application_capture_isolated() {
    let root = fixture(None, None, None);
    let mut first = app(&root.0);
    let mut second = app(&root.0);
    first.boot().await.unwrap();
    second.boot().await.unwrap();
    first
        .call(
            Callback::new(&[], |_| async {
                let sent = Mail::to("to@example.test")
                    .unwrap()
                    .cc("cc@example.test")
                    .bcc("blind@example.test")
                    .send_now(&Receipt)
                    .await
                    .unwrap();
                assert_eq!(
                    sent.as_ref()
                        .expect("邮件未被取消")
                        .message
                        .recipients()
                        .len(),
                    3
                );
                let mime =
                    String::from_utf8(sent.expect("邮件未被取消").message.formatted()).unwrap();
                for value in [
                    "Order receipt",
                    "plain receipt",
                    "&lt;Sam&gt;",
                    "multipart/alternative",
                    "attachment",
                    "receipt.txt",
                    "X-Receipt: R123",
                ] {
                    assert!(mime.contains(value), "{value}: {mime}");
                }
                assert!(!mime.contains("blind@example.test"));
                assert_eq!(Mail::mailer(None).unwrap().sent().unwrap().len(), 1);
                assert!(Mail::mailer(Some("log")).is_ok());
                let error = Mail::mailer(Some("invalid")).err().unwrap().to_string();
                assert!(error.contains("Invalid SMTP URL") && !error.contains("secret-marker"));
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    second
        .call(
            Callback::new(&[], |_| async {
                assert!(Mail::mailer(None).unwrap().sent().unwrap().is_empty());
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn database_notification_is_polymorphic_localized_and_cancellable() {
    let mysql = delivery_mysql();
    let root = fixture(None, mysql.as_deref(), None);
    let mut app = app(&root.0);
    app.boot().await.unwrap();
    let db = setup(&app).await;
    app.call(
        Callback::new(&[], |_| async {
            let user = user();
            let records = Arc::new(Mutex::new(Vec::new()));
            let listener = Arc::new(ListenerProbe {
                records: records.clone(),
                deny: false,
            });
            for name in ["NotificationSending", "NotificationSent"] {
                Event::listen(name, listener.clone(), Delivery::Sync).unwrap();
            }
            Notification::send(&[&user], &Payment { queued: false })
                .await
                .unwrap();
            let id = {
                let records = records.lock().unwrap();
                assert_eq!(records.len(), 4);
                assert!(records.iter().all(|record| record.2 == records[0].2));
                records[0].2.clone()
            };
            let mut stored = user.route.find(&id).await.unwrap().unwrap();
            assert_eq!(stored.data, json!({"paid":true}));
            assert_eq!(stored.kind, "payment.received");
            assert!(stored.unread());
            stored.mark_as_read().await.unwrap();
            assert!(!user.route.find(&id).await.unwrap().unwrap().unread());
            stored.mark_as_unread().await.unwrap();
            assert!(user.route.find(&id).await.unwrap().unwrap().unread());
            let sent = Mail::mailer(None).unwrap().sent().unwrap();
            assert!(
                String::from_utf8_lossy(&sent[0].message.formatted())
                    .contains("Payment confirmation (fr)")
            );
            assert_eq!(Lang::get_locale().unwrap(), "en");
            Event::listen(
                "NotificationSending",
                Arc::new(ListenerProbe {
                    records,
                    deny: true,
                }),
                Delivery::Sync,
            )
            .unwrap();
            Notification::send_now(&[&user], &Payment { queued: true }, Some(&["mail"]))
                .await
                .unwrap();
            assert_eq!(Mail::mailer(None).unwrap().sent().unwrap().len(), 1);
            Ok(())
        }),
        Default::default(),
    )
    .await
    .unwrap();
    if mysql.is_some() {
        drop_delivery_tables(&db).await;
    }
}

async fn queued(redis: Option<u16>, mysql: Option<&str>, smtp: Option<u16>) {
    use openrust::time::ToSpan;
    let root = fixture(redis, mysql, smtp);
    let mut app = app(&root.0);
    app.boot().await.unwrap();
    let db = setup(&app).await;
    if let Ok(driver) = std::env::var("TEST_DELIVERY_DRIVER") {
        assert_eq!(db.get_driver_name(), driver);
    }
    let manager = app.container().make::<QueueManager>().unwrap();
    let queue = manager.connection(None).unwrap();
    app.call(
        Callback::new(&[], |_| async {
            let user = user();
            let notifications = Notification::get_facade_root().unwrap();
            let mut transaction = Db::begin_transaction().await.unwrap();
            notifications
                .send_in_transaction(&[&user], &Payment { queued: true }, Some(&mut transaction))
                .await
                .unwrap();
            transaction.roll_back(None).await.unwrap();
            let mut transaction = Db::begin_transaction().await.unwrap();
            notifications
                .send_in_transaction(
                    &[&user],
                    &DelayedPayment(3.seconds().into()),
                    Some(&mut transaction),
                )
                .await
                .unwrap();
            Mail::to("receipt@example.test")
                .unwrap()
                .queue(
                    &Receipt,
                    DispatchOptions {
                        queue: Some("mail".into()),
                        after_commit: Some(true),
                        ..Default::default()
                    }
                    .delay(3.seconds()),
                    Some(&mut transaction),
                )
                .await
                .unwrap();
            transaction.commit().await.unwrap();
            Ok(())
        }),
        Default::default(),
    )
    .await
    .unwrap();
    assert_eq!(queue.size(Some("mail")).await.unwrap(), 2);
    assert_eq!(queue.size(Some("database")).await.unwrap(), 1);
    assert_eq!(queue.delayed_size(Some("mail")).await.unwrap(), Some(2));
    assert_eq!(queue.delayed_size(Some("database")).await.unwrap(), Some(1));
    assert_eq!(queue.pending_size(Some("mail")).await.unwrap(), Some(0));
    assert_eq!(queue.pending_size(Some("database")).await.unwrap(), Some(0));
    tokio::time::sleep(Duration::from_secs(3)).await;
    let connection = if redis.is_some() { "redis" } else { "database" };
    artisan(
        &root.0,
        &[
            "queue:work",
            connection,
            "--queue=mail,database",
            "--stop-when-empty",
            "--sleep=0",
        ],
    )
    .await;
    assert_eq!(queue.size(Some("mail")).await.unwrap(), 0);
    assert_eq!(queue.size(Some("database")).await.unwrap(), 0);
    assert_eq!(
        db.table("notifications").count_column("*").await.unwrap(),
        1
    );
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(
        db.table("notifications")
            .value_untyped("notifiable_id")
            .await
            .unwrap(),
        Value::Text("01-user".into())
    );
    if smtp.is_some()
        && let Ok(port) = std::env::var("TEST_SMTP_HTTP_PORT")
    {
        let api = format!("http://127.0.0.1:{port}/api/v1");
        let listing: Json = reqwest::get(format!("{api}/messages"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let payment = listing["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["Subject"] == "Payment confirmation (fr)")
            .expect("queued notification delivered to Mailpit");
        let id = payment["ID"].as_str().unwrap();
        let message: Json = reqwest::get(format!("{api}/message/{id}"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(message["HTML"].as_str().unwrap().contains("button-primary"));
        assert!(
            message["HTML"]
                .as_str()
                .unwrap()
                .contains("Thank you for your payment")
        );
        assert!(
            message["Text"]
                .as_str()
                .unwrap()
                .contains("https://example.test/payments/1")
        );
    }
    if mysql.is_some() {
        drop_delivery_tables(&db).await;
    }
}

async fn serve_fixture_http(
    kernel: Kernel,
    route: &str,
) -> (String, tokio::task::JoinHandle<Result<(), std::io::Error>>) {
    use axum::{Router, extract::State};

    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        let (parts, body) = request.into_parts();
        let (parts, body) = kernel
            .handle(&mut Request::from_parts(parts, body))
            .await
            .into_parts();
        axum::response::Response::from_parts(parts, body)
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/{}", listener.local_addr().unwrap(), route);
    let server = tokio::spawn(
        axum::serve(
            listener,
            Router::new()
                .fallback(transport)
                .with_state(Arc::new(kernel)),
        )
        .into_future(),
    );
    (url, server)
}

#[tokio::test]
async fn http_on_demand_notification_broadcasts_from_an_artisan_worker() {
    let Ok(mysql) = std::env::var("TEST_DELIVERY_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let root = fixture(None, Some(&mysql), None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    let log_path = root.0.join("notification.log");
    config["broadcasting"] = json!({"default":"log"});
    config["logging"] = json!({"default":"single","channels":{"single":{"driver":"single","path":log_path,"level":"info"}}});
    std::fs::write(config_path, config.to_string()).unwrap();

    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let application = kernel.get_application();
    let db = setup(application).await;
    let queue = application
        .container()
        .make::<QueueManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let mailer = application
        .container()
        .make::<openrust::mail::MailManager>()
        .unwrap()
        .mailer(None)
        .unwrap();

    let (url, server) = serve_fixture_http(kernel, "notify").await;
    let response = reqwest::get(url).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.json::<Json>().await.unwrap(),
        json!({"accepted":true})
    );
    let sent = mailer.sent().unwrap();
    assert_eq!(sent[0].message.recipients(), ["ondemand@example.test"]);
    assert_eq!(
        db.table("notifications").count_column("*").await.unwrap(),
        0
    );
    assert_eq!(
        queue.size(Some("broadcast-notifications")).await.unwrap(),
        1
    );

    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=broadcast-notifications",
            "--stop-when-empty",
            "--sleep=0",
        ],
    )
    .await;
    assert_eq!(
        queue.size(Some("broadcast-notifications")).await.unwrap(),
        0
    );
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    let log = std::fs::read_to_string(log_path).unwrap();
    for expected in [
        "payment.notification",
        "private-payment.42",
        "payment.accepted",
        "\"id\"",
    ] {
        assert!(log.contains(expected), "{log}");
    }
    assert!(!log.contains("notice-fallback"));

    drop_delivery_tables(&db).await;
    server.abort();
}

#[tokio::test]
async fn mail_and_notification_fakes_are_application_local_over_http_and_artisan() {
    let root = fixture(None, None, None);
    let output = artisan(&root.0, &["fixture:assert-fakes"]).await;
    assert!(output.contains("mail and notification fakes verified"));

    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let container = kernel.get_application().container();
    let real_mailer = container
        .make::<openrust::mail::MailManager>()
        .unwrap()
        .mailer(None)
        .unwrap();
    let mail = container
        .make::<openrust::mail::MailManager>()
        .unwrap()
        .fake();
    let notifications = container
        .make::<openrust::notifications::ChannelManager>()
        .unwrap()
        .fake();
    let (url, server) = serve_fixture_http(kernel, "notify").await;
    let response = reqwest::get(url).await.unwrap();
    assert_eq!(response.status(), 200);
    notifications
        .assert_sent_on_demand_once(RoutedNotice.kind())
        .assert_sent_on_demand_matching(RoutedNotice.kind(), |entry| {
            entry.channels == ["mail", "broadcast"]
        });
    mail.assert_nothing_outgoing();
    assert!(real_mailer.sent().unwrap().is_empty());

    let mut independent = app(&root.0);
    independent.boot().await.unwrap();
    independent
        .call(
            Callback::new(&[], |_| async move {
                Mail::to("real@example.test")
                    .unwrap()
                    .send_now(&Receipt)
                    .await
                    .unwrap();
                assert_eq!(Mail::mailer(None).unwrap().sent().unwrap().len(), 1);
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    mail.assert_nothing_outgoing();
    server.abort();
}

#[tokio::test]
async fn artisan_checks_live_notification_guard_after_http_dispatch() {
    let Some(mysql) = delivery_mysql() else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let root = fixture(None, Some(&mysql), None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"] = json!({"guard_path": root.0});
    std::fs::write(config_path, config.to_string()).unwrap();
    let allow = root.0.join("allow");
    let deny = root.0.join("deny");
    std::fs::write(&deny, b"enabled").unwrap();

    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let application = kernel.get_application();
    let db = setup(application).await;
    let queue = application
        .container()
        .make::<QueueManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let (url, server) = serve_fixture_http(kernel, "guarded-notify").await;
    assert_eq!(reqwest::get(url).await.unwrap().status(), 202);
    assert_eq!(queue.size(Some("guarded")).await.unwrap(), 3);
    let Value::Text(payload) = db.table("jobs").value_untyped("payload").await.unwrap() else {
        panic!("expected serialized job payload");
    };
    let payload: Payload = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload.options().max_tries, Some(2));
    assert_eq!(
        db.table("notifications").count_column("*").await.unwrap(),
        0
    );

    std::fs::remove_file(&deny).unwrap();
    std::fs::write(&allow, b"enabled").unwrap();
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=guarded",
            "--stop-when-empty",
            "--sleep=0",
        ],
    )
    .await;
    assert_eq!(queue.size(Some("guarded")).await.unwrap(), 0);
    assert_eq!(
        db.table("notifications").count_column("*").await.unwrap(),
        1
    );
    assert_eq!(
        db.table("notifications").value_untyped("id").await.unwrap(),
        Value::Text(ALLOW_NOTICE.into())
    );
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);

    drop_delivery_tables(&db).await;
    server.abort();
}

#[tokio::test]
async fn http_and_artisan_use_custom_mailers_and_dispatch_delivery_events() {
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let trace_path = root.0.join("trace.log");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["mail"]["mailers"]["fixture"] = json!({"transport":"fixture","path":trace_path});
    config["fixture"] = json!({"mail_events_path":trace_path});
    std::fs::write(config_path, config.to_string()).unwrap();
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "mail-events").await;
    let response = reqwest::get(url).await.unwrap().error_for_status().unwrap();
    assert_eq!(
        response.json::<Json>().await.unwrap(),
        json!({"delivered":true,"blocked":true,"forced_blocked":true})
    );

    let output = artisan(&root.0, &["fixture:send-mail", "fixture"]).await;
    assert!(output.contains("accepted"));
    let trace = std::fs::read_to_string(trace_path).unwrap();
    assert_eq!(
        trace.lines().collect::<Vec<_>>(),
        [
            "sending http@example.test",
            "transport http@example.test",
            "sent http@example.test",
            "sending blocked@example.test",
            "sending blocked@example.test",
            "sending to@example.test",
            "transport to@example.test",
            "sent to@example.test",
        ]
    );
    server.abort();
}

#[tokio::test]
async fn artisan_worker_delivers_mail_and_notification_after_commit() {
    let database = std::env::var("TEST_DELIVERY_DATABASE_URL")
        .ok()
        .or_else(delivery_mysql);
    queued(None, database.as_deref(), None).await;
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_worker_uses_real_smtp_mysql_and_redis() {
    let redis = std::env::var("TEST_REDIS_PORT")
        .ok()
        .map(|value| value.parse().unwrap());
    let mysql = delivery_mysql();
    let smtp = std::env::var("TEST_SMTP_PORT")
        .ok()
        .map(|value| value.parse().unwrap());
    if std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_some() {
        assert!(redis.is_some() && mysql.is_some() && smtp.is_some());
    }
    if let (Some(redis), Some(mysql), Some(smtp)) = (redis, mysql, smtp) {
        queued(Some(redis), Some(&mysql), Some(smtp)).await;
    }
}

async fn advance_delivery_retry(db: &openrust::database::Connection, queue: &str, attempt: i64) {
    let released =
        "queue = ? AND attempts = ? AND reserved_at IS NULL AND available_at > created_at";
    let args = [Value::Text(queue.into()), Value::Integer(attempt)];
    assert_eq!(
        db.select(
            &format!(
                "SELECT id FROM {}jobs WHERE {released}",
                db.get_table_prefix()
            ),
            &args
        )
        .await
        .unwrap()
        .len(),
        1
    );
    db.statement(
        &format!(
            "UPDATE {}jobs SET available_at = 0 WHERE {released}",
            db.get_table_prefix()
        ),
        &args,
    )
    .await
    .unwrap();
}

#[test]
fn slack_configuration_masks_credentials_and_keeps_the_public_client_id() {
    use openrust::config::{Environment, slack::Slack};

    let env = Environment::from_iter([
        ("SLACK_BOT_TOKEN", "private-bot"),
        ("SLACK_BOT_USER_OAUTH_TOKEN", "private-legacy"),
        ("SLACK_SIGNING_SECRET", "private-signing"),
        ("SLACK_CLIENT_ID", "public-client"),
        ("SLACK_CLIENT_SECRET", "private-client"),
    ]);
    let config = Slack::try_from_env(&env).unwrap();
    assert_eq!(config.bot_token.as_deref(), Some("private-bot"));
    assert_eq!(config.signing_secret.as_deref(), Some("private-signing"));
    assert_eq!(config.client_secret.as_deref(), Some("private-client"));
    assert_eq!(config.timeout.as_secs(), 10);
    let debug = format!("{config:?}");
    assert!(debug.contains("public-client"));
    assert!(!debug.contains("private-"));
    assert_eq!(debug.matches("[redacted]").count(), 3);
}

#[cfg(any(unix, windows))]
#[test]
fn slack_configuration_rejects_non_unicode_credentials() {
    use openrust::config::{Environment, slack::Slack};
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt as _;
    #[cfg(windows)]
    use std::os::windows::ffi::OsStringExt as _;

    #[cfg(windows)]
    let invalid = OsString::from_wide(&[0xd800]);
    #[cfg(unix)]
    let invalid = OsString::from_vec(vec![0xff]);
    for key in [
        "SLACK_BOT_TOKEN",
        "SLACK_BOT_USER_OAUTH_TOKEN",
        "SLACK_SIGNING_SECRET",
        "SLACK_CLIENT_ID",
        "SLACK_CLIENT_SECRET",
    ] {
        let env = Environment::from_iter([(key, invalid.clone())]);
        assert!(
            Slack::try_from_env(&env)
                .unwrap_err()
                .to_string()
                .contains(key)
        );
    }
}

#[tokio::test]
async fn slack_bot_and_webhook_enforce_the_same_request_timeout() {
    use openrust::{notification::Slack, slack, support::facades::Config, testing::TestApp};

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let endpoint = axum::Router::new().route(
        "/{mode}",
        axum::routing::post(
            move |axum::extract::Path(mode): axum::extract::Path<String>| async move {
                tx.send(mode).unwrap();
                std::future::pending::<()>().await
            },
        ),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, endpoint).await.unwrap() });
    let mut fixture = TestApp::create(|builder| builder).unwrap();
    fixture.boot().await.unwrap();
    fixture
        .app()
        .scope(async {
            Config::set(
                "services.slack.notifications",
                json!({
                    "endpoint": format!("{base}/bot"),
                    "bot_user_oauth_token": "private-bot"
                }),
            )
            .unwrap();
            for (mode, route) in [
                ("bot", slack::Route::channel("C42")),
                ("hook", slack::Route::webhook(format!("{base}/hook"))),
            ] {
                for invalid in [json!(0), json!(-1), json!("1"), json!(1.5)] {
                    Config::set("services.slack.timeout", invalid).unwrap();
                    let error = Slack::send(route.clone(), slack::Message::new("test"))
                        .await
                        .unwrap_err();
                    assert!(error.to_string().contains("services.slack.timeout"));
                }
                assert!(rx.try_recv().is_err());
                Config::set("services.slack.timeout", json!(1)).unwrap();
                let error = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    Slack::send(route, slack::Message::new("test")),
                )
                .await
                .expect("未按配置超时")
                .unwrap_err()
                .to_string();
                assert_eq!(rx.try_recv().unwrap(), mode);
                assert!(error.contains("delivery status may be unknown"));
                assert!(!error.contains("private-bot") && !error.contains(&base));
            }
        })
        .await;
    server.abort();
}

#[tokio::test]
async fn slack_installation_checks_session_state_before_exchanging_the_code() {
    use http::StatusCode;
    use openrust::{
        contracts::session::Session as _,
        http::client::Response as ClientResponse,
        slack,
        support::facades::Http,
        testing::{MakesHttpRequests, TestApp},
    };

    fn callback(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let saved = request.session_mut()?.pull("slack_state");
            let query =
                url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
                    .collect::<std::collections::HashMap<_, _>>();
            let Some(state) = saved.as_ref().and_then(Json::as_str) else {
                return Ok(Response::empty(StatusCode::FORBIDDEN));
            };
            if query.get("state").map(|v| v.as_ref()) != Some(state) {
                return Ok(Response::empty(StatusCode::FORBIDDEN));
            }
            let Some(code) = query.get("code") else {
                return Ok(Response::empty(StatusCode::BAD_REQUEST));
            };
            let installed = slack::install(code).await.unwrap();
            assert_eq!(installed.bot_token, "private-bot-token");
            assert_eq!(installed.team_id, "T42");
            assert_eq!(installed.scopes, ["chat:write", "incoming-webhook"]);
            assert_eq!(installed.webhook.as_ref().unwrap().channel_id, "C42");
            let debug = format!("{installed:?}");
            assert!(!debug.contains("private-bot-token") && !debug.contains("private-webhook"));
            Ok(Response::empty(StatusCode::NO_CONTENT))
        })
    }

    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"key":"a".repeat(32)})),
                    ("session".into(), json!({"driver":"array"})),
                    (
                        "services".into(),
                        json!({"slack":{"client_id":"id+42","client_secret":"private&secret"}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/slack/callback", callback)?;
                Ok(())
            }))
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    app.scope(async {
        let link = slack::authorize_url("token& +", ["chat:write", "incoming-webhook"]).unwrap();
        let link = url::Url::parse(&link).unwrap();
        assert_eq!(link.origin().ascii_serialization(), "https://slack.com");
        assert_eq!(link.path(), "/oauth/v2/authorize");
        let fields = link.query_pairs().collect::<std::collections::HashMap<_, _>>();
        assert_eq!(fields["state"], "token& +");
        assert_eq!(fields["scope"], "chat:write,incoming-webhook");
        assert_eq!(fields["client_id"], "id+42");
        assert_eq!(fields.len(), 3);
        Http::prevent_stray_requests(true).unwrap();
        Http::fake(|request| {
            assert_eq!(request.method(), http::Method::POST);
            assert_eq!(request.url().as_str(), "https://slack.com/api/oauth.v2.access");
            assert_eq!(request.headers()["content-type"], "application/x-www-form-urlencoded");
            let fields = url::form_urlencoded::parse(request.body().unwrap().as_bytes().unwrap())
                .collect::<std::collections::HashMap<_, _>>();
            assert_eq!(fields["client_id"], "id+42");
            assert_eq!(fields["client_secret"], "private&secret");
            let body = match fields["code"].as_ref() {
                "code&+" => json!({"ok":true,"access_token":"private-bot-token","team":{"id":"T42"},
                    "scope":"chat:write,,incoming-webhook","incoming_webhook":{"channel_id":"C42","url":"https://example.test/private-webhook"}}),
                "rejected" => json!({"ok":false,"error":"private&secret"}),
                "missing" => json!({"ok":true}),
                _ => panic!("意外的授权码"),
            };
            Some(ClientResponse::from_json(StatusCode::OK, &body))
        }).unwrap();
    }).await;
    let path = "/slack/callback?state=token%26+%2B&code=code%26%2B";
    MakesHttpRequests::get(app, path).await.assert_status(403);
    MakesHttpRequests::get(app, path)
        .with_session(json!({"slack_state":"wrong"}))
        .await
        .assert_status(403)
        .assert_session_missing("slack_state");
    app.scope(async { Http::assert_sent_count(0).unwrap() })
        .await;
    MakesHttpRequests::get(app, path)
        .with_session(json!({"slack_state":"token& +"}))
        .await
        .assert_status(204)
        .assert_session_missing("slack_state");
    app.scope(async {
        for (code, reason) in [("rejected", "拒绝"), ("missing", "access_token")] {
            let error = slack::install(code).await.unwrap_err();
            assert!(error.to_string().contains(reason));
            assert!(!format!("{error:?}").contains("private&secret"));
        }
        Http::assert_sent_count(3).unwrap();
    })
    .await;
}

#[tokio::test]
async fn slack_bot_api_delivers_blocks_and_keeps_workspace_tokens_out_of_queue_plaintext() {
    use axum::response::IntoResponse as _;
    use std::sync::atomic::{AtomicBool, Ordering};

    let (Some(mysql), Ok(redis)) = (delivery_mysql(), std::env::var("TEST_REDIS_PORT")) else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let records = Arc::new(Mutex::new(Vec::new()));
    let fail_once = Arc::new(AtomicBool::new(true));
    let endpoint = axum::Router::new().route(
        "/api/{method}",
        axum::routing::post({
            let records = Arc::clone(&records);
            move |axum::extract::Path(method): axum::extract::Path<String>,
                  headers: http::HeaderMap,
                  body: axum::body::Bytes| {
                let records = Arc::clone(&records);
                let fail_once = Arc::clone(&fail_once);
                async move {
                    assert_eq!(method, "chat.postMessage");
                    assert_eq!(headers[http::header::CONTENT_TYPE], "application/json");
                    let auth = headers[http::header::AUTHORIZATION]
                        .to_str()
                        .unwrap()
                        .to_owned();
                    let payload: Json = serde_json::from_slice(&body).unwrap();
                    let text = payload["text"].as_str().unwrap().to_owned();
                    records.lock().unwrap().push((auth, payload));
                    if text == "redirect" {
                        return axum::response::Redirect::temporary("/api/unexpected")
                            .into_response();
                    }
                    let body = if text == "database" && fail_once.swap(false, Ordering::Relaxed) {
                        json!({"ok":false,"error":"ratelimited"})
                    } else if text == "reject" {
                        json!({"ok":false,"error":"fixture provider detail"})
                    } else if text == "malformed" {
                        json!({"unexpected":true})
                    } else {
                        json!({"ok":true,"channel":"C123","ts":"1710000000.001"})
                    };
                    (
                        [(http::header::CONTENT_TYPE, "application/json")],
                        body.to_string(),
                    )
                        .into_response()
                }
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    let provider = tokio::spawn(async move { axum::serve(socket, endpoint).await });
    let root = fixture(Some(redis.parse().unwrap()), Some(&mysql), None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["app"]["key"] = json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    config["services"] = json!({"slack":{"notifications":{
        "bot_user_oauth_token":"fixture-default-token",
        "channel":"configured-channel",
        "endpoint":format!("http://{address}/api/chat.postMessage")
    }}});
    std::fs::write(&config_path, config.to_string()).unwrap();
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "slack").await;
    for (mode, status) in [
        ("default", http::StatusCode::OK),
        ("message", http::StatusCode::OK),
        ("blocks", http::StatusCode::OK),
        ("invalid", http::StatusCode::INTERNAL_SERVER_ERROR),
        ("invalid-menu", http::StatusCode::INTERNAL_SERVER_ERROR),
        ("invalid-image", http::StatusCode::INTERNAL_SERVER_ERROR),
        ("reject", http::StatusCode::INTERNAL_SERVER_ERROR),
        ("malformed", http::StatusCode::INTERNAL_SERVER_ERROR),
        ("redirect", http::StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        let response = reqwest::get(format!("{url}/{mode}")).await.unwrap();
        assert_eq!(response.status(), status, "{mode}");
        assert!(
            !response
                .text()
                .await
                .unwrap()
                .contains("fixture provider detail")
        );
    }
    server.abort();
    assert_eq!(records.lock().unwrap().len(), 6);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    application
        .call(
            Callback::new(&[], |_| async {
                for (connection, token) in [
                    ("database", Some("workspace-token".into())),
                    ("redis", None),
                ] {
                    let route = SlackRoute::make(Some(format!("{connection}-channel")), token);
                    Notification::route("slack", NotificationRoute::Slack(route))
                        .unwrap()
                        .notify(&SlackNotice {
                            mode: connection.into(),
                            connection: Some(connection),
                        })
                        .await
                        .unwrap();
                }
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    let Value::Text(payload) = db.table("jobs").value_untyped("payload").await.unwrap() else {
        panic!("expected a JSON queue payload");
    };
    assert!(payload.contains("encrypted_token") && !payload.contains("workspace-token"));
    assert_eq!(records.lock().unwrap().len(), 6);
    config["services"]["slack"]["notifications"]["bot_user_oauth_token"] =
        json!("fixture-rotated-token");
    std::fs::write(&config_path, config.to_string()).unwrap();
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=slack-test",
            "--once",
            "--tries=2",
        ],
    )
    .await;
    advance_delivery_retry(&db, "slack-test", 1).await;
    assert_eq!(records.lock().unwrap().len(), 7);
    for connection in ["database", "redis"] {
        artisan(
            &root.0,
            &[
                "queue:work",
                connection,
                "--queue=slack-test",
                "--stop-when-empty",
                "--sleep=0",
                "--tries=2",
            ],
        )
        .await;
    }
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    drop_delivery_tables(&db).await;
    provider.abort();
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 9);
    assert_eq!(records[0].0, "Bearer fixture-default-token");
    assert_eq!(records[0].1["channel"], "configured-channel");
    assert_eq!(records[1].1["channel"], "message-channel");
    let block_message = &records[2].1;
    assert_eq!(block_message["channel"], "override-channel");
    assert_eq!(
        block_message["blocks"][0],
        json!({"type":"header","block_id":"invoice-heading","text":{"type":"plain_text","text":"Invoice Paid","emoji":true}})
    );
    assert_eq!(
        block_message["blocks"][1]["elements"][1],
        json!({"type":"image","image_url":"https://example.test/avatar.png","alt_text":"Customer avatar"})
    );
    assert_eq!(block_message["blocks"][2]["fields"][0]["type"], "mrkdwn");
    assert_eq!(
        block_message["blocks"][3],
        json!({"type":"divider","block_id":"invoice-divider"})
    );
    let button = &block_message["blocks"][4]["elements"][0];
    assert_eq!(button["action_id"], "button_acknowledge-invoice");
    assert_eq!(button["style"], "primary");
    assert_eq!(button["confirm"]["confirm"]["text"], "Continue");
    assert_eq!(block_message["thread_ts"], "1710000000.001");
    assert_eq!(block_message["reply_broadcast"], false);
    assert_eq!(
        block_message["metadata"],
        json!({"event_type":"invoice_created","event_payload":{"invoice":{"id":42,"paid":false,"tags":["new"]}}})
    );
    assert_eq!(block_message["unfurl_links"], false);
    assert!(
        records[6..8]
            .iter()
            .all(|(token, message)| token == "Bearer workspace-token"
                && message["channel"] == "database-channel")
    );
    assert_eq!(records[8].0, "Bearer fixture-rotated-token");
    assert_eq!(records[8].1["channel"], "redis-channel");
    for (_, message) in &records[6..8] {
        assert_eq!(message["thread_ts"], "1710000000.000007");
        assert_eq!(message["reply_broadcast"], true);
        assert_eq!(message["metadata"], block_message["metadata"]);
    }
    let redis_message = &records[8].1;
    assert!(redis_message.get("thread_ts").is_none());
    assert!(redis_message.get("reply_broadcast").is_none());
    assert_eq!(redis_message["metadata"], block_message["metadata"]);
    for message in [&records[2].1, &records[6].1, &records[7].1, &records[8].1] {
        let blocks = message["blocks"].as_array().unwrap();
        assert_eq!(
            blocks[blocks.len() - 3],
            json!({
                "type":"image","block_id":"invoice-chart","image_url":"https://example.test/chart.png",
                "alt_text":"Invoice chart","title":{"type":"plain_text","text":"February invoices","emoji":true}
            })
        );
        let menu = &blocks[blocks.len() - 2]["elements"][0];
        assert_eq!(
            menu,
            &json!({
                "type":"static_select", "action_id":"invoice-status", "focus_on_load":false,
                "placeholder":{"type":"plain_text","text":"Choose a status"},
                "options":[
                    {"text":{"type":"plain_text","text":"Review"},"value":"needsreview"},
                    {"text":{"type":"plain_text","text":"Paid"},"value":"paid"}
                ],
                "initial_option":{"text":{"type":"plain_text","text":"Review"},"value":"needsreview"}
            })
        );
        let users = &blocks.last().unwrap()["accessory"];
        assert!(
            users["action_id"]
                .as_str()
                .unwrap()
                .starts_with("users_select_")
        );
        assert_eq!(users["initial_user"], "U123");
        assert_eq!(users["placeholder"]["text"], "Select a teammate");
    }
}

#[test]
fn slack_visual_blocks_validate_identifiers_alt_text_and_image_bounds() {
    let blocks = SlackMessage::new()
        .divider_block_with(|divider| {
            divider.id("0");
        })
        .image_block_with("u".repeat(3000), |image| {
            image.id("i".repeat(255)).alt("a".repeat(2000));
            image.title("界".repeat(667));
        })
        .to_array()
        .unwrap();
    assert_eq!(blocks["blocks"][0], json!({"type":"divider"}));
    assert_eq!(
        blocks["blocks"][1]["title"]["text"],
        format!("{}...", "界".repeat(665))
    );
    assert_eq!(
        blocks["blocks"][1]["alt_text"].as_str().unwrap().len(),
        2000
    );

    for invalid in [
        SlackMessage::new().header_block_with("Header", |block| {
            block.id("界".repeat(86));
        }),
        SlackMessage::new().divider_block_with(|block| {
            block.id("a".repeat(256));
        }),
        SlackMessage::new().image_block("u".repeat(3001), "Alt"),
        SlackMessage::new().image_block("url", "a".repeat(2001)),
        SlackMessage::new().image_block_with("url", |_| {}),
        SlackMessage::new().image_block_with("url", |image| {
            image.alt("Alt").title("");
        }),
        SlackMessage::new().context_block(|block| {
            block.image_with("url", |_| {});
        }),
    ] {
        assert!(invalid.to_array().is_err());
    }
}

#[test]
fn slack_block_kit_matches_text_and_identifier_boundaries() {
    let payload = SlackMessage::new()
        .header_block("界".repeat(51))
        .section_block(|block| {
            block.text("plain").verbatim().emoji();
            block.field("a".repeat(2001)).emoji().markdown().verbatim();
        })
        .actions_block(|block| {
            block
                .button("a".repeat(250))
                .emoji()
                .confirm("prompt", |dialog| {
                    dialog.title("T".repeat(101)).confirm("Y".repeat(31));
                    dialog.text("**Confirm**").markdown().verbatim();
                });
        })
        .to_array()
        .unwrap();
    let blocks = &payload["blocks"];
    assert_eq!(blocks[0]["text"]["text"], format!("{}...", "界".repeat(49)));
    assert_eq!(
        blocks[1]["text"],
        json!({"type":"plain_text","text":"plain","emoji":true})
    );
    assert_eq!(
        blocks[1]["fields"][0],
        json!({
            "type":"mrkdwn","text":format!("{}...", "a".repeat(1997)),"verbatim":true
        })
    );
    let button = &blocks[2]["elements"][0];
    assert_eq!(button["text"]["text"], format!("{}...", "a".repeat(72)));
    assert_eq!(button["text"]["emoji"], true);
    assert_eq!(button["action_id"].as_str().unwrap().len(), 255);
    assert_eq!(
        button["confirm"]["title"]["text"],
        format!("{}...", "T".repeat(97))
    );
    assert_eq!(
        button["confirm"]["confirm"]["text"],
        format!("{}...", "Y".repeat(27))
    );
    assert_eq!(
        button["confirm"]["text"],
        json!({
            "type":"mrkdwn","text":"**Confirm**","verbatim":true
        })
    );

    for invalid in [
        SlackMessage::new().header_block(""),
        SlackMessage::new().actions_block(|block| {
            block.button("Click").url("a".repeat(3001));
        }),
        SlackMessage::new().actions_block(|block| {
            block.button("Click").accessibility_label("a".repeat(76));
        }),
        SlackMessage::new().actions_block(|block| {
            block.users_select("Choose").id("界".repeat(86));
        }),
        SlackMessage::new().actions_block(|block| {
            block.static_select("");
        }),
    ] {
        assert!(invalid.to_array().is_err());
    }
}

#[tokio::test]
async fn slack_bot_worker_classifies_rejections_and_honors_explicit_attempts() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let endpoint = axum::Router::new().route(
        "/bot",
        axum::routing::post(
            move |headers: http::HeaderMap, body: axum::body::Bytes| async move {
                let payload: Json = serde_json::from_slice(&body).unwrap();
                let mode = payload["channel"].as_str().unwrap();
                tx.send((
                    mode.to_owned(),
                    headers[http::header::AUTHORIZATION].clone(),
                ))
                .unwrap();
                let code = if mode == "single-try" {
                    "ratelimited"
                } else {
                    mode
                };
                json!({"ok":false,"error":code,"detail":"private-response"}).to_string()
            },
        ),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/bot", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, endpoint).await.unwrap() });
    let root = fixture(None, None, None);
    let path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["services"] = json!({"slack":{"notifications":{
        "bot_user_oauth_token":"private-default", "endpoint":url
    }}});
    std::fs::write(path, config.to_string()).unwrap();
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    let codes = [
        "ratelimited",
        "rate_limited",
        "internal_error",
        "fatal_error",
        "service_unavailable",
        "request_timeout",
        "invalid_auth",
        "single-try",
    ];
    application
        .call(
            Callback::new(&[], move |_| async move {
                for code in codes {
                    let token = (code != "single-try").then(|| "private-route".into());
                    let route = SlackRoute::make(Some(code.into()), token);
                    Notification::route("slack", NotificationRoute::Slack(route))
                        .unwrap()
                        .notify(&SlackNotice {
                            mode: code.into(),
                            connection: Some("database"),
                        })
                        .await
                        .unwrap();
                }
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    let payloads = db
        .select(
            &format!("SELECT payload FROM {}jobs", db.get_table_prefix()),
            &[],
        )
        .await
        .unwrap();
    assert_eq!(payloads.len(), codes.len());
    for row in payloads {
        let payload = row.try_get::<String>("payload").unwrap();
        assert!(!payload.contains("private-"));
    }
    assert!(rx.try_recv().is_err());
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=slack-test",
            "--stop-when-empty",
            "--tries=4",
        ],
    )
    .await;
    server.abort();
    let mut actual = Vec::new();
    while let Ok((code, token)) = rx.try_recv() {
        assert_eq!(
            token,
            if code == "single-try" {
                "Bearer private-default"
            } else {
                "Bearer private-route"
            }
        );
        actual.push(code);
    }
    actual.sort();
    let mut expected = codes;
    expected.sort();
    assert_eq!(actual, expected);
    let released = db.select(&format!(
        "SELECT id FROM {}jobs WHERE attempts = 1 AND reserved_at IS NULL AND available_at > created_at",
        db.get_table_prefix()
    ), &[]).await.unwrap();
    assert_eq!(released.len(), 6);
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 6);
    let failures = db
        .select(
            &format!(
                "SELECT exception, payload FROM {}failed_jobs",
                db.get_table_prefix()
            ),
            &[],
        )
        .await
        .unwrap();
    assert_eq!(failures.len(), 2);
    let mut failed = Vec::new();
    for row in failures {
        let payload = row.try_get::<String>("payload").unwrap();
        let error = row.try_get::<String>("exception").unwrap();
        assert!(!payload.contains("private-") && !error.contains("private-"));
        assert!(error.contains("Slack Bot API rejected"));
        failed.push(payload);
    }
    for code in ["invalid_auth", "single-try"] {
        assert_eq!(
            failed
                .iter()
                .filter(|payload| payload.contains(code))
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn slack_worker_retries_rate_limits_and_redirects_but_fails_forbidden_once() {
    use axum::response::IntoResponse as _;
    let records = Arc::new(Mutex::new(Vec::new()));
    let attempts = records.clone();
    let endpoint = axum::Router::new().route(
        "/{mode}",
        axum::routing::post(
            move |axum::extract::Path(mode): axum::extract::Path<String>| {
                let attempts = attempts.clone();
                async move {
                    let mut attempts = attempts.lock().unwrap();
                    let first = !attempts.contains(&mode);
                    attempts.push(mode.clone());
                    match mode.as_str() {
                        "forbidden" => {
                            (http::StatusCode::FORBIDDEN, "private-provider-detail").into_response()
                        }
                        "limited" if first => http::StatusCode::TOO_MANY_REQUESTS.into_response(),
                        "redirect" if first => {
                            axum::response::Redirect::temporary("/unexpected").into_response()
                        }
                        _ => "ok".into_response(),
                    }
                }
            },
        ),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(socket, endpoint).await });
    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    application
        .call(
            Callback::new(&[], move |_| {
                let base = base.clone();
                async move {
                    for mode in ["forbidden", "limited", "redirect"] {
                        let route = NotificationRoute::Slack(format!("{base}/{mode}").into());
                        Notification::route("slack", route)
                            .unwrap()
                            .notify(&SlackNotice {
                                mode: "webhook-blocks".into(),
                                connection: Some("database"),
                            })
                            .await
                            .unwrap();
                    }
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
    for attempt in 0..5 {
        db.statement(
            &format!(
                "UPDATE {}jobs SET available_at = 0 WHERE reserved_at IS NULL",
                db.get_table_prefix()
            ),
            &[],
        )
        .await
        .unwrap();
        artisan(
            &root.0,
            &[
                "queue:work",
                "database",
                "--queue=slack-test",
                "--once",
                "--tries=2",
            ],
        )
        .await;
        assert_eq!(
            db.table("failed_jobs").count_column("*").await.unwrap(),
            1,
            "第 {} 次领取",
            attempt + 1
        );
    }
    provider.abort();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    let Value::Text(message) = db
        .table("failed_jobs")
        .value_untyped("exception")
        .await
        .unwrap()
    else {
        panic!("缺少拒绝诊断")
    };
    assert!(!message.contains("private-provider-detail"));
    let mut requests = records.lock().unwrap().clone();
    requests.sort();
    assert_eq!(
        requests,
        ["forbidden", "limited", "limited", "redirect", "redirect"]
    );
}

#[tokio::test]
async fn slack_webhook_hides_the_delivery_path_from_http_events() {
    use openrust::http::client::events::{RequestSending, ResponseReceived};

    let endpoint =
        axum::Router::new().route("/hook/route-secret", axum::routing::post(|| async { "ok" }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", socket.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(socket, endpoint).await.unwrap() });
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"]["slack_webhook"] = json!(format!("{origin}/hook"));
    std::fs::write(&config_path, config.to_string()).unwrap();

    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let dispatcher = kernel
        .get_application()
        .container()
        .make::<openrust::events::Dispatcher>()
        .unwrap();
    let sending = r"OpenRust\Http\Client\Events\RequestSending";
    let received = r"OpenRust\Http\Client\Events\ResponseReceived";
    let events = dispatcher.fake(&[sending, received]);
    let (url, server) = serve_fixture_http(kernel, "slack").await;
    let response = reqwest::get(format!("{url}/webhook-blocks")).await.unwrap();
    assert_eq!(response.status(), 200);
    let records = events.dispatched(sending);
    assert_eq!(records.len(), 1);
    let event = records[0].downcast_ref::<RequestSending>().unwrap();
    assert_eq!(event.request.url.as_str(), format!("{origin}/"));
    let records = events.dispatched(received);
    assert_eq!(records.len(), 1);
    let event = records[0].downcast_ref::<ResponseReceived>().unwrap();
    assert_eq!(event.request.url.as_str(), format!("{origin}/"));
    server.abort();
    provider.abort();
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn slack_webhook_routes_send_blocks_and_legacy_attachments_with_encrypted_urls() {
    use axum::response::IntoResponse as _;
    use std::sync::atomic::{AtomicBool, Ordering};

    let (Some(mysql), Ok(redis)) = (delivery_mysql(), std::env::var("TEST_REDIS_PORT")) else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let records = Arc::new(Mutex::new(Vec::new()));
    let fail_once = Arc::new(AtomicBool::new(true));
    let endpoint = axum::Router::new().route(
        "/hook/{secret}",
        axum::routing::post({
            let records = Arc::clone(&records);
            move |axum::extract::Path(secret): axum::extract::Path<String>,
                  headers: http::HeaderMap,
                  body: axum::body::Bytes| {
                let records = Arc::clone(&records);
                let fail_once = Arc::clone(&fail_once);
                async move {
                    assert_eq!(secret, "route-secret");
                    assert_eq!(headers[http::header::CONTENT_TYPE], "application/json");
                    assert!(!headers.contains_key(http::header::AUTHORIZATION));
                    let payload: Json = serde_json::from_slice(&body).unwrap();
                    let text = payload["text"].as_str().unwrap().to_owned();
                    if text.starts_with("webhook-legacy") {
                        assert_eq!(
                            payload,
                            json!({
                                "text": text,
                                "username": "Accounting",
                                "icon_emoji": ":moneybag:",
                                "link_names": 1,
                                "unfurl_media": true,
                                "attachments": [{
                                    "title": "Invoice",
                                    "title_link": "https://example.test/invoices/42",
                                    "pretext": "Payment status",
                                    "text": "*Pending*",
                                    "fallback": "Invoice pending",
                                    "color": "danger",
                                    "fields": [
                                        {"title":"Status","value":"pending","short":true},
                                        {"title":"Details","value":"Payment pending","short":false}
                                    ],
                                    "mrkdwn_in": ["text"],
                                    "image_url": "https://example.test/invoice.png",
                                    "thumb_url": "https://example.test/thumb.png",
                                    "author_name": "Billing",
                                    "author_link": "https://example.test",
                                    "footer": "Billing service",
                                    "footer_icon": "https://example.test/footer.png",
                                    "actions": [{
                                        "type": "button", "text": "Review",
                                        "url": "https://example.test/invoices/42", "style": ""
                                    }],
                                    "ts": 1_710_000_000,
                                    "callback_id": "invoice_status"
                                }, {"color": "#123456"}]
                            })
                        );
                    } else {
                        assert!(payload.get("channel").is_none());
                        assert_eq!(payload["blocks"][0]["text"]["text"], "Webhook notice");
                        assert_eq!(
                            payload["metadata"],
                            json!({"event_type":"webhook_notice","event_payload":{}})
                        );
                        assert_eq!(payload["thread_ts"], "1710000000.000007");
                        assert!(payload.get("reply_broadcast").is_none());
                    }
                    records.lock().unwrap().push(text.clone());
                    if text == "webhook-redirect" {
                        return axum::response::Redirect::temporary("/hook/unexpected")
                            .into_response();
                    }
                    if text == "webhook-legacy-database" && fail_once.swap(false, Ordering::Relaxed)
                    {
                        return http::StatusCode::TOO_MANY_REQUESTS.into_response();
                    }
                    if text == "webhook-reject" {
                        return (http::StatusCode::FORBIDDEN, "fixture provider detail")
                            .into_response();
                    }
                    "ok".into_response()
                }
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/hook", socket.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(socket, endpoint).await });
    let root = fixture(Some(redis.parse().unwrap()), Some(&mysql), None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["app"]["key"] = json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    config["fixture"]["slack_webhook"] = json!(base);
    std::fs::write(&config_path, config.to_string()).unwrap();

    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "slack").await;
    for (mode, expected) in [
        ("webhook-blocks", 200),
        ("webhook-invalid", 500),
        ("webhook-reject", 500),
        ("webhook-redirect", 500),
        ("webhook-legacy", 200),
        ("legacy-bot", 200),
    ] {
        let response = reqwest::get(format!("{url}/{mode}")).await.unwrap();
        assert_eq!(response.status().as_u16(), expected, "{mode}");
        let body = response.text().await.unwrap();
        assert!(!body.contains("route-secret") && !body.contains("fixture provider detail"));
    }
    server.abort();
    assert_eq!(
        *records.lock().unwrap(),
        [
            "webhook-blocks",
            "webhook-reject",
            "webhook-redirect",
            "webhook-legacy"
        ]
    );

    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    application
        .call(
            Callback::new(&[], move |_| {
                let base = base.clone();
                async move {
                    for connection in ["database", "redis"] {
                        let route = NotificationRoute::Slack(format!("{base}/route-secret").into());
                        Notification::route("slack", route)
                            .unwrap()
                            .notify(&SlackNotice {
                                mode: format!("webhook-legacy-{connection}"),
                                connection: Some(connection),
                            })
                            .await
                            .unwrap();
                    }
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
    let Value::Text(payload) = db.table("jobs").value_untyped("payload").await.unwrap() else {
        panic!("expected a JSON queue payload");
    };
    let mut redis = ::redis::Client::open(format!("redis://127.0.0.1:{redis}"))
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let prefix = config["database"]["redis"]["options"]["prefix"]
        .as_str()
        .unwrap();
    let redis_payload: String = ::redis::cmd("LINDEX")
        .arg(format!("{prefix}queues:slack-test"))
        .arg(0)
        .query_async(&mut redis)
        .await
        .unwrap();
    for payload in [payload, redis_payload] {
        assert!(payload.contains("encrypted_webhook") && !payload.contains("route-secret"));
        assert!(payload.contains("attachments") && payload.contains("invoice_status"));
    }
    assert_eq!(records.lock().unwrap().len(), 4);

    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=slack-test",
            "--once",
            "--tries=2",
        ],
    )
    .await;
    advance_delivery_retry(&db, "slack-test", 1).await;
    for connection in ["database", "redis"] {
        artisan(
            &root.0,
            &[
                "queue:work",
                connection,
                "--queue=slack-test",
                "--stop-when-empty",
                "--sleep=0",
                "--tries=2",
            ],
        )
        .await;
    }
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    drop_delivery_tables(&db).await;
    provider.abort();
    assert_eq!(
        records.lock().unwrap()[4..],
        [
            "webhook-legacy-database",
            "webhook-legacy-database",
            "webhook-legacy-redis"
        ]
    );
}

#[tokio::test]
async fn notification_envelope_and_attachment_sources_survive_queue_delivery() {
    let (Some(mysql), Ok(redis), Ok(smtp), Ok(mailpit)) = (
        delivery_mysql(),
        std::env::var("TEST_REDIS_PORT"),
        std::env::var("TEST_SMTP_PORT"),
        std::env::var("TEST_SMTP_HTTP_PORT"),
    ) else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let root = fixture(
        Some(redis.parse().unwrap()),
        Some(&mysql),
        Some(smtp.parse().unwrap()),
    );
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    let source = root.0.join("notice.txt");
    let marker = root.0.join("customizer-ready");
    std::fs::write(&marker, b"ok").unwrap();
    std::fs::write(&source, b"notice file").unwrap();
    config["mail"]["default"] = json!("array");
    config["fixture"] = json!({"notice_path":source,"mail_customizer_marker":marker});
    config["filesystems"] = json!({"default":"reports","disks":{
        "reports":{"driver":"local","root":root.0.join("reports")},
        "archive":{"driver":"local","root":root.0.join("archive")}
    }});
    std::fs::write(&config_path, config.to_string()).unwrap();
    for folder in ["reports", "archive"] {
        let disk = root.0.join(folder);
        std::fs::create_dir(&disk).unwrap();
        std::fs::write(disk.join("report.txt"), folder).unwrap();
    }
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "notification-envelope").await;
    assert_eq!(
        reqwest::get(&url).await.unwrap().status(),
        http::StatusCode::OK
    );
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    std::fs::remove_file(&source).unwrap();
    assert_eq!(
        reqwest::get(&url).await.unwrap().status(),
        http::StatusCode::INTERNAL_SERVER_ERROR
    );
    application
        .call(
            Callback::new(&[], |_| async {
                for connection in ["database", "redis"] {
                    Notification::route(
                        "mail",
                        NotificationRoute::Mail(vec![Address {
                            address: "reader@example.test".into(),
                            name: Some("Notice Reader".into()),
                        }]),
                    )
                    .unwrap()
                    .notify(&DeliveryNotice(Some(connection)))
                    .await
                    .unwrap();
                }
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    server.abort();
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=notification-envelope",
            "--once",
            "--tries=2",
        ],
    )
    .await;
    advance_delivery_retry(&db, "notification-envelope", 1).await;
    std::fs::write(&source, b"late notice file").unwrap();
    for connection in ["database", "redis"] {
        artisan(
            &root.0,
            &[
                "queue:work",
                connection,
                "--queue=notification-envelope",
                "--stop-when-empty",
                "--sleep=0",
                "--tries=2",
            ],
        )
        .await;
    }
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    let api = format!("http://127.0.0.1:{mailpit}/api/v1");
    let listing: Json = reqwest::get(format!("{api}/messages"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut delivered = 0;
    for row in listing["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| {
            row["Subject"]
                .as_str()
                .is_some_and(|subject| subject.starts_with("Notification envelope "))
        })
    {
        let id = row["ID"].as_str().unwrap();
        let raw = reqwest::get(format!("{api}/message/{id}/raw"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        for fragment in [
            "From: \"Finance Team\" <finance@example.test>",
            "To: \"Notice Reader\" <reader@example.test>",
            "Cc: team@example.test",
            "Bcc: audit@example.test",
            "Reply-To: support@example.test",
            "X-Tag: payment",
            "X-Metadata-case: notification",
            "X-Custom-Marker: notification-marked",
            "notice.txt",
            "memory.txt",
            "default-report.txt",
            "archive-report.txt",
            "customized.txt",
            "customized body",
            "Regards,\r\nOpenRust",
        ] {
            assert!(raw.contains(fragment), "{fragment}: {raw}");
        }
        if row["Subject"] != "Notification envelope http" {
            use base64::{Engine as _, engine::general_purpose::STANDARD};
            assert!(
                raw.contains(&STANDARD.encode(b"late notice file"))
                    || raw.contains("late notice file"),
                "{raw}"
            );
        }
        let priority = match row["Subject"].as_str().unwrap() {
            "Notification envelope http" => "1 (Highest)",
            "Notification envelope redis" => "5 (Lowest)",
            _ => "3 (Normal)",
        };
        assert!(raw.contains(&format!("X-Priority: {priority}")), "{raw}");
        delivered += 1;
    }
    assert_eq!(delivered, 3);
    drop_delivery_tables(&db).await;
}

#[tokio::test]
async fn attachment_sources_resolve_over_http_and_in_artisan_workers() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    for invalid in [
        "file:///private/report",
        "ftp://example.test/a",
        "/files/report",
        "http:example.test/report",
        "https:///report",
        "https://receipt-user@example.test/report",
        "https://receipt-user:fixture-password@example.test/report",
        "https://:fixture-password@example.test/report",
    ] {
        assert!(Attachment::from_url(invalid).is_err());
    }

    let (Some(mysql), Ok(redis), Ok(smtp), Ok(mailpit)) = (
        delivery_mysql(),
        std::env::var("TEST_REDIS_PORT"),
        std::env::var("TEST_SMTP_PORT"),
        std::env::var("TEST_SMTP_HTTP_PORT"),
    ) else {
        assert!(std::env::var_os("REQUIRE_DELIVERY_SERVICES").is_none());
        return;
    };
    let root = fixture(
        Some(redis.parse().unwrap()),
        Some(&mysql),
        Some(smtp.parse().unwrap()),
    );
    let object_store = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", object_store.local_addr().unwrap());
    let available = Arc::new(AtomicBool::new(true));
    let downloads = Arc::new(AtomicUsize::new(0));
    let redirect = Arc::new(AtomicBool::new(true));
    let objects = axum::Router::new()
        .route(
            "/attachments/tenant/nested/object.bin",
            axum::routing::get(|| async {
                (
                    [(http::header::CONTENT_TYPE, "application/x-object-fixture")],
                    vec![0_u8, 91, 255],
                )
            }),
        )
        .route(
            "/reports/{name}",
            axum::routing::get({
                let available = Arc::clone(&available);
                let downloads = Arc::clone(&downloads);
                let redirect = Arc::clone(&redirect);
                move || {
                    let available = Arc::clone(&available);
                    let downloads = Arc::clone(&downloads);
                    let redirect = Arc::clone(&redirect);
                    async move {
                        use axum::response::IntoResponse as _;
                        if redirect.swap(false, Ordering::Relaxed) {
                            return Err(axum::response::Redirect::temporary("/reports/unexpected")
                                .into_response());
                        }
                        if !available.load(Ordering::Relaxed) {
                            return Err(http::StatusCode::SERVICE_UNAVAILABLE.into_response());
                        }
                        downloads.fetch_add(1, Ordering::Relaxed);
                        Ok((
                            [(http::header::CONTENT_TYPE, "application/x-report-fixture")],
                            vec![0_u8, 92, 255],
                        ))
                    }
                }
            }),
        );
    let object_server = tokio::spawn(async move { axum::serve(object_store, objects).await });
    let attachment_path = PathBuf::from("attachments/source.txt");
    let path = root.0.join(&attachment_path);
    let marker = root.0.join("customization-enabled");
    std::fs::write(&marker, b"enabled").unwrap();
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"]["attachment_file"] = json!(attachment_path);
    config["fixture"]["mail_customizer_marker"] = json!(marker);
    let port = reqwest::Url::parse(&endpoint).unwrap().port().unwrap();
    config["fixture"]["attachment_port"] = json!(port);
    config["fixture"]["attachment_url"] = json!(format!(
        "https://127.0.0.1:{port}/reports/invoice%2042.bin?signature=fixture"
    ));
    config["filesystems"] = json!({
        "default":"local",
        "cloud":"objects",
        "disks": {
            "local":{"driver":"local","root":"local","throw":false},
            "archive":{"driver":"local","root":"archive","throw":true},
            "objects":{"driver":"s3","bucket":"attachments","region":"us-east-1",
                "key":"fixture-key","secret":"fixture-secret","endpoint":endpoint,
                "use_path_style_endpoint":true,"root":"tenant","throw":true}
        }
    });
    std::fs::write(config_path, config.to_string()).unwrap();
    let disk_path = root.0.join("local/exports/default.csv");
    let archive_path = root.0.join("archive/data.bin");
    for file in [&path, &disk_path, &archive_path] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    }
    std::fs::write(&path, [0, 15, 255]).unwrap();
    std::fs::write(&disk_path, [0, 16, 255]).unwrap();
    std::fs::write(&archive_path, [0, 17, 255]).unwrap();

    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    let mut kernel = Kernel::new(app(&root.0));
    kernel.bootstrap().await.unwrap();
    let (url, server) = serve_fixture_http(kernel, "attachment-mail").await;
    let upload_url = url.replace("/attachment-mail", "/attachment-upload");
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    let binary = [0, 31, 255];
    let client = reqwest::Client::new();
    for (name, mime, bytes, url) in [
        (
            "folder/upload.png",
            "text/plain",
            png.as_slice(),
            upload_url.clone(),
        ),
        (
            "unknown.bin",
            "application/x-client-fixture",
            binary.as_slice(),
            format!("{upload_url}?queued=1"),
        ),
    ] {
        let mut body = format!(
            "--fixture\r\nContent-Disposition: form-data; name=\"upload\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n"
        ).into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n--fixture--\r\n");
        client
            .post(url)
            .header(
                http::header::CONTENT_TYPE,
                "multipart/form-data; boundary=fixture",
            )
            .body(body)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }
    assert_eq!(
        reqwest::get(&url).await.unwrap().status(),
        http::StatusCode::INTERNAL_SERVER_ERROR
    );
    assert!(!redirect.load(Ordering::Relaxed));
    assert_eq!(downloads.load(Ordering::Relaxed), 0);
    reqwest::get(&url)
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(downloads.load(Ordering::Relaxed), 1);
    std::fs::remove_file(&marker).unwrap();
    assert_eq!(
        reqwest::get(&url).await.unwrap().status(),
        http::StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(downloads.load(Ordering::Relaxed), 1);
    std::fs::write(&marker, b"enabled").unwrap();
    available.store(false, Ordering::Relaxed);
    assert_eq!(
        reqwest::get(&url).await.unwrap().status(),
        http::StatusCode::INTERNAL_SERVER_ERROR
    );
    std::fs::remove_file(&disk_path).unwrap();
    assert_eq!(
        reqwest::get(&url).await.unwrap().status(),
        http::StatusCode::INTERNAL_SERVER_ERROR
    );
    std::fs::remove_file(&path).unwrap();
    application
        .call(
            Callback::new(&[], |_| {
                let path = attachment_path.clone();
                async move {
                    let receipt = AttachmentReceipt {
                        path: path.clone(),
                        subject: "Source attachments worker",
                    };
                    receipt
                        .assert_has_attachment(&Attachment::from_path(&path))
                        .assert_has_attachment(
                            &RemoteReport(Config::string("fixture.attachment_url").unwrap())
                                .to_mail_attachment()
                                .unwrap(),
                        )
                        .assert_has_attached_data(
                            b"file receipt",
                            "receipt.txt",
                            Some("text/plain"),
                        )
                        .assert_has_attached_data(&[0, 255, 1], "generated.bin", None)
                        .assert_has_attachment_from_storage(
                            "exports/default.csv",
                            Some("default.csv"),
                            None,
                        )
                        .assert_has_attachment_from_storage_disk(
                            "objects",
                            "nested/object.bin",
                            None,
                            None,
                        )
                        .assert_has_attachment_from_storage_disk(
                            "archive",
                            "data.bin",
                            Some("archive-record.bin"),
                            Some("application/x-attachment-fixture"),
                        );
                    assert!(
                        !receipt
                            .has_attachment(&Attachment::from_storage("nested/object.bin"))
                            .unwrap()
                    );
                    assert!(
                        !receipt
                            .has_attachment(&Attachment::from_storage_disk("archive", "data.bin"))
                            .unwrap()
                    );
                    AddressedReceipt.assert_has_no_attachments();
                    for connection in ["database", "redis"] {
                        Mail::to("to@example.test")
                            .unwrap()
                            .queue(
                                &receipt,
                                DispatchOptions {
                                    connection: Some(connection.into()),
                                    queue: Some("attachment-sources".into()),
                                    ..Default::default()
                                },
                                None,
                            )
                            .await
                            .unwrap()
                            .expect("enqueued without reading files");
                    }
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(downloads.load(Ordering::Relaxed), 1);
    // 定制器在入队时完成，Worker 只需重新读取附件来源。
    std::fs::remove_file(&marker).unwrap();
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=attachment-sources",
            "--once",
            "--tries=3",
        ],
    )
    .await;
    advance_delivery_retry(&db, "attachment-sources", 1).await;
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    std::fs::write(&path, [0, 25, 255]).unwrap();
    std::fs::write(&disk_path, [0, 26, 255]).unwrap();
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=attachment-sources",
            "--once",
            "--tries=3",
        ],
    )
    .await;
    advance_delivery_retry(&db, "attachment-sources", 2).await;
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    available.store(true, Ordering::Relaxed);
    for connection in ["database", "redis"] {
        artisan(
            &root.0,
            &[
                "queue:work",
                connection,
                "--queue=attachment-sources",
                "--stop-when-empty",
                "--sleep=0",
                "--tries=3",
            ],
        )
        .await;
    }
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(downloads.load(Ordering::Relaxed), 3);
    let api = format!("http://127.0.0.1:{mailpit}/api/v1");
    let listing: Json = reqwest::get(format!("{api}/messages"))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut delivered = (0, 0);
    let mut uploaded = Vec::new();
    for row in listing["messages"].as_array().unwrap() {
        let subject = row["Subject"].as_str().unwrap();
        match subject {
            "Source attachments HTTP"
            | "Source attachments worker"
            | "Uploaded attachment HTTP" => {}
            _ => continue,
        }
        let id = row["ID"].as_str().unwrap();
        let raw = reqwest::get(format!("{api}/message/{id}/raw"))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        if subject == "Uploaded attachment HTTP" {
            if raw.contains("upload.png") {
                assert!(
                    raw.contains("image/png") && raw.contains(&STANDARD.encode(png)),
                    "{raw}"
                );
                assert!(!raw.contains("folder/upload.png"));
                uploaded.push("png");
            } else {
                assert!(
                    raw.contains("unknown.bin")
                        && raw.contains("application/x-client-fixture")
                        && raw.contains(&STANDARD.encode(binary)),
                    "{raw}"
                );
                uploaded.push("fallback");
            }
            continue;
        }
        let (file, disk) = if subject == "Source attachments HTTP" {
            delivered.0 += 1;
            (15, 16)
        } else {
            delivered.1 += 1;
            (25, 26)
        };
        assert!(
            raw.contains("X-Tag: receipt\r\n")
                && raw.contains("X-Tag: shipment\r\n")
                && raw.contains("X-Metadata-order-id: R123\r\n"),
            "{raw}"
        );
        assert!(
            raw.contains("X-Custom-Marker: tracking-123")
                && raw.contains("customized body")
                && raw.contains("customized.txt"),
            "{raw}"
        );
        for marker in [
            "source.txt",
            "default.csv",
            "archive-record.bin",
            "object.bin",
            "generated.bin",
            "receipt.txt",
            "application/x-attachment-fixture",
            "application/x-object-fixture",
            "application/octet-stream",
            "invoice 42.bin",
            "application/x-report-fixture",
        ] {
            assert!(raw.contains(marker), "missing {marker}: {raw}");
        }
        for bytes in [
            [0, file, 255],
            [0, disk, 255],
            [0, 17, 255],
            [0, 91, 255],
            [0, 92, 255],
            [0, 255, 1],
        ] {
            assert!(raw.contains(&STANDARD.encode(bytes)), "{raw}");
        }
    }
    assert_eq!(delivered, (1, 2));
    uploaded.sort_unstable();
    assert_eq!(uploaded, ["fallback", "png"]);
    server.abort();
    object_server.abort();
    drop_delivery_tables(&db).await;
}

#[tokio::test]
async fn attachment_download_verifies_https_and_rejects_credentials() {
    let Ok(endpoint) = std::env::var("TEST_MAIL_ATTACHMENT_HTTPS_URL") else {
        assert!(std::env::var_os("REQUIRE_MAIL_ATTACHMENT_HTTPS").is_none());
        return;
    };
    let endpoint = reqwest::Url::parse(&endpoint).unwrap();
    assert_eq!(endpoint.scheme(), "https");
    assert_eq!(endpoint.host_str(), Some("localhost"));

    let mut wrong_host = endpoint.clone();
    wrong_host.set_host(Some("127.0.0.1")).unwrap();
    let mut credentialed = endpoint.clone();
    credentialed.set_username("fixture-user").unwrap();
    credentialed.set_password(Some("fixture-password")).unwrap();

    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], move |_| {
                let endpoint = endpoint.clone();
                let wrong_host = wrong_host.clone();
                let credentialed = credentialed.clone();
                async move {
                    let attachment = Attachment::from_url(endpoint.as_str()).unwrap();
                    assert_eq!(attachment.bytes().await.unwrap().as_ref(), &[0, 92, 255]);
                    let wrong_host = Attachment::from_url(wrong_host.as_str()).unwrap();
                    let error = wrong_host.bytes().await.expect_err("拒绝证书主机名不匹配");
                    assert!(
                        error.chain().any(|cause| {
                            let message = cause.to_string();
                            message.contains("invalid peer certificate")
                                && message.contains("certificate not valid for name \"127.0.0.1\"")
                        }),
                        "{error:?}"
                    );

                    let credentialed = AttachmentSource::from_url(credentialed.as_str());
                    let error = credentialed.bytes().await.expect_err("拒绝 URL 凭据");
                    let error = error.to_string();
                    assert!(error.contains("不含凭据的 HTTPS 地址"), "{error}");
                    assert!(!error.contains("fixture-user"));
                    assert!(!error.contains("fixture-password"));
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn remote_attachment_size_limit_is_a_permanent_worker_failure() {
    use axum::{body::Body, response::IntoResponse as _};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LIMIT: usize = 25 * 1024 * 1024;

    struct RemoteAttachment(String);
    impl Mailable for RemoteAttachment {
        fn envelope(&self) -> MailResult<Envelope> {
            Receipt.envelope()
        }

        fn content(&self) -> MailResult<Content> {
            Receipt.content()
        }

        fn attachment_sources(&self) -> MailResult<Vec<AttachmentSource>> {
            Ok(vec![Attachment::from_url(&self.0)?])
        }
    }

    let retries = Arc::new(AtomicUsize::new(0));
    let reports = axum::Router::new().route(
        "/reports/{file}",
        axum::routing::get({
            let retries = retries.clone();
            move |axum::extract::Path(file): axum::extract::Path<String>| {
                let retries = retries.clone();
                async move {
                    match file.as_str() {
                        "exact.bin" => vec![0_u8; LIMIT].into_response(),
                        "oversized.bin" => vec![0_u8; LIMIT + 1].into_response(),
                        "chunked.bin" => {
                            let chunks =
                                [Ok::<_, std::io::Error>(vec![0_u8; LIMIT]), Ok(vec![0_u8])];
                            Body::from_stream(futures_util::stream::iter(chunks)).into_response()
                        }
                        "temporary.bin" if retries.fetch_add(1, Ordering::Relaxed) == 0 => {
                            http::StatusCode::SERVICE_UNAVAILABLE.into_response()
                        }
                        "temporary.bin" => vec![0_u8].into_response(),
                        _ => http::StatusCode::NOT_FOUND.into_response(),
                    }
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, reports).await });
    let root = fixture(None, None, None);
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"]["attachment_port"] = json!(address.port());
    config["mail"]["default"] = json!("log");
    config["logging"] = json!({"default":"null","channels":{"null":{"driver":"null"}}});
    std::fs::write(config_path, config.to_string()).unwrap();

    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    application
        .call(
            Callback::new(&[], move |_| async move {
                for name in ["exact", "oversized", "chunked", "temporary"] {
                    openrust::mail::to("to@example.test")
                        .queue(RemoteAttachment(format!(
                            "https://{address}/reports/{name}.bin"
                        )))
                        .on_queue(name)
                        .await
                        .unwrap();
                }
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 4);

    for (queue, failures) in [
        ("exact", 0),
        ("oversized", 1),
        ("chunked", 2),
        ("temporary", 2),
    ] {
        artisan(
            &root.0,
            &[
                "queue:work",
                "database",
                &format!("--queue={queue}"),
                "--once",
                "--tries=3",
            ],
        )
        .await;
        assert_eq!(
            db.table("failed_jobs").count_column("*").await.unwrap(),
            failures,
            "{queue}"
        );
    }
    advance_delivery_retry(&db, "temporary", 1).await;
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=temporary",
            "--once",
            "--tries=3",
        ],
    )
    .await;
    assert_eq!(retries.load(Ordering::Relaxed), 2);
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 2);
    server.abort();
}

#[tokio::test]
async fn mail_customizers_are_application_local_and_preview_is_read_only() {
    let other = fixture(None, None, None);
    let mut first = app(&other.0);
    first.boot().await.unwrap();
    let manager = first
        .container()
        .make::<openrust::mail::MailManager>()
        .unwrap();
    manager
        .register_message_customizer("fixture.marker", |_, _| Ok(()))
        .unwrap();
    assert!(
        manager
            .register_message_customizer("fixture.marker", |_, _| Ok(()))
            .is_err()
    );
    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], |_| async {
                Config::set(
                    "fixture.attachment_url",
                    json!("https://example.test/unused"),
                )
                .unwrap();
                let receipt = AttachmentReceipt {
                    path: PathBuf::new(),
                    subject: "Custom mail",
                };
                assert!(receipt.render().await.unwrap().contains("Receipt for"));
                let result = Mail::to("to@example.test")
                    .unwrap()
                    .send_now(&receipt)
                    .await;
                assert!(
                    result
                        .err()
                        .unwrap()
                        .to_string()
                        .contains("fixture.marker] is not registered")
                );
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn artisan_worker_records_a_failed_smtp_delivery_after_retry() {
    struct FailingReceipt;

    impl Mailable for FailingReceipt {
        fn envelope(&self) -> MailResult<Envelope> {
            Receipt.envelope()
        }
        fn content(&self) -> MailResult<Content> {
            Receipt.content()
        }
        fn mailer(&self) -> Option<&str> {
            Some("smtp")
        }
    }

    let mysql = delivery_mysql();
    let root = fixture(None, mysql.as_deref(), None);
    let mut app = app(&root.0);
    app.boot().await.unwrap();
    let db = setup(&app).await;
    app.call(
        Callback::new(&[], |_| async {
            let error = Mail::to("failure@example.test")
                .unwrap()
                .send_now(&FailingReceipt)
                .await
                .err()
                .unwrap()
                .to_string();
            assert!(
                error.contains("SMTP connection or protocol failed."),
                "{error}"
            );
            assert!(!error.contains("failure@example.test"));
            Mail::to("failure@example.test")
                .unwrap()
                .queue(&FailingReceipt, DispatchOptions::default(), None)
                .await
                .unwrap();
            Ok(())
        }),
        Default::default(),
    )
    .await
    .unwrap();
    // 投递任务自身的三次尝试优先于 Worker 默认值。只推进隔离库中已释放任务的到期时间。
    for attempt in 1..=2 {
        artisan(&root.0, &["queue:work", "database", "--once", "--tries=2"]).await;
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
        advance_delivery_retry(&db, "default", attempt).await;
    }
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--stop-when-empty",
            "--sleep=0",
            "--tries=2",
        ],
    )
    .await;
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    let failure = db
        .table("failed_jobs")
        .value_untyped("exception")
        .await
        .unwrap();
    let Value::Text(failure) = failure else {
        panic!("missing failed job");
    };
    assert_eq!(
        failure,
        "queue job execution failed: Mail transport failed: SMTP connection or protocol failed.: SMTP connection or protocol failed."
    );
    assert!(!failure.contains("failure@example.test"));
    if mysql.is_some() {
        drop_delivery_tables(&db).await;
    }
}

#[tokio::test]
async fn artisan_generates_the_notifications_table_migration() {
    let root = fixture(None, None, None);
    let output = artisan(&root.0, &["make:notifications-table"]).await;
    assert!(output.contains("created successfully"));
    let directory = root.0.join("database/migrations");
    let files = std::fs::read_dir(directory)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(files.len(), 1);
    let code = std::fs::read_to_string(files[0].path()).unwrap();
    assert!(code.contains("DatabaseNotification::schema") && code.contains("notifiable_id"));
}

// Exercise the public mail facade against actual SMTP bytes, including hostile replies.
#[tokio::test]
async fn smtp_security_keeps_quoted_recipients_and_ignores_blank_extensions() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        stream.write_all(b"220 fixture ESMTP\r\n").await.unwrap();
        let mut transcript = String::new();
        let mut data = false;
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).await.unwrap() == 0 {
                break;
            }
            transcript.push_str(&line);
            let reply: &[u8] = if data {
                if line != ".\r\n" {
                    continue;
                }
                data = false;
                b"250 accepted\r\n"
            } else if line.starts_with("EHLO") {
                b"250-fixture\r\n250-   \r\n250 OK\r\n"
            } else if line == "DATA\r\n" {
                data = true;
                b"354 send body\r\n"
            } else {
                b"250 OK\r\n"
            };
            stream.write_all(reply).await.unwrap();
            if transcript.contains("\r\n.\r\n") {
                break;
            }
        }
        transcript
    });
    let root = fixture(None, None, Some(port));
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], |_| async {
                Mail::to("\"d \"@example.test")
                    .unwrap()
                    .send_now(&Receipt)
                    .await
                    .unwrap();
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    let transcript = tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    assert!(
        transcript.contains("RCPT TO:<\"d \"@example.test>\r\n"),
        "{transcript}"
    );
    assert!(!transcript.contains("RCPT TO:<d@example.test>"));
    assert!(transcript.contains("Subject: Order receipt"));
}

#[tokio::test]
async fn smtp_security_rejects_oversized_replies_and_starttls_injection() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    for starttls in [false, true] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = BufReader::new(stream);
            if starttls {
                stream.write_all(b"220 fixture ESMTP\r\n").await.unwrap();
                let mut line = String::new();
                stream.read_line(&mut line).await.unwrap();
                assert!(line.starts_with("EHLO"));
                stream
                    .write_all(b"250-fixture\r\n250 STARTTLS\r\n")
                    .await
                    .unwrap();
                line.clear();
                stream.read_line(&mut line).await.unwrap();
                assert_eq!(line, "STARTTLS\r\n");
                stream
                    .write_all(b"220 begin TLS\r\n250 forged acceptance\r\n")
                    .await
                    .unwrap();
            } else {
                // More than lettre's 100,000 byte total response bound; no newline.
                let mut reply = b"220 ".to_vec();
                reply.extend(vec![b'x'; 100_001]);
                stream.write_all(&reply).await.unwrap();
            }
            let mut remaining = Vec::new();
            tokio::time::timeout(Duration::from_secs(1), stream.read_to_end(&mut remaining))
                .await
                .expect("client must close before its SMTP timeout")
                .unwrap();
            assert!(
                remaining.is_empty(),
                "no commands or TLS handshake after a rejected reply"
            );
        });
        let root = fixture(None, None, Some(port));
        let mut application = app(&root.0);
        application.boot().await.unwrap();
        application
            .call(
                Callback::new(&[], |_| async {
                    let error = Mail::to("recipient@example.test")
                        .unwrap()
                        .send_now(&Receipt)
                        .await
                        .err()
                        .expect("hostile SMTP reply must fail")
                        .to_string();
                    assert!(
                        error.contains("SMTP connection or protocol failed"),
                        "{error}"
                    );
                    assert!(!error.contains("forged acceptance"));
                    Ok(())
                }),
                Default::default(),
            )
            .await
            .unwrap();
        server.await.unwrap();
    }
}

#[tokio::test]
async fn smtp_security_dot_stuffs_raw_bare_line_endings() {
    use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor, address::Envelope};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        stream.write_all(b"220 fixture ESMTP\r\n").await.unwrap();
        loop {
            let mut line = String::new();
            assert!(stream.read_line(&mut line).await.unwrap() > 0);
            if line == "DATA\r\n" {
                stream.write_all(b"354 send body\r\n").await.unwrap();
                break;
            }
            stream.write_all(b"250 OK\r\n").await.unwrap();
        }
        let mut data = String::new();
        loop {
            let mut line = String::new();
            assert!(stream.read_line(&mut line).await.unwrap() > 0);
            if line == ".\r\n" {
                break;
            }
            data.push_str(&line);
        }
        stream.write_all(b"250 accepted\r\n").await.unwrap();
        data
    });
    let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous("127.0.0.1")
        .port(port)
        .timeout(Some(Duration::from_secs(2)))
        .build();
    let envelope = Envelope::new(
        Some("from@example.test".parse().unwrap()),
        vec!["to@example.test".parse().unwrap()],
    )
    .unwrap();
    transport.send_raw(&envelope, b"Subject: raw\r\n\r\nline\n.\nMAIL FROM:<injected@example.test>\r.\rRCPT TO:<victim@example.test>\r\n").await.unwrap();
    let data = server.await.unwrap();
    assert!(data.contains("line\n..\nMAIL FROM:"), "{data:?}");
    assert!(data.contains("\r..\rRCPT TO:"), "{data:?}");
}

#[tokio::test]
async fn smtp_security_rejects_control_characters_in_display_names() {
    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    application
        .call(
            Callback::new(&[], |_| async {
                for name in ["Reader\r\nBcc: victim@example.test", "Reader\r", "Reader\n"] {
                    let address = Address {
                        address: "reader@example.test".into(),
                        name: Some(name.into()),
                    };
                    let error = Mail::to(address)
                        .unwrap()
                        .send_now(&Receipt)
                        .await
                        .err()
                        .expect("invalid display name must return an error")
                        .to_string();
                    assert!(error.contains("control characters"), "{error}");
                }
                assert!(Mail::mailer(None).unwrap().sent().unwrap().is_empty());
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn notification_manager_and_facade_share_the_application_default_channel() {
    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let manager = application.container().make::<ChannelManager>().unwrap();
    let mut other = app(&root.0);
    other.boot().await.unwrap();
    let other = other.container().make::<ChannelManager>().unwrap();
    application
        .call(
            Callback::new(&[], move |_| {
                let manager = manager.clone();
                let other = other.clone();
                async move {
                    assert_eq!(manager.get_default_driver(), "mail");
                    let mail = manager.channel(Some("mail")).unwrap();
                    let database = manager.driver(Some("database")).unwrap();
                    Notification::deliver_via("database").unwrap();
                    assert_eq!(Notification::delivers_via().unwrap(), "database");
                    assert_eq!(manager.delivers_via(), "database");
                    assert!(Arc::ptr_eq(
                        &Notification::channel(None).unwrap(),
                        &database
                    ));
                    assert!(Arc::ptr_eq(&manager.driver(None).unwrap(), &database));
                    assert!(Arc::ptr_eq(&manager.channel(Some("mail")).unwrap(), &mail));
                    assert_eq!(other.delivers_via(), "mail");
                    manager.deliver_via("custom");
                    assert!(matches!(
                        Notification::channel(None),
                        Err(NotificationError::UnknownChannel { name }) if name == "custom"
                    ));
                    manager.extend("custom", database.clone());
                    assert!(Arc::ptr_eq(&manager.channel(None).unwrap(), &database));
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn mail_and_notification_locale_labels_are_canonical_before_recording_or_queueing() {
    let root = fixture(None, None, None);
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let manager = application.container().make::<ChannelManager>().unwrap();
    application
        .call(
            Callback::new(&[], move |_| {
                let manager = manager.clone();
                async move {
                    let mail = Mail::fake().unwrap();
                    for queued in [false, true] {
                        let pending = Mail::to("locale@example.test").unwrap().locale("ZH-hant");
                        if queued {
                            pending
                                .queue(&Receipt, Default::default(), None)
                                .await
                                .unwrap();
                        } else {
                            pending.send_now(&Receipt).await.unwrap();
                        }
                    }
                    assert_eq!(
                        mail.sent(Receipt.kind())[0].locale.as_deref(),
                        Some("zh-Hant")
                    );
                    assert_eq!(
                        mail.queued(Receipt.kind())[0].locale.as_deref(),
                        Some("zh-Hant")
                    );
                    assert!(
                        Mail::to("locale@example.test")
                            .unwrap()
                            .locale("zh_TW")
                            .send_now(&Receipt)
                            .await
                            .is_err()
                    );
                    mail.assert_outgoing_count(2);
                    let notices = Notification::fake().unwrap();
                    let recipient = user();
                    let notice = Payment { queued: false };
                    openrust::notifications::NotificationSender::new(&manager)
                        .locale("ZH-hans")
                        .send_now(&[&recipient], &notice, Some(&["mail"]))
                        .await
                        .unwrap();
                    notices.assert_sent_to_matching(
                        &NotificationTarget::from(recipient.route.clone()),
                        notice.kind(),
                        |entry| entry.locale.as_deref() == Some("zh-Hans"),
                    );
                    assert!(
                        openrust::notifications::NotificationSender::new(&manager)
                            .locale("zh_CN")
                            .send_now(&[&recipient], &notice, Some(&["mail"]))
                            .await
                            .is_err()
                    );
                    notices.assert_sent_to_once(
                        &NotificationTarget::from(recipient.route),
                        notice.kind(),
                    );
                    assert_eq!(Lang::get_locale().unwrap(), "en");
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn real_artisan_worker_preserves_bcp47_mail_and_notification_locales() {
    let root = fixture(None, None, None);
    let records = root.0.join("locale-records.jsonl");
    let config_path = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["fixture"]["locale_records"] = json!(true);
    config["mail"]["default"] = json!("locale");
    config["mail"]["mailers"]["locale"] = json!({"transport":"locale","path":records});
    std::fs::write(config_path, config.to_string()).unwrap();
    let translated_titles = [
        ("en", "English receipt"),
        ("zh-Hans", "简体收据"),
        ("zh-Hant", "繁體收據"),
        ("ja", "領収書"),
        ("ko", "영수증"),
        ("fr", "Reçu"),
        ("de", "Beleg"),
        ("es", "Recibo"),
        ("pt", "Recibo"),
        ("it", "Ricevuta"),
        ("ru", "Квитанция"),
        ("ar", "إيصال"),
        ("hi", "रसीद"),
        ("id", "Kuitansi"),
        ("vi", "Biên lai"),
        ("th", "ใบเสร็จ"),
        ("tr", "Makbuz"),
        ("nl", "Ontvangstbewijs"),
    ];
    for (locale, title) in translated_titles {
        std::fs::create_dir_all(root.0.join("lang").join(locale)).unwrap();
        std::fs::write(
            root.0.join("lang").join(locale).join("receipt.json"),
            json!({"title":title}).to_string(),
        )
        .unwrap();
    }
    std::fs::write(
        root.0.join("resources/views/receipt.blade.html"),
        "<p>{{ trans('receipt.title') }}</p>",
    )
    .unwrap();
    let mut application = app(&root.0);
    application.boot().await.unwrap();
    let db = setup(&application).await;
    let manager = application.container().make::<ChannelManager>().unwrap();
    application
        .call(
            Callback::new(&[], move |_| {
                let manager = manager.clone();
                async move {
                    for (locale, _) in translated_titles {
                        // 同时保留真实Worker对标签大小写规范化的回归。
                        let locale = match locale {
                            "zh-Hans" => "ZH-hans",
                            "zh-Hant" => "ZH-hant",
                            other => other,
                        };
                        Mail::to("locale@example.test")
                            .unwrap()
                            .locale(locale)
                            .queue(&Receipt, Default::default(), None)
                            .await
                            .unwrap();
                        openrust::notifications::NotificationSender::new(&manager)
                            .locale(locale)
                            .send(&[&user()], &Payment { queued: true }, None)
                            .await
                            .unwrap();
                        assert_eq!(Lang::get_locale().unwrap(), "en");
                    }
                    assert!(
                        Mail::to("locale@example.test")
                            .unwrap()
                            .locale("zh_CN")
                            .queue(&Receipt, Default::default(), None)
                            .await
                            .is_err()
                    );
                    Mail::to("default@example.test")
                        .unwrap()
                        .queue(&Receipt, Default::default(), None)
                        .await
                        .unwrap();
                    Ok(())
                }
            }),
            Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 55);
    let serialized = db.table("jobs").pluck_values("payload").await.unwrap();
    let payloads = serialized
        .iter()
        .map(|value| match value {
            Value::Text(text) => text.as_str(),
            _ => panic!("队列载荷应序列化为 JSON 文本"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(payloads.contains("zh-Hans") && payloads.contains("zh-Hant"));
    assert!(!payloads.contains("ZH-hans") && !payloads.contains("zh_CN"));
    artisan(
        &root.0,
        &[
            "queue:work",
            "database",
            "--queue=default,mail,database",
            "--stop-when-empty",
            "--sleep=0",
        ],
    )
    .await;
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(
        db.table("notifications").count_column("*").await.unwrap(),
        18
    );
    let records: Vec<Json> = std::fs::read_to_string(records)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 37);

    for (locale, title) in translated_titles {
        let mail = records
            .iter()
            .find(|row| row["html"] == format!("<p>{title}</p>"))
            .unwrap();
        assert_eq!(mail["subject"], "Order receipt");
        // 邮件的临时语言只包围 compose；传输阶段已恢复任务默认语言。
        assert_eq!(mail["locale"], "en", "{locale}");
    }
    for (locale, _) in translated_titles {
        let notice = records
            .iter()
            .find(|row| row["subject"] == format!("Payment confirmation ({locale})"))
            .unwrap();
        assert_eq!(notice["locale"], locale);
        assert!(
            notice["html"]
                .as_str()
                .unwrap()
                .contains(&format!("lang=\"{locale}\""))
        );
    }
    // Lang::withLocale 只控制单次投递，App 配置仍是当前任务默认值。
    assert!(records.iter().all(|row| row["app_locale"] == "en"));
    assert_eq!(application.current_locale().unwrap(), "en");
}
