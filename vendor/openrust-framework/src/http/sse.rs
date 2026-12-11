//! 支持有限数据源和异步生产者的服务器发送事件响应。

use std::{convert::Infallible, error::Error, fmt, future::Future, io, sync::Arc, time::Duration};

use axum::response::{
    IntoResponse as _,
    sse::{self, KeepAlive, Sse},
};
use futures_util::{
    Stream, StreamExt as _,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use http::{HeaderMap, HeaderName, HeaderValue};
use serde::Serialize;
use tokio::sync::mpsc;

use super::{
    Html, HttpError, Json, Response, ResponseKind, ResponseOutput, parse_response_header,
    request_context::SERVER_SHUTDOWN,
    streamed::{ClientGone, run_producer, spawn_producer},
    streamed_response::StreamReporter,
};

/// 将事件逐条发送给浏览器，空闲时保持连接。
#[must_use]
pub struct EventStream {
    events: BoxStream<'static, Item>,
    producer: Option<BoxFuture<'static, ()>>,
    keep_alive: Duration,
    end: Option<Event>,
    headers: Result<HeaderMap, HttpError>,
}

enum Item {
    Event(Event),
    Failed,
}

impl EventStream {
    /// 将流中的事件发送给客户端。直接传入的数据使用 update 事件名。
    pub fn new<E>(events: impl Stream<Item = E> + Send + 'static) -> Self
    where
        E: Into<Event> + 'static,
    {
        Self::from_items(events.map(|event| Item::Event(event.into())).boxed())
    }

    /// 从有界异步通道逐条发送事件。接收方关闭时会取消生产者。
    pub fn channel<F, Fut>(produce: F) -> Self
    where
        F: FnOnce(Sender) -> Fut,
        Fut: Future<Output = Result<(), HttpError>> + Send + 'static,
    {
        let (sender, receiver) = mpsc::channel(16);
        let failures = sender.clone();
        let produced = produce(Sender(sender));
        let events = stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|item| (item, receiver))
        });
        let mut response = Self::from_items(events.boxed());
        response.producer = Some(Box::pin(run_producer(produced, failures, Item::Failed)));
        response
    }

    fn from_items(events: BoxStream<'static, Item>) -> Self {
        Self {
            events,
            producer: None,
            keep_alive: Duration::from_secs(15),
            end: Some(Event::from("</stream>")),
            headers: Ok(HeaderMap::new()),
        }
    }

    /// 正常完成时发送应用指定的最终事件。
    pub fn end_with(mut self, event: impl Into<Event>) -> Self {
        self.end = Some(event.into());
        self
    }

    /// 正常完成时直接关闭连接。
    pub fn without_end_event(mut self) -> Self {
        self.end = None;
        self
    }

    /// 指定没有事件到达时两条保活注释之间的间隔。
    pub fn keep_alive(mut self, every: impl Into<jiff::ZonedArithmetic>) -> Self {
        let now = crate::time::clock_timestamp().to_zoned(jiff::tz::TimeZone::UTC);
        self.keep_alive = now.checked_add(every).map_or(Duration::MAX, |later| {
            Duration::try_from(later.timestamp().duration_since(now.timestamp()))
                .unwrap_or(Duration::ZERO)
        });
        self
    }

    /// 设置本次事件响应的一个响应头。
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

    /// 批量设置事件响应的响应头。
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

impl ResponseOutput for EventStream {
    fn into_response(self) -> Result<Response, HttpError> {
        let headers = self.headers?;
        if let Some(producer) = self.producer {
            spawn_producer(producer);
        }
        let reporter = StreamReporter::current();
        let mut items = self.events;
        let end = self.end;
        let events = async_stream::stream! {
            while let Some(item) = items.next().await {
                match item {
                    Item::Event(event) => {
                        if let Some(event) = render_event(event, reporter.as_ref()).await {
                            yield event;
                        }
                    }
                    Item::Failed => return,
                }
            }
            if let Some(event) = end
                && let Some(event) = render_event(event, reporter.as_ref()).await
            {
                yield event;
            }
        };
        let events = match SERVER_SHUTDOWN.try_with(Clone::clone) {
            Ok(shutdown) => events.take_until(shutdown.cancelled_owned()).boxed(),
            Err(_) => events.boxed(),
        };
        let response = Sse::new(events.map(Ok::<_, Infallible>))
            .keep_alive(KeepAlive::new().interval(self.keep_alive))
            .into_response();
        Ok(Response::from_http(response)
            .with_kind(ResponseKind::Stream)
            .with_header("x-accel-buffering", "no")
            .with_headers(headers))
    }
}

