//! 内置验证码认证。只向数据库中的地址投递，不向客户端返回账号是否存在。
use crate::security::{LoginMailer, Security};
use aws_lc_rs::{hmac, rand};
use openrust::{
    auth::{Auth, AuthError, AuthIdentifier},
    cache::{Cache, RateLimiter, Ttl, Value as Cached},
    contracts::{auth::StatefulGuard as _, container::Container as _, session::Session as _},
    encryption::Encrypter,
    http::{HttpError, HttpFuture, Request, Response},
    notifications::{
        AnonymousNotifiable, ChannelManager, Notifiable, Notification, NotificationResult,
        NotificationRoute,
        channels::ChannelResponse,
        sms::{SmsMessage, SmsSubmissionStatus, SmsTemplate},
    },
    support::facades::{App, Config, Db, Gate},
};
use serde_json::{Value, json};

fn unavailable<E>(_: E) -> HttpError {
    openrust::abort(503).into()
}
fn denied() -> HttpError {
    openrust::auth::unauthenticated().into()
}

pub(crate) async fn ready(method: &str) -> Result<bool, HttpError> {
    match method {
        "email_code" if App::get_container()?.bound::<dyn LoginMailer>() => {
            App::make::<dyn LoginMailer>().await?.ready().await
        }
        "sms_code" if crate::session::login_fields()?.contains(&"phone") => {
            #[cfg(all(feature = "sms", feature = "settings"))]
            if let Some(channel) = crate::sms::current().await? {
                return Ok(channel.ready());
            }
            let sms = Config::get("sms")?.unwrap_or_default();
            let profile = sms["default"].as_str().unwrap_or_default();
            let driver = sms["drivers"][profile]["driver"]
                .as_str()
                .unwrap_or_default();
            Ok(!matches!(driver, "" | "log")
                && App::make::<ChannelManager>()
                    .await?
                    .channel(Some("sms"))
                    .is_ok())
        }
        _ => Ok(false),
    }
}

pub(crate) async fn enabled(policy: &Security, method: &str) -> Result<bool, HttpError> {
    if (method == "email_code" && policy.email_code) || (method == "sms_code" && policy.sms_code) {
        ready(method).await
    } else {
        Ok(false)
    }
}

struct LoginSms<'a>(&'a str, String);
impl Notification for LoginSms<'_> {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["sms".into()])
    }
    fn to_sms(&self, _: &dyn Notifiable, to: String) -> NotificationResult<Option<SmsMessage>> {
        if self.1.is_empty() {
            return SmsMessage::new(to, format!("OpenRust Admin: {}", self.0)).map(Some);
        }
        SmsMessage::template(
            to,
            SmsTemplate::named(&self.1, [("code".into(), self.0.to_owned())].into()),
        )
        .map(Some)
    }
}

async fn deliver(method: &str, address: &str, code: &str) -> Result<(), HttpError> {
    if method == "email_code" {
        return App::make::<dyn LoginMailer>()
            .await?
            .send(address, code)
            .await;
    }
    #[cfg(all(feature = "sms", feature = "settings"))]
    if let Some(channel) = crate::sms::current().await? {
        return channel.send(address, code).await;
    }
    let target = AnonymousNotifiable::default()
        .route("sms", NotificationRoute::Sms(address.to_owned()))
        .map_err(unavailable)?;
    let channel = App::make::<ChannelManager>()
        .await?
        .channel(Some("sms"))
        .map_err(unavailable)?;
    let sms = LoginSms(code, Config::string_or("admin.sms_template", ""));
    if let Some(ChannelResponse::Sms(receipt)) =
        channel.send(&target, &sms).await.map_err(unavailable)?
        && matches!(
            receipt.status,
            SmsSubmissionStatus::Accepted | SmsSubmissionStatus::Delivered
        )
    {
        return Ok(());
    }
    Err(openrust::abort(502).into())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    method: String,
    login: String,
    code: Option<String>,
}

