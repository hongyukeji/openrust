//! 类型化广播事件。

use std::any::{Any, TypeId};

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
    fn broadcast_when(&self) -> bool {
        true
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
    if name.is_empty() || name.len() > 200 || name.starts_with("pusher:") {
        return Err(crate::fail("广播事件名称无效"));
    }
    let serde_json::Value::Object(payload) = event.broadcast_with()? else {
        return Err(crate::fail("广播载荷须为 JSON 对象"));
    };
    Ok(Some(BroadcastEvent::typed(
        name.into(),
        channels.into_iter().map(|channel| channel.0).collect(),
        payload,
    )))
}

pub(crate) fn registration<E: Send + Sync + 'static>() -> Option<&'static __Registration> {
    inventory::iter::<__Registration>
        .into_iter()
        .find(|entry| (entry.type_id)() == TypeId::of::<E>())
}

impl __Registration {
    pub(crate) async fn dispatch<E: Send + Sync + 'static>(&self, event: &E) -> Result<()> {
        if let Some(delivery) = (self.prepare)(event)? {
            crate::support::facades::Event::dispatcher()?
                .deliver_typed_broadcast(delivery, self.immediately, std::any::type_name::<E>())
                .await?;
        }
        Ok(())
    }
}
