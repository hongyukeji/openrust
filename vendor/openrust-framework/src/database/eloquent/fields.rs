use super::{Model, ModelState};
use crate::database::DatabaseResult;

/// 自动生成区域携带的静态类型入口；不保存应用、连接或可变模型状态。
#[doc(hidden)]
pub struct FieldModel {
    pub(crate) module: &'static str,
    pub(crate) class: &'static str,
    pub(crate) definition: fn() -> DatabaseResult<(String, Option<String>)>,
}

inventory::collect!(FieldModel);

/// 仅供模型宏登记静态声明，避免读取实例属性或执行关系查询。
#[doc(hidden)]
pub struct ModelDescription {
    pub(crate) module: &'static str,
    pub(crate) class: &'static str,
    pub(crate) describe: fn() -> serde_json::Value,
    pub(crate) columns: &'static [&'static str],
}

inventory::collect!(ModelDescription);

impl ModelDescription {
    pub const fn new<M: Model>(
        module: &'static str,
        class: &'static str,
        columns: &'static [&'static str],
    ) -> Self {
        Self {
            module,
            class,
            columns,
            describe: || {
                let meta = M::metadata();
                let casts = M::casts()
                    .iter()
                    .map(|(name, cast)| (*name, cast.label()))
                    .collect::<std::collections::BTreeMap<_, _>>();
                serde_json::json!({
                    "relations": M::named_relations().names().collect::<Vec<_>>(),
                    "global_scopes": M::global_scopes().iter().map(|(name, _)| name).collect::<Vec<_>>(),
                    "named_scopes": M::named_scopes().iter().map(|(name, _)| name).collect::<Vec<_>>(),
                    "table":meta.table,"connection":meta.connection,"primary_key":meta.primary_key,
                    "incrementing":meta.incrementing,"fillable":meta.fillable,"guarded":meta.guarded,
                    "hidden":meta.hidden,"visible":meta.visible,"casts":casts,
                    "created_at":meta.created_at,"updated_at":meta.updated_at,"deleted_at":meta.deleted_at
                })
            },
        }
    }
}

impl FieldModel {
    pub const fn new<M: Model>(module: &'static str, class: &'static str) -> Self {
        Self {
            module,
            class,
            definition: || {
                let model = M::from_state(ModelState::default());
                Ok((
                    model.get_table().to_owned(),
                    model
                        .resolve_connection_name()?
                        .map(|name| name.into_owned()),
                ))
            },
        }
    }
}

/// 从一处可选声明生成模型的列名常量。
///
/// 常量是未限定表名的 `&'static str`，直接复用现有查询接口及标识符语法器。
/// 声明独立于批量赋值白名单和属性转换；不会连接数据库或推断动态属性。
/// 宏内部可用 `#[generated(command = "artisan model:fields User")]` 记录生成来源。
/// 该元信息不会作为 Rust 属性输出，也不会执行其中的命令。
/// 编译器检查常量是否存在，不检查查询模型、值类型或数据库结构。
///
/// ```
/// use openrust::database::eloquent::model_fields;
/// struct User;
/// model_fields! {
///     impl User {
///         pub const ID = "id";
///         pub const NAME = "display_name";
///     }
/// }
/// assert_eq!(User::NAME, "display_name");
/// ```
///
/// 未声明或重命名后仍使用的常量会编译失败：
///
/// ```compile_fail,E0599
/// use openrust::database::eloquent::model_fields;
/// struct User;
/// model_fields! { impl User { pub const NAME = "name"; } }
/// let _ = User::NAEM;
/// ```
#[macro_export]
macro_rules! model_fields {
    (#[generated(command = $command:literal $(,)?)] $model:ident { $($fields:tt)* }) => {
        const _: &str = $command;
        $crate::model_fields! { $model { $($fields)* } }
    };
    ($model:ident { $($(#[$attribute:meta])* $field:ident = $column:literal;)* }) => {
        $crate::database::eloquent::__inventory::submit! {
            $crate::database::eloquent::__FieldModel::new::<$model>(module_path!(), stringify!($model))
        }
        $crate::database::eloquent::__inventory::submit! {
            $crate::database::eloquent::__ModelDescription::new::<$model>(module_path!(), stringify!($model), &[$($column),*])
        }
        $crate::model_fields! {
            #[allow(dead_code, reason = "数据库列集合包含应用尚未引用的字段")]
            impl $model {
                $($(#[$attribute])* pub const $field = $column;)*
            }
        }
    };
    ($(#[$implementation:meta])* impl $model:ty { $($(#[$attribute:meta])* $visibility:vis const $field:ident = $column:literal;)* }) => {
        $(#[$implementation])*
        impl $model {
            $(
                $(#[$attribute])*
                $visibility const $field: &'static str = $column;
            )*
        }
    };
}
