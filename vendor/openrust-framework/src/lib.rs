//! Public module layout and contracts for the OpenRust framework.

#![recursion_limit = "256"]

extern crate self as openrust;

pub mod auth;
pub mod broadcast;
pub mod broadcasting;
pub mod bus;
pub mod cache;
pub use cache::rate_limiting::continuous as rate_limit;
pub mod concurrency;
pub mod config;
pub mod console;
pub mod container;
pub use container::resolve;
pub mod context;
pub use context::{once, once_for};
pub mod contracts;
pub mod cookie;
pub mod database;
pub use database as db;
pub mod embed;
pub mod encryption;
mod error;
pub use error::{
    Error, ErrorContext, OrAbort, Result, abort, abort_if, abort_unless, abort_with, fail,
};
pub mod errors;
pub mod event;
pub mod events;
pub mod feature;
pub mod filesystem;
pub mod foundation;
pub use foundation::{Application, exceptions::report};
#[cfg(feature = "grpc")]
pub mod grpc;
pub mod hashing;
pub mod head;
pub use hashing as hash;
pub mod http;
#[cfg(feature = "image")]
pub mod image;
#[cfg(not(feature = "image"))]
pub mod image {
    pub use crate::{image_dimensions::encoded_dimensions, image_format::Format};
}
mod image_dimensions;
mod image_format;
#[cfg(feature = "inertia")]
pub mod inertia;
pub mod json_schema;
pub mod localization;
pub mod log;
pub mod lottery;
pub mod mail;
pub mod model {
    pub use crate::auth::Users;
    pub use crate::database::eloquent::UpdateValue;
    pub use crate::database::eloquent::factories::{FakeInteger, Faker, IntoModels, Unique};
    pub use crate::database::eloquent::relations::{
        IntoJoinKeys, JoinRelation, JoinedCollection, JoinedQuery, ManyToMany, SyncChanges,
    };
    #[doc(hidden)]
    pub use crate::database::eloquent::{
        __Date, __Text, __Time, __Timestamp, __Vector, Decrement, Increment, Null, Updates,
    };
    pub use crate::database::eloquent::{
        __declared_column_changes, __decode_join_column, __model_column, Assignments, BelongsTo,
        BelongsToMany, Change, Changes, ChildQuery, Column, Columns, CountOperand, CreateMany,
        Created, Deleted, Draft, Eager, Fill, FillRef, FillValue, FindOrCreate, FoundOrCreated,
        HasMany, HasManyThrough, HasOne, HasOneThrough, Hooks, IntoAggregate, IntoColumnList,
        IntoColumnOperand, IntoCount, IntoCreate, IntoEager, IntoHas, IntoMorph, IntoMorphParent,
        IntoParent, IntoRow, JoinColumn, JoinMorphColumns, JoinMorphField, JoinRow, JoinValues,
        Joined, Model, ModelList, Morph, MorphEager, MorphKey, MorphMany, MorphOf, MorphOne,
        MorphQuery, MorphRelation, MorphTo, MorphToMany, MorphType, MorphedByMany, Numeric,
        Ordered, QueryTable, Relation, RelationCount, RelationCountSource, Replica, Updated,
        update_filled, without_events,
    };
    pub use openrust_routing_macros::{
        Fill, create, factory, join_row, joined, model, morph, row, update,
    };
}
pub mod notification;
pub mod notifications;
pub use notifications::slack;
pub use openrust_routing_macros::notification;
pub mod numeric;
pub use openrust_routing_macros::{Enum, Newtype, embed, extension, input, once, query, test};
pub mod pagination;
pub mod pipeline;
pub mod prelude;

/// 框架版本。
pub const VERSION: &str = Application::VERSION;
pub mod process;
pub mod queue;
#[cfg(feature = "redis")]
pub mod redis;
pub mod routing;
#[cfg(feature = "sanctum")]
pub mod sanctum;
#[path = "sanctum/service_provider.rs"]
mod sanctum_service_provider;
pub mod schedule;
pub mod search;
pub mod session;
#[cfg(feature = "sms")]
pub mod sms;
pub mod storage;
pub mod str;
pub mod stream;
pub mod support;
pub mod task;
pub mod testing;
pub mod time;
pub use time::now;
mod tls;
pub mod url;
pub mod validation;
pub mod view;
pub mod workflow;
