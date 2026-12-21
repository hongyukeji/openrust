#[cfg(all(feature = "passport", feature = "sanctum"))]
fn init_auth_fixture<T, E: std::error::Error + Send + Sync + 'static>(
    operation: &str,
    result: Result<T, E>,
) -> Result<T, openrust::http::HttpError> {
    result.map_err(|source| {
        eprintln!("初始化令牌夹具在{operation}时失败，{source}");
        openrust::http::HttpError::Internal {
            source: Box::new(source),
        }
    })
}

#[cfg(all(feature = "passport", feature = "sanctum"))]
fn init_auth_tokens(
    _: &mut openrust::http::Request,
) -> openrust::http::HttpFuture<'_, Result<openrust::http::Response, openrust::http::HttpError>> {
    Box::pin(async move {
        use openrust::contracts::container::Container as _;
        let container = openrust::container::Container::get_instance();
        let mut query = init_auth_fixture(
            "创建用户查询",
            <crate::app::models::User as openrust::model::Model>::query(),
        )?;
        query.r#where("email", "=", "alice@example.test");
        let user = init_auth_fixture("读取已注册的用户", query.first().await)?
            .expect("初始化测试应已注册用户");
        let passport = init_auth_fixture(
            "签发 Passport 令牌",
            openrust_passport::HasApiTokens::create_token(&user, "Init acceptance", &[]).await,
        )?;
        let sanctum = init_auth_fixture(
            "解析 Sanctum",
            container.make::<openrust::sanctum::Sanctum>(),
        )?;
        let database = init_auth_fixture(
            "解析数据库管理器",
            container.make::<openrust::database::DatabaseManager>(),
        )?;
        let sanctum = init_auth_fixture(
            "签发 Sanctum 令牌",
            openrust::sanctum::HasApiTokens::create_token(
                &user,
                &sanctum,
                &database,
                "Init acceptance",
                &["*"],
                None,
            )
            .await,
        )?;
        openrust::http::Response::json(
            openrust::http::StatusCode::OK,
            serde_json::json!({"passport":passport.access_token,"sanctum":sanctum.plain_text_token.as_str()}),
        )
    })
}
#[cfg(feature = "passport")]
fn init_passport_user(
    _: &mut openrust::http::Request,
) -> openrust::http::HttpFuture<'_, Result<openrust::http::Response, openrust::http::HttpError>> {
    Box::pin(async move { openrust::http::Response::json(openrust::http::StatusCode::OK, true) })
}
