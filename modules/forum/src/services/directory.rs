use crate::repositories::directory;
use openrust::{http::HttpError, support::facades::Lang};
use serde_json::{Value, json};
use std::collections::BTreeSet;

// 阅读和发帖都受祖先可见范围约束；版主授权只认实际版块。锁定只禁止本版新增内容。
pub(crate) async fn path(
    mut id: i64,
    member: bool,
    lock: bool,
) -> Result<(Vec<Value>, bool, bool), HttpError> {
    let mut seen = BTreeSet::new();
    let mut list = Vec::new();
    let mut locked = false;
    let mut review = false;
    while id != 0 {
        if !seen.insert(id) {
            return Err(HttpError::NotFound);
        }
        let board = directory::board(id, lock)
            .await?
            .ok_or(HttpError::NotFound)?;
        match board.try_get::<String>("visibility")?.as_str() {
            "public" => {}
            "members" if member => {}
            _ => return Err(HttpError::NotFound),
        }
        if list.is_empty() {
            locked = board.try_get("locked")?;
            review = board.try_get("review_required")?;
        }
        list.push(json!({"id":id,"name":board.try_get::<String>("name")?}));
        id = board.try_get("parent_id")?;
    }
    list.reverse();
    Ok((list, locked, review))
}

pub(crate) fn labels() -> Result<Value, HttpError> {
    let mut data = json!({});
    for name in [
        "home",
        "boards",
        "threads",
        "locked",
        "empty",
        "more",
        "replies",
        "previous",
        "quote",
        "first",
        "report",
        "reason",
        "received",
        "featured",
        "pinned",
        "search",
        "find",
        "no_topics",
        "edit",
        "save",
        "pending",
        "sanctions",
        "follow",
        "unfollow",
        "bookmark",
        "unbookmark",
        "bookmarks",
        "following",
        "no_marks",
        "inbox",
        "no_activity",
        "mention",
        "activity",
        "read",
        "unread",
        "all",
        "syntax",
        "direct",
    ] {
        data[name] = Lang::get(&format!("forum::public.{name}"), &Default::default(), None)?.into();
    }
    Ok(data)
}

pub(crate) async fn browse(
    board: i64,
    reader: Option<i64>,
    page: u32,
    filter: directory::Filter,
) -> Result<Value, HttpError> {
    let member = reader.is_some();
    let (trail, locked, _) = path(board, member, false).await?;
    let muted = super::sanctions::read(board, reader).await?;
    let children = directory::children(board, reader, (u64::from(page) - 1) * 30).await?;
    let more = children.len() > 30;
    let boards=children.into_iter().take(30).map(|row|Ok(json!({
        "id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("name")?,"locked":row.try_get::<bool>("locked")?
    }))).collect::<Result<Vec<_>,HttpError>>()?;
    let mut topics = Vec::new();
    let mut next = String::new();
    if board != 0 {
        let rows = directory::topics(board, member, &filter).await?;
        for row in rows.iter().take(20) {
            topics.push(
                json!({"id":row.try_get::<i64>("id")?,"title":row.try_get::<String>("title")?,
                "pinned":row.try_get::<bool>("pinned")?,"featured":row.try_get::<bool>("featured")?,
                "locked":row.try_get::<String>("state")?=="locked"}),
            );
        }
        if rows.len() > 20 {
            let mut args = json!({"before":rows[19].try_get::<i64>("id")?});
            if rows[19].try_get::<bool>("pinned")? {
                args["pinned"] = 1.into();
            }
            if filter.featured {
                args["featured"] = 1.into();
            }
            if !filter.search.is_empty() {
                args["search"] = filter.search.clone().into();
            }
            next = openrust::support::Arr::query(&args).map_err(|_| openrust::abort(422))?;
        }
    }
    let labels = labels()?;
    let heading = trail.last().map(|b| &b["name"]).unwrap_or(&labels["home"]);
    Ok(
        json!({"labels":labels,"trail":trail,"heading":heading,"board":board,"locked":locked||muted,"signed_in":member,
        "boards":boards,"topics":topics,"search":filter.search,"featured":filter.featured,"no_topics":topics.is_empty(),"none":board==0&&boards.is_empty(),"previous":page-1,"more":more,"nextPage":u64::from(page)+1,"next":next}),
    )
}

pub(crate) async fn thread(id: i64, reader: Option<i64>, after: i64) -> Result<Value, HttpError> {
    let member = reader.is_some();
    let row = directory::topic(id, member)
        .await?
        .ok_or(HttpError::NotFound)?;
    let (trail, locked, _) = path(row.try_get("board_id")?, member, false).await?;
    let muted = super::sanctions::read(row.try_get("board_id")?, reader).await?;
    let marks = if let Some(user) = reader {
        crate::repositories::marks::flags(id, user).await?
    } else {
        vec![]
    };
    let files = crate::admin::FILES
        .linked_files::<crate::TopicResource>(&[(id, row.try_get("author_id")?)])
        .await?;
    let mut items = super::replies::entries(id, member, after, reader).await?;
    let next = if items.len() > 30 {
        items.truncate(30);
        items[29]["floor"]
            .as_i64()
            .ok_or_else(|| openrust::abort(500))?
    } else {
        0
    };
    Ok(
        json!({"labels":labels()?,"trail":trail,"id":id,"heading":row.try_get::<String>("title")?,
        "author":row.try_get::<i64>("author_id")?,"following":marks.iter().any(|v|v=="follow"),"saved":marks.iter().any(|v|v=="bookmark"),"attachments":super::attachments::links(files.get(&id)), "content":row.try_get::<String>("content")?,"locked":muted||locked||row.try_get::<String>("state")?=="locked",
        "pinned":row.try_get::<bool>("pinned")?,"featured":row.try_get::<bool>("featured")?,"signed_in":member,"reportable":member && reader!=Some(row.try_get::<i64>("author_id")?),"replies":items,"next":next,"after":after}),
    )
}
