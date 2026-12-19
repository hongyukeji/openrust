use openrust::{
    contracts::validation::Validator as _,
    database::{
        Row,
        query::{Builder, Values},
    },
    http::{ApiResult, HeaderMap, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    image::{Format, Limits},
    routing::{RouteParameter, Router, SignatureMode},
    support::facades::{Db, Gate, Storage, Url, Validator},
    validation::{Data, RuleSet},
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn routes(router: &mut Router) {
    router
        .get("/media/{record}/thumbnail", thumbnail)
        .name("admin.api.media.thumbnail")
        .can("admin.media.view", &[]);
    router
        .post("/media/{record}/crop", crop)
        .name("admin.api.media.crop")
        .can("admin.media.view", &[])
        .can("admin.media.upload", &[]);
    router
        .delete("/media", destroy)
        .name("admin.api.media.bulk_delete")
        .can("admin.media.view", &[])
        .can("admin.media.delete", &[]);
    router
        .get("/media/cleanup", pending)
        .name("admin.api.media.cleanup.index")
        .can("admin.media.view", &[])
        .can("admin.media.delete", &[]);
    router
        .post("/media/cleanup", retry)
        .name("admin.api.media.cleanup.retry")
        .can("admin.media.view", &[])
        .can("admin.media.delete", &[]);
    router
        .get("/media/policy", crate::uploads::policy)
        .name("admin.api.media.policy")
        .can("admin.media.upload", &[]);
    router
        .get("/media", index)
        .name("admin.api.media.index")
        .can("admin.media.view", &[]);
    router
        .post("/media", upload)
        .name("admin.api.media.store")
        .can("admin.media.upload", &[]);
    router
        .get("/media/{record}", download)
        .name("admin.api.media.download")
        .can("admin.media.view", &[]);
    router
        .post("/media/{record}/link", temporary_link)
        .name("admin.api.media.link")
        .can("admin.media.view", &[]);
    router
        .get("/media/{record}/temporary", download)
        .name("admin.api.media.temporary")
        .middleware_name("signed:relative")
        .can("admin.media.view", &[]);
    router
        .delete("/media/{record}", destroy)
        .name("admin.api.media.destroy")
        .can("admin.media.delete", &[]);
}

pub(super) async fn owner(request: &mut Request) -> Result<i64, HttpError> {
    openrust::auth::user_id(request)
        .await?
        .and_then(|id| id.0.as_i64())
        .filter(|id| *id > 0)
        .ok_or_else(|| openrust::abort(403).into())
}

pub(super) async fn restriction(request: &mut Request) -> Result<Option<i64>, HttpError> {
    if Gate::allows(request, "admin.media.manage_all", &[]).await? {
        Ok(None)
    } else {
        Ok(Some(owner(request).await?))
    }
}

async fn scope(request: &mut Request) -> Result<Builder<'static>, HttpError> {
    let query = Db::table("admin_media")?;
    Ok(match restriction(request).await? {
        Some(user) => query.r#where("user_id", "=", user),
        None => query,
    })
}

fn time_bound(request: &Request, key: &str) -> Result<Option<i64>, HttpError> {
    request
        .query(Some(key))?
        .map(|v| {
            v.as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| (0..=253_402_300_800).contains(n))
                .ok_or_else(|| openrust::abort(422).into())
        })
        .transpose()
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let page = match request.query(Some("page"))? {
            None => 1,
            Some(v) => v
                .as_str()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| openrust::abort(422))? as u64,
        };
        let mut query = scope(request).await?;
        let from = time_bound(request, "uploaded_from")?;
        let before = time_bound(request, "uploaded_before")?;
        if let (Some(start), Some(end)) = (from, before)
            && start >= end
        {
            return Err(openrust::abort(422).into());
        }
        if let Some(start) = from {
            query = query.r#where("uploaded_at", ">=", start);
        }
        if let Some(end) = before {
            query = query.r#where("uploaded_at", "<", end);
        }
        if let Some(folder) = crate::media_folders::filter(request)? {
            query = query.r#where("folder_id", "=", folder);
        }
        if let Some(filter) = request.query(Some("type"))? {
            query = match filter.as_str() {
                Some("image") => query.where_in(
                    "mime",
                    vec!["image/png".into(), "image/jpeg".into(), "image/webp".into()],
                ),
                Some("pdf") => query.r#where("mime", "=", "application/pdf"),
                _ => return Err(openrust::abort(422).into()),
            };
        }
        if let Some(user) = request.query(Some("user_id"))? {
            let id = user
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|id| *id > 0)
                .ok_or_else(|| openrust::abort(422))?;
            query = query.r#where("user_id", "=", id);
        }
        if let Some(usage) = request.query(Some("usage"))? {
            let mut references = Db::table("admin_media_references")?.select(["media_id"]);
            query = match usage.as_str() {
                Some("used") => query.where_in_sub("id", &mut references)?,
                Some("unused") => query.where_not_in_sub("id", &mut references)?,
                _ => return Err(openrust::abort(422).into()),
            };
        }
        if let Some(search) = request.query(Some("search"))? {
            let term = search
                .as_str()
                .filter(|s| s.len() <= 512)
                .ok_or_else(|| openrust::abort(422))?;
            query = query.where_like("name", &format!("%{term}%"), false);
        }
        let total = query.clone_query().count_column("*").await?;
        let rows = query
            .select([
                "id",
                "name",
                "mime",
                "bytes",
                "user_id",
                "folder_id",
                "uploaded_at",
                "width",
                "height",
            ])
            .order_by_desc("id")
            .offset((page - 1) * 20)
            .limit(20)
            .get_rows()
            .await?;
        let mut refs = std::collections::BTreeMap::<i64, Vec<String>>::new();
        if !rows.is_empty() {
            let ids = rows
                .iter()
                .map(|r| r.try_get::<i64>("id").map(Into::into))
                .collect::<Result<Vec<_>, _>>()?;
            for r in Db::table("admin_media_references")?
                .where_in("media_id", ids)
                .get_rows()
                .await?
            {
                refs.entry(r.try_get("media_id")?)
                    .or_default()
                    .push(format!(
                        "{}.{}",
                        r.try_get::<String>("settings_group")?,
                        r.try_get::<String>("field_name")?
                    ));
            }
        }
        let mut items = Vec::new();
        for row in rows {
            let id = row.try_get::<i64>("id")?;
            items.push(json!({
                "id":id,"folder_id":row.try_get::<i64>("folder_id")?,
                "references":refs.remove(&id).unwrap_or_default(),
                "name":row.try_get::<String>("name")?,"mime":row.try_get::<String>("mime")?,
                "bytes":row.try_get::<i64>("bytes")?,"user_id":row.try_get::<i64>("user_id")?,
                "uploaded_at":row.try_get::<Option<i64>>("uploaded_at")?,
                "width":row.try_get::<Option<i64>>("width")?,"height":row.try_get::<Option<i64>>("height")?
            }));
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(items).with_meta(PageMeta {
                page,
                per_page: 20,
                total,
                total_pages: total.div_ceil(20),
            }),
        )
    })
}

