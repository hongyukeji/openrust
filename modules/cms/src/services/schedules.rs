use crate::{admin::Reviews, jobs::publish::Publish, repositories::reviews};
use openrust::{
    console::ConsoleError,
    database::{
        Value,
        query::{Builder, Values},
    },
    http::HttpError,
    time::Timestamp,
};
use openrust_admin::{ActionInput, ScheduledAction};

pub(crate) async fn schedule(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let at = input.values["publish_at"]
        .as_str()
        .ok_or_else(|| openrust::abort(422))?;
    let time = at.parse::<Timestamp>().map_err(|_| openrust::abort(422))?;
    if time <= openrust::now().timestamp() || at.len() != 20 || time.to_string() != at {
        return Err(openrust::abort_with(422, "请选择未来的预约时间").into());
    }
    let action = ScheduledAction::capture::<Reviews>(&input, "publish").await?;
    let context = serde_json::to_string(&action).map_err(|_| openrust::abort(500))?;
    let actor = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    if query
        .where_in("review_state", vec!["pending".into(), "scheduled".into()])
        .update(
            Values::new()
                .set("review_state", "scheduled")
                .set("publish_at", at)
                .set("reviewer_id", actor)
                .set("publication_context", context),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn cancel(query: Builder<'static>) -> Result<(), HttpError> {
    if query
        .r#where("review_state", "=", "scheduled")
        .update(
            Values::new()
                .set("review_state", "pending")
                .set("publish_at", Value::Null)
                .set("reviewer_id", Value::Null)
                .set("publication_context", Value::Null),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) fn now() -> String {
    openrust::now()
        .timestamp()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

// 按主键分页，不在任务入队时改变审核状态。漏投时下轮调度仍能查回。
pub(crate) async fn dispatch_due() -> Result<usize, ConsoleError> {
    let at = now();
    let mut after = 0;
    let mut checked = 0;
    let mut failed = 0;
    let invalid = |_| ConsoleError::new("无法读取内容预约，请检查模块迁移与数据库连接");
    loop {
        let page = reviews::due(&at, after).await.map_err(invalid)?;
        let size = page.len();
        for row in page {
            after = row.try_get::<i64>("id").map_err(invalid)?;
            let version = row.try_get::<i64>("review_version").map_err(invalid)?;
            checked += 1;
            if (Publish { id: after, version }).dispatch().await.is_err() {
                failed += 1;
            }
        }
        if size < 100 {
            break;
        }
    }
    if failed > 0 {
        return Err(ConsoleError::new(format!(
            "{failed} 条到期内容预约未派发，请核对队列及权限"
        )));
    }
    Ok(checked)
}
