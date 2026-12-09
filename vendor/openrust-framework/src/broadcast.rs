//! 类型化广播事件。

pub(crate) mod fake;
pub use fake::{BroadcastFake, Broadcasted, fake};
mod anonymous;
mod channels;
pub use anonymous::{PendingChannel, PendingSend, presence, private, public};
pub use channels::{Channels, PrivateChannelDecision, PrivateChannelHandler};

use std::{
    any::{Any, TypeId},
    future::Future,
    future::IntoFuture,
    pin::Pin,
};

use crate::{
    Result,
    broadcasting::{BroadcastChannel, BroadcastEvent},
};

#[doc(hidden)]
pub use inventory as __inventory;
#[doc(hidden)]
pub use serde_json as __serde_json;

#[doc(hidden)]
pub mod __placeholder {
    pub struct Part<'a, T: ?Sized>(pub &'a T);
    pub trait ModelRoutePart {
        fn part(&self) -> String;
    }
    impl<T: crate::contracts::routing::UrlRoutable> ModelRoutePart for &&Part<'_, T> {
        fn part(&self) -> String {
            crate::url::RouteParam::to_route_param(&self.0)
        }
    }
    pub trait RoutePart {
        fn part(&self) -> String;
    }
    impl<T: crate::routing::RouteModel + crate::url::RouteParam> RoutePart for &Part<'_, T> {
        fn part(&self) -> String {
            self.0.to_route_param()
        }
    }
    pub trait DisplayPart {
        fn part(&self) -> String;
    }
    impl<T: std::fmt::Display + ?Sized> DisplayPart for Part<'_, T> {
        fn part(&self) -> String {
            self.0.to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    Public,
    Private,
    Presence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel(BroadcastChannel);

impl Channel {
    pub fn public(name: impl Into<String>) -> Result<Self> {
        Self::new(ChannelKind::Public, name.into())
    }
    pub fn private(name: impl Into<String>) -> Result<Self> {
        Self::new(ChannelKind::Private, name.into())
    }
    pub fn presence(name: impl Into<String>) -> Result<Self> {
        Self::new(ChannelKind::Presence, name.into())
    }

    fn new(kind: ChannelKind, name: String) -> Result<Self> {
        let prefix = match kind {
            ChannelKind::Public => 0,
            ChannelKind::Private => 8,
            ChannelKind::Presence => 9,
        };
        if name.is_empty()
            || prefix + name.len() > 200
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-=@,.;".contains(&byte))
        {
            return Err(crate::fail("广播频道名称无效"));
        }
        use crate::broadcasting::{Channel as Public, PresenceChannel, PrivateChannel};
        Ok(Self(match kind {
            ChannelKind::Public => Public { name }.into(),
            ChannelKind::Private => PrivateChannel { name }.into(),
            ChannelKind::Presence => PresenceChannel { name }.into(),
        }))
    }

    pub fn kind(&self) -> ChannelKind {
        match &self.0 {
            BroadcastChannel::Public(_) => ChannelKind::Public,
            BroadcastChannel::Private(_) => ChannelKind::Private,
            BroadcastChannel::Presence(_) => ChannelKind::Presence,
        }
    }

    pub fn name(&self) -> &str {
        match &self.0 {
            BroadcastChannel::Public(channel) => &channel.name,
            BroadcastChannel::Private(channel) => &channel.name,
            BroadcastChannel::Presence(channel) => &channel.name,
        }
    }
}

#[doc(hidden)]
pub trait __Event: Send + Sync + 'static {
    const __NAME: &'static str;
    fn __payload(&self) -> Result<serde_json::Value>;
}

pub trait Broadcast: __Event {
    fn broadcast_on(&self) -> Result<Vec<Channel>>;
    fn broadcast_as(&self) -> &str {
        Self::__NAME
    }
    fn broadcast_with(&self) -> Result<serde_json::Value> {
        self.__payload()
    }
    #[cfg(feature = "inertia")]
    fn broadcast_props(&self) -> Result<serde_json::Value> {
        Ok(serde_json::Value::Object(serde_json::Map::new()))
    }
    fn broadcast_when(&self) -> bool {
        true
    }
}

#[derive(Default, Debug)]
pub(crate) struct Options {
    pub(crate) connection: Option<String>,
    pub(crate) socket: Option<String>,
    pub(crate) queue_connection: Option<String>,
    pub(crate) queue: Option<String>,
}

#[derive(Default, Debug)]
enum Exclude {
    #[default]
    None,
    Others,
    Socket(String),
}