async fn render_event(event: Event, reporter: Option<&StreamReporter>) -> Option<sse::Event> {
    match event.encode() {
        Ok(event) => Some(event),
        Err(error) => {
            if let Some(reporter) = reporter {
                reporter.report(error).await;
            }
            None
        }
    }
}

impl fmt::Debug for EventStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventStream")
            .field("keep_alive", &self.keep_alive)
            .finish_non_exhaustive()
    }
}

/// 向异步事件流发送数据。通道满时等待客户端读取。
#[derive(Debug, Clone)]
pub struct Sender(mpsc::Sender<Item>);

impl Sender {
    /// 发送一个事件。连接断开时返回 HTTP 499。
    pub async fn send(&self, event: impl Into<Event>) -> Result<(), HttpError> {
        self.0
            .send(Item::Event(event.into()))
            .await
            .map_err(|_| ClientGone.into())
    }

    /// 等待响应停止读取事件。独立任务可在此信号后异步清理资源。
    pub async fn closed(&self) {
        self.0.closed().await;
    }
}

/// 一个事件及其数据，可附带浏览器重连时使用的标识。
#[derive(Clone, Debug)]
#[must_use]
pub struct Event {
    name: Option<String>,
    data: EventData,
    id: Option<String>,
}

impl Event {
    /// 构造具名事件。
    pub fn new(name: impl Into<String>, data: impl Into<EventData>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::message(data)
        }
    }

    /// 构造由浏览器按 message 分发的匿名事件。
    pub fn message(data: impl Into<EventData>) -> Self {
        Self {
            name: None,
            data: data.into(),
            id: None,
        }
    }

    /// 设置客户端通过 Last-Event-ID 回传的标识。
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    fn encode(self) -> Result<sse::Event, Arc<dyn Error + Send + Sync>> {
        for (field, value) in [("名称", self.name.as_deref()), ("标识", self.id.as_deref())] {
            if value.is_some_and(|value| value.contains(['\r', '\n', '\0'])) {
                return Err(Arc::new(io::Error::other(format!(
                    "事件{field}包含无效字符"
                ))));
            }
        }
        let mut data = match self.data {
            EventData(Data::Text(data)) => data,
            EventData(Data::Json(result)) => {
                result.map_err(|error| -> Arc<dyn Error + Send + Sync> { error })?
            }
            EventData(Data::View(view)) => view
                .render()
                .map(Html::into_string)
                .map_err(|error| -> Arc<dyn Error + Send + Sync> { Arc::new(error) })?,
        };
        if data.contains("\r\n") {
            data = data.replace("\r\n", "\n");
        }
        if data.is_empty() {
            data.push('\n');
        }
        let mut event = sse::Event::default();
        if let Some(name) = self.name {
            event = event.event(name);
        }
        event = event.data(data);
        if let Some(id) = self.id {
            event = event.id(id);
        }
        Ok(event)
    }
}

impl<D: Into<EventData>> From<D> for Event {
    fn from(data: D) -> Self {
        Self::new("update", data)
    }
}

/// 事件携带的文本、HTML、视图或 JSON。视图在发送事件时渲染。
#[derive(Clone, Debug)]
pub struct EventData(Data);

#[derive(Clone, Debug)]
enum Data {
    Text(String),
    Json(Result<String, Arc<serde_json::Error>>),
    View(Arc<crate::view::View>),
}

impl From<crate::view::View> for EventData {
    fn from(view: crate::view::View) -> Self {
        Self(Data::View(Arc::new(view)))
    }
}

impl From<String> for EventData {
    fn from(text: String) -> Self {
        Self(Data::Text(text))
    }
}

impl From<&str> for EventData {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl From<Html> for EventData {
    fn from(markup: Html) -> Self {
        markup.into_string().into()
    }
}

impl<T: Serialize> From<Json<T>> for EventData {
    fn from(Json(value): Json<T>) -> Self {
        Self(Data::Json(serde_json::to_string(&value).map_err(Arc::new)))
    }
}
