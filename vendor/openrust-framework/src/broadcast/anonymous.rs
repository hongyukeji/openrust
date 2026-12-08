use std::{
    fmt,
    future::{Future, IntoFuture},
    marker::PhantomData,
    pin::Pin,
};

use serde::Serialize;

use super::{Channel, Exclude, Options, validate_name};
use crate::{Result, broadcasting::BroadcastEvent};

pub fn public(name: impl Into<String>) -> PendingChannel {
    PendingChannel(Channel::public(name))
}

pub fn private(name: impl Into<String>) -> PendingChannel {
    PendingChannel(Channel::private(name))
}

pub fn presence(name: impl Into<String>) -> PendingChannel {
    PendingChannel(Channel::presence(name))
}

#[derive(Debug)]
#[must_use = "等待 send 或 send_now 后才会发送广播"]
pub struct PendingChannel(Result<Channel>);

impl PendingChannel {
    pub fn send<'a, P: Serialize + Send + 'a>(
        self,
        name: impl Into<String>,
        payload: P,
    ) -> PendingSend<'a, P> {
        PendingSend {
            channel: self.0,
            name: name.into(),
            payload,
            immediately: false,
            exclude: Exclude::None,
            options: Options::default(),
            lifetime: PhantomData,
        }
    }

    pub fn send_now<'a, P: Serialize + Send + 'a>(
        self,
        name: impl Into<String>,
        payload: P,
    ) -> PendingSend<'a, P> {
        PendingSend {
            immediately: true,
            ..self.send(name, payload)
        }
    }
}

#[must_use = "等待后才会发送广播"]
pub struct PendingSend<'a, P> {
    channel: Result<Channel>,
    name: String,
    payload: P,
    immediately: bool,
    exclude: Exclude,
    options: Options,
    lifetime: PhantomData<&'a ()>,
}

impl<P> fmt::Debug for PendingSend<'_, P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PendingSend")
            .field("channel", &self.channel)
            .field("name", &self.name)
            .field("immediately", &self.immediately)
            .field("exclude", &self.exclude)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl<P> PendingSend<'_, P> {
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

impl<'a, P: Serialize + Send + 'a> IntoFuture for PendingSend<'a, P> {
    type Output = Result<()>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let dispatcher = crate::support::facades::Event::dispatcher()
                .expect("broadcast::send 需要应用上下文");
            let channel = self.channel?;
            let socket = self.exclude.resolve()?;
            validate_name(&self.name)?;
            let serde_json::Value::Object(payload) = serde_json::to_value(self.payload)? else {
                return Err(crate::fail("广播载荷须为 JSON 对象"));
            };
            let delivery = BroadcastEvent::typed(self.name.clone(), vec![channel.0], payload)
                .with_typed_options(self.options.connection, socket);
            dispatcher
                .deliver_typed_broadcast(
                    delivery,
                    self.immediately,
                    None,
                    &self.name,
                    self.options.queue_connection,
                    self.options.queue,
                )
                .await?;
            Ok(())
        })
    }
}
