use openrust::{
    database::{
        DatabaseResult,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) struct Pending {
    pub(crate) text: String,
    query: Builder<'static>,
}

impl Pending {
    pub(crate) async fn load(reply: bool, id: i64, revision: i64) -> DatabaseResult<Option<Self>> {
        let mut query = Db::table(if reply {
            "forum_replies"
        } else {
            "forum_topics"
        })?
        .use_write_connection()
        .r#where("id", "=", id)
        .r#where("revision", "=", revision)
        .r#where("state", "=", "pending")
        .where_null("screening");
        if !reply {
            query = query.where_null("deleted_at");
        }
        let Some(row) = query
            .clone_query()
            .select(if reply {
                ["topic_id", "content"]
            } else {
                ["title", "content"]
            })
            .first_row()
            .await?
        else {
            return Ok(None);
        };
        let content = row.try_get::<String>("content")?;
        let text = if reply {
            let topic = row.try_get::<i64>("topic_id")?;
            let mut parent = Db::table("forum_topics")?
                .use_write_connection()
                .r#where("id", "=", topic)
                .where_null("deleted_at")
                .where_in("state", vec!["open".into(), "locked".into()]);
            let Some(current) = parent
                .clone_query()
                .select(["board_id", "revision"])
                .first_row()
                .await?
            else {
                return Ok(None);
            };
            // 迁版不会改变楼层的版本，回填时也要核对所属主题。
            parent = parent
                .select(["id"])
                .r#where("board_id", "=", current.try_get::<i64>("board_id")?)
                .r#where("revision", "=", current.try_get::<i64>("revision")?);
            query = query.where_in_sub("topic_id", &mut parent)?;
            content
        } else {
            format!("{}\n{content}", row.try_get::<String>("title")?)
        };
        Ok(Some(Self { text, query }))
    }
    // 一条条件更新同时拦截人工决定、改版和并发返回。机审不消耗人工复核版本。
    pub(crate) async fn record(self, advice: &'static str) -> DatabaseResult<bool> {
        Ok(self
            .query
            .update(Values::new().set("screening", advice))
            .await?
            == 1)
    }
}
