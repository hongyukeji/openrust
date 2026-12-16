// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use super::{__Deliver, Channel, Receives, ToChannel};
use super::{Mail, ReceivesMail, ToMail};
#[cfg(feature = "sms")]
use super::{ReceivesSms, Sms, ToSms};
use crate::{Result, time::Moment};
use futures_util::future::BoxFuture;
use std::{
    any::{TypeId, type_name},
    fmt,
    future::IntoFuture,
    marker::PhantomData,
    panic::Location,
};

pub trait Notifiables<'a, N> {
    fn into_notifiables(self) -> Vec<&'a N>;
}

impl<'a, N> Notifiables<'a, N> for &'a N {
    fn into_notifiables(self) -> Vec<&'a N> {
        vec![self]
    }
}

impl<'a, N> Notifiables<'a, N> for &'a [N] {
    fn into_notifiables(self) -> Vec<&'a N> {
        self.iter().collect()
    }
}

impl<'a, N> Notifiables<'a, N> for &'a Vec<N> {
    fn into_notifiables(self) -> Vec<&'a N> {
        self.iter().collect()
    }
}

impl<'a, N> Notifiables<'a, N> for Vec<&'a N> {
    fn into_notifiables(self) -> Vec<&'a N> {
        self
    }
}

use super::fake::{Messages, Route};

pub trait NotifiedBy<T> {
    #[doc(hidden)]
    fn __routes(&self) -> Vec<Route>;
}

impl<T: Notification<N>, N> NotifiedBy<T> for N {
    fn __routes(&self) -> Vec<Route> {
        <T::Channels as sealed::Channels<T, N>>::routes(self)
    }
}

pub trait Notification<N>: Send + Sync + Sized + 'static {
    type Channels: Channels<Self, N>;

    fn channels(&self, notifiable: &N, channels: &mut Selected<Self, N>) {
        let _ = notifiable;
        <Self::Channels as sealed::Channels<Self, N>>::add_all(channels);
    }
}

pub trait Delivers<T, N>: sealed::Channel<T, N> {}

impl<T: ToMail<N>, N: ReceivesMail> Delivers<T, N> for Mail {}
#[cfg(feature = "sms")]
impl<T: ToSms<N>, N: ReceivesSms> Delivers<T, N> for Sms {}

impl<C: Channel, T: ToChannel<C, N>, N: Receives<C>> Delivers<T, N> for C {}

pub trait Channels<T, N>: sealed::Channels<T, N> {}

impl<T, N, C: sealed::Channels<T, N>> Channels<T, N> for C {}

pub struct Selected<T, N> {
    channels: Vec<(TypeId, &'static str, sealed::Prepare<T, N>)>,
    notification: PhantomData<fn(&T, &N)>,
}

impl<T, N> Selected<T, N> {
    const fn new() -> Self {
        Self {
            channels: Vec::new(),
            notification: PhantomData,
        }
    }

    pub fn add<C: Delivers<T, N> + Copy>(&mut self, channel: C) -> &mut Self {
        let _ = channel;
        self.push::<C>()
    }

    fn push<C: Delivers<T, N>>(&mut self) -> &mut Self {
        let channel = TypeId::of::<C>();
        if !self.channels.iter().any(|(added, ..)| *added == channel) {
            self.channels.push((channel, C::NAME, C::prepare));
        }
        self
    }
}

impl<T, N> fmt::Debug for Selected<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.channels.iter().map(|(_, name, _)| *name).collect();
        f.debug_tuple("Selected").field(&names).finish()
    }
}

pub fn to<'a, N: Sync>(notifiables: impl Notifiables<'a, N>) -> PendingNotification<'a, N> {
    PendingNotification {
        notifiables: notifiables.into_notifiables(),
    }
}

#[must_use = "a notification is sent only by `send` or `queue`"]
pub struct PendingNotification<'a, N> {
    notifiables: Vec<&'a N>,
}

