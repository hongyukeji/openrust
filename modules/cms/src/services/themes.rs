use crate::repositories::themes;
use openrust::{database::query::Builder, http::HttpError, view::view};
use openrust_admin::ActionInput;

// 只把固定视图名交给 Blade，提交的值不参与路径拼接。
pub(crate) async fn activate(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let name = input.values["theme"]
        .as_str()
        .ok_or_else(|| openrust::abort(422))?;
    let template = match name {
        "journal" => "cms::themes.journal",
        "studio" => "cms::themes.studio",
        _ => return Err(openrust::abort(422).into()),
    };
    if !view(template, ())
        .render()
        .is_ok_and(|html| !html.as_str().trim().is_empty())
    {
        return Err(super::invalid("themes", "theme", "unavailable"));
    }
    if themes::current().await?.as_deref() != Some(name) && !themes::select(query, name).await? {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn studio() -> Result<bool, HttpError> {
    Ok(themes::current().await?.as_deref() == Some("studio"))
}