impl Exclude {
    fn resolve(self) -> Result<Option<String>> {
        let socket = match self {
            Self::None => None,
            Self::Socket(socket) => Some(socket),
            Self::Others => crate::http::request_context::broadcast_socket()
                .map(|value| {
                    value
                        .to_str()
                        .map(str::to_owned)
                        .map_err(|_| crate::abort_with(400, "广播连接 ID 无效"))
                })
                .transpose()?,
        };
        if let Some(socket) = &socket {
            validate_socket(socket)?;
        }
        Ok(socket)
    }
}

#[must_use = "广播事件仅在等待时派发"]
pub struct PendingBroadcast<E> {
    event: E,
    exclude: Exclude,
    options: Options,
}

pub fn event<E: Broadcast>(event: E) -> PendingBroadcast<E> {
    PendingBroadcast {
        event,
        exclude: Exclude::None,
        options: Options::default(),
    }
}

impl<E: Broadcast> PendingBroadcast<E> {
    pub fn to_others(mut self) -> Self {
        self.exclude = Exclude::Others;
        self
    }
    pub fn except_socket(mut self, socket: impl Into<String>) -> Self {
        self.exclude = Exclude::Socket(socket.into());
        self
    }
    pub fn via(mut self, connection: impl Into<String>) -> Self {
        self.options.connection = Some(connection.into());
        self
    }
    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.options.queue_connection = Some(connection.into());
        self
    }
    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.options.queue = Some(queue.into());
        self
    }
}

impl<E: Broadcast> IntoFuture for PendingBroadcast<E> {
    type Output = Result<()>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;
    fn into_future(mut self) -> Self::IntoFuture {
        Box::pin(async move {
            self.options.socket = self.exclude.resolve()?;
            crate::event::dispatch_with_options(self.event, self.options).await
        })
    }
}

pub fn validate_socket(socket: &str) -> Result<()> {
    if socket.len() <= 200
        && socket.split_once('.').is_some_and(|(left, right)| {
            !left.is_empty()
                && !right.is_empty()
                && left.bytes().all(|byte| byte.is_ascii_digit())
                && right.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        Ok(())
    } else {
        Err(crate::abort_with(400, "广播连接 ID 无效"))
    }
}

#[doc(hidden)]
pub struct __Registration {
    type_id: fn() -> TypeId,
    prepare: fn(&(dyn Any + Send + Sync)) -> Result<Option<BroadcastEvent>>,
    immediately: bool,
}

impl __Registration {
    pub const fn new<E: Broadcast>(immediately: bool) -> Self {
        Self {
            type_id: TypeId::of::<E>,
            prepare: prepare::<E>,
            immediately,
        }
    }
}
inventory::collect!(__Registration);

fn prepare<E: Broadcast>(event: &(dyn Any + Send + Sync)) -> Result<Option<BroadcastEvent>> {
    let event = event.downcast_ref::<E>().expect("广播注册与事件类型一致");
    if !event.broadcast_when() {
        return Ok(None);
    }
    let channels = event.broadcast_on()?;
    if channels.is_empty() {
        return Ok(None);
    }
    let name = event.broadcast_as();
    validate_name(name)?;
    let serde_json::Value::Object(payload) = event.broadcast_with()? else {
        return Err(crate::fail("广播载荷须为 JSON 对象"));
    };
    let delivery = BroadcastEvent::typed(
        name.into(),
        channels.into_iter().map(|channel| channel.0).collect(),
        payload,
    );
    #[cfg(feature = "inertia")]
    let delivery = {
        let serde_json::Value::Object(props) = event.broadcast_props()? else {
            return Err(crate::fail("广播实时属性须为 JSON 对象"));
        };
        delivery.with_live_props(props)?
    };
    Ok(Some(delivery))
}

fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 200
        || name.starts_with("pusher:")
        || name.chars().any(char::is_control)
    {
        return Err(crate::fail("广播事件名称无效"));
    }
    Ok(())
}

pub(crate) fn registration<E: Send + Sync + 'static>() -> Option<&'static __Registration> {
    inventory::iter::<__Registration>
        .into_iter()
        .find(|entry| (entry.type_id)() == TypeId::of::<E>())
}

impl __Registration {
    pub(crate) async fn dispatch<E: Send + Sync + 'static>(
        &self,
        event: &E,
        options: Options,
    ) -> Result<()> {
        if let Some(delivery) = (self.prepare)(event)? {
            let delivery = delivery.with_typed_options(options.connection, options.socket);
            crate::support::facades::Event::dispatcher()?
                .deliver_typed_broadcast(
                    delivery,
                    self.immediately,
                    Some(TypeId::of::<E>()),
                    std::any::type_name::<E>(),
                    options.queue_connection,
                    options.queue,
                )
                .await?;
        }
        Ok(())
    }
}
