//! 默认应用欢迎页。未启用 Inertia 时只依赖 Blade。
mod token_credentials;
pub use token_credentials::Definition as TokenCredentials;

pub const SANCTUM_ENABLED: bool = cfg!(feature = "sanctum");

#[cfg(feature = "inertia")]
use crate::{
    Application,
    contracts::support::Responsable,
    inertia,
    support::facades::{Config, Lang},
};
use crate::{
    http::{HeaderMap, HttpError, Request, Response, StatusCode},
    support::facades::App,
    view::view,
};

/// 骨架可用的页面协议由框架的编译选项决定。
pub const INERTIA_ENABLED: bool = cfg!(feature = "inertia");

pub async fn welcome(request: &mut Request) -> Result<Response, HttpError> {
    let locale = App::current_locale()?;
    let mut headers = HeaderMap::new();
    headers.insert("content-language", locale.parse()?);
    #[cfg(feature = "inertia")]
    if Config::get("inertia.home")?.and_then(|value| value.as_bool()) == Some(true) {
        let name = Config::string_or("app.name", "OpenRust");
        let heading = Lang::get("welcome.heading", &Default::default(), None)?;
        let description = Lang::get(
            "welcome.description",
            &[("name".to_owned(), name)].into(),
            None,
        )?;
        let translate = |key| Lang::get(key, &Default::default(), None);
        let docs_locale = if Lang::has_for_locale("welcome.documentation_locale", Some(&locale))? {
            translate("welcome.documentation_locale")?
        } else {
            "en".to_owned()
        };
        let direction = if Lang::has_for_locale("languages.direction", Some(&locale))?
            && translate("languages.direction")? == "rtl"
        {
            "rtl"
        } else {
            "ltr"
        };
        let repository = Application::REPOSITORY;
        let docs_root = format!("{repository}/blob/master/docs/{docs_locale}");
        let page = inertia::render(
            "Welcome",
            inertia::props! {
                locale => locale.clone(), direction, heading, description,
                read => translate("welcome.read")?,
                documentation => translate("welcome.documentation")?,
                documentationUrl => format!("{docs_root}/README.md"),
                explore => translate("welcome.explore")?,
                source => translate("welcome.source")?,
                sourceUrl => repository,
                deployment => translate("welcome.deployment")?,
                deploymentUrl => format!("{docs_root}/getting-started/deployment.md"),
                frameworkVersion => Application::VERSION,
            },
        )
        .with_view_data("locale", &locale);
        return Ok(page.to_response(request).await?.with_headers(headers));
    }
    let page = view("welcome", ());
    Response::view(StatusCode::OK, page, headers, request).await
}

/// 由 API 安装器挂载当前用户接口，关闭 Sanctum 时不挂载其路由。
pub fn authenticated_user(
    route: &mut crate::routing::Router,
    path: &'static str,
    guard: &'static str,
) {
    if guard != "auth:sanctum" || cfg!(feature = "sanctum") {
        route.get(path, user).middleware_name(guard);
    }
}

fn user(
    request: &mut crate::http::Request,
) -> crate::http::HttpFuture<'_, Result<crate::http::Response, crate::http::HttpError>> {
    use crate::{
        http::{ApiResult, HttpError, Response, StatusCode},
        support::facades::Auth,
    };

    Box::pin(async move {
        let auth = Auth::manager()?;
        let user = auth
            .user(request)
            .await?
            .ok_or(HttpError::Unauthenticated)?;
        let attributes = auth.user_attributes(user.as_ref())?;
        Response::json(StatusCode::OK, ApiResult::success(attributes))
    })
}

/// 是否编译了 gRPC 服务和客户端。
pub const GRPC_ENABLED: bool = cfg!(feature = "grpc");

/// 是否编译图片处理驱动。
pub const IMAGE_ENABLED: bool = cfg!(feature = "image");

/// 是否编译 dynamodb 驱动。
pub const DYNAMODB_ENABLED: bool = cfg!(feature = "dynamodb");

/// 是否编译 ses 驱动。
pub const SES_ENABLED: bool = cfg!(feature = "ses");

/// 是否编译 sesv2 驱动。
pub const SESV2_ENABLED: bool = cfg!(feature = "sesv2");

/// 是否编译 sqs 驱动。
pub const SQS_ENABLED: bool = cfg!(feature = "sqs");

/// 是否编译 s3 驱动。
pub const S3_ENABLED: bool = cfg!(feature = "s3");

/// 是否编译 Redis 驱动。
pub const REDIS_ENABLED: bool = cfg!(feature = "redis");

/// 是否启用 sms 扩展。
pub const SMS_ENABLED: bool = cfg!(feature = "sms");

/// 是否启用 search 扩展。
pub const SEARCH_ENABLED: bool = cfg!(feature = "search");

/// 将扩展所属的模块或启动钩子和包一起编译。关闭时不解析模块、执行配置或创建服务。
#[macro_export]
macro_rules! register_extension {
    ($package:literal, $visibility:vis mod $name:ident;) => {
        #[cfg(feature = $package)]
        $visibility mod $name;
    };
    ($package:literal, |$app:ident| $configure:expr) => {
        |$app| {
            #[cfg(feature = $package)]
            let $app = $configure;
            $app
        }
    };
    ($package:literal, $body:block) => {{
        #[cfg(feature = $package)]
        $body
    }};
}

/// 按应用声明顺序装配 Provider。可选项在对应扩展关闭时不参与构造。
#[macro_export]
macro_rules! providers {
    ($($(@ $package:literal =>)? $provider:expr),* $(,)?) => {
        vec![$($(#[cfg(feature = $package)])? $provider),*]
    };
}

#[doc(hidden)]
pub use inventory as __inventory;

#[doc(hidden)]
pub struct ApplicationDefaults(pub fn(super::ApplicationBuilder) -> super::ApplicationBuilder);
inventory::collect!(ApplicationDefaults);

/// 由应用 crate 提供约定目录中的静态入口，框架无需反向依赖应用。
#[macro_export]
macro_rules! application_defaults {
    ($app:ident) => {
        $crate::foundation::starter::__inventory::submit! {
            $crate::foundation::starter::ApplicationDefaults(|builder| {
                builder
                    .with_source_root(env!("CARGO_MANIFEST_DIR"))
                    .with_config($app::config::load)
                    .with_packages(self::packages::manifest())
                    .with_providers(self::providers::providers())
                    .discover_services(env!("CARGO_CRATE_NAME"))
                    .with_seeders($app::database::seeders::entries())
                    .with_artisan_commands($app::app::console::commands::register)
                    .with_route_files($crate::foundation::configuration::Routing::default()
                        .commands($app::routes::console::register))
            })
        }
    };
}
