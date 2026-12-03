use std::any::{Any, TypeId};

use super::{__private::DerivedMustVerifyEmail, Authenticatable};

/// 需要验证邮箱的用户。使用派生将类型登记到认证管线。
pub trait MustVerifyEmail: Authenticatable + DerivedMustVerifyEmail {
    fn email_for_verification(&self) -> &str;
    fn has_verified_email(&self) -> bool;
}

#[doc(hidden)]
pub struct __VerifiedUser {
    pub user: fn() -> TypeId,
    pub verified: fn(&dyn Any) -> bool,
    pub verify: fn(&mut dyn Any),
}

inventory::collect!(__VerifiedUser);

fn registration(user_type: TypeId) -> Option<&'static __VerifiedUser> {
    inventory::iter::<__VerifiedUser>
        .into_iter()
        .find(|entry| (entry.user)() == user_type)
}

pub(super) fn verified(user: &dyn crate::contracts::auth::Authenticatable) -> bool {
    if let Some(legacy) = user.as_email_verification() {
        return legacy.has_verified_email();
    }
    let user = user as &dyn Any;
    registration(user.type_id()).is_none_or(|entry| (entry.verified)(user))
}

/// 取得写回该类型内存验证状态的操作。数据持久化由用户提供器负责。
pub fn verify_of<U: 'static>() -> Option<fn(&mut dyn Any)> {
    registration(TypeId::of::<U>()).map(|entry| entry.verify)
}
