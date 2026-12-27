/// 接受表名或带一个限定符的表名，供应用配置校验使用。
pub(crate) fn is_identifier_path(name: &str) -> bool {
    name.split('.').count() <= 2
        && name.split('.').all(|part| {
            part.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}
