use openrust::{
    database::{DatabaseResult, Row},
    support::facades::Db,
};

// 读取当前路径，找不到父版或遇到环时不公开残缺的路径。
pub(crate) async fn board(id: i64, lock: bool) -> DatabaseResult<Option<Row>> {
    let mut query = Db::table("forum_boards")?
        .use_write_connection()
        .select([
            "id",
            "name",
            "parent_id",
            "visibility",
            "locked",
            "review_required",
        ])
        .r#where("id", "=", id);
    if lock {
        query = query.shared_lock()
    }
    query.first_row().await
}

pub(crate) async fn children(
    id: i64,
    reader: Option<i64>,
    offset: u64,
) -> DatabaseResult<Vec<Row>> {
    let mut query = Db::table("forum_boards")?
        .use_write_connection()
        .select(["id", "name", "locked"])
        .r#where("parent_id", "=", id);
    query = if let Some(user) = reader {
        let mut hidden = super::sanctions::active(user)?
            .r#where("kind", "=", "ban")
            .select(["board_id"]);
        query = query.where_not_in_sub("id", &mut hidden)?;
        query.where_in("visibility", vec!["public".into(), "members".into()])
    } else {
        query.r#where("visibility", "=", "public")
    };
    query
        .order_by("position")
        .order_by("id")
        .offset(offset)
        .limit(31)
        .get_rows()
        .await
}

#[derive(Default)]
pub(crate) struct Filter {
    pub(crate) search: String,
    pub(crate) featured: bool,
    pub(crate) before: i64,
    pub(crate) pinned: bool,
}

pub(crate) async fn topics(board: i64, member: bool, filter: &Filter) -> DatabaseResult<Vec<Row>> {
    let mut query = super::replies::readable(member)?
        .select(["id", "title", "state", "pinned", "featured"])
        .r#where("board_id", "=", board);
    if filter.featured {
        query = query.r#where("featured", "=", true);
    }
    if !filter.search.is_empty() {
        // 字面子串匹配。将标题、正文和可见楼层的并集限制在当前版块及公开主题范围中。
        let text = format!(
            "%{}%",
            filter
                .search
                .replace('!', "!!")
                .replace('%', "!%")
                .replace('_', "!_")
        );
        let mut replies = Db::table("forum_replies")?
            .select(["topic_id"])
            .r#where("state", "=", "visible")
            .where_raw(
                "lower(content) like lower(?) escape '!'",
                vec![text.clone().into()],
            );
        let mut matches=Db::table("forum_topics")?.select(["id"])
         .where_raw("(lower(title) like lower(?) escape '!' or lower(content) like lower(?) escape '!')",vec![text.clone().into(),text.into()])
         .or_where_in_sub("id",&mut replies)?.group_predicates().r#where("board_id","=",board);
        query = query.where_in_sub("id", &mut matches)?;
    }
    // 置顶组翻完后须包含所有普通主题，不可再用置顶组的最小编号截断它们。
    if filter.before > 0 {
        query = if filter.pinned {
            query.where_nested(|q| {
                q.r#where("pinned", "=", false)
                    .or_where("id", "<", filter.before)
            })
        } else {
            query
                .r#where("pinned", "=", false)
                .r#where("id", "<", filter.before)
        };
    }
    query
        .order_by_desc("pinned")
        .order_by_desc("id")
        .limit(21)
        .get_rows()
        .await
}

pub(crate) async fn topic(id: i64, member: bool) -> DatabaseResult<Option<Row>> {
    super::replies::readable(member)?
        .select([
            "id",
            "title",
            "content",
            "board_id",
            "state",
            "author_id",
            "pinned",
            "featured",
        ])
        .r#where("id", "=", id)
        .first_row()
        .await
}
