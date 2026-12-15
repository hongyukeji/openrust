use openrust::{
    database::DatabaseResult,
    model::{Faker, IntoCreate, create, factory},
    time::Timestamp,
};

use crate::app::models::User;

#[factory(User)]
pub(crate) struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> DatabaseResult<impl IntoCreate<User>> {
        let email = fake.unique_with_reset(false).safe_email()?;
        let remember_token = fake.regexify("[A-Za-z0-9]{10}")?;
        Ok(create!(User {
            name: fake.name(),
            email,
            email_verified_at: Timestamp::now(),
            password: "password",
            remember_token,
        }))
    }

    #[allow(dead_code, reason = "供应用 Seeder 和测试选择未验证状态")]
    pub(crate) fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
