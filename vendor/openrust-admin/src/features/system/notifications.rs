use openrust::{
    database::Value,
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    notifications::{
        DatabaseKey, DatabaseRoute, Notifiable, Notification, NotificationResult, NotificationRoute,
    },
    routing::{Router, RoutingError},
};
use serde_json::json;

/// 后台专用的数据库通知接收者，编号使用宿主用户主键。
pub struct AdminRecipient(pub i64);

impl AdminRecipient {
    /// 获取同一站内信收件箱。业务模块应从已认证会话取用户编号，并限定自己的通知类型。
    pub fn route(&self) -> DatabaseRoute {
        DatabaseRoute {
            connection: None,
            model_type: "openrust.admin".into(),
            key: DatabaseKey::Integer(self.0),
        }
    }
}

impl Notifiable for AdminRecipient {
    fn notification_key(&self) -> Option<String> {
        Some(self.0.to_string())
    }
    fn route_notification_for(
        &self,
        channel: &str,
        _: &dyn Notification,
    ) -> NotificationResult<Option<NotificationRoute>> {
        Ok((channel == "database").then(|| NotificationRoute::Database(self.route())))
    }
}

/// 保留已有应用的显式登记；新应用由后台自动装配个人消息中心。
#[macro_export]
macro_rules! register_notifications {
    () => {
        $crate::__inventory::submit! {
            $crate::Registration("notifications", $crate::register_notifications)
        }
    };
}

pub fn register_notifications(router: &mut Router) -> Result<(), RoutingError> {
    router.group_with(crate::api_group(), |router| {
        router
            .get("/notifications", index)
            .name("admin.api.notifications");
        router
            .put("/notifications/read", mark_all)
            .name("admin.api.notifications.read_all");
        router
            .put("/notifications/{notification}/read", mark)
            .name("admin.api.notifications.read");
        router
            .delete("/notifications/{notification}/read", mark)
            .name("admin.api.notifications.unread");
        Ok(())
    })
}

async fn recipient(request: &mut Request) -> Result<DatabaseRoute, HttpError> {
    let id = openrust::auth::user_id(request)
        .await?
        .and_then(|(id, _)| id.as_i64())
        .filter(|id| *id > 0)
        .ok_or_else(|| openrust::abort(403))?;
    Ok(AdminRecipient(id).route())
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let route = recipient(request).await?;
        let page = match request.query(Some("page"))? {
            None => 1,
            Some(s) => s
                .as_str()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| openrust::abort(422))? as u64,
        };
        let unread = match request.query(Some("unread"))? {
            None => false,
            Some(s) => match s.as_str() {
                Some("1") => true,
                Some("0") => false,
                _ => return Err(openrust::abort(422).into()),
            },
        };
        let query = route.query().map_err(|_| openrust::abort(500))?;
        let mut query = if unread {
            query.where_null("read_at")
        } else {
            query
        };
        if let Some(value) = request.query(Some("type"))? {
            let kind = value
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 255 && !s.chars().any(char::is_control))
                .ok_or_else(|| openrust::abort(422))?;
            query = query.r#where("type", "=", kind);
        }
        let from = crate::panel::filter_date(request, "created_from")?;
        let through = crate::panel::filter_date(request, "created_through")?;
        if matches!((from,through),(Some(start),Some(end)) if start>end) {
            return Err(openrust::abort(422).into());
        }
        if let Some(day) = from {
            query = query.r#where("created_at", ">=", format!("{day} 00:00:00"));
        }
        if let Some(day) = through {
            let next = day.tomorrow().map_err(|_| openrust::abort(422))?;
            query = query.r#where("created_at", "<", format!("{next} 00:00:00"));
        }
        let total = query.clone_query().count_column("*").await?;
        let rows = query
            .select(["id", "type", "data", "created_at", "read_at"])
            .latest("created_at")
            .order_by_desc("id")
            .offset((page - 1) * 20)
            .limit(20)
            .get_rows()
            .await?;
        let mut items = Vec::new();
        let mut destinations = None;
        for row in rows {
            let data: serde_json::Value = serde_json::from_str(&row.try_get::<String>("data")?)
                .map_err(|_| openrust::abort(500))?;
            // PostgreSQL 的 timestamp 不是文字列，先由驱动按实际列类型解码。
            let Value::Text(created_at) = row.try_get::<Value>("created_at")? else {
                return Err(openrust::abort(500).into());
            };
            // 每页至多查一次获准访问的入口，消息中携带的网址不能作为跳转地址。
            let mut resource = None;
            if let Some(path) = data["resource"]
                .as_str()
                .filter(|p| crate::panel::valid_path(p))
            {
                if destinations.is_none() {
                    destinations = Some(crate::panel::visible(request).await?);
                }
                if destinations
                    .as_ref()
                    .is_some_and(|visible| visible.contains_key(path))
                {
                    resource = Some(path);
                }
            }
            items.push(json!({
                "type":row.try_get::<String>("type")?,
                "sender":data["sender"].as_str(),
                "resource":resource,
                "id":row.try_get::<String>("id")?,
                "title":data["title"].as_str(),
                "body":data["body"].as_str(),
                "created_at":created_at,
                "unread":matches!(row.get("read_at"),Some(Value::Null)),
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

// 使用接收者的数据库路由，同时限定类型和账号，不受当前页码影响。
fn mark_all(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let route = recipient(request).await?;
        if request
            .json_field(None)
            .await?
            .is_some_and(|data| data.as_object().is_none_or(|obj| !obj.is_empty()))
        {
            return Err(openrust::abort(422).into());
        }
        let now = openrust::time::Timestamp::now()
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string();
        route
            .query()
            .map_err(|_| openrust::abort(500))?
            .where_null("read_at")
            .update(
                openrust::database::query::Values::new()
                    .set("read_at", now.clone())
                    .set("updated_at", now),
            )
            .await?;
        Ok(Response::no_content())
    })
}

fn mark(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let route = recipient(request).await?;
        let id = request
            .route("notification")
            .filter(|id| openrust::support::Str::is_uuid(id, None))
            .ok_or(HttpError::NotFound)?;
        let mut entry = route
            .find(id)
            .await
            .map_err(|_| openrust::abort(500))?
            .ok_or(HttpError::NotFound)?;
        if request.method() == "PUT" {
            entry.mark_as_read().await
        } else {
            entry.mark_as_unread().await
        }
        .map_err(|_| openrust::abort(500))?;
        Ok(Response::no_content())
    })
}
