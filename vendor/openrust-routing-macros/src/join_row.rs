use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Error, Expr, ExprLit, ExprStruct, Fields, GenericArgument, ItemStruct, Lit, LitStr, Member,
    Meta, PathArguments, Result, Token, Type,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

pub(super) struct Options(Option<LitStr>);

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut table = None;
        for option in Punctuated::<Meta, Token![,]>::parse_terminated(input)? {
            let Meta::NameValue(option) = option else {
                return Err(Error::new_spanned(option, "请使用 `table = \"表名\"`"));
            };
            if !option.path.is_ident("table") || table.is_some() {
                return Err(Error::new_spanned(
                    option.path,
                    "只可声明一次中间表名 `table`",
                ));
            }
            let Expr::Lit(ExprLit {
                lit: Lit::Str(name),
                ..
            }) = option.value
            else {
                return Err(Error::new_spanned(option.value, "中间表名必须是字符串"));
            };
            table = Some(name);
        }
        Ok(Self(table))
    }
}

pub(super) fn expand(options: Options, mut item: ItemStruct) -> Result<TokenStream> {
    let name = &item.ident;
    let vis = &item.vis;
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(Error::new_spanned(
            &item.generics,
            "`join_row` 需要具体结构体",
        ));
    }
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new_spanned(name, "`join_row` 需要具名字段"));
    };
    let table = options
        .0
        .unwrap_or_else(|| LitStr::new(&snake_case(&name.unraw().to_string()), name.span()));
    if table.value().split('.').any(|part| !identifier(part)) {
        return Err(Error::new_spanned(&table, "中间表名必须是 SQL 标识符"));
    }

    let values = format_ident!("{name}Values");
    let mut seen = HashSet::new();
    let mut columns = Vec::new();
    let mut definitions = Vec::new();
    let mut setters = Vec::new();
    let mut raw_fields = Vec::new();
    let mut pivot_fields = Vec::new();
    let mut morph_markers = Vec::new();
    let mut created_at = quote!(None);
    let mut updated_at = quote!(None);

    for field in &mut fields.named {
        let ident = field.ident.as_ref().expect("具名字段");
        let column_name = column_accessor(ident)?;
        let ty = &field.ty;
        let mut renamed = None;
        let mut default = false;
        let mut retained = Vec::new();
        for attr in std::mem::take(&mut field.attrs) {
            if attr.path().is_ident("column") {
                if renamed.is_some() {
                    return Err(Error::new_spanned(attr, "只可声明一次列名"));
                }
                renamed = Some(attr.parse_args::<LitStr>()?);
            } else if attr.path().is_ident("default") {
                if default || !matches!(attr.meta, Meta::Path(_)) {
                    return Err(Error::new_spanned(attr, "请使用单个 `#[default]`"));
                }
                default = true;
            } else if attr.path().is_ident("key") {
                return Err(Error::new_spanned(attr, "中间表行没有模型主键声明"));
            } else {
                retained.push(attr);
            }
        }
        field.attrs = retained;
        if super::option_inner(ty).and_then(morph_enum).is_some() {
            return Err(Error::new_spanned(
                ty,
                "中间表的 `MorphKey` 不能放在 `Option` 中",
            ));
        }
        if let Some(enumeration) = morph_enum(ty) {
            let field = ident.unraw().to_string();
            if let Some(column) = &renamed
                && column.value() != field
            {
                return Err(Error::new_spanned(
                    column,
                    "`MorphKey` 的两列由字段名派生，请更改字段名",
                ));
            }
            let kind = LitStr::new(&format!("{field}_type"), ident.span());
            let key = LitStr::new(&format!("{field}_id"), ident.span());
            let [kind_selected, key_selected] = [&kind, &key].map(selected_column);
            for (column, selected) in [(&kind, &kind_selected), (&key, &key_selected)] {
                if !identifier(&column.value()) || !seen.insert(column.value().to_ascii_lowercase())
                {
                    return Err(Error::new_spanned(ident, "多态中间表的列名无效或重复"));
                }
                definitions.push(quote!(::openrust::model::JoinColumn { name: #column, selected: #selected, required: false }));
            }
            let marker = super::generated_type(&format!("__JoinMorph{name}"), ident);
            morph_markers.push(quote! {
                #[doc(hidden)]
                #vis struct #marker;

                impl ::openrust::model::JoinMorphField for #marker {
                    type Row = #name;
                    type Enum = #enumeration;
                    const TYPE: &'static str = #kind;
                    const ID: &'static str = #key;
                }
            });
            columns.push(quote! {
                #vis const #column_name: ::openrust::model::JoinMorphColumns<#marker> = ::openrust::model::JoinMorphColumns::__new();
            });
            raw_fields.push(quote!(#ident: <#ty>::__decode(row, #kind_selected, #key_selected)?));
            pivot_fields
                .push(quote!(#ident: <#ty>::__from_pivot(Self::TABLE, pivot, #kind, #key)?));
            continue;
        }
        let column =
            renamed.unwrap_or_else(|| LitStr::new(&ident.unraw().to_string(), ident.span()));
        let value = column.value();
        if !identifier(&value) || !seen.insert(value.to_ascii_lowercase()) {
            return Err(Error::new_spanned(column, "中间表的列名无效或重复"));
        }

        let timestamp = if ident == "created_at" {
            created_at = quote!(Some(#column));
            true
        } else if ident == "updated_at" {
            updated_at = quote!(Some(#column));
            true
        } else {
            false
        };
        let required = !default && !timestamp && value != "id" && super::option_inner(ty).is_none();
        let selected = selected_column(&column);
        definitions.push(quote!(::openrust::model::JoinColumn { name: #column, selected: #selected, required: #required }));
        columns.push(quote!(
            #vis const #column_name: ::openrust::model::Column<Self, #ty> = ::openrust::model::Column::__join_column(#table, #column);
        ));
        setters.push(quote!(
            #vis fn #ident(self, value: impl ::openrust::model::FillValue<#ty>) -> Self {
                Self(self.0.set(#name::#ident, value))
            }
        ));
        raw_fields.push(quote!(#ident: row.try_get::<#ty>(#selected)?));
        pivot_fields.push(quote!(#ident: ::openrust::model::__decode_join_column::<#ty>(Self::TABLE, pivot, #column)?));
    }

    Ok(quote! {
        #[derive(::core::clone::Clone, ::core::fmt::Debug, ::openrust::validation::__private::serde::Serialize)]
        #[serde(crate = "::openrust::validation::__private::serde")]
        #item
        #(#morph_markers)*

        impl ::openrust::model::JoinRow for #name {
            const TABLE: &'static str = #table;
            const __COLUMNS: &'static [::openrust::model::JoinColumn] = &[#(#definitions),*];
            const __CREATED_AT: Option<&'static str> = #created_at;
            const __UPDATED_AT: Option<&'static str> = #updated_at;

            fn __from_row(row: &::openrust::database::Row) -> ::openrust::database::DatabaseResult<Self> {
                Ok(Self { #(#raw_fields),* })
            }

            fn __from_pivot(pivot: &::openrust::database::eloquent::relations::Pivot) -> ::openrust::database::DatabaseResult<Self> {
                Ok(Self { #(#pivot_fields),* })
            }
        }

        impl<N: ::openrust::model::Model> ::openrust::model::QueryTable<N> for #name {
            fn __aggregate_table() -> Option<&'static str> {
                Some(#table)
            }
        }

        impl #name {
            #(#columns)*

            #vis fn values() -> #values {
                #values(::openrust::model::JoinValues::default())
            }
        }

        #[derive(Clone, Debug)]
        #[must_use]
        #vis struct #values(::openrust::model::JoinValues<#name>);

        impl #values {
            #(#setters)*

            #[doc(hidden)]
            #vis fn __with_source(self, source: impl Into<::openrust::model::JoinValues<#name>>) -> Self {
                Self(self.0.__extend(source))
            }
        }

        impl From<#values> for ::openrust::model::JoinValues<#name> {
            fn from(values: #values) -> Self {
                values.0
            }
        }
    })
}

fn selected_column(column: &LitStr) -> LitStr {
    LitStr::new(&format!("orm_join_{}", column.value()), column.span())
}

fn morph_enum(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else {
        return None;
    };
    let segment = path.path.segments.last()?;
    if segment.ident != "MorphKey" {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    let mut arguments = arguments.args.iter();
    match (arguments.next(), arguments.next()) {
        (Some(GenericArgument::Type(enumeration)), None) => Some(enumeration),
        _ => None,
    }
}

pub(super) fn expand_values(input: ExprStruct) -> Result<TokenStream> {
    let path = &input.path;
    let mut values = quote!(#path::values());
    if let Some(source) = input.rest {
        values = quote!(#values.__with_source(#source));
    }
    let mut seen = HashSet::new();
    for field in input.fields {
        let Member::Named(name) = field.member else {
            return Err(Error::new_spanned(field.member, "`joined!` 需要具名字段"));
        };
        if !seen.insert(name.unraw().to_string()) {
            return Err(Error::new_spanned(name, "中间表字段重复"));
        }
        let value = field.expr;
        values = quote!(#values.#name(#value));
    }
    Ok(values)
}

pub(super) fn identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

// 查询 DSL 使用 Rust 字段名，数据库列重命名不改变访问器。原始标识符保留 r#。
pub(super) fn column_accessor(field: &syn::Ident) -> Result<syn::Ident> {
    let name = field.unraw().to_string();
    let accessor = snake_case(&name);
    if name != accessor {
        return Err(Error::new_spanned(
            field,
            "模型字段请使用 snake_case，数据库列名可通过 column 指定",
        ));
    }
    Ok(if field.to_string().starts_with("r#") {
        format_ident!("r#{accessor}")
    } else {
        format_ident!("{accessor}")
    })
}

pub(super) fn snake_case(name: &str) -> String {
    let mut result = String::new();
    let mut letters = name.chars().peekable();
    let mut previous = None;
    while let Some(letter) = letters.next() {
        if letter.is_uppercase()
            && previous.is_some_and(|previous: char| {
                previous.is_lowercase()
                    || previous.is_ascii_digit()
                    || previous.is_uppercase()
                        && letters.peek().is_some_and(|next| next.is_lowercase())
            })
        {
            result.push('_');
        }
        result.extend(letter.to_lowercase());
        previous = Some(letter);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::column_accessor;

    #[test]
    fn column_accessors_preserve_rust_names_and_reject_mixed_case() {
        for name in ["created_at", "r#type"] {
            let field = syn::parse_str(name).unwrap();
            assert_eq!(column_accessor(&field).unwrap(), name);
        }
        let field = syn::parse_quote!(createdAt);
        assert!(
            column_accessor(&field)
                .unwrap_err()
                .to_string()
                .contains("snake_case")
        );
    }
}
