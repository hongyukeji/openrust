use std::{future::IntoFuture, panic::Location, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{database::Transaction, queue::DispatchOptions};

use super::{
    DeliveredMessage, MailManager, MailResult, Mailable, SentMessage,
    mailables::{Address, Envelope},
};

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Recipients {
    to: Vec<Address>,
    cc: Vec<Address>,
    bcc: Vec<Address>,
    pub(super) locale: Option<String>,
}

impl Recipients {
    pub(crate) fn to(to: Vec<Address>) -> Self {
        Self {
            to,
            ..Self::default()
        }
    }

    pub(super) fn fill(&self, envelope: &mut Envelope) {
        envelope.to.extend(self.to.iter().cloned());
        envelope.cc.extend(self.cc.iter().cloned());
        envelope.bcc.extend(self.bcc.iter().cloned());
    }
}

/// Holds recipients and delivery options before a message is sent.
#[must_use = "选择收件人后还需发送或排队"]
pub struct PendingMail<B = ()> {
    manager: B,
    mailer: Option<String>,
    recipients: Recipients,
}

pub type BoundPendingMail = PendingMail<Arc<MailManager>>;

impl PendingMail {
    #[track_caller]
    pub fn send_background<M: Mailable + 'static>(self, mailable: M) -> crate::Result<()> {
        let caller = Location::caller();
        let mailer = self.resolve(&mailable)?;
        super::background::send(mailer, mailable, self.recipients).map_err(|error| error.at(caller))
    }

    pub(super) fn deferred() -> Self {
        Self {
            manager: (),
            mailer: None,
            recipients: Recipients::default(),
        }
    }

    #[track_caller]
    pub fn send<M: Mailable>(self, mailable: M) -> PendingSend<M> {
        PendingSend {
            mail: self,
            mailable,
            caller: Location::caller(),
        }
    }

    #[track_caller]
    pub fn queue<M: Mailable>(self, mailable: M) -> PendingQueue<M> {
        PendingQueue {
            mail: self,
            mailable,
            options: crate::queue::Placement::default(),
            caller: Location::caller(),
        }
    }

    fn resolve(&self, mailable: &dyn Mailable) -> MailResult<Arc<super::Mailer>> {
        super::Mail::mailer(self.mailer.as_deref().or_else(|| mailable.mailer()))
    }
}

#[must_use = "等待后才发送邮件"]
pub struct PendingSend<M> {
    mail: PendingMail,
    mailable: M,
    caller: &'static Location<'static>,
}

impl<M: Mailable + 'static> IntoFuture for PendingSend<M> {
    type Output = crate::Result<SentMessage>;
    type IntoFuture = super::MailFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let caller = self.caller;
            let send = async move {
                let mailer = self.mail.resolve(&self.mailable)?;
                if let Some(fake) = mailer.typed_fakes.active() {
                    let prepared = super::PreparedMail::prepare(
                        &mailer,
                        &self.mailable,
                        self.mail.recipients,
                    )?;
                    fake.sent(self.mailable, mailer.name.clone(), prepared.draft)?;
                    return Ok(SentMessage::default());
                }
                mailer
                    .send_now_to(&self.mailable, self.mail.recipients)
                    .await?
                    .map(|sent| sent.receipt)
                    .ok_or_else(|| crate::fail("邮件发送已被事件监听器取消"))
            };
            send.await.map_err(|error| error.at(caller))
        })
    }
}

#[must_use = "等待后才将邮件加入队列"]
pub struct PendingQueue<M> {
    mail: PendingMail,
    mailable: M,
    options: crate::queue::Placement,
    caller: &'static Location<'static>,
}

impl<M> PendingQueue<M> {
    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.options.connection = Some(connection.into());
        self
    }

    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.options.queue = Some(queue.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<crate::time::Moment>) -> Self {
        self.options.delay = Some(delay.into());
        self
    }
}

impl<M: Mailable + 'static> IntoFuture for PendingQueue<M> {
    type Output = crate::Result<()>;
    type IntoFuture = super::MailFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let caller = self.caller;
            let mailer = self
                .mail
                .resolve(&self.mailable)
                .map_err(|error| crate::Error::from(error).at(caller))?;
            let message =
                super::PreparedMail::prepare(&mailer, &self.mailable, self.mail.recipients)
                    .map_err(|error| crate::Error::from(error).at(caller))?;
            let subject = self.mailable.queue_subject_type();
            message
                .queue_after_commit(mailer, subject, self.options.into_options(), self.mailable)
                .await
                .map_err(|error| error.at(caller))
        })
    }
}

impl PendingMail<Arc<MailManager>> {
    pub(super) fn new(manager: Arc<MailManager>, addresses: Vec<Address>) -> Self {
        Self {
            manager,
            mailer: None,
            recipients: Recipients::to(addresses),
        }
    }
}

impl<B> PendingMail<B> {
    pub fn mailer(mut self, name: impl Into<String>) -> Self {
        self.mailer = Some(name.into());
        self
    }

    pub fn to(mut self, recipients: impl super::Recipients) -> Self {
        self.recipients.to.extend(recipients.into_addresses());
        self
    }

    pub fn cc(mut self, recipients: impl super::Recipients) -> Self {
        self.recipients.cc.extend(recipients.into_addresses());
        self
    }

    pub fn bcc(mut self, recipients: impl super::Recipients) -> Self {
        self.recipients.bcc.extend(recipients.into_addresses());
        self
    }

    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.recipients.locale = Some(locale.into());
        self
    }
}

impl PendingMail<Arc<MailManager>> {
    fn resolve(&self, mailable: &dyn Mailable) -> MailResult<Arc<super::Mailer>> {
        self.manager
            .mailer(self.mailer.as_deref().or_else(|| mailable.mailer()))
    }

    pub async fn send(self, mailable: &dyn Mailable) -> MailResult<Option<DeliveredMessage>> {
        self.resolve(mailable)?
            .deliver(mailable, self.recipients)
            .await
    }

    pub async fn send_now(self, mailable: &dyn Mailable) -> MailResult<Option<DeliveredMessage>> {
        self.resolve(mailable)?
            .send_now_to(mailable, self.recipients)
            .await
    }

    pub async fn queue(
        self,
        mailable: &dyn Mailable,
        options: DispatchOptions,
        transaction: Option<&mut Transaction>,
    ) -> MailResult<Option<String>> {
        self.resolve(mailable)?
            .enqueue(mailable, self.recipients, options, transaction)
            .await
    }
}
