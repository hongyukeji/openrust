use email_address::EmailAddress;

/// 校验邮件地址的语法，支持国际化域名和本地部分，不查询 DNS。
pub fn valid_email(value: &str) -> bool {
    if value.chars().any(char::is_control) {
        return false;
    }
    let Some((local, domain)) = value.rsplit_once('@') else {
        return false;
    };
    let quoted = local.starts_with('"') && local.ends_with('"');
    if local.len() > 64
        || (!quoted
            && local
                .chars()
                .any(|ch| ch.is_whitespace() || matches!(ch, '(' | ')')))
    {
        return false;
    }
    let Ok(ascii_domain) = idna::domain_to_ascii_strict(domain) else {
        return false;
    };
    if ascii_domain.ends_with('.') || local.len() + 1 + ascii_domain.len() > 254 {
        return false;
    }
    // 非 ASCII 字符的 UTF-8 长度已经校验。语法检查保留引号、转义和点等位置。
    let local_syntax: String = local
        .chars()
        .map(|ch| if ch.is_ascii() { ch } else { 'a' })
        .collect();
    EmailAddress::is_valid_local_part(&local_syntax)
}
