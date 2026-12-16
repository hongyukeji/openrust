//! 类型化通知渠道与接收人路由。

mod dispatch;
mod fake;
pub use dispatch::NotifiedBy;
pub use dispatch::{
    Channels, Delivers, Notifiables, Notification, PendingNotification, PendingQueue, PendingSend,
    Selected, to,
};
pub(crate) use fake::Fakes;
pub use fake::{NotificationFake, SentNotification, fake};

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    Result,
    queue::{__queueable::ModelRows, Attempt, Job, JobOptions, Queueable},
    slack,
    support::facades::Crypt,
};
pub use openrust_routing_macros::notification_channel as channel;

#[derive(Debug, Clone, Copy)]
pub struct Mail;

pub trait ToMail<N> {
    fn mail(&self, notifiable: &N) -> Result<impl crate::mail::Mailable + 'static>;
}

pub trait ReceivesMail {
    fn mail_address(&self) -> Option<crate::mail::Address>;
}

pub trait Channel: Copy + Send + Sync + 'static {
    const NAME: &'static str;
    type Route: Serialize + DeserializeOwned + Send + Sync + 'static;
    type Message: Serialize + DeserializeOwned + Send + Sync + 'static;

    fn send(route: Self::Route, message: Self::Message) -> impl Future<Output = Result<()>> + Send;

    fn queue(
        route: Self::Route,
        message: Self::Message,
        options: crate::queue::DispatchOptions,
        subject: &'static str,
    ) -> impl Future<Output = Result<()>> + Send {
        async move {
            let job = __Deliver::<Self>::new(route, message)?;
            let mut pending = crate::queue::dispatch(job).display_name(subject);
            if let Some(connection) = options.connection {
                pending = pending.on_connection(connection);
            }
            if let Some(queue) = options.queue {
                pending = pending.on_queue(queue);
            }
            if let Some(delay) = options.delay {
                pending = match delay {
                    crate::queue::Delay::For(duration) => pending.delay(duration),
                    crate::queue::Delay::Until(time) => pending.delay(time),
                };
            }
            pending.await.map(drop)
        }
    }

    fn check(_message: &Self::Message) -> Result<()> {
        Ok(())
    }
}

pub trait Receives<C: Channel> {
    fn route(&self) -> Option<C::Route>;
}

pub trait ToChannel<C: Channel, N> {
    fn message(&self, notifiable: &N) -> Result<impl Into<C::Message>>;
}

#[derive(Debug, Clone, Copy)]
pub struct Slack;

pub trait ReceivesSlack {
    fn slack_route(&self) -> Option<slack::Route>;
}

impl<N: ReceivesSlack> Receives<Slack> for N {
    fn route(&self) -> Option<slack::Route> {
        self.slack_route()
    }
}

#[channel(name = "slack.deliver.v1")]
impl Slack {
    fn check(message: &slack::Message) -> Result<()> {
        message.check()
    }

    pub async fn send(route: slack::Route, message: slack::Message) -> Result<()> {
        Self::check(&message)?;
        crate::notifications::channels::SlackChannel::send_typed(route, message).await?;
        Ok(())
    }
}

#[doc(hidden)]
pub struct __Deliver<C> {
    payload: String,
    channel: std::marker::PhantomData<fn() -> C>,
}

impl<C: Channel> __Deliver<C> {
    fn new(route: C::Route, message: C::Message) -> Result<Self> {
        let bytes = serde_json::to_vec(&(C::NAME, route, message))?;
        Ok(Self {
            payload: Crypt::encrypt_string(bytes)?,
            channel: std::marker::PhantomData,
        })
    }
}

impl<C: Channel> Queueable for __Deliver<C> {
    fn __store(&self, _: &mut ModelRows) -> Result<serde_json::Value> {
        Ok(serde_json::json!({ "payload": self.payload }))
    }

    fn __assemble(value: serde_json::Value, _: &ModelRows) -> Result<Self> {
        let payload = value["payload"]
            .as_str()
            .ok_or_else(|| crate::fail("通知任务缺少密文"))?;
        Ok(Self {
            payload: payload.into(),
            channel: std::marker::PhantomData,
        })
    }

    async fn __restore(value: serde_json::Value) -> Result<Self> {
        Self::__assemble(value, &ModelRows::new())
    }
}

impl<C: Channel> Job for __Deliver<C> {
    const NAME: &'static str = C::NAME;

    fn options() -> JobOptions {
        crate::queue::delivery::options()
    }

    async fn handle(self, attempt: &Attempt) -> Result<()> {
        let bytes = Crypt::decrypt_string(self.payload.as_str())?;
        let (name, route, message): (String, C::Route, C::Message) =
            serde_json::from_slice(&bytes)?;
        if name != C::NAME {
            return Err(crate::fail("通知任务渠道不匹配"));
        }
        match C::send(route, message).await {
            Err(error)
                if error
                    .chain()
                    .any(|source| source.is::<crate::queue::delivery::Refused>()) =>
            {
                attempt.fail(error);
                Ok(())
            }
            result => result,
        }
    }
}
