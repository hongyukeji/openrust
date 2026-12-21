use crate::repositories::{forms, models};
use openrust::{
    database::{Row, query::Values},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::{Block, Change};
use serde_json::{Value, json};

pub(crate) fn actor_id(actor: &Value) -> Result<i64, HttpError> {
    actor.as_i64().ok_or_else(|| openrust::abort(403).into())
}
fn invalid() -> HttpError {
    openrust::abort(422).into()
}

pub(crate) async fn publish(change: &Change) -> Result<(), HttpError> {
    let owner = actor_id(&change.actor)?;
    let row = forms::owned(owner)?
        .r#where("id", "=", change.id)
        .select([
            "model_id",
            "visible",
            "kind",
            "capacity",
            "deadline",
            "product_id",
        ])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let product = row.try_get::<Option<i64>>("product_id")?;
    if row.try_get::<String>("kind")? == "inquiry" {
        if row.try_get::<bool>("visible")?
            && !matches!(product,Some(id) if published(id,owner,true).await?.is_some())
        {
            return Err(super::invalid("forms", "product_id", "product"));
        }
    } else if product.is_some() {
        return Err(super::invalid("forms", "product_id", "product"));
    }
    let capacity = row.try_get::<Option<i64>>("capacity")?;
    let deadline = row
        .try_get::<Option<String>>("deadline")?
        .filter(|s| !s.is_empty());
    if row.try_get::<String>("kind")? == "signup" {
        let occupied = forms::count(change.id).await?;
        if capacity.is_none_or(|n| n < 1 || n.unsigned_abs() < occupied) {
            return Err(super::invalid("forms", "capacity", "limit"));
        }
        if !deadline.as_deref().is_some_and(|value| {
            value.len() == 20
                && value
                    .parse::<openrust::time::Timestamp>()
                    .is_ok_and(|t| t.to_string() == value)
        }) {
            return Err(super::invalid("forms", "deadline", "deadline"));
        }
    } else if capacity.is_some() || deadline.is_some() {
        return Err(super::invalid("forms", "kind", "signup"));
    }
    if !row.try_get::<bool>("visible")? {
        return Ok(());
    }
    let model = row.try_get::<i64>("model_id")?;
    let revision = models::owned(owner)?
        .r#where("id", "=", model)
        .select(["revision"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(invalid)?
        .try_get::<i64>("revision")?;
    let fields = super::validation::describe(models::fields(model).await?)?;
    if fields.is_empty() {
        return Err(super::invalid("forms", "model_id", "empty"));
    }
    let definition = json!({"model_id":model,"revision":revision,"fields":fields});
    forms::freeze(change.id, owner, definition.to_string()).await?;
    Ok(())
}

fn decode(row: &Row, key: &str) -> Result<Value, HttpError> {
    serde_json::from_str(&row.try_get::<String>(key)?).map_err(|_| openrust::abort(409).into())
}
fn fields(definition: &Value) -> Result<&Vec<Value>, HttpError> {
    definition["fields"]
        .as_array()
        .ok_or_else(|| openrust::abort(409).into())
}
pub(crate) async fn show(id: i64) -> Result<Value, HttpError> {
    let row = forms::live(id, false).await?.ok_or(HttpError::NotFound)?;
    let definition = decode(&row, "definition")?;
    let source = row.try_get::<Option<i64>>("product_id")?;
    let product = if let Some(id) = source {
        published(id, row.try_get::<i64>("owner_id")?, false)
            .await?
            .ok_or(HttpError::NotFound)?
    } else {
        String::new()
    };
    let signup = row.try_get::<String>("kind")? == "signup";
    let mut remaining = 0;
    let mut deadline = String::new();
    if signup {
        deadline = row.try_get::<String>("deadline")?;
        remaining = row
            .try_get::<i64>("capacity")?
            .unsigned_abs()
            .saturating_sub(forms::count(id).await?);
        if remaining < 1 || deadline <= super::schedules::now() {
            return Err(openrust::abort(410).into());
        }
    }
    Ok(
        json!({"title":row.try_get::<String>("title")?,"revision":row.try_get::<i64>("revision")?,
        "product":product,"product_id":source,"signup":signup,"remaining":remaining,"deadline":deadline,"form_id":id,"fields":fields(&definition)?,"token":openrust::str::uuid7().to_string()}),
    )
}

// 只解析正文，禁止通过查询参数补齐缺失字段。相同表单回执由唯一索引裁决。
pub(crate) async fn submit(id: i64, body: Value) -> Result<(), HttpError> {
    let input = body.as_object().ok_or_else(invalid)?;
    if input.keys().any(|k| {
        !matches!(
            k.as_str(),
            "_token" | "token" | "revision" | "answers" | "product_id"
        )
    }) {
        return Err(invalid());
    }
    let token = body["token"].as_str().ok_or_else(invalid)?;
    if !openrust::support::Str::is_uuid(token, Some(7)) || token != token.to_ascii_lowercase() {
        return Err(invalid());
    }
    let revision = body["revision"]
        .as_i64()
        .or_else(|| body["revision"].as_str()?.parse().ok())
        .ok_or_else(invalid)?;
    let input = body["answers"].as_object().ok_or_else(invalid)?;
    if input.is_empty() || input.len() > 100 {
        return Err(invalid());
    }
    let mut values = Vec::new();
    for (key, value) in input {
        let text = if value.is_null() {
            ""
        } else {
            value.as_str().ok_or_else(invalid)?.trim()
        };
        if text.chars().count() > 4000 || text.contains('\0') || !super::models::valid_handle(key) {
            return Err(invalid());
        }
        values.push((key.to_owned(), text.to_owned()));
    }
    let form = forms::live(id, false).await?.ok_or(HttpError::NotFound)?;
    if form.try_get::<i64>("revision")? != revision {
        return Err(openrust::abort(409).into());
    }
    let owner = form.try_get::<i64>("owner_id")?;
    let product = form.try_get::<Option<i64>>("product_id")?;
    if let Some(source) = product {
        if body["product_id"]
            .as_i64()
            .or_else(|| body["product_id"].as_str()?.parse().ok())
            != Some(source)
        {
            return Err(invalid());
        }
    } else if body.get("product_id").is_some() {
        return Err(invalid());
    }
    let definition = decode(&form, "definition")?;
    let schema = fields(&definition)?;
    if values
        .iter()
        .any(|(key, _)| !schema.iter().any(|f| f["handle"] == *key))
    {
        return Err(invalid());
    }
    values.retain(|(_, value)| !value.is_empty());
    if values.is_empty() {
        return Err(invalid());
    }
    let (_, answers) = super::validation::check(schema.clone(), values, false).await?;
    let values = Values::new()
        .set("form_id", id)
        .set(
            "product_id",
            product.map_or(openrust::database::Value::Null, Into::into),
        )
        .set("form_revision", revision)
        .set("owner_id", form.try_get::<i64>("owner_id")?)
        .set("token", token)
        .set("title", form.try_get::<String>("title")?)
        .set("kind", form.try_get::<String>("kind")?)
        .set("definition", definition.to_string())
        .set("answers", Value::Array(answers).to_string())
        .set("submitted_at", openrust::now().timestamp().to_string());
    // 验证不占用写锁。入库前锁定当前表单，重新核对是否关闭或已切换版本。
    let db = Db::connection(None)?;
    let sqlite = db.get_driver_name() == "sqlite";
    let result = db
        .transaction(async |tx| {
            if sqlite {
                tx.table("cms_forms")
                    .where_raw("1 = 0", vec![])
                    .update(Values::new().set("id", id))
                    .await?;
            }
            let Some(row) = forms::live(id, true).await? else {
                return Ok(false);
            };
            if row.try_get::<i64>("revision")? != revision {
                return Ok(false);
            }
            if row.try_get::<String>("kind")? == "signup"
                && (row.try_get::<String>("deadline")? <= super::schedules::now()
                    || forms::count(id).await? >= row.try_get::<i64>("capacity")?.unsigned_abs())
            {
                return Ok(false);
            }
            if let Some(source) = product {
                let Some(product) = forms::product(source, owner, true).await? else {
                    return Ok(false);
                };
                if !serde_json::from_str::<Value>(&product.try_get::<String>("snapshot")?)
                    .is_ok_and(|s| s["page_layout"] == "product")
                {
                    return Ok(false);
                }
            }
            forms::insert(values).await?;
            Ok(true)
        })
        .await;
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(openrust::abort(409).into()),
        Err(error) if error.is_unique_violation() => Err(openrust::abort(409).into()),
        Err(error) => Err(error.into()),
    }
}

// 收件箱列表只投影元数据。只有详情请求才读取当次定义和用户提交的值。
pub(crate) async fn answers(owner: i64, record: &Value) -> Result<Vec<Block>, HttpError> {
    let id = record["id"].as_i64().ok_or(HttpError::NotFound)?;
    let row = forms::inbox(owner)?
        .r#where("id", "=", id)
        .select(["title", "definition", "answers"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let definition = decode(&row, "definition")?;
    let data = decode(&row, "answers")?;
    let values = data.as_array().ok_or_else(|| openrust::abort(409))?;
    let items = fields(&definition)?
        .iter()
        .filter_map(|f| {
            let a = values.iter().find(|a| a["handle"] == f["handle"])?;
            Some((
                f["label"].as_str()?.to_owned(),
                a["field_value"].as_str()?.to_owned(),
            ))
        })
        .collect();
    Ok(vec![Block::Details {
        title: row.try_get::<String>("title")?,
        items,
    }])
}

async fn published(id: i64, owner: i64, lock: bool) -> Result<Option<String>, HttpError> {
    let Some(row) = forms::product(id, owner, lock).await? else {
        return Ok(None);
    };
    let snapshot = super::publication::parse(&row)?;
    Ok(snapshot["title"]
        .as_str()
        .filter(|_| snapshot["page_layout"] == "product")
        .map(str::to_owned))
}

pub(crate) async fn assign(
    query: openrust::database::query::Builder<'static>,
    input: openrust_admin::ActionInput,
) -> Result<(), HttpError> {
    let actor = actor_id(&input.actor)?;
    let target = input.values["assignee_id"].as_i64().ok_or_else(invalid)?;
    if openrust_admin::organization::active_colleagues(actor)?
        .r#where("id", "=", target)
        .select(["id"])
        .lock_for_update()
        .first_row()
        .await?
        .is_none()
    {
        return Err(openrust::abort(403).into());
    }
    if query
        .r#where("owner_id", "=", actor)
        .r#where("kind", "=", "inquiry")
        .update(Values::new().set("assignee_id", target))
        .await?
        != 1
    {
        return Err(openrust::abort(403).into());
    }
    crate::admin::notify_assignee(target, input.id).await
}

pub(crate) async fn check_kind(
    actor: &Value,
    id: Option<i64>,
    input: &Value,
) -> Result<(), HttpError> {
    if let (Some(id), Some(kind)) = (id, input["kind"].as_str())
        && !forms::owned(actor_id(actor)?)?
            .r#where("id", "=", id)
            .where_exact_text("kind", kind)
            .exists()
            .await?
    {
        return Err(super::invalid("forms", "kind", "immutable"));
    }
    Ok(())
}
