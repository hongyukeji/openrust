// SQL 模板解析与展开移植自 Laravel Rust 7837d40d8508957fd0e48a25d0087c851095fcc9。
// 上游许可见 LICENSE.sql-template。

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, Lit, LitStr, Token};

pub struct Input {
    connection: Option<Expr>,
    sql: LitStr,
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let connection = if input.peek(LitStr) {
            None
        } else {
            let connection = input.parse()?;
            input.parse::<Token![,]>()?;
            Some(connection)
        };
        let sql = input.parse()?;
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }
        if !input.is_empty() {
            return Err(input.error("需要 SQL 字符串字面量，可在前面指定连接"));
        }

        Ok(Self { connection, sql })
    }
}

enum Part {
    Sql(String),
    Value(Expr),
    /// 以逗号分隔的元素，或带括号的一组行字段。
    Spread(Expr, Option<Vec<Expr>>),
}

enum State {
    Sql,
    Quote(char),
    LineComment,
    BlockComment(usize),
    DollarQuote(String),
}

pub fn expand(input: Input) -> syn::Result<TokenStream> {
    let parts = parse_template(&input.sql)?;
    let start = input.connection.map_or_else(
        || quote! { ::openrust::database::__query_default_connection() },
        |connection| quote! { (#connection).__query_template() },
    );
    let query = Ident::new("__sql_query", Span::mixed_site());
    let sql = Ident::new("__sql_sql", Span::mixed_site());
    let empty = Ident::new("__sql_empty_list", Span::mixed_site());
    let value = Ident::new("__sql_value", Span::mixed_site());
    let first = Ident::new("__sql_first", Span::mixed_site());
    let steps = parts.into_iter().map(|part| match part {
        Part::Sql(text) => quote! { #sql.push_str(#text); },
        Part::Value(name) => quote! {
            #query = #query.__bind_template(&mut #sql, &#name);
        },
        Part::Spread(name, fields) => {
            let item = match fields {
                None => quote! { #query = #query.__bind_template(&mut #sql, #value); },
                Some(fields) => {
                    let bindings = fields.iter().enumerate().map(|(index, field)| {
                        let separator = (index > 0).then(|| quote! { #sql.push_str(", "); });
                        quote! {
                            #separator
                            #query = #query.__bind_template(&mut #sql, &#value.#field);
                        }
                    });
                    quote! {
                        #sql.push('(');
                        #(#bindings)*
                        #sql.push(')');
                    }
                }
            };
            quote! {
                let mut #first = true;
                for #value in (#name).iter() {
                    if !#first {
                        #sql.push_str(", ");
                    }
                    #first = false;
                    #item
                }
                #empty |= #first;
            }
        }
    });

    Ok(quote! {{
        let mut #query = #start;
        let mut #sql = ::std::string::String::new();
        let mut #empty = false;
        #(#steps)*
        #query.__finish_template(::openrust::database::sqlx::AssertSqlSafe(#sql), #empty)
    }})
}

pub fn expand_raw(input: Expr) -> syn::Result<TokenStream> {
    let Expr::Lit(syn::ExprLit {
        lit: Lit::Str(literal),
        ..
    }) = input
    else {
        return Ok(quote! { ::openrust::database::Raw::__verbatim(#input) });
    };
    let raw = Ident::new("__sql_raw", Span::mixed_site());
    let value = Ident::new("__sql_value", Span::mixed_site());
    let first = Ident::new("__sql_first", Span::mixed_site());
    let steps = parse_template(&literal)?
        .into_iter()
        .map(|part| match part {
            Part::Sql(text) => Ok(quote! { #raw.__sql(#text); }),
            Part::Value(expression) => Ok(quote! { #raw.__value(&#expression); }),
            Part::Spread(expression, None) => Ok(quote! {
                let mut #first = true;
                for #value in (#expression).iter() {
                    if !#first {
                        #raw.__sql(", ");
                    }
                    #first = false;
                    #raw.__value(#value);
                }
                #raw.__end_list(#first);
            }),
            Part::Spread(_, Some(_)) => Err(syn::Error::new(
                literal.span(),
                "raw! 支持展开值列表，行列表请用 query! 展开",
            )),
        })
        .collect::<syn::Result<Vec<_>>>()?;
    Ok(quote! {
        ::core::convert::identity::<::openrust::database::Raw>({
            let mut #raw = ::openrust::database::Raw::__template();
            #(#steps)*
            #raw
        })
    })
}

fn parse_template(literal: &LitStr) -> syn::Result<Vec<Part>> {
    let text = literal.value();
    let mut parts = Vec::new();
    let mut chunk = String::new();
    let mut state = State::Sql;
    let mut offset = 0;
    while offset < text.len() {
        let remaining = &text[offset..];
        let ch = remaining
            .chars()
            .next()
            .expect("the offset is before the template's end");
        if remaining.starts_with("{{") || remaining.starts_with("}}") {
            chunk.push(ch);
            offset += 2;
            continue;
        }
        if ch == '{' {
            if !matches!(state, State::Sql) {
                return Err(syn::Error::new(
                    literal.span(),
                    "SQL 引号和注释中不能绑定参数。字面花括号请写成两个花括号",
                ));
            }
            let end = remaining
                .find('}')
                .ok_or_else(|| syn::Error::new(literal.span(), "SQL 绑定缺少右花括号"))?;
            let binding = parse_binding(remaining[1..end].trim(), literal.span())?;
            parts.push(Part::Sql(std::mem::take(&mut chunk)));
            parts.push(binding);
            offset += end + 1;
            continue;
        }
        if ch == '}' {
            return Err(syn::Error::new(
                literal.span(),
                "多余的右花括号。字面右花括号请写成 `}}`",
            ));
        }

        let mut consumed = ch.len_utf8();
        match &mut state {
            State::Sql => {
                if remaining.starts_with("--") || is_hash_comment(remaining) {
                    state = State::LineComment;
                } else if remaining.starts_with("/*") {
                    state = State::BlockComment(1);
                    consumed = 2;
                } else if matches!(ch, '\'' | '"' | '`') {
                    state = State::Quote(ch);
                } else if ch == '$' {
                    if let Some(end) = remaining[1..].find('$') {
                        let tag = &remaining[1..end + 1];
                        if is_dollar_quote_tag(tag) {
                            consumed = end + 2;
                            state = State::DollarQuote(remaining[..consumed].into());
                        }
                    }
                    if remaining.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
                        return Err(syn::Error::new(
                            literal.span(),
                            "请使用花括号绑定参数，SQL 模板不能使用带编号的占位符",
                        ));
                    }
                } else if ch == '?' {
                    return Err(syn::Error::new(
                        literal.span(),
                        "SQL 模板不接受 `?` 占位符或运算符，请使用花括号绑定参数",
                    ));
                }
            }
            State::Quote(quote) => {
                if ch == *quote {
                    if remaining[ch.len_utf8()..].starts_with(*quote) {
                        consumed *= 2;
                    } else {
                        state = State::Sql;
                    }
                } else if ch == '\\' {
                    consumed += remaining[1..].chars().next().map_or(0, char::len_utf8);
                }
            }
            State::LineComment => {
                if ch == '\n' {
                    state = State::Sql;
                }
            }
            State::BlockComment(depth) => {
                if remaining.starts_with("/*") {
                    *depth += 1;
                    consumed = 2;
                } else if remaining.starts_with("*/") {
                    *depth -= 1;
                    consumed = 2;
                    if *depth == 0 {
                        state = State::Sql;
                    }
                }
            }
            State::DollarQuote(tag) => {
                if remaining.starts_with(tag.as_str()) {
                    consumed = tag.len();
                    state = State::Sql;
                }
            }
        }
        chunk.push_str(&remaining[..consumed]);
        offset += consumed;
    }
    if !matches!(state, State::Sql | State::LineComment) {
        return Err(syn::Error::new(literal.span(), "SQL 引号或注释未闭合"));
    }
    parts.push(Part::Sql(chunk));

    Ok(parts)
}

fn is_hash_comment(remaining: &str) -> bool {
    remaining.starts_with('#') && !remaining[1..].starts_with(['>', '-'])
}

fn is_dollar_quote_tag(tag: &str) -> bool {
    tag.is_empty()
        || (tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

fn parse_binding(hole: &str, span: Span) -> syn::Result<Part> {
    let (capture, spread) = hole
        .strip_prefix("...")
        .map_or((hole, false), |name| (name, true));
    let expression = syn::parse_str::<Expr>(capture).map_err(|_| binding_error(span))?;
    if !spread {
        if !is_field_path(&expression) {
            return Err(binding_error(span));
        }
        return Ok(Part::Value(expression));
    }

    let (name, fields) = match expression {
        Expr::Call(call) => (*call.func, call.args),
        Expr::MethodCall(call) if call.turbofish.is_none() => {
            let receiver = call.receiver;
            let field = call.method;
            (syn::parse2(quote! { #receiver.#field })?, call.args)
        }
        name if is_field_path(&name) => return Ok(Part::Spread(name, None)),
        _ => return Err(binding_error(span)),
    };
    if !is_field_path(&name) || fields.is_empty() || !fields.iter().all(is_row_field) {
        return Err(binding_error(span));
    }

    Ok(Part::Spread(name, Some(fields.into_iter().collect())))
}

fn binding_error(span: Span) -> syn::Error {
    syn::Error::new(
        span,
        "SQL 绑定须使用 {value}、{user.id}、{...values} 或 {...users(name, email)}。行字段须使用字段路径或元组索引",
    )
}

fn is_row_field(expression: &Expr) -> bool {
    if let Expr::Lit(literal) = expression
        && let Lit::Int(index) = &literal.lit
    {
        return index
            .to_string()
            .chars()
            .all(|digit| digit.is_ascii_digit())
            && syn::parse2::<syn::Index>(quote! { #index }).is_ok();
    }

    is_field_path(expression)
}

fn is_field_path(expression: &Expr) -> bool {
    match expression {
        Expr::Path(path) => path.qself.is_none() && path.path.get_ident().is_some(),
        Expr::Field(field) => is_field_path(&field.base),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_reject_non_value_interpolation_and_ambiguous_parameters() {
        for sql in [
            "SELECT '{value}'",
            "SELECT \"{value}\"",
            "SELECT `{value}`",
            "SELECT $$ {value} $$",
            "SELECT $tag$ {value} $tag$",
            "SELECT 1 -- {value}",
            "SELECT 1 # {value}",
            "SELECT 1 /* outer /* nested */ {value} */",
            "SELECT {value + 1}",
            "SELECT {user.id()}",
            "SELECT {users[0].id}",
            "SELECT {module::value}",
            "SELECT {values*}",
            "SELECT {...users()}",
            "SELECT {...users(name, email())}",
            "SELECT {...users(name, profile[0])}",
            "SELECT {...users(name, 1 + 1)}",
            "SELECT {...users(name, \"email\")}",
            "SELECT {...users[0](name)}",
            "SELECT {...users(name)} -- {...ids}",
            "SELECT {value",
            "SELECT value}",
            "SELECT ?",
            "SELECT $1",
            "SELECT 'unclosed",
            "SELECT /* unclosed",
        ] {
            let literal = LitStr::new(sql, Span::call_site());
            let input = syn::parse2(quote! { connection, #literal }).unwrap();
            assert!(expand(input).is_err(), "accepted invalid template: {sql}");
        }

        for sql in [
            "SELECT {value}, {...values}, {value}",
            "SELECT {user.id}, {user.profile.email}, {...user.roles}, {pair.0}",
            "INSERT INTO users VALUES {...users(name, profile.email, optional,)}",
            "INSERT INTO users VALUES {...batch.users(name)}, {...pairs(0, 1)}",
            "SELECT '{{json}}', 'it''s quoted', {value}",
            "SELECT $tag$ {{literal}} $tag$, {value}",
            "SELECT 1 /* outer /* nested */ comment */ + {value}",
            "SELECT 1 -- {{comment}}\n + {value}",
            "SELECT * FROM posts WHERE tags && ARRAY[{tag}] AND tags[{index}] = {tag}",
            "SELECT data #>> '{{a,b}}' FROM posts WHERE id = {tag}",
            "SELECT data #>> {path}, data #> {path}, data #- {path} FROM posts",
        ] {
            let literal = LitStr::new(sql, Span::call_site());
            let input = syn::parse2(quote! { connection, #literal }).unwrap();
            assert!(expand(input).is_ok(), "rejected valid template: {sql}");
        }
    }

    #[test]
    fn raw_accepts_bound_lists_and_trusted_expressions() {
        for input in [
            r#""score > {points} and status in ({...states})""#,
            r#"sqlx::AssertSqlSafe("tags ? 'gift'")"#,
        ] {
            assert!(expand_raw(syn::parse_str(input).unwrap()).is_ok());
        }
        for input in [
            r#""values {...rows(id, name)}""#,
            r#""score > ?""#,
            r#""'{value}'""#,
        ] {
            assert!(expand_raw(syn::parse_str(input).unwrap()).is_err());
        }
    }
}
