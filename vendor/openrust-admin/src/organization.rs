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
    let mut tree = rules.clone_query().r#where("mode", "=", "department_tree");
    let mut descendants = department_tree(actor)?.where_exists(&mut tree)?;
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
    let owners = Db::table("users")?
        .select(["id"])
        .where_not_exists(&mut rules)?;
    let mut all = rules.r#where("mode", "=", "all");
    Ok(owners
        .or_where_exists(&mut all)?
        .or_where_in_sub("id", &mut own_users)?
        .or_where_in_sub("id", &mut peers)?
        .or_where_in_sub("id", &mut descendants)?
        .or_where_in_sub("id", &mut assigned)?)
}

/// SQL Server 不支持在 IN 子查询内声明递归公用表表达式。
pub fn supports_department_tree() -> Result<bool, HttpError> {
    Ok(Db::connection(None)?.driver() != openrust::database::Driver::SqlServer)
}

/// 在资源语句内按当前任职展开，不缓存用户或下级编号。多岗重叠时按部门去重。
fn department_tree(actor: i64) -> Result<Builder<'static>, HttpError> {
    let members = Db::table(ASSIGNMENTS)?.select(["user_id"]);
    if !supports_department_tree()? {
        return Ok(members.where_raw("1 = 0", vec![]));
    }
    let grammar = members.get_grammar()?;
    let departments = grammar.table("admin_departments")?;
    let assignments = grammar.table(ASSIGNMENTS)?;
    Ok(members.where_raw(
        &format!(
            "department_id IN (
            WITH RECURSIVE branch(id, organization_id) AS (
                SELECT d.id, d.organization_id FROM {departments} d
                JOIN {assignments} a ON a.department_id = d.id WHERE a.user_id = ?
                UNION
                SELECT d.id, d.organization_id FROM {departments} d
                JOIN branch b ON d.parent_id = b.id AND d.organization_id = b.organization_id
                WHERE b.organization_id > 0
            ) SELECT id FROM branch
        )"
        ),
        vec![actor.into()],
    ))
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
