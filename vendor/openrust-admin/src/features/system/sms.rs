//! 后台只选择宿主具名短信通道，凭据和请求地址由短信扩展管理。
use crate::{Field, FieldType, SettingsPage, login_code, settings::fresh};
use openrust::{
    contracts::container::Container as _,
    http::{HttpError, HttpFuture, Request, Response},
    routing::Router,
    support::facades::{App, Config, Db, Schema},
};
use openrust_settings::{Settings, SettingsGroup, SettingsResult};
use openrust_sms::{Sms, SmsMessage, SmsSender, SmsSubmissionStatus, SmsTemplate};
use serde_json::{Value, json};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Channel {
    enabled: bool,
    profile: String,
    sender: String,
    template: String,
}

impl SettingsGroup for Channel {
    fn group() -> &'static str {
        "ui_sms"
    }

    fn defaults(config: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
        // 已使用宿主默认通道的站点升级后仍可用原来的验证码入口。
        let sms = config.get("sms").unwrap_or_default();
        let name = sms["default"].as_str().unwrap_or_default();
        let enabled = matches!(sms["drivers"][name]["driver"].as_str(), Some(driver) if !driver.is_empty() && driver!="log");
        Ok(Self {
            enabled,
            profile: if enabled { name.into() } else { String::new() },
            sender: String::new(),
            template: config
                .get("admin.sms_template")
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
        })
    }
}

pub(crate) async fn current() -> Result<Option<Channel>, HttpError> {
    if App::get_container()?.bound::<Settings<Channel>>() {
        return Ok(Some(fresh::<Channel>().await?.get().await));
    }
    Ok(None)
}

impl SettingsPage for Channel {
    const LABEL: &'static str = "短信设置";
    const PARAMETER_SCOPE: Option<&'static str> =
        Some("后台登录验证码与本人试发，不改变宿主默认短信配置");
    const RESETTABLE: bool = true;
    const FIELDS: &'static [Field] = &[
        Field::new("enabled", "启用后台短信")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
        Field::new("profile", "服务商配置").writable("string|max:128"),
        Field::new("sender", "发送方（可选）").writable("string|max:64"),
        Field::new("template", "模板 ID（可选）").writable("string|max:128"),
    ];

    fn context() -> Result<Option<Value>, HttpError> {
        let profiles = Config::get("sms.drivers")?.unwrap_or_default();
        let names: Vec<_> = profiles
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, profile)| {
                let driver = profile["driver"].as_str()?;
                (!matches!(driver, "" | "log")).then_some((name, driver))
            })
            .collect();
        Ok(Some(json!({"profiles":names})))
    }

    fn validate_changes(&self) -> HttpFuture<'_, Result<(), HttpError>> {
        Box::pin(async move {
            if crate::security::current().await?.sms_code {
                return Err(
                    openrust::abort_with(409, "请先保留其他登录方式并关闭短信验证码登录").into(),
                );
            }
            if self.enabled {
                self.resolve()?;
            } else if !self.profile.is_empty() {
                let profiles = Config::get("sms.drivers")?.unwrap_or_default();
                if matches!(
                    profiles[&self.profile]["driver"].as_str(),
                    None | Some("" | "log")
                ) {
                    return Err(openrust::abort(422).into());
                }
            }
            Ok(())
        })
    }
}

impl Channel {
    // 部分驱动在知道收件市场后才创建客户端。保存时至少要有一个可用市场，
    // 具体号码、区域、签名和凭据仍由扩展在实际发送时校验。
    fn configured(&self, profile: &Value, driver: &str) -> bool {
        let has = |market: &str, key: &str| {
            profile["markets"][market]
                .get(key)
                .unwrap_or(&profile[key])
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
        };
        if driver == "telnyx" {
            return has("", "key")
                && (!self.sender.is_empty() || has("", "from") || has("", "messaging_profile_id"));
        }
        ["mainland", "international"].into_iter().any(|market| {
            if profile["market"]
                .as_str()
                .is_some_and(|m| m != "auto" && m != market)
            {
                return false;
            }
            let set = |k| has(market, k);
            let mainland = market == "mainland";
            match driver {
                "aliyun" => {
                    set("access_key_id")
                        && set("access_key_secret")
                        && if mainland {
                            set("sign_name") && !self.template.is_empty()
                        } else {
                            self.template.is_empty()
                        }
                }
                "tencent" => {
                    set("secret_id")
                        && set("secret_key")
                        && set("sdk_app_id")
                        && (!mainland || set("sign_name"))
                }
                "smsbao" => set("username") && set("api_key"),
                "yunpian" => set("api_key") && (mainland || self.template.is_empty()),
                "twilio" => {
                    set("account_sid")
                        && set("api_key_sid")
                        && set("api_key_secret")
                        && (set("from") || set("messaging_service_sid"))
                }
                _ => true,
            }
        })
    }

