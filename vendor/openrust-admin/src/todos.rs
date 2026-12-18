use crate::{Field, FieldType, Operation, Resource};
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::facades::Db,
};
use serde_json::Value;

/// 显式登记时复用宿主的 todos 表，自动登记时使用扩展专属表。
pub struct PersonalTodos<const BUILTIN: bool = false>;
pub(crate) type BuiltinTodos = PersonalTodos<true>;

pub(crate) fn is_personal<R: Resource>() -> bool {
    use std::any::TypeId;
    TypeId::of::<R>() == TypeId::of::<PersonalTodos>()
        || TypeId::of::<R>() == TypeId::of::<BuiltinTodos>()
}

fn owner(actor: &Value) -> Result<i64, HttpError> {
    actor.as_i64().ok_or_else(|| openrust::abort(403).into())
}

impl<const BUILTIN: bool> Resource for PersonalTodos<BUILTIN> {
    const PATH: &'static str = "todos";
    const ABILITY: &'static str = "todo";
    const LABEL: &'static str = "待办事项";
    const DASHBOARD_COUNT: bool = true;
    const DICTIONARIES: &'static [(&'static str, &'static str)] = &[("priority", "todo_priority")];
    const SEARCH: Option<&'static str> = Some("title");
    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("title", "标题")
            .writable("required|string|max:160")
            .sortable(),
        Field::new("content", "内容")
            .kind(FieldType::Textarea)
            .writable("nullable|string|max:20000"),
        Field::new("priority", "优先级")
            .writable("required|string")
            .filterable()
            .options(&[("normal", "普通"), ("urgent", "紧急")]),
        Field::new("status", "状态")
            .writable("required|string")
            .filterable()
            .options(&[("pending", "待处理"), ("done", "已完成")]),
    ];

    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.name != "content")
            .collect()
    }

    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        let table = if BUILTIN { "admin_todos" } else { "todos" };
        Ok(Db::table(table)?.r#where("owner_id", "=", owner(actor)?))
    }

    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values.set("owner_id", owner(actor)?))
    }
}