fn upload(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = owner(request).await?;
        let folder = crate::media_folders::filter(request)?.unwrap_or_default();
        if folder != 0 && !Gate::allows(request, "admin.media.view", &[]).await? {
            return Err(openrust::abort(403).into());
        }
        let policy = crate::uploads::current().await?;
        let types = policy.extensions().join(",");
        let rule = format!(
            "required|file|max:{}|mimes:{types}|extensions:{types}",
            policy.max_kib
        );
        let rules = RuleSet::parse([("file", rule.as_str())])?;
        let input = Validator::make(Data::from_request(request).await?, rules)?
            .validate()
            .await?;
        let file = input.file("file").ok_or_else(|| openrust::abort(422))?;
        store(request, user, folder, &policy.directory, file, "upload").await
    })
}

async fn store(
    request: &mut Request,
    user: i64,
    folder: i64,
    directory: &str,
    file: &openrust::http::UploadedFile,
    action: &'static str,
) -> Result<Response, HttpError> {
    #[cfg(not(feature = "activitylog"))]
    let _ = (request, action);
    let name = file.get_client_original_name();
    let mime = file.content_type().ok_or_else(|| openrust::abort(422))?;
    let ext = file.extension().ok_or_else(|| openrust::abort(422))?;
    let supplied = file
        .client_extension()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.chars().count() > 255
        || name.chars().any(char::is_control)
        || name.contains(['/', '\\'])
        || (supplied != ext
            && !(mime == "image/jpeg" && matches!(supplied.as_str(), "jpg" | "jpeg")))
    {
        return Err(openrust::abort(422).into());
    }
    let dimensions = if mime.starts_with("image/") {
        openrust::image::encoded_dimensions(&file.get())
    } else {
        None
    };
    let disk = Storage::disk(Some("local"))?;
    let mut tx = Db::begin_transaction().await?;
    if folder != 0 {
        crate::media_folders::lock(&mut tx, folder, Some(user)).await?;
    }
    let path = disk
        .put_file(&format!("admin/{directory}/{user}"), file)
        .await?;
    let mut values = Values::new()
        .set(
            "uploaded_at",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
        )
        .set("user_id", user)
        .set("folder_id", folder)
        .set("name", name)
        .set("path", path.clone())
        .set("mime", mime)
        .set("bytes", file.size());
    if let Some((width, height)) = dimensions {
        values = values
            .set("width", i64::from(width))
            .set("height", i64::from(height));
    }
    let inserted = async {
        let id = tx.table("admin_media").insert_get_id(values, "id").await?;
        tx.commit().await?;
        Ok::<_, openrust::database::DatabaseError>(id)
    }
    .await;
    let id = match inserted {
        Ok(id) => id,
        Err(error) => {
            if !disk.delete(&path).await.unwrap_or(false) {
                openrust::report(std::io::Error::other("后台上传失败后附件清理失败"));
            }
            return Err(error.into());
        }
    };
    #[cfg(feature = "activitylog")]
    request
        .parts_mut()
        .extensions
        .insert(openrust_admin::panel::ActionInfo(action, vec![id]));
    Response::json(StatusCode::CREATED, ApiResult::success(json!({"id":id})))
}

