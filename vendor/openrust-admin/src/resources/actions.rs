use super::{
    Action, ActionInput, Operation, Resource, actor, bad_record, ids_from, invalid, record, scoped,
    version, write,
};
use openrust::{
    contracts::validation::Validator as _,
    database::Transaction,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Gate, Validator},
    validation::{Data, RuleSet},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) mod queued;
pub use queued::ScheduledAction;
pub(super) use queued::{enqueue, register, status};
pub(crate) use queued::{queue_identity, worker_gate};

pub(super) fn bulk<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(dispatch::<R>(request, true, false))
}

pub(super) fn action<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(dispatch::<R>(request, false, false))
}

pub(super) async fn parameters(
    definition: &'static [super::Field],
    data: Value,
) -> Result<Value, HttpError> {
    let fields = data.as_object().ok_or_else(|| invalid("body"))?;
    if fields
        .keys()
        .any(|name| !definition.iter().any(|f| f.name == name))
    {
        return Err(invalid("body"));
    }
    if definition.is_empty() {
        return Ok(data);
    }
    let mut rules = RuleSet::parse(
        definition
            .iter()
            .filter_map(|field| field.write_rules.map(|rule| (field.name, rule))),
    )?;
    for field in definition {
        if fields.contains_key(field.name) {
            rules = field.with_constraints(rules, None)?;
        }
    }
    Ok(Validator::make(Data::new(data)?, rules)?
        .validate()
        .await?
        .into_value())
}

async fn dispatch<R: Resource>(
    request: &mut Request,
    multiple: bool,
    enqueue: bool,
) -> Result<Response, HttpError> {
    let action = R::ACTIONS
        .iter()
        .find(|a| {
            Some(a.name) == request.route("action")
                && (!multiple || R::BULK_ACTIONS.contains(&a.name))
                && (!enqueue || R::QUEUED_ACTIONS.contains(&a.name))
        })
        .ok_or_else(bad_record)?;
    Gate::authorize(request, &format!("{}.{}", R::ABILITY, action.name), &[]).await?;
    for ability in R::action_abilities(action.name) {
        Gate::authorize(request, ability, &[]).await?;
    }
    if R::EDIT_ACTIONS.contains(&action.name) {
        Gate::authorize(request, &format!("{}.update", R::ABILITY), &[]).await?;
        if !super::FieldAccess::for_request::<R>(request, true)
            .await?
            .readonly
            .is_empty()
        {
            return Err(openrust::abort(403).into());
        }
    }
    let user = actor(request).await?;
    let mut data = if request.body_bytes().await?.is_empty() {
        json!({})
    } else {
        request
            .json_field(None)
            .await?
            .ok_or_else(|| invalid("body"))?
    };
    let queued_data = enqueue.then(|| data.clone());
    let (ids, mut result) = if multiple {
        let ids = ids_from(
            data.as_object_mut()
                .and_then(|obj| obj.remove("ids"))
                .as_ref(),
        )?;
        let result = json!({"ids":ids});
        (ids, result)
    } else {
        let id = record(request)?;
        (BTreeSet::from([id]), json!({"id":id}))
    };
    let versions = version::take::<R>(&mut data, ids.iter().copied())?;
    let values = parameters(action.fields, data).await?;
    #[cfg(feature = "activitylog")]
    request
        .parts_mut()
        .extensions
        .insert(crate::audit::ActionInfo(
            action.name,
            ids.iter().copied().collect(),
        ));
    #[cfg(feature = "activitylog")]
    crate::audit::targets::<R>(request, ids.iter().copied());
    let mut patches = BTreeMap::new();
    if !enqueue && R::EDIT_ACTIONS.contains(&action.name) {
        for &id in &ids {
            if let Some(data) = R::action_patch(&user, id, action.name, &values).await? {
                if R::TREE.is_some() {
                    return Err(invalid("action"));
                }
                patches.insert(id, super::input::<R>(request, &user, data, true).await?);
            }
        }
    }
    let input = Selection {
        patches,
        ids,
        values,
        versions,
    };
    // 导航只接受已注册的资源。先查权限，避免在事务提交后因检查失败误报写入失败。
    if !multiple
        && !enqueue
        && !request
            .route_name()
            .is_some_and(|name| name.starts_with("admin.token."))
        && let Some(path) = R::action_destination(action.name)
        && let Some(ability) = super::App::make::<super::Registry>()
            .await?
            .resource_ability(path)
        && Gate::for_request(request)
            .await?
            .allows(&format!("{ability}.view_any"), &[])
            .await?
    {
        result["redirect_resource"] = json!(path);
    }
    transact::<R>(action, &user, input, enqueue).await?;
    if let Some(data) = queued_data {
        return queued::submit::<R>(request, action.name, &user, data).await;
    }
    Response::json(StatusCode::OK, ApiResult::success(result))
}

