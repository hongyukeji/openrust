use std::sync::Arc;

use crate::{
    contracts::{
        events::Dispatcher as _,
        mail::{MailQueue, Mailer as Contract},
    },
    database::Transaction,
    events::{Dispatcher, EventContext, ListenerResponse},
    foundation::observability::trace_notification,
    queue::{Delay, DispatchOptions},
    support::facades::Lang,
    view,
};

use super::{
    DeliveredMessage, Email, MailFuture, MailResult, Mailable, MessageDraft, SendQueuedMailable,
    mailables::Address,
    message_customization::MessageCustomizers,
    pending_mail::Recipients,
    transport::{ArrayTransport, Transport},
};

/// Builds messages and dispatches them through the selected transport.
pub struct Mailer {
    pub(super) queue_connection: Option<String>,
    pub(super) queue: Option<String>,
    pub(crate) name: String,
    pub(super) from: Option<Address>,
    pub(super) defaults: std::sync::Mutex<super::address_defaults::Defaults>,
    pub(super) owner: std::sync::Weak<crate::container::Container>,
    pub(super) views: Arc<view::Factory>,
    pub(super) markdown: super::Markdown,
    pub(super) events: Arc<Dispatcher>,
    pub(super) transport: Arc<dyn Transport>,
    pub(super) captured: Option<Arc<ArrayTransport>>,
    pub(super) fake: super::mail_fake::FakeState,
    pub(super) typed_fakes: Arc<super::typed_fake::Fakes>,
    pub(super) customizers: Arc<MessageCustomizers>,
}

impl Mailer {
    fn change_address(
        &self,
        change: impl FnOnce(&mut super::address_defaults::Defaults),
    ) -> MailResult<()> {
        use crate::contracts::container::Container as _;
        let owner = self
            .owner
            .upgrade()
            .ok_or_else(|| super::composition("邮件应用不可用"))?;
        if owner.has_active_scope() {
            let state = owner
                .make::<super::address_defaults::AddressOverrides>()
                .map_err(super::composition)?;
            change(
                state
                    .0
                    .lock()
                    .expect("邮件地址覆盖锁中毒")
                    .entry(self.name.clone())
                    .or_default(),
            );
        } else {
            // Provider 启动配置属于应用默认值；请求／任务中的覆盖只留在当前作用域。
            change(&mut self.defaults.lock().expect("邮件默认地址锁中毒"));
        }
        Ok(())
    }

    pub fn always_from(&self, address: impl Into<Address>) -> MailResult<()> {
        self.change_address(|defaults| defaults.from = Some(address.into()))
    }
    pub fn always_to(&self, address: impl Into<Address>) -> MailResult<()> {
        self.change_address(|defaults| defaults.to = Some(address.into()))
    }
    pub fn always_reply_to(&self, address: impl Into<Address>) -> MailResult<()> {
        self.change_address(|defaults| defaults.reply_to = Some(address.into()))
    }
    pub fn always_return_path(&self, address: impl Into<String>) -> MailResult<()> {
        self.change_address(|defaults| defaults.return_path = Some(address.into()))
    }

    fn addresses(&self) -> super::address_defaults::Defaults {
        use crate::contracts::container::Container as _;
        let mut defaults = self.defaults.lock().expect("邮件默认地址锁中毒").clone();
        if let Some(state) = self.owner.upgrade().and_then(|owner| {
            owner
                .make::<super::address_defaults::AddressOverrides>()
                .ok()
        }) && let Some(overrides) = state.0.lock().expect("邮件地址覆盖锁中毒").get(&self.name)
        {
            if overrides.from.is_some() {
                defaults.from.clone_from(&overrides.from);
            }
            if overrides.to.is_some() {
                defaults.to.clone_from(&overrides.to);
            }
            if overrides.reply_to.is_some() {
                defaults.reply_to.clone_from(&overrides.reply_to);
            }
            if overrides.return_path.is_some() {
                defaults.return_path.clone_from(&overrides.return_path);
            }
        }
        defaults
    }

    pub fn sent(&self) -> Option<Vec<DeliveredMessage>> {
        self.captured.as_ref().map(|transport| transport.messages())
    }

    pub async fn send(&self, mailable: &dyn Mailable) -> MailResult<Option<DeliveredMessage>> {
        self.deliver(mailable, Recipients::default()).await
    }

