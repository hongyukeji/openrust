use std::{error::Error, pin::Pin, sync::Arc};

use async_stream::try_stream;
use axum::body::Bytes;
use futures_util::{Stream, StreamExt as _, stream};
use http::{
    HeaderValue,
    header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE},
};
use serde::Serialize;

use crate::{
    container::{Container, ServiceKey},
    contracts::{
        container::Container as _,
        debug::{Exception, ExceptionHandler},
    },
    support::facades,
};

use super::{
    Body, HeaderMap, HttpError, Response, StatusCode, filename_header,
    json_formatter::JsonFormatter,
};

pub(super) type StreamError = Box<dyn Error + Send + Sync>;
pub(super) type ByteStream = Pin<Box<dyn Stream<Item = Result<Bytes, StreamError>> + Send>>;

pub(super) struct StreamReporter {
    container: Arc<Container>,
    handler: Arc<dyn ExceptionHandler>,
}

impl StreamReporter {
    pub(super) fn current() -> Option<Self> {
        let container = facades::current_container()?;
        let handler = container
            .get::<dyn ExceptionHandler>(ServiceKey::typed::<dyn ExceptionHandler>())
            .ok()?;
        Some(Self { container, handler })
    }

    pub(super) async fn report(&self, error: Arc<dyn Error + Send + Sync>) {
        let shared = crate::contracts::debug::SharedException::from_arc(error);
        facades::scope(self.container.clone(), async {
            let _ = self.handler.report(&Exception::Error(&shared)).await;
        })
        .await;
    }
}

/// A JSON document assembled incrementally from values, containers and item streams.
pub struct StreamedJson(ByteStream);

impl StreamedJson {
    /// Serializes a value before response headers are sent.
    pub fn value(value: impl Serialize) -> Result<Self, HttpError> {
        let mut bytes = Vec::new();
        JsonFormatter::STREAM.write(&mut bytes, &value)?;
        Ok(Self(Box::pin(stream::once(async {
            Ok(Bytes::from(bytes))
        }))))
    }

