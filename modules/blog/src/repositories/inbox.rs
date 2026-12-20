use openrust::{
    database::{DatabaseResult, Row, Value},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::AdminRecipient;

pub(crate) const KIND: &str = "blog.interaction";

// 仅通知文章作者和被直接回复者。即使同一人兼有两种身份也只有一条订阅。
pub(crate) async fn recipients(
    article: i64,
    parent: Option<i64>,
    writer: i64,
) -> DatabaseResult<Vec<i64>> {
    let mut published = super::publications::published()?.select(["article_id"]);
    let Some(owner) = Db::table("blog_articles")?
        .use_write_connection()
        .r#where("id", "=", article)
        .where_in_sub("id", &mut published)?
        .select(["author_id"])
        .first_row()
        .await?
    else {
        return Ok(vec![]);
    };
    let mut users = vec![Value::from(owner.try_get::<i64>("author_id")?)];
    if let Some(id) = parent {
        let Some(row) = super::comments::visible(article)?
            .r#where("id", "=", id)
            .select(["author_id"])
            .first_row()
            .await?
        else {
            return Ok(vec![]);
        };
        users.push(Value::from(row.try_get::<i64>("author_id")?));
    }
    Db::table("blog_reactions")?
        .use_write_connection()
        .r#where("article_id", "=", article)
        .r#where("kind", "=", "subscribe")
        .r#where("user_id", "<>", writer)
        .where_in("user_id", users)
        .select(["user_id"])
        .order_by("user_id")
        .get_rows()
        .await?
        .into_iter()
        .map(|row| row.try_get::<i64>("user_id"))
        .collect()
}

pub(crate) async fn page(user: i64, offset: u64) -> Result<Vec<Row>, HttpError> {
    Ok(AdminRecipient(user)
        .route()
        .notifications()
        .map_err(|_| openrust::abort(500))?
        .use_write_connection()
        .r#where("type", "=", KIND)
        .order_by_desc("id")
        .select(["id", "data", "read_at"])
        .offset(offset)
        .limit(21)
        .get_rows()
        .await?)
}
