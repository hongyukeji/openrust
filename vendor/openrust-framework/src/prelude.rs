//! 应用路由和处理器常用的类型与函数。

pub use crate::container::Inject;
pub use crate::foundation::Application;
pub use crate::http::{
    Body, HttpError, HttpFuture, RedirectResponse, Request, Response, ResponseOutput, StatusCode,
};
pub use crate::route;
pub use crate::routing::{Params, Router};
pub use crate::session::Session;
pub use crate::support::facades::Route;
pub use crate::view::{View, view};
