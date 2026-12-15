// 使用宿主应用的真实模型，按安装后的配置为两个测试入口装配认证能力。
#[path = "../../../../app/models/user.rs"]
mod user;
pub(crate) use user::User;

impl openrust_fortify::TwoFactorAuthenticatable for User {}
impl openrust_fortify::passkeys::PasskeyAuthenticatable for User {}