pub(crate) fn valid_destination(method: &str, address: &str) -> bool {
    !address.is_empty()
        && address.len() <= 254
        && !address.chars().any(char::is_whitespace)
        && !address.chars().any(char::is_control)
        && match method {
            "sms_code" => {
                address.starts_with('+')
                    && openrust::notifications::sms::international_number(address).is_ok()
            }
            "email_code" => openrust::validation::valid_email(address),
            _ => false,
        }
}

#[cfg(feature = "settings")]
pub(crate) async fn has_destination(
    request: &mut Request,
    policy: &Security,
) -> Result<bool, HttpError> {
    let Some(id) = openrust::auth::user_id(request)
        .await?
        .and_then(|(value, _)| value.as_i64())
    else {
        return Ok(false);
    };
    for (active, method, field) in [
        (policy.email_code, "email_code", "email"),
        (policy.sms_code, "sms_code", "phone"),
    ] {
        if !active {
            continue;
        }
        let Some(row) = Db::table("users")?
            .select([field])
            .r#where("id", "=", id)
            .first_row()
            .await?
        else {
            return Ok(false);
        };
        let Some(login) = row.try_get::<Option<String>>(field)? else {
            continue;
        };
        if valid_destination(method, &login) && account(request, method, &login).await? == Some(id)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

struct Target {
    method: String,
    address: String,
    key: hmac::Key,
    bucket: String,
    session: String,
}
impl Target {
    async fn new(
        request: &mut Request,
        policy: &Security,
        input: Input,
    ) -> Result<Self, HttpError> {
        let method = input.method;
        if !enabled(policy, &method).await? {
            return Err(HttpError::NotFound);
        }
        let address = input.login.trim().to_owned();
        if !valid_destination(&method, &address) {
            return Err(openrust::abort(422).into());
        }
        let encrypter = App::make::<Encrypter>().await?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, encrypter.get_key());
        let tag = hmac::sign(
            &key,
            format!("admin:login:v1:{method}:{}", address.to_lowercase()).as_bytes(),
        );
        let mut bucket = String::from("admin:code:");
        for byte in tag.as_ref() {
            use std::fmt::Write;
            write!(&mut bucket, "{byte:02x}").map_err(unavailable)?;
        }
        let session = request
            .session()
            .map_err(AuthError::from)?
            .get_id()
            .to_owned();
        Ok(Self {
            method,
            address,
            key,
            bucket,
            session,
        })
    }
}
pub(crate) async fn account(
    request: &mut Request,
    method: &str,
    address: &str,
) -> Result<Option<i64>, HttpError> {
    let field = if method == "email_code" {
        "email"
    } else {
        "phone"
    };
    let rows = Db::table("users")?
        .select(["id", field])
        .r#where(field, "=", address)
        .limit(2)
        .get_rows()
        .await?;
    let [row] = rows.as_slice() else {
        return Ok(None);
    };
    if row.try_get::<String>(field)? != address {
        return Ok(None);
    }
    let id = row.try_get::<i64>("id")?;
    let provider = Auth::session_guard(request, None)?.get_provider();
    let Some(user) = provider
        .retrieve_by_id(&AuthIdentifier::Integer(id))
        .await?
    else {
        return Ok(None);
    };
    let matches = match user.get_auth_identifier() {
        AuthIdentifier::Integer(v) => v == id,
        AuthIdentifier::UnsignedInteger(v) => v == id as u64,
        _ => false,
    };
    if !matches
        || crate::session::suspended_id(id).await?
        || !Gate::for_user(Some(user.into()))?
            .allows("admin.access", &[])
            .await?
    {
        return Ok(None);
    }
    Ok(Some(id))
}
impl Target {
    fn payload(&self, id: i64, nonce: &str, code: &str) -> Vec<u8> {
        format!(
            "admin:verify:v1:{}:{}:{id}:{nonce}:{code}",
            self.bucket, self.session
        )
        .into_bytes()
    }
}

async fn reserve(key: &str, max: u64, seconds: u64) -> Result<(), HttpError> {
    if App::make::<RateLimiter>()
        .await?
        .reserve(key, max, seconds)
        .await
        .map_err(unavailable)?
        .is_some()
    {
        return Err(openrust::abort(429).into());
    }
    Ok(())
}

pub(crate) fn digits() -> Result<String, HttpError> {
    let mut code = String::new();
    while code.len() < 6 {
        let mut bytes = [0_u8; 12];
        rand::fill(&mut bytes).map_err(unavailable)?;
        for byte in bytes {
            if byte < 250 {
                code.push(char::from(b'0' + byte % 10));
                if code.len() == 6 {
                    break;
                }
            }
        }
    }
    Ok(code)
}

pub(crate) fn issue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if crate::session::host_login()? {
            return Err(HttpError::NotFound);
        }
        if Auth::user(request).await?.is_some() {
            return Err(openrust::abort(409).into());
        }
        let policy = crate::security::current().await?;
        let mut body = request.json_field(None).await?.unwrap_or_default();
        if policy.login_captcha {
            super::captcha::verify(request, &body).await?;
            if let Some(fields) = body.as_object_mut() {
                fields.remove("captcha");
                fields.remove("captcha_id");
            }
        }
        let input: Input = serde_json::from_value(body).map_err(|_| openrust::abort(422))?;
        if input.code.is_some() {
            return Err(openrust::abort(422).into());
        }
        let target = Target::new(request, &policy, input).await?;
        let bucket = &target.bucket;
        reserve(&format!("{bucket}:interval"), 1, policy.code_interval).await?;
        reserve(&format!("{bucket}:daily"), policy.code_daily, 86400).await?;
        if let Some(id) = account(request, &target.method, &target.address).await? {
            let code = digits()?;
            let nonce = openrust::str::uuid7().to_string();
            let tag = hmac::sign(&target.key, &target.payload(id, &nonce, &code));
            deliver(&target.method, &target.address, &code).await?;
            let value = Cached::Json(json!({"nonce":nonce,"tag":tag.as_ref()}));
            if !Cache::put(bucket, &value, Ttl::Seconds(policy.code_ttl as i64))
                .await
                .map_err(unavailable)?
            {
                return Err(openrust::abort(503).into());
            }
        }
        Ok(Response::no_content())
    })
}

