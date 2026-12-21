use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) async fn owner(slug: &str) -> DatabaseResult<Option<i64>> {
    Db::table("cms_entry_paths")?
        .use_write_pdo()
        .r#where("slug", "=", slug)
        .select(["entry_id"])
        .first_row()
        .await?
        .map(|row| row.try_get("entry_id"))
        .transpose()
}

pub(crate) async fn taken(id: Option<i64>, slug: &str) -> DatabaseResult<bool> {
    if owner(slug).await?.is_some_and(|entry| Some(entry) != id) {
        return Ok(true);
    }
    draft_taken(id, slug).await
}

async fn draft_taken(id: Option<i64>, slug: &str) -> DatabaseResult<bool> {
    let mut entries = Db::table("cms_entries")?
        .use_write_pdo()
        .r#where("url_slug", "=", slug);
    if let Some(entry) = id {
        entries = entries.r#where("id", "<>", entry);
    }
    entries.exists().await
}

// 仅记录已发布的地址。旧短名永久指向同一个内容编号，不存储下一跳。
pub(crate) async fn assign(id: i64, slug: Option<&str>) -> DatabaseResult<bool> {
    if let Some(value) = slug {
        if let Some(entry) = owner(value).await? {
            if entry != id {
                return Ok(false);
            }
        } else {
            if draft_taken(Some(id), value).await? {
                return Ok(false);
            }
            Db::table("cms_entry_paths")?
                .insert(Values::new().set("slug", value).set("entry_id", id))
                .await?;
        }
    }
    Db::table("cms_entries")?
        .r#where("id", "=", id)
        .update(Values::new().set("published_slug", slug.map(str::to_owned)))
        .await?;
    Ok(true)
}

fn listed() -> DatabaseResult<Builder<'static>> {
    let mut ids = super::reviews::current(
        Db::table("cms_entry_revisions")?
            .r#where("review_state", "=", "published")
            .select(["entry_id"]),
    );
    Db::table("cms_entries")?
        .use_write_pdo()
        .where_in_sub("id", &mut ids)
}

pub(crate) async fn count() -> DatabaseResult<u64> {
    listed()?.count().await
}

pub(crate) async fn page(offset: u64, limit: u64) -> DatabaseResult<Vec<Row>> {
    listed()?
        .select(["id", "published_slug", "page_slug"])
        .order_by("id")
        .offset(offset)
        .limit(limit)
        .get_rows()
        .await
}
