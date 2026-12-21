use openrust::{
    database::{
        DatabaseResult,
        query::{Builder, Values},
    },
    support::facades::Db,
};

// 管理动作和网页共用同一份站点记录。发布后下一次请求直接读取主库。
pub(crate) fn site() -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("cms_site")?.r#where("id", "=", 1_i64))
}

pub(crate) async fn current() -> DatabaseResult<Option<String>> {
    site()?
        .use_write_pdo()
        .select(["theme"])
        .first_row()
        .await?
        .map(|r| r.try_get("theme"))
        .transpose()
}

pub(crate) async fn select(query: Builder<'static>, name: &str) -> DatabaseResult<bool> {
    Ok(query.update(Values::new().set("theme", name)).await? == 1)
}