struct Selection {
    patches: BTreeMap<i64, super::Prepared>,
    ids: BTreeSet<i64>,
    versions: std::collections::BTreeMap<i64, i64>,
    values: Value,
}

async fn transact<R: Resource>(
    action: &Action,
    user: &Value,
    input: Selection,
    check_only: bool,
) -> Result<(), HttpError> {
    let mut tx = scoped::<R>(user, Operation::Action(action.name))?
        .get_connection()?
        .begin()
        .await?;
    let outcome = tx
        .scope(async |tx| Ok(execute::<R>(tx, action, user, input, check_only).await))
        .await?;
    write::finish(tx, outcome).await
}

async fn execute<R: Resource>(
    tx: &mut Transaction,
    action: &Action,
    user: &Value,
    input: Selection,
    check_only: bool,
) -> Result<(), HttpError> {
    let Selection {
        mut patches,
        ids,
        versions,
        values,
    } = input;
    // 先按主键顺序确认全部记录，再允许应用代码产生副作用。
    let mut pending = Vec::with_capacity(ids.len());
    for id in ids {
        let mut query = scoped::<R>(user, Operation::Action(action.name))?.r#where("id", "=", id);
        if pending.is_empty() {
            write::reserve(tx, &mut query).await?;
            for row in patches.values() {
                R::before_update_lock(user, &row.input).await?;
            }
        } else if !tx.belongs_to(&query.get_connection()?) {
            return Err(invalid("connection"));
        }
        if R::EDIT_ACTIONS.contains(&action.name) {
            let edit = scoped::<R>(user, Operation::Update)?.r#where("id", "=", id);
            if !tx.belongs_to(&edit.get_connection()?) {
                return Err(invalid("connection"));
            }
            edit.select(["id"])
                .lock_for_update()
                .first_row()
                .await?
                .ok_or_else(bad_record)?;
        }
        if let Some((column, n)) = version::lock::<R>(
            &mut query,
            versions.get(&id).copied(),
            patches.get(&id).map(|row| &row.input),
            super::ActionState::for_action::<R>(action.name),
        )
        .await?
            && !check_only
            && query
                .clone_query()
                .r#where(column, "=", n)
                .update(super::Values::new().set(column, n + 1))
                .await?
                != 1
        {
            return Err(version::conflict());
        }
        pending.push((id, query));
    }
    // 入队前仅核对权限、记录、状态和版本。业务钩子在实际执行的事务中运行。
    if check_only {
        return Ok(());
    }
    for (id, _) in &pending {
        R::before_action(user, *id, action.name, &values).await?;
    }
    for (id, mut query) in pending {
        let input = ActionInput {
            actor: user.clone(),
            id,
            values: values.clone(),
        };
        if let Some(row) = patches.remove(&id) {
            write::save_row::<R>(tx, user, id, query.clone_query(), row, false).await?;
        }
        (action.handle)(query, input).await?;
        write::written::<R>(tx, user, id, Operation::Action(action.name)).await?;
    }
    Ok(())
}