    fn resolve(&self) -> Result<(SmsSender, String), HttpError> {
        let profiles = Config::get("sms.drivers")?.unwrap_or_default();
        let profile = &profiles[&self.profile];
        let driver = profile["driver"].as_str().unwrap_or_default();
        let invalid = || openrust::abort_with(422, "请选择真实短信通道，并核对发送方和模板 ID");
        if self.profile.is_empty()
            || matches!(driver, "" | "log")
            || [&self.sender, &self.template]
                .iter()
                .any(|s| s.chars().any(char::is_control) || s.trim() != s.as_str())
            || (!self.sender.is_empty()
                && matches!(driver, "aliyun" | "tencent" | "smsbao" | "yunpian"))
            || (!self.template.is_empty() && matches!(driver, "telnyx" | "vonage" | "smsbao"))
            || (self.template.is_empty()
                && (driver == "tencent" || (driver == "aliyun" && profile["market"] == "mainland")))
        {
            return Err(invalid().into());
        }
        let unavailable = || openrust::abort_with(503, "宿主短信配置不可用，请检查服务商配置");
        let sender = Sms::driver(&self.profile).map_err(|_| unavailable())?;
        if !self.configured(profile, driver) {
            return Err(unavailable().into());
        }
        Ok((sender, driver.to_owned()))
    }

    pub(crate) fn ready(&self) -> bool {
        self.enabled && self.resolve().is_ok()
    }

    pub(crate) async fn send(&self, to: &str, code: &str) -> Result<(), HttpError> {
        if !self.enabled {
            return Err(openrust::abort_with(409, "请先启用后台短信并保存").into());
        }
        let (sender, driver) = self.resolve()?;
        let message = if self.template.is_empty() {
            SmsMessage::new(to, format!("OpenRust Admin: {code}"))
        } else if driver == "tencent" {
            SmsMessage::template(
                to,
                SmsTemplate::positional(&self.template, vec![code.into()]),
            )
        } else {
            SmsMessage::template(
                to,
                SmsTemplate::named(&self.template, [("code".into(), code.into())].into()),
            )
        }
        .and_then(|message| {
            message.with_from((!self.sender.is_empty()).then(|| self.sender.clone()))
        })
        .map_err(|_| openrust::abort(422))?;
        Self::submit(sender, message).await
    }

    // 通知文本不能套用登录验证码模板。仅允许明确配置为文本模式的通道。
    pub(crate) async fn send_text(&self, to: &str, body: &str) -> Result<(), HttpError> {
        if !self.enabled || !self.template.is_empty() {
            return Err(openrust::abort_with(409, "请启用支持纯文本的后台短信通道").into());
        }
        let (sender, _) = self.resolve()?;
        let message = SmsMessage::new(to, body.to_owned())
            .and_then(|message| {
                message.with_from((!self.sender.is_empty()).then(|| self.sender.clone()))
            })
            .map_err(|_| openrust::abort(422))?;
        Self::submit(sender, message).await
    }

    async fn submit(sender: SmsSender, message: SmsMessage) -> Result<(), HttpError> {
        if let Ok(receipt) = sender.submit(message).await
            && matches!(
                receipt.status,
                SmsSubmissionStatus::Accepted | SmsSubmissionStatus::Delivered
            )
        {
            return Ok(());
        }
        Err(openrust::abort_with(502, "未确认短信受理，请核对服务商配置及号码").into())
    }
}

pub(crate) fn routes(router: &mut Router) {
    router
        .post("/settings/ui_sms/send-test", send_test)
        .name("admin.api.settings.ui_sms.send_test")
        .can("admin.settings.ui_sms.view", &[])
        .can("admin.settings.ui_sms.update", &[])
        .middleware_name("throttle:3,1,admin-sms-test");
}

fn send_test(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !input
            .as_object()
            .is_some_and(|m| m.len() == 1 && m.contains_key("revision"))
        {
            return Err(openrust::abort(422).into());
        }
        let settings = fresh::<Channel>().await?;
        if input["revision"] != json!(settings.revision().await) {
            return Err(openrust::abort_with(409, "短信设置已变更，请重新加载").into());
        }
        let phone = own_phone(request).await?;
        // 使用与登录相同的模板参数，但不创建登录挑战。
        settings
            .get()
            .await
            .send(&phone, &login_code::digits()?)
            .await?;
        Ok(Response::no_content())
    })
}

pub(crate) async fn own_phone(request: &mut Request) -> Result<String, HttpError> {
    let id = openrust::auth::user_id(request)
        .await?
        .and_then(|(v, _)| v.as_i64())
        .ok_or(HttpError::NotFound)?;
    let missing = || openrust::abort_with(422, "请先为当前账号绑定唯一的国际格式手机号");
    if !Schema::has_column("users", "phone").await? {
        return Err(missing().into());
    }
    let phone = Db::table("users")?
        .select(["phone"])
        .r#where("id", "=", id)
        .first_row()
        .await?
        .ok_or_else(missing)?
        .try_get::<Option<String>>("phone")?
        .ok_or_else(missing)?;
    if !login_code::valid_destination("sms_code", &phone)
        || login_code::account(request, "sms_code", &phone).await? != Some(id)
    {
        return Err(missing().into());
    }
    Ok(phone)
}
