use serde::{Deserialize, Serialize};

use crate::{
    contracts::queue::JobHandler,
    database::Transaction,
    queue::{
        DispatchOptions, DispatchResult, JobContext, Payload, QueueError, QueueFuture, QueueResult,
    },
    support::facades::{Lang, Queue},
};

use super::{
    DeliveredMessage, Email, Mail, MailError, MailResult, Mailable, Mailer, MessageDraft,
    pending_mail::Recipients,
};
use crate::support::facades::Crypt;

pub struct SendQueuedMailable;

#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename = "mail.delivery")]
pub(crate) struct PreparedMail {
    mailer: String,
    kind: String,
    pub(crate) draft: MessageDraft,
    pub(super) locale: Option<String>,
}

impl PreparedMail {
    pub(crate) fn prepare(
        mailer: &Mailer,
        mailable: &dyn Mailable,
        recipients: Recipients,
    ) -> MailResult<Self> {
        let locale = recipients
            .locale
            .as_deref()
            .or_else(|| mailable.locale())
            .map(crate::localization::canonical_locale)
            .transpose()
            .map_err(super::composition)?;
        let prepare = || {
            let mut draft = mailer.render_draft(mailable, &recipients)?;
            draft.envelope.validate_delivery()?;
            draft.envelope.ensure_delivery_id();
            draft.remaining_bytes()?;
            Ok(Self {
                mailer: mailer.name.clone(),
                kind: mailable.kind().into(),
                draft,
                locale: locale.clone().or_else(|| Lang::get_locale().ok()),
            })
        };
        match locale.as_deref() {
            Some(locale) => {
                use crate::support::facades::Facade as _;
                Lang::get_facade_root()
                    .map_err(super::composition)?
                    .with_locale_sync(locale, prepare)
                    .map_err(super::composition)?
            }
            None => prepare(),
        }
    }

    pub(crate) fn send_to_fake<M: Mailable + 'static>(
        self,
        mailer: &Mailer,
        mailable: M,
    ) -> crate::Result<Option<Self>> {
        if let Some(fake) = mailer.typed_fakes.active() {
            fake.sent(mailable, mailer.name.clone(), self.draft)?;
            return Ok(None);
        }
        Ok(Some(self))
    }

    pub(crate) async fn queue_after_commit<M: Mailable + 'static>(
        self,
        mailer: std::sync::Arc<Mailer>,
        subject: &'static str,
        mut options: DispatchOptions,
        mailable: M,
    ) -> crate::Result<()> {
        let message = self;
        mailer.apply_queue_defaults(&mut options);
        use crate::support::facades::Facade;
        let (connection, queue) = Queue::get_facade_root()?.route_chain_step(&options)?;
        if let Some(fake) = mailer.typed_fakes.active() {
            use super::typed_fake::{Built, Delivery};
            let email = Email::render(message.draft)?;
            return crate::queue::after_commit(move || async move {
                let delay = options
                    .delay
                    .map(crate::queue::Delay::remaining)
                    .unwrap_or_default();
                fake.record(
                    Built::new(mailable),
                    message.mailer,
                    email,
                    Delivery::Queued {
                        connection,
                        queue,
                        delay,
                    },
                );
                Ok(())
            })
            .await;
        }
        drop(mailable);
        options.connection = Some(connection);
        options.queue = Some(queue);
        let fake = mailer.fake.read().expect("邮件替身锁已损坏").clone();
        if let Some(fake) = fake {
            return crate::queue::after_commit(move || async move {
                fake.record(super::RecordedMail {
                    kind: message.kind,
                    mailer: message.mailer,
                    envelope: message.draft.envelope,
                    locale: message.locale,
                    message: None,
                    queue: Some(options),
                });
                Ok(())
            })
            .await;
        }
        let encrypted = message.encrypt()?;
        crate::queue::after_commit(move || async move {
            SendQueuedMailable::dispatch_encrypted(encrypted, subject, options, None).await?;
            Ok(())
        })
        .await
    }

    pub(crate) fn with_kind(mut self, kind: &str) -> Self {
        self.kind = kind.into();
        self
    }

    pub(crate) fn encrypt(&self) -> MailResult<String> {
        let bytes = serde_json::to_vec(self).map_err(super::composition)?;
        Crypt::encrypt_string(bytes).map_err(super::composition)
    }

    pub(crate) fn decrypt(payload: &str) -> MailResult<Self> {
        let bytes = Crypt::decrypt_string(payload).map_err(super::composition)?;
        serde_json::from_slice(&bytes).map_err(|_| super::composition("邮件任务格式无效"))
    }

    pub(crate) async fn send(self, queued: bool) -> MailResult<Option<DeliveredMessage>> {
        let mailer = Mail::mailer(Some(&self.mailer))?;
        let message = Email::prepare(self.draft).await?;
        mailer
            .deliver_composed(message, &self.kind, queued, self.locale)
            .await
    }
}

impl Email {
    /// 使用当前或历史应用密钥读取队列邮件，不下载外部附件。
    pub fn decrypt(payload: &str) -> crate::Result<Self> {
        Ok(Self::compose(PreparedMail::decrypt(payload)?.draft)?)
    }
}

impl SendQueuedMailable {
    pub(crate) const NAME: &str = "mail.send_queued_mailable";

    pub(super) async fn dispatch(
        mailer: &Mailer,
        mailable: &dyn Mailable,
        recipients: Recipients,
        options: DispatchOptions,
        transaction: Option<&mut Transaction>,
    ) -> MailResult<Option<String>> {
        let message = PreparedMail::prepare(mailer, mailable, recipients)?;
        Self::dispatch_encrypted(
            message.encrypt()?,
            mailable.queue_subject_type(),
            options,
            transaction,
        )
        .await
    }

    async fn dispatch_encrypted(
        encrypted: String,
        subject: &'static str,
        options: DispatchOptions,
        transaction: Option<&mut Transaction>,
    ) -> MailResult<Option<String>> {
        let payload = Payload::new(Self::NAME, serde_json::json!({ "email": encrypted }))
            .map_err(MailError::Queue)?
            .with_job_subject(crate::queue::JobType::Mail, subject)
            .with_display_name(subject.into())
            .with_options(crate::queue::delivery::options());
        match Queue::dispatch(payload, options, transaction)
            .await
            .map_err(MailError::Queue)?
        {
            DispatchResult::Queued(id) => Ok(Some(id)),
            DispatchResult::Deferred | DispatchResult::Completed | DispatchResult::Duplicate => {
                Ok(None)
            }
        }
    }
}

impl JobHandler for SendQueuedMailable {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let ciphertext = payload
                .data()
                .get("email")
                .and_then(serde_json::Value::as_str)
                .ok_or(QueueError::InvalidPayload)?;
            let message =
                PreparedMail::decrypt(ciphertext).map_err(|_| QueueError::InvalidPayload)?;
            message
                .send(true)
                .await
                .inspect_err(|error| {
                    if crate::queue::delivery::refused_source(error) {
                        context.fail_without_retry();
                    }
                })
                .map_err(|source| QueueError::Execution {
                    source: std::sync::Arc::new(source),
                })?;
            Ok(())
        })
    }
}
