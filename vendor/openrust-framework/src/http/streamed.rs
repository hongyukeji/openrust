use std::{convert::Infallible, fmt, future::Future, io, panic::AssertUnwindSafe, sync::Arc};

use axum::body::Bytes;
use futures_util::{
    FutureExt as _, Stream, StreamExt as _,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use http::{HeaderMap, HeaderName, HeaderValue, header::CONTENT_TYPE};
use tokio::sync::mpsc;
use tracing::Instrument as _;

use crate::{log::context::Origin, support::facades};

use super::{
    Body, HttpError, Response, ResponseKind, ResponseOutput, StatusCode, parse_response_header,
    stream_scope::CapturedStreamScope, streamed_response::StreamReporter,
};

const CAPACITY: usize = 16;

type Chunk = Result<Bytes, io::Error>;

/// 随着分块到达发送响应，可由异步生产者写入。
#[must_use]
pub struct Streamed {
    body: Body,
    producer: Option<BoxFuture<'static, ()>>,
    headers: Result<HeaderMap, HttpError>,
}

impl Streamed {
    /// 逐块发送不会失败的字节流。
    pub fn new<S>(chunks: S) -> Self
    where
        S: Stream + Send + 'static,
        S::Item: Into<Bytes>,
    {
        Self {
            body: Body::from_stream(chunks.map(|chunk| Ok::<_, Infallible>(chunk.into()))),
            producer: None,
            headers: Ok(HeaderMap::new()),
        }
    }

    /// 启动异步生产者，并通过有界通道发送正文。接收方关闭时会取消生产者。
    pub fn channel<F, Fut>(produce: F) -> Self
    where
        F: FnOnce(Sender) -> Fut,
        Fut: Future<Output = Result<(), HttpError>> + Send + 'static,
    {
        let (producer, chunks) = channel(
            |sender| produce(Sender(sender)),
            Err(io::Error::other("流式响应中途失败")),
        );
        Self {
            body: Body::from_stream(chunks),
            producer: Some(producer),
            headers: Ok(HeaderMap::new()),
        }
    }

    /// 覆盖流式响应的默认媒体类型。
    pub fn content_type(self, content_type: impl Into<String>) -> Self {
        self.with_header(CONTENT_TYPE, content_type.into())
    }

    /// 设置响应头，后写入的同名值覆盖之前的值。
    pub fn with_header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        self.headers = self.headers.and_then(|mut headers| {
            let (name, value) = parse_response_header(name, value)?;
            headers.insert(name, value);
            Ok(headers)
        });
        self
    }

    /// 批量设置流式响应的响应头。
    pub fn with_headers<K, V>(mut self, headers: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        for (name, value) in headers {
            self = self.with_header(name, value);
        }
        self
    }
}

impl ResponseOutput for Streamed {
    fn into_response(self) -> Result<Response, HttpError> {
        let headers = self.headers?;
        if let Some(producer) = self.producer {
            spawn_producer(producer);
        }

        Ok(Response::new((StatusCode::OK, self.body))
            .with_kind(ResponseKind::Stream)
            .with_header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .with_header("x-accel-buffering", "no")
            .with_headers(headers))
    }
}

impl fmt::Debug for Streamed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Streamed").finish_non_exhaustive()
    }
}

/// 向流式响应发送正文，等待客户端腾出通道容量。
#[derive(Debug, Clone)]
pub struct Sender(mpsc::Sender<Chunk>);

impl Sender {
    /// 客户端断开时返回携带 `ClientGone` 的 HTTP 499。
    pub async fn send(&self, chunk: impl Into<Bytes>) -> Result<(), HttpError> {
        self.0
            .send(Ok(chunk.into()))
            .await
            .map_err(|_| ClientGone.into())
    }

    /// 等待响应停止读取正文。独立任务可在此信号后异步清理资源。
    pub async fn closed(&self) {
        self.0.closed().await;
    }
}

/// 流式正文已无接收方。
#[derive(Debug, Clone, Copy)]
pub struct ClientGone;

impl fmt::Display for ClientGone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("客户端已停止接收响应")
    }
}
impl std::error::Error for ClientGone {}

pub(super) fn channel<T, Fut>(
    produce: impl FnOnce(mpsc::Sender<T>) -> Fut,
    failure: T,
) -> (BoxFuture<'static, ()>, BoxStream<'static, T>)
where
    T: Send + 'static,
    Fut: Future<Output = Result<(), HttpError>> + Send + 'static,
{
    let (sender, receiver) = mpsc::channel(CAPACITY);
    let producer = run_producer(produce(sender.clone()), sender, failure).boxed();
    let items = stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|item| (item, receiver))
    });
    (producer, items.boxed())
}

async fn run_producer<T>(
    producer: impl Future<Output = Result<(), HttpError>>,
    sender: mpsc::Sender<T>,
    failure: T,
) {
    tokio::select! {
        biased;
        () = sender.closed() => {},
        failed = produce_failed(producer) => {
            if failed {
                let _ = sender.send(failure).await;
            }
        }
    }
}

async fn produce_failed(producer: impl Future<Output = Result<(), HttpError>>) -> bool {
    let error: Arc<dyn std::error::Error + Send + Sync> =
        match AssertUnwindSafe(producer).catch_unwind().await {
            Ok(Ok(())) | Ok(Err(HttpError::ClientGone(_))) => return false,
            Ok(Err(HttpError::Internal { source })) => Arc::from(source),
            Ok(Err(error)) => Arc::new(error),
            Err(payload) => {
                let detail = payload
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied())
                    .unwrap_or("没有文本的异常");
                Arc::new(io::Error::other(format!("流式响应生产者异常：{detail}")))
            }
        };
    if let Some(reporter) = StreamReporter::current() {
        reporter.report(error).await;
    }
    true
}

pub(super) fn spawn_producer(producer: BoxFuture<'static, ()>) {
    let producer = producer.instrument(tracing::Span::current());
    if let Some(scope) = CapturedStreamScope::capture() {
        tokio::spawn(scope.bind(producer));
    } else if let Some(owner) = facades::current_container() {
        let origin = Origin::current();
        tokio::spawn(facades::scope(
            owner.clone(),
            Origin::scope(owner, origin, producer),
        ));
    } else {
        tokio::spawn(producer);
    }
}