impl<'a, N: Sync> PendingNotification<'a, N> {
    #[track_caller]
    pub fn send<T: Notification<N>>(self, notification: T) -> PendingSend<'a, N, T> {
        PendingSend {
            notifiables: self.notifiables,
            notification,
            caller: Location::caller(),
        }
    }

    #[track_caller]
    pub fn queue<T: Notification<N>>(self, notification: T) -> PendingQueue<'a, N, T> {
        PendingQueue {
            notifiables: self.notifiables,
            notification,
            placement: Placement::default(),
            caller: Location::caller(),
        }
    }
}

impl<N> fmt::Debug for PendingNotification<'_, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingNotification")
            .field("notifiables", &self.notifiables.len())
            .finish()
    }
}

#[must_use = "a notification is sent only when awaited"]
pub struct PendingSend<'a, N, T> {
    notifiables: Vec<&'a N>,
    notification: T,
    caller: &'static Location<'static>,
}

impl<'a, N: Sync, T: Notification<N>> IntoFuture for PendingSend<'a, N, T> {
    type Output = Result<()>;
    type IntoFuture = BoxFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            deliver(self.notification, &self.notifiables, None)
                .await
                .map_err(|error| error.at(self.caller))
        })
    }
}

pub use crate::queue::Placement;

impl<N, T> fmt::Debug for PendingSend<'_, N, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingSend")
            .field("notifiables", &self.notifiables.len())
            .field("notification", &type_name::<T>())
            .finish()
    }
}

#[must_use = "a notification is queued only when awaited"]
pub struct PendingQueue<'a, N, T> {
    notifiables: Vec<&'a N>,
    notification: T,
    placement: Placement,
    caller: &'static Location<'static>,
}

impl<N, T> PendingQueue<'_, N, T> {
    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.placement.connection = Some(connection.into());
        self
    }

    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.placement.queue = Some(queue.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<Moment>) -> Self {
        self.placement.delay = Some(delay.into());
        self
    }
}

impl<'a, N: Sync, T: Notification<N>> IntoFuture for PendingQueue<'a, N, T> {
    type Output = Result<()>;
    type IntoFuture = BoxFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            deliver(self.notification, &self.notifiables, Some(self.placement))
                .await
                .map_err(|error| error.at(self.caller))
        })
    }
}

impl<N, T> fmt::Debug for PendingQueue<'_, N, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingQueue")
            .field("notifiables", &self.notifiables.len())
            .field("notification", &type_name::<T>())
            .field("placement", &self.placement)
            .finish()
    }
}

async fn deliver<N: Sync, T: Notification<N>>(
    notification: T,
    recipients: &[&N],
    placement: Option<Placement>,
) -> Result<()> {
    // 全部消息通过校验后才允许第一条投递。
    use crate::{notifications::NotificationFacade, support::facades::Facade};
    let fake = NotificationFacade::get_facade_root()?.typed_fakes.active();
    let mut records = Vec::new();
    let mut deliveries = Vec::new();
    for &recipient in recipients {
        let mut selected = Selected::new();
        notification.channels(recipient, &mut selected);
        let mut messages = fake.as_ref().map(|_| Messages::default());
        for (_, _, prepare) in selected.channels {
            deliveries.extend(prepare(&notification, recipient, messages.as_mut())?);
        }
        if let Some(mut record) = messages
            && (record.mail.is_some() || record.has_sms() || !record.channels.is_empty())
        {
            if let Some(placement) = &placement {
                placement.validate(&record)?;
            }
            record.routes = <N as NotifiedBy<T>>::__routes(recipient);
            record.queued = placement.is_some();
            records.push(record);
        }
    }
    if let Some(fake) = fake {
        if placement.is_some() {
            return crate::queue::after_commit(move || async move {
                fake.record(notification, records);
                Ok(())
            })
            .await;
        }
        fake.record(notification, records);
        return Ok(());
    }
    for delivery in deliveries {
        delivery(placement.clone()).await?;
    }
    Ok(())
}

