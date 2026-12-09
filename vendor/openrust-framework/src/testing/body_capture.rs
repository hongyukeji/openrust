use std::{
    error::Error,
    future::poll_fn,
    io,
    pin::Pin,
    sync::atomic::{AtomicBool, Ordering},
};

use axum::body::Bytes;
use http_body::Body as _;

use crate::http::Body;

use super::{ResponseCaptureOptions, TestResponse};

pub(super) struct BodyFailure {
    pub(super) error: axum::Error,
    asserted: AtomicBool,
}

pub(super) async fn capture_with_failure(
    mut body: Body,
    options: ResponseCaptureOptions,
) -> Result<(Bytes, Option<BodyFailure>), Box<dyn Error + Send + Sync>> {
    let capture = async {
        let mut contents = Vec::new();
        let failure = loop {
            tokio::task::coop::consume_budget().await;
            match poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
                Some(Ok(frame)) => {
                    let Some(data) = frame.data_ref() else {
                        continue;
                    };
                    if data.len() > options.max_bytes - contents.len() {
                        return Err(io::Error::other(format!(
                            "响应正文超过 {} 字节",
                            options.max_bytes
                        )));
                    }
                    contents.extend_from_slice(data);
                }
                Some(Err(error)) => {
                    break Some(BodyFailure {
                        error,
                        asserted: AtomicBool::new(false),
                    });
                }
                None => break None,
            }
        };
        Ok((Bytes::from(contents), failure))
    };
    Ok(tokio::time::timeout(options.timeout, capture).await??)
}

impl TestResponse {
    /// 确认响应正文流读取失败。已经收到的部分仍可通过 `body` 或 `text` 读取。
    #[track_caller]
    pub fn assert_body_failed(&self) -> &Self {
        let failure = self.body_failure.as_ref().unwrap_or_else(|| {
            panic!(
                "响应没有正文流错误，HTTP {}{}",
                self.status(),
                self.response_diagnostic()
            )
        });
        failure.asserted.store(true, Ordering::Relaxed);
        self
    }
}

impl Drop for TestResponse {
    fn drop(&mut self) {
        if let Some(failure) = &self.body_failure
            && !failure.asserted.load(Ordering::Relaxed)
            && !std::thread::panicking()
        {
            panic!(
                "响应正文流失败，使用 assert_body_failed() 确认该错误\nHTTP {}\n{}",
                self.status(),
                failure.error,
            );
        }
    }
}
