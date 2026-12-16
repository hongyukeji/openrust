//! 安装后的用户动作共用凭据更新策略。事务内更新必须走套件的凭据撤销流程。
use openrust::{
    contracts::auth::Authenticatable,
    database::{Transaction, eloquent::Model},
    hashing::{Hash, HashOptions},
    http::HttpError,
};

pub async fn prepare_created_user<M: Model + Authenticatable + Clone>(
    user: M,
) -> Result<M, HttpError> {
    #[cfg(feature = "sanctum")]
    if openrust::support::facades::Config::has("user.profile")? {
        let mut user = user;
        super::credentials::refresh_created(&mut user).await?;
        return Ok(user);
    }
    Ok(user)
}

pub async fn save_password<M: Model + Authenticatable + Clone>(
    user: &mut M,
    password: &str,
) -> Result<(), HttpError> {
    #[cfg(feature = "sanctum")]
    if openrust::support::facades::Config::has("user.profile")? {
        super::credentials::change_password(user, password).await?;
        return Ok(());
    }
    let password = Hash::make(password, &HashOptions::new()).await?;
    user.force_fill([("password".into(), password.into())].into())?
        .save()
        .await?;
    Ok(())
}

pub async fn save_password_in_transaction<M: Model + Authenticatable + Clone>(
    user: &mut M,
    transaction: &mut Transaction,
    password: &str,
) -> Result<(), HttpError> {
    #[cfg(feature = "sanctum")]
    {
        super::credentials::change_password_in_transaction(user, transaction, password).await?;
        Ok(())
    }
    #[cfg(not(feature = "sanctum"))]
    {
        let _ = (user, transaction, password);
        Err(HttpError::from(std::io::Error::other(
            "套件密码事务需要Sanctum功能",
        )))
    }
}
