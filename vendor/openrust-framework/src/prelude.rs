//! 应用路由和处理器常用的类型与函数。

pub use crate::auth::{Access, Authenticated, Authorizable};
pub use crate::container::Inject;
pub use crate::feature::{HasFeatures, OptionalFeatures as _};
pub use crate::foundation::Application;
pub use crate::http::{
    Body, HttpError, HttpFuture, IntoResponse, Json, Query, Redirect, RedirectResponse, Request,
    Response, StatusCode, redirect,
};
pub use crate::model::ModelList as _;
pub use crate::model::{MorphRelation, Relation};
pub use crate::route;
pub use crate::routing::{Bound, Params, RouteModel, Router};
pub use crate::session::Session;
pub use crate::str::Str;
pub use crate::support::facades::Route;
pub use crate::time::{Dates, ToSpan};
pub use crate::validation::{
    BorrowedValidRequest, DatabaseRules, Sometimes, Valid, ValidRequest, Validate,
    ValidatesRequest, invalid,
};
pub use crate::view::{View, data, view};
pub use crate::{Enum, ErrorContext, Newtype, OrAbort};
