// 事件解析源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use futures_util::{Stream, StreamExt};
use serde::de::DeserializeOwned;

use super::{Response, Result};

impl Response {
    /// 按到达顺序读取字节。缓冲的模拟响应按行分块。
    pub fn chunks(self) -> super::ResponseStream {
        match self.body_stream() {
            Ok(stream) => stream,
            Err(error) => Box::pin(futures_util::stream::once(async { Err(error) })),
        }
    }

    /// 逐条读取完整的 SSE 事件，忽略注释及未结束的末条事件。
    pub fn events(self) -> impl Stream<Item = Result<ServerSentEvent>> + Send + Unpin + 'static {
        let mut chunks = self.chunks();
        Box::pin(async_stream::try_stream! {
            let mut parser = EventParser::default();
            while let Some(chunk) = chunks.next().await {
                for event in parser.feed(&chunk?) {
                    yield event;
                }
            }
        })
    }
}

/// One server-sent event, with its data, and with its name and ID when the server sent them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSentEvent {
    name: Option<String>,
    data: String,
    id: Option<String>,
}

impl ServerSentEvent {
    /// The event's name, from its `event:` field.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The event's data, from its `data:` fields, joined with line breaks.
    pub fn data(&self) -> &str {
        &self.data
    }

    /// The last event ID that the server sent, from an `id:` field.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The event's data decoded as JSON.
    ///
    /// # Errors
    ///
    /// Fails when the data isn't JSON of this type.
    pub fn json<T: DeserializeOwned>(&self) -> serde_json::Result<T> {
        serde_json::from_str(&self.data)
    }
}

#[derive(Default)]
struct EventParser {
    line: Vec<u8>,
    after_carriage_return: bool,
    name: Option<String>,
    data: String,
    id: Option<String>,
}

impl EventParser {
    fn feed(&mut self, chunk: &[u8]) -> Vec<ServerSentEvent> {
        let mut events = Vec::new();
        for &byte in chunk {
            match byte {
                b'\n' if self.after_carriage_return => self.after_carriage_return = false,
                b'\n' | b'\r' => {
                    self.after_carriage_return = byte == b'\r';
                    let line = std::mem::take(&mut self.line);
                    events.extend(self.process(&line));
                }
                _ => {
                    self.after_carriage_return = false;
                    self.line.push(byte);
                }
            }
        }

        events
    }

    fn process(&mut self, line: &[u8]) -> Option<ServerSentEvent> {
        if line.is_empty() {
            return self.dispatch();
        }

        let line = String::from_utf8_lossy(line);
        let (field, value) = match line.split_once(':') {
            Some(("", _)) => return None,
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (&*line, ""),
        };
        match field {
            "event" => self.name = Some(value.to_owned()),
            "data" => {
                self.data.push_str(value);
                self.data.push('\n');
            }
            "id" if !value.contains('\0') => self.id = Some(value.to_owned()),
            _ => {}
        }

        None
    }

    fn dispatch(&mut self) -> Option<ServerSentEvent> {
        let name = self.name.take();
        if self.data.is_empty() {
            return None;
        }

        let mut data = std::mem::take(&mut self.data);
        data.pop();
        Some(ServerSentEvent {
            name,
            data,
            id: self.id.clone(),
        })
    }
}
