use std::{
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};

use ::redis::{Client, Msg, PushInfo, aio::PubSubStream, cluster_async::ClusterConnection};
use futures_util::{Stream, StreamExt, stream};
use tokio::{sync::mpsc::UnboundedReceiver, time};

use crate::redis::{RedisResult, backend};

/// 独占连接的订阅流。单机断线后最多重连 30 秒，期间发布的消息不会补发。
pub struct Subscription(Pin<Box<dyn Stream<Item = Msg> + Send>>);

struct Listener {
    client: Client,
    discovery: Option<super::discovery::Discovery>,
    timeout: Duration,
    names: Vec<Vec<u8>>,
    pattern: bool,
}

impl Listener {
    async fn connect(&self) -> RedisResult<PubSubStream> {
        time::timeout(self.timeout, async {
            let client = match &self.discovery {
                Some(d) => d.primary().await?,
                None => self.client.clone(),
            };
            let mut subscription = client.get_async_pubsub().await?;
            if self.pattern {
                subscription.psubscribe(&self.names).await?;
            } else {
                subscription.subscribe(&self.names).await?;
            }
            Ok::<_, ::redis::RedisError>(subscription.into_on_message())
        })
        .await
        .map_err(backend)?
        .map_err(backend)
    }

    async fn reconnect(&self) -> Option<PubSubStream> {
        let retry = async {
            let mut delay = Duration::from_millis(100);
            loop {
                tracing::warn!("Redis 订阅连接断开，正在重新订阅");
                if let Ok(messages) = self.connect().await {
                    tracing::info!("Redis 订阅已恢复");
                    return messages;
                }
                time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(5));
            }
        };
        time::timeout(Duration::from_secs(30), retry)
            .await
            .inspect_err(|_| tracing::error!("Redis 订阅重连超时，停止接收消息"))
            .ok()
    }
}

impl Subscription {
    pub(super) async fn open(
        client: Client,
        discovery: Option<super::discovery::Discovery>,
        timeout: Duration,
        names: Vec<Vec<u8>>,
        pattern: bool,
    ) -> RedisResult<Self> {
        let listener = Listener {
            client,
            discovery,
            timeout,
            names,
            pattern,
        };
        let messages = listener.connect().await?;
        let stream = stream::unfold(
            (listener, messages),
            |(listener, mut messages)| async move {
                loop {
                    if let Some(message) = messages.next().await {
                        return Some((message, (listener, messages)));
                    }
                    messages = listener.reconnect().await?;
                }
            },
        );
        Ok(Self(Box::pin(stream.fuse())))
    }

    pub(super) fn cluster(
        connection: ClusterConnection,
        messages: UnboundedReceiver<PushInfo>,
    ) -> Self {
        let stream = stream::unfold(
            (connection, messages),
            |(connection, mut messages)| async move {
                loop {
                    if let Some(message) = Msg::from_push_info(messages.recv().await?) {
                        return Some((message, (connection, messages)));
                    }
                }
            },
        );
        Self(Box::pin(stream.fuse()))
    }

    pub async fn next(&mut self) -> Option<Msg> {
        self.0.next().await
    }
}

impl Stream for Subscription {
    type Item = Msg;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Msg>> {
        self.0.as_mut().poll_next(cx)
    }
}
