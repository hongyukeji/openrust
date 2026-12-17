use openrust::{
    contracts::validation::Validator as _,
    database::query::Values,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Config, Db, Facade, Url, Validator},
    validation::{Data, RuleSet},
};
use serde_json::json;

async fn account(request: &mut Request) -> Result<i64, HttpError> {
    let guard = Config::string_or("auth.defaults.guard", "web");
    if Config::string_or(&format!("auth.guards.{guard}.driver"), "") != "session"
        || Config::string_or(&format!("auth.guards.{guard}.provider"), "") != "users"
        || Config::string_or("auth.providers.users.table", "users") != "users"
    {
        return Err(HttpError::NotFound);
    }
    openrust::auth::user_id(request)
        .await?
        .filter(|(_, column)| column == "id")
        .and_then(|(id, _)| id.as_i64())
        .ok_or_else(|| openrust::auth::unauthenticated().into())
}

fn editable() -> Result<bool, HttpError> {
    Ok(Config::get_facade_root()?.get("fortify").is_none()
        && Url::route("user-profile-information.update", &[], false).is_err())
}

pub fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = account(request).await?;
        let user = Db::table("users")?
            .select(["name", "email"])
            .r#where("id", "=", id)
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let roles = Db::table("admin_roles")?
            .join_columns(
                "admin_role_users",
                "admin_roles.id",
                "=",
                "admin_role_users.role_id",
            )
            .r#where("admin_role_users.user_id", "=", id)
            .order_by_column("admin_roles.id", "asc")
            .pluck::<String>("name")
            .await?;
        let data = json!({"id":id,"name":user.try_get::<String>("name")?,"email":user.try_get::<String>("email")?,"roles":roles,"editable":editable()?});
        Ok(Response::json(StatusCode::OK, ApiResult::success(data))?
            .with_header("cache-control", "private, no-store"))
    })
}

pub fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = account(request).await?;
        if !editable()? {
            return Err(HttpError::NotFound);
        }
        let mut body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !body
            .as_object()
            .is_some_and(|fields| fields.keys().all(|key| key == "name"))
        {
            return Err(openrust::abort(422).into());
        }
        if let Some(name) = body["name"].as_str() {
            body["name"] = json!(name.trim());
        }
        let input = Validator::make(
            Data::new(body)?,
            RuleSet::parse([("name", "required|string|max:100")])?,
        )?
        .validate()
        .await?
        .into_value();
        let name = input["name"].as_str().ok_or_else(|| openrust::abort(422))?;
        Db::table("users")?
            .r#where("id", "=", id)
            .update(Values::new().set("name", name.to_owned()))
            .await?;
        Ok(Response::no_content())
    })
}
