//! 图形验证仅保护内置密码登录和验证码投递，宿主认证由宿主自己的管线处理。
use aws_lc_rs::hmac;
use openrust::{
    auth::{Auth, AuthError},
    cache::{Cache, Ttl, Value as Cached},
    contracts::{container::Container as _, session::Session as _},
    encryption::Encrypter,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::App,
};
use serde_json::{Value, json};

const TTL: i64 = 120;

/// 宿主可在容器中绑定自定义渲染器。工作在线程池中，不依赖异步请求上下文。
pub trait LoginCaptcha: Send + Sync {
    fn generate(&self) -> Result<CaptchaPrompt, HttpError>;
}

/// 答案限五位 ASCII 数字。图片和语音使用 PNG、WAV 数据 URI，不能含答案元数据。
pub struct CaptchaPrompt {
    pub answer: String,
    pub image: String,
    pub audio: String,
}

#[cfg(feature = "captcha")]
pub struct BuiltinCaptcha;

#[cfg(feature = "captcha")]
impl LoginCaptcha for BuiltinCaptcha {
    fn generate(&self) -> Result<CaptchaPrompt, HttpError> {
        let challenge = captcha_rs::text::TextEngine::builder()
            .size(196, 68)
            .length(5)
            .chars(('0'..='9').collect())
            .generate();
        Ok(CaptchaPrompt {
            answer: challenge.answer().to_owned(),
            image: challenge.to_png_data_uri().map_err(unavailable)?,
            audio: challenge.to_audio_data_uri(),
        })
    }
}

fn unavailable<E>(_: E) -> HttpError {
    openrust::abort(503).into()
}

fn invalid() -> HttpError {
    openrust::abort_with(422, "图形验证码有误或已失效，请换一张后重试").into()
}

fn digits(answer: &str) -> bool {
    answer.len() == 5 && answer.bytes().all(|c| c.is_ascii_digit())
}

#[cfg(feature = "settings")]
pub(crate) fn ready() -> Result<bool, HttpError> {
    Ok(cfg!(feature = "captcha") || App::get_container()?.bound::<dyn LoginCaptcha>())
}

async fn generate() -> Result<CaptchaPrompt, HttpError> {
    let renderer: std::sync::Arc<dyn LoginCaptcha> =
        if App::get_container()?.bound::<dyn LoginCaptcha>() {
            App::make::<dyn LoginCaptcha>().await?
        } else {
            #[cfg(feature = "captcha")]
            {
                std::sync::Arc::new(BuiltinCaptcha)
            }
            #[cfg(not(feature = "captcha"))]
            {
                return Err(unavailable(()));
            }
        };
    let prompt = tokio::task::spawn_blocking(move || renderer.generate())
        .await
        .map_err(unavailable)??;
    if !digits(&prompt.answer)
        || !prompt.image.starts_with("data:image/png;base64,")
        || !prompt.audio.starts_with("data:audio/wav;base64,")
    {
        return Err(unavailable(()));
    }
    Ok(prompt)
}

async fn context(request: &mut Request) -> Result<(String, hmac::Key), HttpError> {
    let encrypter = App::make::<Encrypter>().await?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, encrypter.get_key());
    let session = request.session().map_err(AuthError::from)?.get_id();
    let hash = hmac::sign(&key, format!("admin:captcha:session:{session}").as_bytes());
    let mut bucket = String::from("admin:captcha:");
    for byte in hash.as_ref() {
        use std::fmt::Write;
        write!(&mut bucket, "{byte:02x}").map_err(unavailable)?;
    }
    Ok((bucket, key))
}

pub(crate) fn issue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if crate::session::host_login()? || !crate::security::current().await?.login_captcha {
            return Err(HttpError::NotFound);
        }
        if Auth::user(request).await?.is_some() {
            return Err(openrust::abort(409).into());
        }
        let (bucket, key) = context(request).await?;
        let prompt = generate().await?;
        let id = openrust::str::uuid7().to_string();
        let tag = hmac::sign(&key, format!("{bucket}:{id}:{}", prompt.answer).as_bytes());
        let stored = Cached::Json(json!({"id":id,"tag":tag.as_ref()}));
        if !Cache::put(&bucket, &stored, Ttl::Seconds(TTL))
            .await
            .map_err(unavailable)?
        {
            return Err(unavailable(()));
        }
        let challenge = json!({"id":id,"image":prompt.image,"audio":prompt.audio,"expires_in":TTL});
        Ok(
            Response::json(StatusCode::OK, ApiResult::success(challenge))?
                .with_header("cache-control", "private, no-store"),
        )
    })
}

pub(crate) async fn verify(request: &mut Request, input: &Value) -> Result<(), HttpError> {
    let (bucket, key) = context(request).await?;
    let id = input["captcha_id"].as_str().ok_or_else(invalid)?;
    let Some(Cached::Json(value)) = Cache::get(&bucket).await.map_err(unavailable)? else {
        return Err(invalid());
    };
    // 旧页面的请求不能消费新挑战。同一个挑战只允许一次尝试，包括答错和并发。
    if value["id"].as_str() != Some(id)
        || !Cache::add(
            &format!("admin:captcha:used:{id}"),
            &Cached::Json(json!(true)),
            Ttl::Seconds(TTL + 10),
        )
        .await
        .map_err(unavailable)?
    {
        return Err(invalid());
    }
    let answer = input["captcha"]
        .as_str()
        .filter(|s| digits(s))
        .ok_or_else(invalid)?;
    let tag: Vec<u8> = serde_json::from_value(value["tag"].clone()).map_err(unavailable)?;
    hmac::verify(&key, format!("{bucket}:{id}:{answer}").as_bytes(), &tag).map_err(|_| invalid())
}
