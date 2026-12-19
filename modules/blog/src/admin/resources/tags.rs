use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use openrust_admin::{Field, FieldType, Operation, Resource};
use serde_json::Value;

pub(super) struct Tags;
impl Resource for Tags {
    const PATH: &'static str = "blog-tags";
    const ABILITY: &'static str = "blog.tag";
    const LABEL: &'static str = "博客标签";
    const OWNER_COLUMN: Option<&'static str> = Some("author_id");
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TRANSLATIONS: Option<&'static str> = Some("blog::admin.tags");
    const SEARCH: &'static [&'static str] = &["name"];

    const FIELDS: &'static [Field] = &[
        Field::new("id", "ID").kind(FieldType::Integer).sortable(),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("name", "名称")
            .writable("required|string|max:80")
            .sortable(),
    ];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(Db::table("blog_tags")?.r#where(
            "author_id",
            "=",
            actor.as_i64().ok_or_else(|| openrust::abort(403))?,
        ))
    }
    async fn before_delete(_: &Value, id: i64) -> Result<(), HttpError> {
        if Db::table("blog_article_tag")?
            .r#where("tag_id", "=", id)
            .lock_for_update()
            .first_row()
            .await?
            .is_some()
        {
            return Err(openrust::abort_with(409, "请先解除文章关联").into());
        }
        Ok(())
    }
}