pub(crate) async fn verify(
    request: &mut Request,
    policy: &Security,
    body: Value,
) -> Result<(), HttpError> {
    let mut input: Input = serde_json::from_value(body).map_err(|_| openrust::abort(422))?;
    let code = input
        .code
        .take()
        .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| openrust::abort(422))?;
    let target = Target::new(request, policy, input).await?;
    let Some(Cached::Json(value)) = Cache::get(&target.bucket).await.map_err(unavailable)? else {
        return Err(denied());
    };
    let nonce = value["nonce"].as_str().ok_or_else(denied)?;
    let tag: Vec<u8> = serde_json::from_value(value["tag"].clone()).map_err(unavailable)?;
    reserve(
        &format!("admin:code:attempts:{nonce}"),
        policy.code_attempts,
        610,
    )
    .await?;
    let id = account(request, &target.method, &target.address)
        .await?
        .ok_or_else(denied)?;
    hmac::verify(&target.key, &target.payload(id, nonce, &code), &tag).map_err(|_| denied())?;
    // 并发校验仅一次可取得消费标记；不依赖非原子的读取后删除。
    if !Cache::add(
        &format!("admin:code:used:{nonce}"),
        &Cached::Json(json!(true)),
        Ttl::Seconds(610),
    )
    .await
    .map_err(unavailable)?
    {
        return Err(denied());
    }
    if Auth::session_guard(request, None)?
        .login_using_id(&AuthIdentifier::Integer(id), false)
        .await?
        .is_none()
    {
        return Err(denied());
    }
    if !crate::session::allowed(request).await? {
        crate::session::clear(request).await?;
        return Err(openrust::abort(403).into());
    }
    #[cfg(feature = "activitylog")]
    request
        .parts_mut()
        .extensions
        .insert(crate::audit::ActionInfo(
            if target.method == "email_code" {
                "email_code"
            } else {
                "sms_code"
            },
            vec![],
        ));
    Ok(())
}
