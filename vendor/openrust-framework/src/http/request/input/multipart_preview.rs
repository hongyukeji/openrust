use std::{
    convert::Infallible,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll},
};

use axum::body::Bytes;
use futures_util::{StreamExt as _, stream};
use http_body::Body as _;

use super::{BodyBuffer, InputFailure, MAX_MULTIPART_HEADER_BYTES};
use crate::http::{Body, is_body_timeout};

const MAX_PREVIEW_BYTES: usize = 64 * 1024;

/// 仅读取首个文件前的字段。已读字节仍按原顺序交给后续路由。
pub(super) async fn peek_field(
    body: Body,
    content_type: &str,
    name: &str,
) -> Result<(Option<String>, Body), InputFailure> {
    let Ok(boundary) = multer::parse_boundary(content_type) else {
        return Ok((None, body));
    };
    let source = Arc::new(Mutex::new(Preview {
        body,
        read: BodyBuffer::default(),
        unread_tail: None,
        remaining: MAX_PREVIEW_BYTES,
        failed: None,
    }));
    let value = {
        let source = source.clone();
        let input = stream::poll_fn(move |context| {
            source
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .poll_data(context)
        });
        let constraints = multer::Constraints::new()
            .size_limit(multer::SizeLimit::new().per_header(MAX_MULTIPART_HEADER_BYTES));
        let mut parts = multer::Multipart::with_constraints(input, boundary, constraints);
        let mut value = None;
        while let Ok(Some(part)) = parts.next_field().await {
            if part.file_name().is_some() {
                break;
            }
            let matches = part.name() == Some(name);
            let Ok(text) = part.text().await else {
                break;
            };
            if matches {
                value = Some(text);
                break;
            }
        }
        value
    };
    let mut source = source.lock().unwrap_or_else(PoisonError::into_inner);
    let read = std::mem::take(&mut source.read).finish();
    let unread_tail = source.unread_tail.take();
    let failed = source.failed.take();
    if failed.as_ref().is_some_and(|error| is_body_timeout(error)) {
        return Err(InputFailure::TimedOut);
    }
    let rest = std::mem::take(&mut source.body);
    let replay = stream::iter((!read.is_empty()).then_some(Ok(read)))
        .chain(stream::iter(unread_tail.map(Ok)))
        .chain(stream::iter(failed.map(Err)))
        .chain(rest.into_data_stream());
    Ok((value, Body::from_stream(replay)))
}

struct Preview {
    body: Body,
    read: BodyBuffer,
    unread_tail: Option<Bytes>,
    remaining: usize,
    failed: Option<axum::Error>,
}

impl Preview {
    fn poll_data(&mut self, context: &mut Context<'_>) -> Poll<Option<Result<Bytes, Infallible>>> {
        while self.remaining != 0 && self.failed.is_none() {
            match Pin::new(&mut self.body).poll_frame(context) {
                Poll::Ready(Some(Ok(frame))) => {
                    if let Ok(bytes) = frame.into_data() {
                        let length = bytes.len().min(self.remaining);
                        let chunk = bytes.slice(..length);
                        self.remaining -= length;
                        self.read.push(&chunk);
                        // 预读上限截在帧内时，把余下部分交还正式解析。
                        if length < bytes.len() {
                            self.unread_tail = Some(bytes.slice(length..));
                        }
                        return Poll::Ready(Some(Ok(chunk)));
                    }
                }
                Poll::Ready(Some(Err(error))) => self.failed = Some(error),
                Poll::Ready(None) => break,
                Poll::Pending => return Poll::Pending,
            }
        }
        Poll::Ready(None)
    }
}
