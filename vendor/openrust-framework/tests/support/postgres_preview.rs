use std::fmt::Write as _;

/// 将固定 PHP 参考夹具中的位置占位符转换为 PostgreSQL 的预览格式。
pub fn postgres_placeholders(sql: &str) -> String {
    let mut parts = sql.split('?');
    let mut numbered = parts.next().unwrap().to_owned();
    for (offset, part) in parts.enumerate() {
        write!(&mut numbered, "${}{part}", offset + 1).unwrap();
    }
    numbered
}
