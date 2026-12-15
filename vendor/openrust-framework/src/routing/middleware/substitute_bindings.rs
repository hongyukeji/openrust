use std::collections::HashMap;

use crate::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
    routing::BindingContext,
};

/// Resolves matched route parameters to request-scoped models before the handler runs.
pub struct SubstituteBindings;

impl Middleware for SubstituteBindings {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let plan = std::mem::take(&mut request.binding_plan);
            let mut resolved = HashMap::new();
            for binding in &plan.bindings {
                if request.route_models.contains_key(&binding.name) {
                    continue;
                }
                let Some(value) = request.route(&binding.name) else {
                    continue;
                };
                let parent = binding
                    .parent
                    .as_deref()
                    .filter(|name| request.route_models.contains_key(*name));
                let context = BindingContext {
                    name: &binding.name,
                    parent_resolver: parent.and_then(|name| resolved.get(name).copied()),
                    request: request.parts(),
                    value,
                    field: binding.field.as_deref(),
                    parent,
                    with_trashed: binding.with_trashed,
                    models: &request.route_models,
                };
                match binding.resolver.resolve(context).await? {
                    Some(model) => {
                        resolved.insert(binding.name.as_str(), &binding.resolver);
                        request.set_route_model(binding.name.clone(), model);
                    }
                    None => {
                        return match plan.missing {
                            Some(handler) => handler.handle(request).await,
                            None => Err(HttpError::NotFound),
                        };
                    }
                }
            }
            Ok(next.run(request).await)
        })
    }
}
