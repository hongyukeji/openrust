use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use serde_json::Value;
const ASSIGNMENTS: &str = "admin_assignments";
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
