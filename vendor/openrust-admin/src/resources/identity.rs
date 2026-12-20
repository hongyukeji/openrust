//! 个人信息仅用于显式授权的单条表单与详情。格式正确不能证明身份或号码归属。
use super::{Field, FieldControl, Rule, Value};
use openrust::validation::{RuleContext, RuleFailure};

impl Field {
    /// 与后台账号的手机号约束一致。请同时声明 PROTECTED_FIELDS。
    pub const fn mobile(mut self) -> Self {
        self.control = Some(FieldControl::Mobile);
        self
    }
    /// 18 位中国居民身份证号码，检查日期和校验位，不调用外部核验服务。
    pub const fn id_card(mut self) -> Self {
        self.control = Some(FieldControl::IdCard);
        self
    }

    /// 可选的只写业务密码。省略时不更新，不负责账号改密或会话撤销。
    pub const fn password(mut self) -> Self {
        self.control = Some(FieldControl::Password);
        self.writable("sometimes|string")
    }

    pub(crate) fn identity(&self) -> bool {
        matches!(
            self.control,
            Some(FieldControl::Mobile | FieldControl::IdCard | FieldControl::Password)
        )
    }

    pub(super) fn identity_rule(&self) -> Rule {
        if self.control == Some(FieldControl::Mobile) {
            return Rule::regex(r"/\A[+]?[0-9]{7,15}\z/").into();
        }
        Rule::custom(|_: &RuleContext<'_>, _: &str, value: Option<&Value>| {
            if value.is_none_or(|v| v.is_null() || v.as_str().is_some_and(id_card)) {
                Ok(Vec::new())
            } else {
                Ok(vec![RuleFailure::new("validation.regex")])
            }
        })
    }
}

fn id_card(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 18
        || bytes[0] == b'0'
        || !bytes[..17].iter().all(u8::is_ascii_digit)
        || &bytes[6..10] == b"0000"
        || jiff::civil::Date::strptime("%Y%m%d", &value[6..14]).is_err()
    {
        return false;
    }
    // GB 11643—1999，按前十七位加权和的余数取校验字符。
    const WEIGHTS: [usize; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let sum: usize = bytes
        .iter()
        .zip(WEIGHTS)
        .map(|(digit, w)| usize::from(digit - b'0') * w)
        .sum();
    bytes[17] == b"10X98765432"[sum % 11]
}