    pub async fn send_now(&self, mailable: &dyn Mailable) -> MailResult<Option<DeliveredMessage>> {
        self.send_now_to(mailable, Recipients::default()).await
    }

    pub async fn queue(
        &self,
        mailable: &dyn Mailable,
        options: DispatchOptions,
        transaction: Option<&mut Transaction>,
    ) -> MailResult<Option<String>> {
        self.enqueue(mailable, Recipients::default(), options, transaction)
            .await
    }

    pub(super) async fn deliver(
        &self,
        mailable: &dyn Mailable,
        recipients: Recipients,
    ) -> MailResult<Option<DeliveredMessage>> {
        if let Some(options) = mailable.queue_options() {
            self.enqueue(mailable, recipients, options, None).await?;
            return Ok(None);
        }
        self.send_immediately(mailable, recipients).await
    }

    pub(super) async fn send_now_to(
        &self,
        mailable: &dyn Mailable,
        recipients: Recipients,
    ) -> MailResult<Option<DeliveredMessage>> {
        self.send_immediately(mailable, recipients).await
    }

    pub(super) async fn send_immediately(
        &self,
        mailable: &dyn Mailable,
        recipients: Recipients,
    ) -> MailResult<Option<DeliveredMessage>> {
        self.send_with_context(mailable, recipients, mailable.kind(), false)
            .await
    }

    pub(super) async fn send_with_context(
        &self,
        mailable: &dyn Mailable,
        recipients: Recipients,
        kind: &str,
        queued: bool,
    ) -> MailResult<Option<DeliveredMessage>> {
        let locale = recipients
            .locale
            .as_deref()
            .or_else(|| mailable.locale())
            .map(crate::localization::canonical_locale)
            .transpose()
            .map_err(super::composition)?;
        let message = match locale.as_deref() {
            Some(locale) => Lang::with_locale(locale, self.compose(mailable, &recipients))
                .await
                .map_err(super::composition)??,
            None => self.compose(mailable, &recipients).await?,
        };
        self.deliver_composed(message, kind, queued, locale).await
    }

    pub(super) async fn deliver_composed(
        &self,
        message: Email,
        kind: &str,
        queued: bool,
        locale: Option<String>,
    ) -> MailResult<Option<DeliveredMessage>> {
        let fake = self.fake.read().expect("mail fake lock poisoned").clone();
        if let Some(fake) = fake {
            let sent = DeliveredMessage::new(message, Default::default());
            fake.record(super::RecordedMail {
                kind: kind.into(),
                mailer: self.name.clone(),
                envelope: sent.message.1.envelope.clone(),
                locale: locale.clone().or_else(|| Lang::get_locale().ok()),
                message: Some(sent.clone()),
                queue: None,
            });
            return Ok(Some(sent));
        }
        self.transmit(message, kind, queued).await
    }

    pub(super) async fn transmit(
        &self,
        message: Email,
        kind: &str,
        queued: bool,
    ) -> MailResult<Option<DeliveredMessage>> {
        let before = self
            .events
            .until(
                Arc::new(super::events::MessageSending {
                    mailer: self.name.clone(),
                    message: message.clone(),
                }),
                &mut EventContext::new(),
            )
            .await
            .map_err(super::composition)?;
        if matches!(before, Some(ListenerResponse::Stop))
            || matches!(before, Some(ListenerResponse::Value(value)) if value.downcast_ref::<bool>() == Some(&false))
        {
            return Ok(None);
        }
        let span = tracing::debug_span!(
            target: "mail",
            "mail",
            otel.name = "mail.send",
            otel.kind = "client",
            otel.status_code = tracing::field::Empty,
            sentry.name = "mail.send",
            sentry.op = "mail.send",
            mail.mailer = self.name.as_str(),
            error.type = tracing::field::Empty,
        );
        let receipt =
            trace_notification(span, async { self.transport.send(&message).await }).await?;
        let sent = DeliveredMessage::new(message, receipt);
        self.events
            .dispatch(
                Arc::new(super::events::MessageSent {
                    mailer: self.name.clone(),
                    sent: sent.clone(),
                    mailable: kind.into(),
                    queued,
                }),
                &mut EventContext::new(),
            )
            .await
            .map_err(super::composition)?;
        Ok(Some(sent))
    }

