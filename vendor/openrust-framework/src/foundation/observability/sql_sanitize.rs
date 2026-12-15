//! 基于 Laravel Rust 7837d40d8，许可证见 ../../workflow/LICENSE-UPSTREAM.md。
//! 只输出移除注释和字面量后的 SQL，无法确定边界时省略全文。

pub(super) fn sanitize(sql: &str, driver: &str) -> Option<String> {
    let mysql = match driver {
        "mysql" | "mariadb" => true,
        "pgsql" | "postgresql" | "sqlite" => false,
        _ => return None,
    };
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        let rest = &sql[i..];
        let follows_word = i > 0 && is_word(bytes[i - 1]);
        match byte {
            b'\'' => {
                i = string_end(bytes, i, b'\'', mysql)?;
                out.push('?');
            }

            b'"' if mysql || driver == "sqlite" => {
                i = string_end(bytes, i, b'"', mysql)?;
                out.push('?');
            }
            b'"' | b'`' => {
                let end = string_end(bytes, i, byte, false)?;
                out.push_str(&sql[i..end]);
                i = end;
            }

            b'x' | b'X' | b'b' | b'B' | b'e' | b'E' | b'n' | b'N'
                if !follows_word && bytes.get(i + 1) == Some(&b'\'') =>
            {
                let backslashes = mysql || matches!(byte, b'e' | b'E');
                i = string_end(bytes, i + 1, b'\'', backslashes)?;
                out.push('?');
            }
            b'-' if rest.starts_with("--") => {
                i += rest.find('\n').unwrap_or(rest.len());
            }
            b'#' if mysql => {
                i += rest.find('\n').unwrap_or(rest.len());
            }
            b'/' if rest.starts_with("/*") => {
                let end = rest[2..].find("*/")? + 2;
                if rest[2..end].contains("/*") {
                    return None;
                }
                i += end + 2;
                out.push(' ');
            }
            b'$' if !follows_word => {
                let digits = rest[1..].bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    out.push_str(&rest[..=digits]);
                    i += 1 + digits;
                    continue;
                }

                let tag_length = rest[1..].bytes().take_while(|byte| is_word(*byte)).count();
                if rest.as_bytes().get(1 + tag_length) != Some(&b'$') {
                    out.push('$');
                    i += 1;
                    continue;
                }
                let tag = &rest[..tag_length + 2];
                i += tag.len() + rest[tag.len()..].find(tag)? + tag.len();
                out.push('?');
            }
            b'0'..=b'9' if !follows_word => {
                i += number_length(&bytes[i..]);
                out.push('?');
            }
            b'.' if !follows_word && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                i += number_length(&bytes[i..]);
                out.push('?');
            }
            _ => {
                let length = rest.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..length]);
                i += length;
            }
        }
    }

    Some(out)
}

fn string_end(bytes: &[u8], start: usize, quote: u8, backslashes: bool) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if backslashes => i += 2,
            byte if byte == quote && bytes.get(i + 1) == Some(&quote) => i += 2,
            byte if byte == quote => return Some(i + 1),
            _ => i += 1,
        }
    }

    None
}

fn number_length(bytes: &[u8]) -> usize {
    if bytes.len() > 2 && bytes[0] == b'0' && matches!(bytes[1], b'x' | b'X' | b'b' | b'B') {
        return 2 + bytes[2..]
            .iter()
            .take_while(|byte| byte.is_ascii_hexdigit())
            .count();
    }
    let mut i = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if bytes.get(i) == Some(&b'.') {
        i += 1 + bytes[i + 1..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(i + 1), Some(b'+' | b'-')));
        let digits = bytes[(i + 1 + sign).min(bytes.len())..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits > 0 {
            i += 1 + sign + digits;
        }
    }

    i
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

pub(super) fn error_code(mut source: &(dyn std::error::Error + 'static)) -> Option<String> {
    for _ in 0..32 {
        let code = if let Some(error) = source.downcast_ref::<tokio_postgres::Error>() {
            error.code().map(|state| state.code().to_owned())
        } else if let Some(mysql_async::Error::Server(error)) =
            source.downcast_ref::<mysql_async::Error>()
        {
            Some(error.code.to_string())
        } else if let Some(rusqlite::Error::SqliteFailure(error, _)) =
            source.downcast_ref::<rusqlite::Error>()
        {
            Some(error.extended_code.to_string())
        } else if let Some(sqlx::Error::Database(error)) = source.downcast_ref::<sqlx::Error>() {
            error.code().map(|code| code.into_owned())
        } else {
            None
        };
        if let Some(code) = code {
            return (!code.is_empty()
                && code.len() <= 10
                && code
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase()))
            .then_some(code);
        }
        source = source.source()?;
    }
    None
}
