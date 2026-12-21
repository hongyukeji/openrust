use openrust::{
    database::{DatabaseResult, Row, query::Builder},
    support::facades::Db,
};

pub(crate) async fn in_use(section: i64) -> DatabaseResult<bool> {
    Db::table("cms_entry_revisions")?
        .r#where("section_id", "=", section)
        .where_in(
            "review_state",
            vec!["published".into(), "pending".into(), "scheduled".into()],
        )
        .exists()
        .await
}
pub(crate) async fn taken(slug: &str) -> DatabaseResult<bool> {
    Db::table("cms_entries")?
        .r#where("page_slug", "=", slug)
        .exists()
        .await
}

fn visible(slug: Option<&str>) -> DatabaseResult<Builder<'static>> {
    let entries = Db::table("cms_entries")?.select(["id"]);
    let mut ids = match slug {
        Some(value) => entries.r#where("page_slug", "=", value),
        None => entries.where_null("page_slug"),
    };
    Ok(super::reviews::current(
        Db::table("cms_entry_revisions")?
            .r#where("review_state", "=", "published")
            .where_in_sub("entry_id", &mut ids)?,
    ))
}
pub(crate) async fn listing(
    section: Option<i64>,
    offset: u64,
    limit: u64,
) -> DatabaseResult<Vec<Row>> {
    let mut query = visible(None)?;
    if let Some(id) = section {
        query = query.r#where("section_id", "=", id);
    }
    query
        .select(["entry_id", "review_title", "reviewed_at"])
        .order_by_desc("reviewed_at")
        .order_by_desc("id")
        .offset(offset)
        .limit(limit)
        .get_rows()
        .await
}
pub(crate) async fn layout(id: i64) -> DatabaseResult<Option<Row>> {
    Db::table("cms_sections")?
        .r#where("id", "=", id)
        .select(["layout"])
        .first_row()
        .await
}
pub(crate) async fn article(id: i64) -> DatabaseResult<Option<Row>> {
    visible(None)?
        .r#where("entry_id", "=", id)
        .use_write_pdo()
        .select([
            "entry_id",
            "editor_id",
            "revision",
            "snapshot",
            "reviewed_at",
        ])
        .first_row()
        .await
}
pub(crate) async fn by_id(id: i64) -> DatabaseResult<Option<Row>> {
    super::reviews::current(
        Db::table("cms_entry_revisions")?
            .r#where("review_state", "=", "published")
            .r#where("entry_id", "=", id),
    )
    .use_write_pdo()
    .select([
        "entry_id",
        "editor_id",
        "revision",
        "snapshot",
        "reviewed_at",
    ])
    .first_row()
    .await
}
pub(crate) async fn page(slug: &str) -> DatabaseResult<Option<Row>> {
    visible(Some(slug))?
        .use_write_pdo()
        .select([
            "entry_id",
            "editor_id",
            "revision",
            "snapshot",
            "reviewed_at",
        ])
        .first_row()
        .await
}

// 列表只读取已发布修订的摘要和当前规范地址，不加载正文、审核备注及自定义字段。
pub(crate) fn feed(
    section: Option<i64>,
    locale: Option<&str>,
    slug: Option<&str>,
) -> DatabaseResult<Builder<'static>> {
    use openrust::database::query::Conditions;
    let mut query = super::reviews::current(
        Db::table("cms_entry_revisions")?
            .use_write_pdo()
            .join(
                "cms_entries",
                Conditions::default().where_column(
                    "cms_entries.id",
                    "=",
                    "cms_entry_revisions.entry_id",
                ),
            )
            .r#where("review_state", "=", "published"),
    );
    if let Some(section) = section {
        query = query.r#where("cms_entry_revisions.section_id", "=", section);
    }
    if let Some(locale) = locale {
        query = query.r#where("content_locale", "=", locale);
    }
    if let Some(slug) = slug {
        query = query.r#where("published_slug", "=", slug);
    }
    Ok(query)
}

pub(crate) async fn summaries(
    query: Builder<'static>,
    offset: u64,
    limit: u64,
) -> DatabaseResult<Vec<Row>> {
    query
        .select([
            "entry_id",
            "cms_entry_revisions.revision",
            "cms_entry_revisions.section_id",
            "review_title",
            "reviewed_at",
            "content_locale",
            "published_slug",
            "page_slug",
        ])
        .order_by_desc("reviewed_at")
        .order_by_desc("entry_id")
        .offset(offset)
        .limit(limit)
        .get_rows()
        .await
}