    /// Streams a source into a JSON array without collecting it.
    pub fn items<T, E>(source: impl Stream<Item = Result<T, E>> + Send + 'static) -> Self
    where
        T: Serialize,
        E: Into<StreamError>,
    {
        Self::sequence(b"[", b"]", source, |item, bytes| {
            JsonFormatter::STREAM.write(bytes, &item)
        })
    }

    /// Streams key-value pairs into a JSON object without collecting them.
    pub fn entries<K, T, E>(source: impl Stream<Item = Result<(K, T), E>> + Send + 'static) -> Self
    where
        K: AsRef<str>,
        T: Serialize,
        E: Into<StreamError>,
    {
        Self::sequence(b"{", b"}", source, |(key, value): (K, T), bytes| {
            JsonFormatter::STREAM.write(&mut *bytes, &key.as_ref())?;
            bytes.push(b':');
            JsonFormatter::STREAM.write(bytes, &value)
        })
    }

    fn sequence<T, E>(
        open: &'static [u8],
        close: &'static [u8],
        source: impl Stream<Item = Result<T, E>> + Send + 'static,
        encode: impl Fn(T, &mut Vec<u8>) -> serde_json::Result<()> + Send + 'static,
    ) -> Self
    where
        E: Into<StreamError>,
    {
        Self(Box::pin(try_stream! {
            yield Bytes::from_static(open);
            let mut comma = false;
            let mut source = std::pin::pin!(source.map(move |item| {
                let item = item.map_err(Into::<StreamError>::into)?;
                let mut bytes = Vec::new();
                if comma {
                    bytes.push(b',');
                }
                encode(item, &mut bytes)?;
                comma = true;
                Ok::<_, StreamError>(Bytes::from(bytes))
            }));
            while let Some(item) = source.next().await {
                yield item?;
            }
            yield Bytes::from_static(close);
        }))
    }

    pub fn array(items: impl IntoIterator<Item = Self>) -> Self {
        Self::container(
            b"[",
            b"]",
            items.into_iter().map(|item| (None, item)).collect(),
        )
    }

    pub fn object<K: Into<String>>(fields: impl IntoIterator<Item = (K, Self)>) -> Self {
        Self::container(
            b"{",
            b"}",
            fields
                .into_iter()
                .map(|(key, item)| (Some(key.into()), item))
                .collect(),
        )
    }

    fn container(
        open: &'static [u8],
        close: &'static [u8],
        fields: Vec<(Option<String>, Self)>,
    ) -> Self {
        Self(Box::pin(try_stream! {
            yield Bytes::from_static(open);
            for (index, (key, Self(mut value))) in fields.into_iter().enumerate() {
                let mut prefix = Vec::new();
                if index != 0 {
                    prefix.push(b',');
                }
                if let Some(key) = key {
                    JsonFormatter::STREAM.write(&mut prefix, &key)?;
                    prefix.push(b':');
                }
                if !prefix.is_empty() {
                    yield Bytes::from(prefix);
                }
                while let Some(bytes) = value.next().await {
                    yield bytes?;
                }
            }
            yield Bytes::from_static(close);
        }))
    }
}

/// An event and its payload in a server-sent event response.
pub struct StreamedEvent {
    event: String,
    data: String,
}

impl StreamedEvent {
    pub fn new(event: impl Into<String>, data: impl Into<String>) -> Result<Self, HttpError> {
        let event = event.into();
        if event.contains(['\r', '\n', '\0']) {
            return Err(HttpError::InvalidRequest);
        }
        Ok(Self {
            event,
            data: data.into(),
        })
    }

    pub fn message(data: impl Into<String>) -> Self {
        Self {
            event: "update".to_owned(),
            data: data.into(),
        }
    }

    pub fn json(event: impl Into<String>, data: impl Serialize) -> Result<Self, HttpError> {
        let mut bytes = Vec::new();
        JsonFormatter::EVENT.write(&mut bytes, &data)?;
        let data = String::from_utf8(bytes).expect("JSON serializer writes UTF-8");
        Self::new(event, data)
    }

    fn encode(self) -> Bytes {
        use std::fmt::Write as _;

        let mut frame = format!("event: {}\n", self.event);
        for line in self
            .data
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .split('\n')
        {
            writeln!(frame, "data: {line}").expect("writing to String");
        }
        frame.push('\n');
        Bytes::from(frame)
    }
}

impl Response {
    pub fn stream_json(status: StatusCode, data: StreamedJson) -> Self {
        if status.is_informational()
            || matches!(status, StatusCode::NO_CONTENT | StatusCode::NOT_MODIFIED)
        {
            return Self::empty(status);
        }
        Self::new(status, Body::from_stream(data.0))
            .with_kind(super::ResponseKind::Stream)
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
    }

    pub fn event_stream<E>(
        source: impl Stream<Item = Result<StreamedEvent, E>> + Send + 'static,
    ) -> Self
    where
        E: Into<StreamError> + 'static,
    {
        Self::event_stream_with_end(source, Some(StreamedEvent::message("</stream>")))
    }

    /// Supplies a custom final event, or disables the final event with `None`.
    pub fn event_stream_with_end<E>(
        source: impl Stream<Item = Result<StreamedEvent, E>> + Send + 'static,
        end: Option<StreamedEvent>,
    ) -> Self
    where
        E: Into<StreamError> + 'static,
    {
        let reporter = StreamReporter::current();
        let events = try_stream! {
            let mut source = std::pin::pin!(source.map(|event| {
                event.map_err(Into::<StreamError>::into).map(StreamedEvent::encode)
            }));
            while let Some(event) = source.next().await {
                match event {
                    Ok(frame) => yield frame,
                    Err(error) => {
                        if let Some(reporter) = &reporter {
                            reporter.report(Arc::from(error)).await;
                            return;
                        }
                        Err(error)?;
                    }
                }
            }
            if let Some(event) = end {
                yield event.encode();
            }
        };
        Self::stream::<Bytes, StreamError>(StatusCode::OK, events)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream; charset=utf-8"),
            )
            .header(CACHE_CONTROL, HeaderValue::from_static("no-cache, private"))
    }

    pub fn stream_download<T, E>(
        source: impl Stream<Item = Result<T, E>> + Send + 'static,
        name: Option<&str>,
        mut headers: HeaderMap,
        disposition: &str,
    ) -> Result<Self, HttpError>
    where
        T: Into<Bytes> + 'static,
        E: Into<StreamError> + 'static,
    {
        if let Some(name) = name {
            headers.insert(CONTENT_DISPOSITION, filename_header(disposition, name)?);
        }
        Ok(Self::new(StatusCode::OK, Body::from_stream(source))
            .with_kind(super::ResponseKind::Stream)
            .with_headers(headers))
    }
}
