use std::sync::Arc;

use crate::{
    auth::middleware::Authorize,
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
};

use super::MiddlewareEntry;

/// 控制器提供的静态路由中间件声明。
pub trait HasMiddleware {
    fn middleware() -> Vec<ControllerMiddleware>;
}

/// 一组共享动作过滤条件的控制器中间件。
#[derive(Clone)]
pub struct ControllerMiddleware {
    entries: Vec<MiddlewareEntry>,
    exclusions: Vec<String>,
    only: Option<Vec<String>>,
    except: Vec<String>,
}

impl ControllerMiddleware {
    pub fn new(entries: impl IntoIterator<Item = MiddlewareEntry>) -> Self {
        Self {
            entries: entries.into_iter().collect(),
            exclusions: Vec::new(),
            only: None,
            except: Vec::new(),
        }
    }

    pub fn named(name: impl Into<String>) -> Self {
        Self::new([MiddlewareEntry::named(name)])
    }

    /// 从选定动作的路由管线排除指定中间件。
    pub fn without(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let mut declaration = Self::new([]);
        declaration.exclusions = names.into_iter().map(Into::into).collect();
        declaration
    }

    /// 将策略检查登记为可按动作筛选的控制器中间件。
    pub fn authorize(authorization: Authorize) -> Self {
        Self::new([Arc::new(authorization).into()])
    }

    pub fn from_fn<F>(callback: F) -> Self
    where
        F: for<'a> Fn(
                &'a mut Request,
                BorrowedNext<'a>,
            ) -> HttpFuture<'a, Result<Response, HttpError>>
            + Send
            + Sync
            + 'static,
    {
        Self::new([MiddlewareEntry::Instance(Arc::new(InlineMiddleware(
            callback,
        )))])
    }

    /// 仅为列出的动作启用，空切片表示不应用于任何动作。
    pub fn only(mut self, actions: &[&str]) -> Self {
        self.only = Some(actions.iter().map(|action| (*action).to_owned()).collect());
        self
    }

    pub fn except(mut self, actions: &[&str]) -> Self {
        self.except = actions.iter().map(|action| (*action).to_owned()).collect();
        self
    }

    fn applies(&self, action: &str) -> bool {
        self.only
            .as_ref()
            .is_none_or(|items| items.iter().any(|item| item == action))
            && !self.except.iter().any(|item| item == action)
    }
}

#[derive(Default)]
pub(super) struct ActionMiddleware {
    pub(super) entries: Vec<MiddlewareEntry>,
    pub(super) exclusions: Vec<String>,
}

pub(super) fn for_action(definitions: Vec<ControllerMiddleware>, action: &str) -> ActionMiddleware {
    let mut middleware = ActionMiddleware::default();
    for definition in definitions
        .into_iter()
        .filter(|definition| definition.applies(action))
    {
        middleware.entries.extend(definition.entries);
        middleware.exclusions.extend(definition.exclusions);
    }
    middleware
}

struct InlineMiddleware<F>(F);

impl<F> Middleware for InlineMiddleware<F>
where
    F: for<'a> Fn(&'a mut Request, BorrowedNext<'a>) -> HttpFuture<'a, Result<Response, HttpError>>
        + Send
        + Sync
        + 'static,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        (self.0)(request, next)
    }
}
