use super::{
    Gateway, HttpFuture, HttpResult, Protocol, Request, Response, StatusCode, authorize, json,
};
use openrust::support::facades::Facade;

pub(super) fn models(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let protocol = Protocol::OpenAi;
        let key = match authorize(&gateway, protocol.token(request), protocol).await {
            Ok(key) => key,
            Err(response) => return response,
        };
        let data: Vec<_> = gateway
            .models
            .iter()
            .filter(|(name, model)| {
                key.allows_model(name) && model.supports_gemini_image_batches(&key)
            })
            .map(|(name, _)| json!({"id":name,"object":"model","provider":"gemini_api"}))
            .collect();
        Response::json(StatusCode::OK, json!({"object":"list","data":data}))
    })
}
