use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    contracts::broadcasting::{Factory, ShouldBeUnique, ShouldBroadcast},
    queue::{JobContext, Payload, QueueError, QueueFuture, QueueResult, UniqueJob},
};

use super::{BroadcastChannel, BroadcastException, BroadcastPayload, BroadcastResult};

pub(crate) const JOB: &str = "broadcast.deliver.v1";

/// The delivery data for a compiled broadcastable event.
#[derive(Serialize, Deserialize)]
pub struct BroadcastEvent {
    event: String,
    channels: Vec<BroadcastChannel>,
    payload: BroadcastPayload,
    connections: Vec<String>,
    socket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) unique: Option<UniqueBroadcast>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct UniqueBroadcast {
    id: String,
    for_seconds: Option<u64>,
    via: Option<String>,
}

impl UniqueBroadcast {
    pub(crate) fn for_event<E: ShouldBeUnique>(event: &E) -> Self {
        let name = std::any::type_name::<E>();
        Self {
            id: format!("{}:{name}:{}", name.len(), event.unique_id()),
            for_seconds: event.unique_for(),
            via: event.unique_via().map(str::to_owned),
        }
    }
}

impl BroadcastEvent {
    pub(crate) fn connections(&self) -> &[String] {
        &self.connections
    }

    pub(crate) fn set_default_connection(&mut self, connection: String) {
        if self.connections.is_empty() {
            self.connections.push(connection);
        }
    }

    pub(crate) fn recordings(&self, queued: bool) -> Vec<crate::broadcast::Broadcasted> {
        self.connections
            .iter()
            .map(|connection| crate::broadcast::Broadcasted {
                name: self.event.clone(),
                channels: self
                    .channels
                    .iter()
                    .map(|channel| channel.wire_name().into_owned())
                    .collect(),
                payload: serde_json::Value::Object(self.payload.clone()),
                socket: self.socket.clone(),
                connection: connection.clone(),
                queued,
            })
            .collect()
    }

    #[cfg(feature = "inertia")]
    pub(crate) fn with_live_props(mut self, props: BroadcastPayload) -> BroadcastResult<Self> {
        self.payload = with_inertia_props(self.payload, props)?;
        Ok(self)
    }
    pub(crate) fn with_typed_options(
        mut self,
        connection: Option<String>,
        socket: Option<String>,
    ) -> Self {
        self.connections = connection.into_iter().collect();
        self.socket = socket;
        self
    }
    pub(crate) fn typed(
        event: String,
        channels: Vec<BroadcastChannel>,
        payload: BroadcastPayload,
    ) -> Self {
        Self {
            event,
            channels,
            payload,
            connections: Vec::new(),
            socket: None,
            unique: None,
        }
    }
    pub(crate) fn from_event(
        event: &dyn ShouldBroadcast,
        socket: Option<&str>,
    ) -> BroadcastResult<Option<Self>> {
        if !event.broadcast_when() {
            return Ok(None);
        }
        let channels = event.broadcast_on();
        if channels.is_empty() {
            return Ok(None);
        }
        let name = event
            .broadcast_as()
            .unwrap_or_else(|| event.name())
            .to_owned();
        let payload = event
            .broadcast_with()
            .unwrap_or_else(|| event.broadcast_data());
        #[cfg(feature = "inertia")]
        let payload = with_inertia_props(payload, event.broadcast_props()?)?;
        Ok(Some(Self {
            event: name,
            channels,
            payload,
            connections: event.broadcast_connections(),
            socket: event.broadcast_socket().or(socket).map(str::to_owned),
            unique: None,
        }))
    }

    pub async fn handle(&self, factory: &dyn Factory) -> BroadcastResult<()> {
        let default = self.connections.is_empty().then_some(None);
        let connections = self.connections.iter().map(|name| Some(name.as_str()));
        for name in default.into_iter().chain(connections) {
            factory
                .connection(name)?
                .broadcast(
                    &self.channels,
                    &self.event,
                    &self.payload,
                    self.socket.as_deref(),
                )
                .await?;
        }
        Ok(())
    }
}

#[cfg(feature = "inertia")]
fn with_inertia_props(
    payload: BroadcastPayload,
    props: BroadcastPayload,
) -> BroadcastResult<BroadcastPayload> {
    use serde_json::Value;

    if props.is_empty() {
        return Ok(payload);
    }
    let value = ::inertia::broadcast_props(Value::Object(payload), props)
        .map_err(|error| BroadcastException::Backend(Box::new(error)))?;
    let Value::Object(payload) = value else {
        unreachable!("协议包只为 JSON 对象添加实时属性");
    };
    Ok(payload)
}

pub(super) struct DeliverBroadcast(pub(super) Arc<dyn Factory>);

impl crate::contracts::queue::JobHandler for DeliverBroadcast {
    fn unique_job(&self, payload: &Payload) -> Option<UniqueJob> {
        let unique: UniqueBroadcast =
            serde_json::from_value(payload.data().get("unique")?.clone()).ok()?;
        Some(UniqueJob {
            id: unique.id,
            for_seconds: unique.for_seconds,
            via: unique.via,
            until_processing: false,
        })
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let event: BroadcastEvent = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            event.handle(self.0.as_ref()).await.map_err(|error| {
                if crate::queue::delivery::refused_source(&error) {
                    context.fail_without_retry();
                }
                execution(error)
            })
        })
    }
}

fn execution(source: BroadcastException) -> QueueError {
    QueueError::Execution {
        source: std::sync::Arc::new(source),
    }
}
