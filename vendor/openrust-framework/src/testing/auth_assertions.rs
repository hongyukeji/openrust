use serde::Serialize;
use serde_json::Value;

use crate::{auth::Authenticatable, contracts::auth::Authenticatable as LegacyUser};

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

    /// 按原生认证用户的 `auth_id` 检查会话中的登录身份。
    #[track_caller]
    pub fn assert_authenticated_as<U: Authenticatable>(&self, user: &U) -> &Self {
        self.assert_session_user_id(user.auth_id())
    }

    /// 用旧认证接口的用户对象检查会话中的登录身份。
    #[track_caller]
    pub fn assert_authenticated_as_legacy(&self, user: &(impl LegacyUser + ?Sized)) -> &Self {
        self.assert_session_user_id(user.get_auth_identifier())
    }

    #[track_caller]
    fn assert_session_user_id(&self, expected: impl Serialize) -> &Self {
        let actual = self.logged_in_id();
        let expected = serde_json::to_value(expected).expect("身份标识可序列化");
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
        let key = self
            .session_login_key
            .as_deref()
            .unwrap_or(crate::auth::USER_ID_KEY);
        self.session(key)
            .filter(|id| !id.is_null())
    }
}

#[cfg(test)]
mod tests {
    use super::TestResponse;
    use serde_json::json;

    #[test]
    fn only_an_unresolved_guard_uses_the_web_session_key() {
        let response = || {
            let (parts, _) = ::http::Response::new(()).into_parts();
            TestResponse::from_parts(parts, Default::default(), std::time::SystemTime::now())
        };
        let session = json!({"_auth":{"web":{"id":"001"}}});
        response()
            .with_session(session.clone(), None)
            .assert_authenticated();
        response()
            .with_session(session, Some("login_staff".into()))
            .assert_guest();
    }
}