impl Placement {
    fn validate(&self, record: &Messages) -> Result<()> {
        use crate::support::facades::{Facade, Queue};
        let queue = Queue::get_facade_root()?;
        if let Some(name) = &record.mailer {
            let mailer = crate::mail::Mail::mailer(Some(name))?;
            let mut options = self.clone().into_options();
            mailer.apply_queue_defaults(&mut options);
            queue.route_chain_step(&options)?;
        }
        #[cfg(feature = "sms")]
        if record.has_sms() {
            let mut options = self.clone().into_options();
            crate::support::facades::Sms::get_facade_root()?.apply_queue_defaults(&mut options)?;
            queue.route_chain_step(&options)?;
        }
        if !record.channels.is_empty() {
            queue.route_chain_step(&self.clone().into_options())?;
        }
        Ok(())
    }
}

mod sealed {
    use super::super::fake::ChannelMessage;
    use super::{__Deliver, BoxFuture, Placement, Receives, Result, Selected, ToChannel};
    use super::{Mail, ReceivesMail, ToMail};
    use super::{Messages, Route};
    #[cfg(feature = "sms")]
    use super::{ReceivesSms, Sms, ToSms};
    use std::sync::Arc;

    pub(super) type Prepared =
        Box<dyn FnOnce(Option<Placement>) -> BoxFuture<'static, Result<()>> + Send>;
    pub(super) type Prepare<T, N> = fn(&T, &N, Option<&mut Messages>) -> Result<Option<Prepared>>;

