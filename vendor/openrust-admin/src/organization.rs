use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use serde_json::Value;
const ASSIGNMENTS: &str = "admin_assignments";

pub async fn manages_scopes(actor: &Value, abilities: &[String]) -> Result<bool, HttpError> {
    if !abilities.iter().any(|v| v == "admin.roles.manage") {
        return Ok(false);
    }
    let Some(id) = actor.as_i64() else {
        return Ok(false);
    };
    Ok(Db::table("admin_role_users")?
        .join_columns(
            "admin_roles",
            "admin_roles.id",
            "=",
            "admin_role_users.role_id",
        )
        .r#where("admin_role_users.user_id", "=", id)
        .r#where("admin_roles.name", "=", "administrator")
        .exists()
        .await?)
}

/// 返回角色策略允许的所有者编号查询。只用于收窄资源本身的范围。
pub fn permitted_owners(
    actor: i64,
    path: &str,
    operation: &str,
) -> Result<Builder<'static>, HttpError> {
    let mut roles = Db::table("admin_role_users")?
        .select(["role_id"])
        .r#where("user_id", "=", actor);
    let mut rules = Db::table("admin_data_scopes")?
        .select(["role_id"])
        .r#where("resource", "=", path)
        .r#where("operation", "=", operation)
        .where_in_sub("role_id", &mut roles)?;
    let mut own = rules.clone_query().r#where("mode", "=", "own");
    let mut own_users = Db::table("users")?
        .select(["id"])
        .r#where("id", "=", actor)
        .where_exists(&mut own)?;
    let mut department = rules.clone_query().r#where("mode", "=", "department");
    let mut peers = same_department(
        Db::table("users")?.select(["id"]),
        "id",
        &Value::from(actor),
    )?
    .where_exists(&mut department)?;
    let mut selected = rules.clone_query().r#where("mode", "=", "selected");
    let mut departments = Db::table("admin_scope_departments")?
        .select(["department_id"])
        .r#where("resource", "=", path)
        .r#where("operation", "=", operation)
        .where_in_sub("role_id", &mut selected)?;
    let mut assigned = Db::table(ASSIGNMENTS)?
        .select(["user_id"])
        .where_in_sub("department_id", &mut departments)?;
    // 多角色取显式范围并集；无策略时沿用业务资源原先的授权。
    Ok(Db::table("users")?
        .select(["id"])
        .where_not_exists(&mut rules)?
        .or_where_in_sub("id", &mut own_users)?
        .or_where_in_sub("id", &mut peers)?
        .or_where_in_sub("id", &mut assigned)?)
}
/// 按数据所有者列过滤，只返回与当前用户至少同属一个部门的成员记录。
pub fn same_department(
    query: Builder<'static>,
    owner: &str,
    actor: &Value,
) -> Result<Builder<'static>, HttpError> {
    let actor = actor
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| openrust::abort(403))?;
    let mut departments = Db::table(ASSIGNMENTS)?
        .select(["department_id"])
        .r#where("user_id", "=", actor);
    let mut users = Db::table(ASSIGNMENTS)?
        .select(["user_id"])
        .where_in_sub("department_id", &mut departments)?;
    Ok(query.where_in_sub(owner, &mut users)?)
}