async fn source(request: &mut Request) -> Result<openrust::image::Image, HttpError> {
    let (_, row) = find(request).await?;
    if !matches!(
        row.try_get::<String>("mime")?.as_str(),
        "image/jpeg" | "image/png" | "image/webp"
    ) {
        return Err(openrust::abort(422).into());
    }
    let bytes = Storage::disk(Some("local"))?
        .get(&row.try_get::<String>("path")?)
        .await?
        .ok_or(HttpError::NotFound)?;
    Ok(openrust::support::facades::Image::from_bytes(bytes)
        .map_err(|_| openrust::abort(500))?
        .with_limits(Limits {
            max_input_bytes: 5 * 1024 * 1024,
            max_dimension: 8192,
            max_pixels: 16_000_000,
        })
        .orient()
        .encode(Format::Png))
}

fn thumbnail(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let bytes = source(request)
            .await?
            .scale(Some(192), Some(192))
            .map_err(|_| openrust::abort(422))?
            .to_bytes()
            .await
            .map_err(|_| openrust::abort(422))?;
        Ok(Response::new(bytes)
            .with_header("content-type", "image/png")
            .with_header("cache-control", "private, no-store")
            .with_header("x-content-type-options", "nosniff"))
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Crop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

fn crop(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let Crop {
            x,
            y,
            width,
            height,
        } = serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
            .map_err(|_| openrust::abort(422))?;
        let policy = crate::uploads::current().await?;
        if !policy.extensions().contains(&"png")
            || width == 0
            || height == 0
            || x.saturating_add(width) > 8192
            || y.saturating_add(height) > 8192
        {
            return Err(openrust::abort(422).into());
        }
        let user = owner(request).await?;
        let id = crate::role_api::id(request, "record")?;
        let bytes = source(request)
            .await?
            .crop(width, height, x, y)
            .to_bytes()
            .await
            .map_err(|_| openrust::abort(422))?;
        let file = openrust::http::UploadedFile::from_bytes(
            format!("crop-{id}.png"),
            Some("image/png".into()),
            bytes,
        );
        if file.size() > policy.max_kib * 1024 || file.content_type() != Some("image/png") {
            return Err(openrust::abort(422).into());
        }
        store(request, user, 0, &policy.directory, &file, "crop").await
    })
}

async fn find(request: &mut Request) -> Result<(Builder<'static>, Row), HttpError> {
    let id = request
        .route("record")
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .ok_or(HttpError::NotFound)?;
    let mut query = scope(request).await?.r#where("id", "=", id);
    let row = query
        .clone_query()
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    Ok((query, row))
}

/// 签名限制链接有效期，不代替下载者自己的登录和附件访问权限。
fn temporary_link(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request.json_field(None).await?.unwrap_or_default();
        let minutes = body
            .as_object()
            .filter(|m| m.len() == 1)
            .and_then(|m| m.get("minutes"))
            .and_then(|v| v.as_u64())
            .filter(|v| (1..=60).contains(v))
            .ok_or_else(|| openrust::abort(422))?;
        let (_, row) = find(request).await?;
        let expires = SystemTime::now() + Duration::from_secs(minutes * 60);
        let url = Url::temporary_signed_route(
            "admin.api.media.temporary",
            expires,
            &[RouteParameter::named(
                "record",
                row.try_get::<i64>("id")?.to_string(),
            )],
            SignatureMode::Relative,
        )?;
        let expires_at = expires
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Ok(Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"url":url,"expires_at":expires_at})),
        )?
        .with_header("cache-control", "private, no-store"))
    })
}

fn download(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (_, row) = find(request).await?;
        let name = row.try_get::<String>("name")?;
        let path = row.try_get::<String>("path")?;
        Ok(Storage::disk(Some("local"))?
            .download(&path, Some(&name), HeaderMap::new())
            .await?
            .with_header("cache-control", "private, no-store")
            .with_header("x-content-type-options", "nosniff"))
    })
}