    pub trait Channel<T, N>: 'static {
        const NAME: &'static str;
        fn route(recipient: &N) -> Route;
        fn prepare(
            notification: &T,
            recipient: &N,
            record: Option<&mut Messages>,
        ) -> Result<Option<Prepared>>;
    }

    impl<T: ToMail<N>, N: ReceivesMail> Channel<T, N> for Mail {
        const NAME: &'static str = "mail";
        fn route(recipient: &N) -> Route {
            Route::Mail(recipient.mail_address())
        }

        fn prepare(
            notification: &T,
            recipient: &N,
            record: Option<&mut Messages>,
        ) -> Result<Option<Prepared>> {
            use crate::mail::{DeliveryRecipients, Mailable, PreparedMail};
            let Some(address) = recipient.mail_address() else {
                return Ok(None);
            };
            let mailable = notification.mail(recipient)?;
            let mailer = crate::mail::Mail::mailer(mailable.mailer())?;
            let subject = std::any::type_name::<T>();
            let message =
                PreparedMail::prepare(&mailer, &mailable, DeliveryRecipients::to(vec![address]))?
                    .with_kind(subject);
            if let Some(record) = record {
                record.mailer = Some(mailer.name.clone());
                record.mail = Some((
                    crate::mail::Email::render(message.draft)?,
                    Arc::new(mailable),
                ));
                return Ok(None);
            }
            Ok(Some(Box::new(move |placement| {
                Box::pin(async move {
                    let Some(placement) = placement else {
                        if let Some(message) = message.send_to_fake(&mailer, mailable)? {
                            message.send(false).await?;
                        }
                        return Ok(());
                    };
                    message
                        .queue_after_commit(mailer, subject, placement.into_options(), mailable)
                        .await
                })
            })))
        }
    }

    #[cfg(feature = "sms")]
    impl<T: ToSms<N>, N: ReceivesSms> Channel<T, N> for Sms {
        const NAME: &'static str = "sms";
        fn route(recipient: &N) -> Route {
            Route::Sms(recipient.sms_number())
        }

        fn prepare(
            notification: &T,
            recipient: &N,
            record: Option<&mut Messages>,
        ) -> Result<Option<Prepared>> {
            let Some(number) = recipient.sms_number() else {
                return Ok(None);
            };
            let message = crate::sms::to(number).prepare(notification.sms(recipient)?.into())?;
            if let Some(record) = record {
                record.sms = Some(message.message);
                return Ok(None);
            }
            Ok(Some(Box::new(move |placement| {
                Box::pin(async move {
                    match placement {
                        Some(placement) => {
                            message
                                .queue(placement.into_options(), Some(std::any::type_name::<T>()))
                                .await
                        }
                        None => message.send().await.map(drop),
                    }
                })
            })))
        }
    }

    impl<C: super::Channel, T: ToChannel<C, N>, N: Receives<C>> Channel<T, N> for C {
        const NAME: &'static str = C::NAME;
        fn route(recipient: &N) -> Route {
            Route::Channel(
                C::NAME,
                serde_json::to_value(<N as Receives<C>>::route(recipient)).unwrap_or_default(),
            )
        }

        fn prepare(
            notification: &T,
            recipient: &N,
            record: Option<&mut Messages>,
        ) -> Result<Option<Prepared>> {
            let Some(route) = <N as Receives<C>>::route(recipient) else {
                return Ok(None);
            };
            let message = <T as ToChannel<C, N>>::message(notification, recipient)?.into();
            C::check(&message)?;
            if let Some(record) = record {
                record.channels.push(ChannelMessage {
                    channel: C::NAME,
                    message: Arc::new(message),
                });
                return Ok(None);
            }
            Ok(Some(Box::new(move |placement| {
                Box::pin(async move {
                    let Some(placement) = placement else {
                        return C::send(route, message).await;
                    };
                    let job = __Deliver::<C>::new(route, message)?;
                    let mut pending =
                        crate::queue::dispatch(job).display_name(std::any::type_name::<T>());
                    if let Some(connection) = placement.connection {
                        pending = pending.on_connection(connection);
                    }
                    if let Some(queue) = placement.queue {
                        pending = pending.on_queue(queue);
                    }
                    if let Some(delay) = placement.delay {
                        pending = pending.delay(delay);
                    }
                    pending.await.map(drop)
                })
            })))
        }
    }

    pub trait Channels<T, N> {
        fn add_all(selected: &mut Selected<T, N>);
        fn routes(recipient: &N) -> Vec<Route>;
    }

    #[cfg(feature = "sms")]
    impl<T: ToSms<N>, N: ReceivesSms> Channels<T, N> for Sms {
        fn add_all(selected: &mut Selected<T, N>) {
            selected.push::<Self>();
        }
        fn routes(recipient: &N) -> Vec<Route> {
            vec![<Self as Channel<T, N>>::route(recipient)]
        }
    }

    impl<T: ToMail<N>, N: ReceivesMail> Channels<T, N> for Mail {
        fn add_all(selected: &mut Selected<T, N>) {
            selected.push::<Self>();
        }
        fn routes(recipient: &N) -> Vec<Route> {
            vec![<Self as Channel<T, N>>::route(recipient)]
        }
    }

    impl<C: super::Channel, T, N> Channels<T, N> for C
    where
        Self: super::Delivers<T, N>,
    {
        fn add_all(selected: &mut Selected<T, N>) {
            selected.push::<Self>();
        }
        fn routes(recipient: &N) -> Vec<Route> {
            vec![<Self as Channel<T, N>>::route(recipient)]
        }
    }

    macro_rules! tuples {
        ($($channel:ident),+) => {
            impl<T, N, $($channel: super::Delivers<T,N>),+> Channels<T,N> for ($($channel,)+) {
                fn add_all(selected: &mut Selected<T,N>) {
                    $(selected.push::<$channel>();)+
                }
                fn routes(recipient: &N) -> Vec<Route> {
                    vec![$(<$channel as Channel<T, N>>::route(recipient)),+]
                }
            }
        };
    }
    tuples!(A);
    tuples!(A, B);
    tuples!(A, B, C);
    tuples!(A, B, C, D);
}
