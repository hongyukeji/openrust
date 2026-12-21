//! 宿主显式注册的个人 OAuth 客户端页面。只接受当前会话模型，不接受外部传入的所有者。
use crate::{Block, Field, Page, ToolForm};
use openrust::{
    contracts::auth::Authenticatable,
    database::{Value, eloquent::Model},
    http::{HttpError, HttpFuture, Request, Uri},
    support::facades::{App, Auth, Config},
};
use openrust_passport::{ClientOwner, ClientRecord, ClientRepository, Passport};
use std::marker::PhantomData;

/// 管理当前用户的 OAuth 客户端。U 必须是宿主 Web Guard 的实际模型。
pub struct PassportClients<U>(PhantomData<U>);

impl<U: Authenticatable + Model> Page for PassportClients<U> {
    const PATH: &'static str = "passport-clients";
    const LABEL: &'static str = "OAuth 客户端";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("operation", "操作")
                .options(&[("create", "登记公开客户端"), ("revoke", "撤销客户端及令牌")])
                .writable("required|string|in:create,revoke"),
            Field::new("name", "客户端名称")
                .writable("required_if:operation,create|nullable|string|max:100")
                .only_when_required(),
            Field::new("redirect_uri", "已批准的 HTTPS 回调地址")
                .writable("required_if:operation,create|nullable|string|max:512")
                .only_when_required(),
            Field::new("client_id", "确认要撤销的客户端编号")
                .writable("required_if:operation,revoke|nullable|string|max:128")
                .only_when_required(),
        ],
        handle: submit::<U>,
    });

    fn blocks(request: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async move {
            let owner = owner::<U>(request).await?;
            let passport = App::make::<Passport>().await?;
            let repo = App::make::<ClientRepository>().await?;
            let clients = repo.for_user(&owner).await?;
            let scopes = passport.scope_ids();
            let now = jiff::Timestamp::now().as_second();
            let mut blocks = vec![Block::Details {
                title: "授权码模式下新签发令牌的有效期".into(),
                items: [
                    ("访问令牌", passport.tokens_expire_in(None)),
                    ("刷新令牌", passport.refresh_tokens_expire_in(None)),
                ]
                .into_iter()
                .map(|(name, ttl)| {
                    let expiry = ttl
                        .expires_at(now)
                        .map_err(|_| openrust::abort_with(500, "令牌期限配置无效"))?;
                    Ok((name.into(), format!("{} 秒", expiry.saturating_sub(now))))
                })
                .collect::<Result<_, HttpError>>()?,
            }];
            for (_, client) in clients.iter() {
                let (id, name) = identity(client).await?;
                let mut permitted = Vec::new();
                for scope in &scopes {
                    if client.has_scope(scope).await? {
                        permitted.push(scope.as_str());
                    }
                }
                blocks.push(Block::Details {
                    title: name,
                    items: vec![
                        ("客户端编号".into(), id),
                        (
                            "类型".into(),
                            if client.confidential().await {
                                "机密"
                            } else {
                                "公开"
                            }
                            .into(),
                        ),
                        ("可申请的范围".into(), permitted.join(", ")),
                    ],
                });
            }
            Ok(blocks)
        })
    }
}

async fn owner<U: Authenticatable + Model>(
    request: &mut Request,
) -> Result<ClientOwner, HttpError> {
    let user = Auth::user(request)
        .await?
        .ok_or(HttpError::Unauthenticated)?;
    let model = user
        .wrapped_auth_user()
        .unwrap_or(user.as_ref())
        .downcast_ref::<U>()
        .ok_or_else(|| openrust::abort(403))?;
    if matches!(model.get_key(), None | Some(Value::Null)) {
        return Err(openrust::abort(403).into());
    }
    Ok(ClientOwner::for_user(model)?)
}

async fn identity(client: &ClientRecord) -> Result<(String, String), HttpError> {
    let id = match client.get_key().await {
        Some(Value::Text(id)) => id,
        Some(Value::Integer(id)) => id.to_string(),
        Some(Value::Unsigned(id)) => id.to_string(),
        _ => return Err(openrust::abort_with(500, "客户端编号无效").into()),
    };
    let Some(Value::Text(name)) = client.get_attribute_value("name").await? else {
        return Err(openrust::abort_with(500, "客户端名称无效").into());
    };
    Ok((id, name))
}

fn submit<U: Authenticatable + Model>(
    request: &mut Request,
    values: serde_json::Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let owner = owner::<U>(request).await?;
        let repo = App::make::<ClientRepository>().await?;
        let field = |key: &str| {
            values[key]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| openrust::abort(422))
        };
        let message = match field("operation")? {
            "create" => {
                let uri = field("redirect_uri")?;
                let approved = Config::get("admin.passport_redirects")?;
                if !approved
                    .as_ref()
                    .and_then(|value| value.as_array())
                    .is_some_and(|list| list.iter().any(|v| v == uri))
                    || uri.contains(['#', '\\', '@'])
                    || !uri
                        .parse::<Uri>()
                        .is_ok_and(|u| u.scheme_str() == Some("https") && u.host().is_some())
                {
                    return Err(openrust::abort_with(422, "请选择宿主批准的 HTTPS 回调地址").into());
                }
                let client = repo
                    .create_authorization_code_grant_client(
                        field("name")?,
                        &[uri.into()],
                        false,
                        Some(&owner),
                        false,
                    )
                    .await?;
                let (id, name) = identity(&client).await?;
                format!("已登记 {name}，客户端编号 {id}。请使用 PKCE。")
            }
            "revoke" => {
                let id = field("client_id")?;
                let client = repo
                    .find_for_user(id, &owner)
                    .await?
                    .ok_or(HttpError::NotFound)?;
                // 数据库可能按不区分大小写或数字转换匹配。必须原样确认所有者名下的编号。
                let (actual, name) = identity(&client).await?;
                if actual != id {
                    return Err(HttpError::NotFound);
                }
                repo.delete(&client).await?;
                if repo.find_for_user(id, &owner).await?.is_some() {
                    return Err(
                        openrust::abort_with(409, "客户端撤销未生效，请检查模型事件").into(),
                    );
                }
                format!("已撤销 {name} 及其令牌")
            }
            _ => return Err(openrust::abort(422).into()),
        };
        Ok(vec![Block::Text {
            title: "OAuth 客户端".into(),
            body: message,
        }])
    })
}
