use serde_json::Value;

use crate::contracts::auth::Authenticatable;

use super::TestResponse;

impl TestResponse {
    /// 检查请求完成后会话守卫中已有登录身份。
    #[track_caller]
    pub fn assert_authenticated(&self) -> &Self {
        assert!(
            self.logged_in_id().is_some(),
            "会话中没有已登录用户{}",
            self.response_diagnostic()
        );
        self
    }

    /// 检查请求完成后会话守卫中没有登录身份。
    #[track_caller]
    pub fn assert_guest(&self) -> &Self {
        if let Some(id) = self.logged_in_id() {
            panic!("会话中已有用户 {id} 登录{}", self.response_diagnostic());
        }
        self
    }

    /// 按原有的标识符类型检查会话中的登录身份。
    #[track_caller]
    pub fn assert_authenticated_as(&self, user: &(impl Authenticatable + ?Sized)) -> &Self {
        let actual = self.logged_in_id();
        let expected = serde_json::to_value(user.get_auth_identifier()).expect("身份标识可序列化");
        assert_eq!(
            actual,
            Some(&expected),
            "会话登录身份不符{}",
            self.response_diagnostic()
        );
        self
    }

    #[track_caller]
    fn logged_in_id(&self) -> Option<&Value> {
        assert!(
            self.session.is_object(),
            "请求没有会话{}",
            self.response_diagnostic()
        );
        self.session
            .get(self.session_login_key.as_deref()?)
            .filter(|id| !id.is_null())
    }
}
