use std::collections::HashSet;

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Error, Expr, Ident, Result, Token,
    ext::IdentExt,
    parse::{ParseStream, Parser},
    spanned::Spanned,
};

enum Assignment {
    Set(Expr),
    Add(Expr),
    Subtract(Expr),
}

pub(super) fn expand(input: TokenStream) -> Result<TokenStream> {
    let mut target: Vec<_> = input.into_iter().collect();
    let Some(TokenTree::Group(fields)) = target.pop().filter(
        |token| matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace),
    ) else {
        return Err(Error::new(
            Span::call_site(),
            "请在更新目标后用大括号列出字段",
        ));
    };
    let target: Expr = syn::parse2(target.into_iter().collect())?;
    let (fields, input) = (|input: ParseStream<'_>| {
        let mut fields = Vec::new();
        let mut names = HashSet::new();
        let mut fill = None;
        while !input.is_empty() {
            if input.peek(Token![..]) {
                let dots = input.parse::<Token![..]>()?;
                if input.is_empty() || input.peek(Token![,]) {
                    return Err(Error::new(dots.span(), "请在 `..` 后指定 Fill 输入"));
                }
                fill = Some(input.parse::<Expr>()?);
                if !input.is_empty() {
                    input.parse::<Token![,]>()?;
                }
                if !input.is_empty() {
                    return Err(input.error("`..输入` 必须放在最后"));
                }
                break;
            }
            let field: Ident = input.parse()?;
            if !names.insert(field.unraw().to_string()) {
                return Err(Error::new(field.span(), "同一个更新字段只能声明一次"));
            }
            let value = if input.peek(Token![+=]) {
                input.parse::<Token![+=]>()?;
                Assignment::Add(input.parse()?)
            } else if input.peek(Token![-=]) {
                input.parse::<Token![-=]>()?;
                Assignment::Subtract(input.parse()?)
            } else if input.peek(Token![:]) {
                input.parse::<Token![:]>()?;
                Assignment::Set(input.parse()?)
            } else {
                Assignment::Set(syn::parse_quote!(#field))
            };
            fields.push((field, value));
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok((fields, fill))
    })
    .parse2(fields.stream())?;

    let mut values = Vec::new();
    let mut setters = Vec::new();
    if let Some(input) = input {
        let local = Ident::new("__model_fill", Span::mixed_site());
        values.push(quote!(let #local = #input;));
        setters.push(quote!(.fill(#local)));
    }
    for (index, (field, value)) in fields.into_iter().enumerate() {
        let local = format_ident!("__model_value_{index}", span = Span::mixed_site());
        let value = match value {
            Assignment::Set(Expr::Path(path))
                if path.qself.is_none() && path.path.is_ident("None") =>
            {
                quote_spanned!(path.span()=> ::openrust::model::Null)
            }
            Assignment::Set(value) => quote!(#value),
            Assignment::Add(amount) => quote!(::openrust::model::Increment(#amount)),
            Assignment::Subtract(amount) => quote!(::openrust::model::Decrement(#amount)),
        };
        values.push(quote!(let #local = #value;));
        setters.push(quote!(.#field(#local)));
    }
    // 先读取输入，随后调用实例的可变更新方法。
    Ok(quote!({ #(#values)* (#target).update() #(#setters)* }))
}
