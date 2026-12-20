use crate::repositories::screening::Pending;
use openrust::{
    console::{AsyncCommandCallback, ConsoleError, Input},
    support::facades::Artisan,
};
use openrust_content_moderation::{Decision, Modality, Moderation, TextInput};

pub(crate) fn register() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "forum:screen {kind} {id} {revision}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let reply = match input
                    .argument("kind")
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .as_deref()
                {
                    Some("topic") => false,
                    Some("reply") => true,
                    _ => return Err(ConsoleError::new("送审类型须为 topic 或 reply")),
                };
                let item = Pending::load(reply, number(input, "id")?, number(input, "revision")?)
                    .await
                    .map_err(ConsoleError::from_source)?;
                let Some(item) = item else {
                    return Err(ConsoleError::new(
                        "内容不在待审状态、版本已变化或已有机审建议",
                    ));
                };
                // 在事务外等待驱动，正文与凭据不进入日志或队列。
                let input = TextInput::new(&item.text).map_err(ConsoleError::from_source)?;
                let result = Moderation::text(&input)
                    .await
                    .map_err(ConsoleError::from_source)?;
                let advice = match result.decision(&[Modality::Text]) {
                    Some(Decision::Allow) => "allow",
                    Some(Decision::Block) => "block",
                    Some(Decision::Review) => "review",
                    None => return Err(ConsoleError::new("机审未覆盖完整文本，请人工复核")),
                };
                if !item
                    .record(advice)
                    .await
                    .map_err(ConsoleError::from_source)?
                {
                    return Err(ConsoleError::new("待审记录已变更，已丢弃本次建议"));
                }
                output
                    .write_raw(&format!("{advice}\n"))
                    .map_err(ConsoleError::from_source)?;
                Ok(0)
            })
        }),
    )?;
    Ok(())
}

fn number(input: &Input, name: &str) -> Result<i64, ConsoleError> {
    input
        .argument(name)
        .and_then(|n| n.as_str()?.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| ConsoleError::new("记录编号和版本必须为正整数"))
}
