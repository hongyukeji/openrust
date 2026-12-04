//! Service provider extension contracts.
use std::future::Future;

use crate::{
    container::ServiceKey,
    http::{HttpError, IntoResponse, Request, Response, StatusCode},
};

/// Builds a response for the request that produced this object.
pub trait Responsable: Send {
    fn to_response(
        self,
        request: &mut Request,
    ) -> impl Future<Output = Result<Response, HttpError>> + Send;
}

impl<T: IntoResponse + Send> Responsable for T {
    async fn to_response(self, _: &mut Request) -> Result<Response, HttpError> {
        let mut response = self.into_response();
        match response.take_build_error() {
            Some(error) => Err(error),
            None => Ok(response),
        }
    }
}

impl<T: Responsable> Responsable for (StatusCode, T) {
    async fn to_response(self, request: &mut Request) -> Result<Response, HttpError> {
        Ok(self.1.to_response(request).await?.with_status(self.0))
    }
}

/// Provides the original HTML markup.
pub trait Htmlable {
    fn to_html(&self) -> &str;
}

/// Static service metadata for a compiled deferred provider factory.
pub trait DeferrableProvider {
    fn provides() -> Vec<ServiceKey>;

    /// Events that register the provider without resolving a service key.
    fn when() -> Vec<&'static str> {
        Vec::new()
    }
}

mod validated_data;
pub use validated_data::{ArrayAccess, Arrayable, ValidatedData};

mod message_provider;
pub use message_provider::MessageProvider;