    async fn compose(&self, mailable: &dyn Mailable, recipients: &Recipients) -> MailResult<Email> {
        trace_notification(
            super::render_span(),
            self.compose_message(mailable, recipients),
        )
        .await
    }

    async fn compose_message(
        &self,
        mailable: &dyn Mailable,
        recipients: &Recipients,
    ) -> MailResult<Email> {
        let draft = self.render_draft(mailable, recipients)?;
        Email::prepare(draft).await
    }

    pub(super) fn render_draft(
        &self,
        mailable: &dyn Mailable,
        recipients: &Recipients,
    ) -> MailResult<MessageDraft> {
        let defaults = self.addresses();
        let mailable = mailable.build().map_err(super::composition)?;
        let mut envelope = mailable.envelope()?;
        recipients.fill(&mut envelope);
        if envelope.from.is_none() {
            envelope.from = defaults.from.clone().or_else(|| self.from.clone());
        }
        if let Some(address) = defaults.reply_to {
            envelope.reply_to.insert(0, address);
        }
        if envelope.return_path.is_none() {
            envelope.return_path = defaults.return_path;
        }
        let mut draft = MessageDraft::render(
            envelope,
            mailable.headers()?,
            mailable.content()?,
            &self.views,
            &self.markdown,
        )?;
        self.customizers.apply(&mut draft)?;
        mailable.append_attachments(&mut draft);
        if let Some(address) = defaults.to {
            draft.envelope.to = vec![address];
            draft.envelope.cc.clear();
            draft.envelope.bcc.clear();
        }
        Ok(draft)
    }

    pub(crate) fn apply_queue_defaults(&self, options: &mut DispatchOptions) {
        if options.connection.is_none() {
            options.connection = self.queue_connection.clone();
        }
        if options.queue.is_none() {
            options.queue = self.queue.clone();
        }
    }

    pub(super) async fn enqueue(
        &self,
        mailable: &dyn Mailable,
        recipients: Recipients,
        mut options: DispatchOptions,
        transaction: Option<&mut Transaction>,
    ) -> MailResult<Option<String>> {
        self.apply_queue_defaults(&mut options);
        let fake = self.fake.read().expect("mail fake lock poisoned").clone();
        if let Some(fake) = fake {
            let prepared = super::PreparedMail::prepare(self, mailable, recipients)?;
            fake.record(super::RecordedMail {
                kind: mailable.kind().into(),
                mailer: self.name.clone(),
                envelope: prepared.draft.envelope,
                locale: prepared.locale,
                message: None,
                queue: Some(options),
            });
            return Ok(None);
        }
        SendQueuedMailable::dispatch(self, mailable, recipients, options, transaction).await
    }
}

impl Contract for Mailer {
    fn send<'a>(
        &'a self,
        mailable: &'a dyn Mailable,
    ) -> MailFuture<'a, MailResult<Option<DeliveredMessage>>> {
        Box::pin(self.send(mailable))
    }

    fn send_now<'a>(
        &'a self,
        mailable: &'a dyn Mailable,
    ) -> MailFuture<'a, MailResult<Option<DeliveredMessage>>> {
        Box::pin(self.send_immediately(mailable, Recipients::default()))
    }
}

impl MailQueue for Mailer {
    fn queue<'a>(
        &'a self,
        mailable: &'a dyn Mailable,
        queue: Option<&'a str>,
    ) -> MailFuture<'a, MailResult<Option<String>>> {
        Box::pin(self.enqueue(
            mailable,
            Recipients::default(),
            queue_options(mailable, queue, None),
            None,
        ))
    }

    fn later<'a>(
        &'a self,
        delay: Delay,
        mailable: &'a dyn Mailable,
        queue: Option<&'a str>,
    ) -> MailFuture<'a, MailResult<Option<String>>> {
        Box::pin(self.enqueue(
            mailable,
            Recipients::default(),
            queue_options(mailable, queue, Some(delay)),
            None,
        ))
    }
}

fn queue_options(
    mailable: &dyn Mailable,
    queue: Option<&str>,
    delay: Option<Delay>,
) -> DispatchOptions {
    let mut options = mailable.queue_options().unwrap_or_default();
    if let Some(queue) = queue {
        options.queue = Some(queue.into());
    }
    if delay.is_some() {
        options.delay = delay;
    }
    options
}
