use super::Html;

/// 将可序列化值编码为适用于脚本及引号包裹属性的 JavaScript 表达式。
pub fn js(value: impl serde::Serialize) -> crate::Result<Html> {
    let json = serde_json::to_string(&value)?;
    let mut expression = String::with_capacity(json.len() + 16);
    expression.push_str("JSON.parse(`");
    for character in json.chars() {
        expression.push_str(match character {
            '\\' => r"\\",
            '"' => r"\u0022",
            '\'' => r"\u0027",
            '`' => r"\u0060",
            '$' => r"\u0024",
            '<' => r"\u003C",
            '>' => r"\u003E",
            '&' => r"\u0026",
            '\u{2028}' => r"\u2028",
            '\u{2029}' => r"\u2029",
            _ => {
                expression.push(character);
                continue;
            }
        });
    }
    expression.push_str("`)");
    Ok(Html::raw(expression))
}
