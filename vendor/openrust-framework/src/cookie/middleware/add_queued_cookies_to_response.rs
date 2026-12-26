use std::cell::RefCell;

use crate::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
    support::facades::Cookie,
};

use crate::cookie::CookieJar;

tokio::task_local! {
    static QUEUE: Option<RefCell<CookieJar>>;
}

/// Adds request-local queued cookies after the downstream handler runs.
pub struct AddQueuedCookiesToResponse;

impl Middleware for AddQueuedCookiesToResponse {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let jar = Cookie::factory()?.for_request();
            QUEUE
                .scope(Some(RefCell::new(jar)), async move {
                    let mut response = next.run(request).await;
                    for cookie in with_queue(CookieJar::drain)? {
                        response.set_cookie(&cookie, request.is_secure())?;
                    }
                    Ok(response)
                })
                .await
        })
    }
}

pub(in crate::cookie) fn with_queue<T>(
    f: impl FnOnce(&mut CookieJar) -> T,
) -> Result<T, crate::cookie::CookieError> {
    QUEUE
        .try_with(|jar| jar.as_ref().map(|jar| f(&mut jar.borrow_mut())))
        .ok()
        .flatten()
        .ok_or(crate::cookie::CookieError)
}

pub(crate) async fn request_scope<F: std::future::Future>(future: F) -> F::Output {
    QUEUE.scope(None, future).await
}

pub(crate) async fn branch_scope<F: Future>(
    queue: Option<CookieJar>,
    future: F,
) -> (F::Output, Option<CookieJar>) {
    let queue = queue.or_else(|| with_queue(|jar| jar.fork_request()).ok());
    QUEUE
        .scope(queue.map(RefCell::new), async {
            let output = future.await;
            (output, with_queue(std::mem::take).ok())
        })
        .await
}

pub(crate) fn accept_branch_queue(queue: CookieJar) {
    let _ = with_queue(|current| *current = queue);
}