/// 只公开仍有发布引用的图片，不公开文件名、存储地址和其他附件。
pub(super) fn published(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = request
            .route("record")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .ok_or(HttpError::NotFound)?;
        let mut refs = Db::table("admin_media_references")?
            .select(["media_id"])
            .r#where("media_id", "=", id);
        let row = Db::table("admin_media")?
            .where_in_sub("id", &mut refs)?
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let mime = row.try_get::<String>("mime")?;
        if !matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp") {
            return Err(HttpError::NotFound);
        }
        let bytes = Storage::disk(Some("local"))?
            .get(&row.try_get::<String>("path")?)
            .await?
            .ok_or(HttpError::NotFound)?;
        Ok(Response::new(bytes)
            .with_header("content-type", mime)
            .with_header("cache-control", "no-store")
            .with_header("x-content-type-options", "nosniff"))
    })
}

fn destroy(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let ids = if request.route("record").is_some() {
            BTreeSet::from([crate::role_api::id(request, "record")?])
        } else {
            openrust_admin::panel::bulk_ids(request).await?
        };
        let user = restriction(request).await?;
        let mut tx = Db::begin_transaction().await?;
        let keys = || ids.iter().copied().map(Into::into).collect();
        let mut files = tx.table("admin_media").where_in("id", keys());
        if let Some(user) = user {
            files = files.r#where("user_id", "=", user);
        }
        let rows = files
            .order_by_column("id", "asc")
            .lock_for_update()
            .get_rows()
            .await?;
        if rows.len() != ids.len() {
            return Err(HttpError::NotFound);
        }
        if tx
            .table("admin_media_references")
            .where_in("media_id", keys())
            .lock_for_update()
            .first_row()
            .await?
            .is_some()
        {
            return Err(openrust::abort_with(409, "图片仍被设置引用，请先替换或移除引用").into());
        }
        // 在同一事务内撤销可见性并登记清理。提交前不触碰磁盘，回滚时原件仍可下载。
        let mut pending = Vec::new();
        for row in rows {
            pending.push(BTreeMap::from([
                ("media_id".to_owned(), row.try_get::<i64>("id")?.into()),
                ("user_id".to_owned(), row.try_get::<i64>("user_id")?.into()),
                ("path".to_owned(), row.try_get::<String>("path")?.into()),
            ]));
        }
        tx.table("admin_media_cleanup").insert(&pending).await?;
        if tx
            .table("admin_media")
            .where_in("id", keys())
            .delete()
            .await?
            != ids.len() as u64
        {
            return Err(HttpError::NotFound);
        }
        tx.commit().await?;
        cleanup(request, ids, user, "delete").await
    })
}

fn pending(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut query = Db::table("admin_media_cleanup")?;
        if let Some(user) = restriction(request).await? {
            query = query.r#where("user_id", "=", user);
        }
        let mut ids = Vec::new();
        for row in query
            .select(["media_id"])
            .order_by_column("media_id", "asc")
            .limit(100)
            .get_rows()
            .await?
        {
            ids.push(row.try_get::<i64>("media_id")?);
        }
        Ok(Response::json(StatusCode::OK, ApiResult::success(ids))?
            .with_header("cache-control", "private, no-store"))
    })
}

fn retry(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let ids = openrust_admin::panel::bulk_ids(request).await?;
        let user = restriction(request).await?;
        cleanup(request, ids, user, "cleanup").await
    })
}

async fn cleanup(
    request: &mut Request,
    ids: BTreeSet<i64>,
    user: Option<i64>,
    action: &'static str,
) -> Result<Response, HttpError> {
    let mut tx = Db::begin_transaction().await?;
    let mut query = tx
        .table("admin_media_cleanup")
        .where_in("media_id", ids.iter().copied().map(Into::into).collect());
    if let Some(user) = user {
        query = query.r#where("user_id", "=", user);
    }
    let rows = query
        .order_by_column("media_id", "asc")
        .lock_for_update()
        .get_rows()
        .await?;
    if action == "cleanup" && rows.len() != ids.len() {
        return Err(HttpError::NotFound);
    }
    #[cfg(feature = "activitylog")]
    request
        .parts_mut()
        .extensions
        .insert(openrust_admin::panel::ActionInfo(
            action,
            ids.into_iter().collect(),
        ));
    #[cfg(not(feature = "activitylog"))]
    let _ = request;
    let disk = Storage::disk(Some("local"))?;
    let mut remaining = Vec::new();
    for row in rows {
        let id = row.try_get::<i64>("media_id")?;
        let path = row.try_get::<String>("path")?;
        if matches!(disk.delete(&path).await, Ok(true)) {
            tx.table("admin_media_cleanup")
                .r#where("media_id", "=", id)
                .delete()
                .await?;
        } else {
            remaining.push(id);
        }
    }
    tx.commit().await?;
    if remaining.is_empty() {
        Ok(Response::no_content())
    } else {
        Response::json(
            StatusCode::ACCEPTED,
            ApiResult::success(json!({"pending":remaining})),
        )
    }
}
