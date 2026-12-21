//! 直接指定、部门与角色取并集。预览与确认核对同一批账号，执行时只允许收窄。
use super::*;
use openrust::database::query::Builder;
use std::collections::BTreeSet;

const LIMIT: usize = 100;
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Audience {
    #[serde(default)]
    users: Vec<i64>,
    #[serde(default)]
    departments: Vec<i64>,
    #[serde(default)]
    roles: Vec<i64>,
}

fn directory(kind: &str) -> Result<Builder<'static>, HttpError> {
    match kind {
        "users" => super::super::super::active_members(),
        "departments" => Ok(Db::table("admin_departments")?.r#where("enabled", "=", 1_i64)),
        "roles" => Ok(Db::table("admin_roles")?),
        _ => Err(invalid()),
    }
}
pub(super) fn options(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let page = page_number(request)?;
        let mut query = directory(request.route("kind").ok_or_else(invalid)?)?;
        if let Some(name) = request.query(Some("name"))? {
            let value = name
                .as_str()
                .filter(|s| s.chars().count() <= 80)
                .ok_or_else(invalid)?;
            query = query.r#where("name", "like", format!("%{value}%"));
        }
        let total = query.clone_query().count_column("*").await?;
        let mut items = Vec::new();
        for row in query
            .select(["id", "name"])
            .order_by("id")
            .offset((page - 1) * 20)
            .limit(20)
            .get_rows()
            .await?
        {
            items.push(
                json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?}),
            );
        }
        paged(page, total, items)
    })
}
impl Audience {
    pub(super) async fn resolve(&self, only: Option<i64>) -> Result<Vec<i64>, HttpError> {
        let mut result = BTreeSet::new();
        for (kind, keys, table, column) in [
            ("users", &self.users, "", ""),
            (
                "departments",
                &self.departments,
                "admin_assignments",
                "department_id",
            ),
            ("roles", &self.roles, "admin_role_users", "role_id"),
        ] {
            if keys.is_empty() {
                continue;
            }
            if keys.len() > LIMIT || keys.iter().any(|k| *k <= 0) {
                return Err(invalid());
            }
            let mut selected = directory(kind)?
                .use_write_pdo()
                .select(["id"])
                .where_in("id", keys.iter().copied().map(Into::into).collect());
            let mut members = if kind == "users" {
                selected
            } else {
                let mut peers = Db::table(table)?
                    .select(["user_id"])
                    .where_in_sub(column, &mut selected)?;
                directory("users")?
                    .use_write_pdo()
                    .where_in_sub("id", &mut peers)?
            };
            if let Some(id) = only {
                members = members.r#where("id", "=", id);
            }
            result.extend(members.limit(LIMIT as u64 + 1).pluck::<i64>("id").await?);
            if result.len() > LIMIT {
                return Err(
                    openrust::abort_with(422, "请分批发送，每批最多 100 个后台账号").into(),
                );
            }
        }
        if result.is_empty() {
            return Err(openrust::abort_with(422, "未选中可接收的后台账号").into());
        }
        Ok(result.into_iter().collect())
    }
}
