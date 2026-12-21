use super::{entries, reviews};
use openrust::{
    database::{DatabaseResult, Row},
    support::facades::Db,
};

// 翻译组仅引用同一作者的原稿。语言、所属译组和单页身份在创建后固定。
pub(crate) async fn owned(actor: i64, id: i64) -> DatabaseResult<Option<Row>> {
    entries::owned(actor)?
        .use_write_pdo()
        .r#where("id", "=", id)
        .select(["model_id", "content_locale", "translation_of", "page_slug"])
        .first_row()
        .await
}

pub(crate) async fn taken(parent: i64, locale: &str) -> DatabaseResult<bool> {
    Db::table("cms_entries")?
        .use_write_pdo()
        .r#where("translation_of", "=", parent)
        .r#where("content_locale", "=", locale)
        .exists()
        .await
}

pub(crate) async fn published(group: i64) -> DatabaseResult<Vec<Row>> {
    let mut visible = reviews::current(
        Db::table("cms_entry_revisions")?
            .r#where("review_state", "=", "published")
            .select(["entry_id"]),
    );
    Db::table("cms_entries")?
        .use_write_pdo()
        .where_nested(|q| {
            q.r#where("id", "=", group)
                .or_where("translation_of", "=", group)
        })
        .where_in_sub("id", &mut visible)?
        .where_not_null("content_locale")
        .select(["id", "content_locale", "published_slug", "page_slug"])
        .order_by("content_locale")
        .get_rows()
        .await
}
