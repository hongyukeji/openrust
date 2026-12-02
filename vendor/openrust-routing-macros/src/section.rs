use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Data, DeriveInput, Error, Expr, Field, Fields, Ident, Lit, LitStr, Path, Token, Type,
    parse::ParseStream,
};

pub(super) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    if !matches!(&input.data, Data::Struct(data) if matches!(data.fields, Fields::Named(_)))
        || !input.generics.params.is_empty()
        || input.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            &input.ident,
            "配置段须为非泛型具名结构体",
        ));
    }
    let mut key: Option<LitStr> = None;
    let mut loader: Option<Path> = None;
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("section"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("key") && key.is_none() {
                key = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("load") && loader.is_none() {
                loader = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("配置段仅接受各一次 key 和 load"));
            }
            Ok(())
        })?;
    }
    let key = key
        .ok_or_else(|| Error::new_spanned(&input.ident, "配置段需要 #[section(key = \"...\")]"))?;
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        unreachable!()
    };
    let declarative = data.fields.iter().any(|field| {
        field
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident("env") || attr.path().is_ident("section"))
    });
    if declarative && loader.is_some() {
        return Err(Error::new_spanned(
            name,
            "字段配置属性不能与配置段 load 同用",
        ));
    }
    let load = if declarative {
        let fields = data
            .fields
            .iter()
            .map(field_value)
            .collect::<syn::Result<Vec<_>>>()?;
        Some(quote!(#name { #(#fields),* }))
    } else {
        loader.map(|loader| quote!(#loader(environment)?))
    };
    let registration = load.map(|load| {
        quote! {
            ::openrust::config::__inventory::submit! {
                ::openrust::config::__SectionRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    key: #key,
                    load: |environment| {
                        let section: #name = #load;
                        ::openrust::config::__serialize_section(#key, section)
                    },
                }
            }
        }
    });
    Ok(quote! {
        impl ::openrust::config::ConfigSection for #name {
            const KEY: &'static str = #key;
        }
        #registration
    })
}

fn field_value(field: &Field) -> syn::Result<TokenStream> {
    let name = field.ident.as_ref().expect("named field");
    let mut keys = Vec::<LitStr>::new();
    let mut required = false;
    let mut default = None::<Expr>;
    for attr in &field.attrs {
        if attr.path().is_ident("env") {
            if !keys.is_empty() {
                return Err(Error::new_spanned(attr, "字段仅接受一个 #[env]"));
            }
            attr.parse_args_with(|input: ParseStream<'_>| {
                keys.push(input.parse()?);
                while !input.is_empty() {
                    input.parse::<Token![,]>()?;
                    if input.is_empty() {
                        break;
                    }
                    if input.peek(LitStr) {
                        keys.push(input.parse()?);
                        continue;
                    }
                    let option: Ident = input.parse()?;
                    match option.to_string().as_str() {
                        "required" if !required => required = true,
                        "default" if default.is_none() => {
                            input.parse::<Token![=]>()?;
                            default = Some(input.parse()?);
                        }
                        _ => {
                            return Err(Error::new_spanned(
                                option,
                                "预期 required 或 default = 表达式",
                            ));
                        }
                    }
                }
                Ok(())
            })?;
        } else if attr.path().is_ident("section") {
            attr.parse_nested_meta(|meta| {
                if !meta.path.is_ident("default") || default.is_some() {
                    return Err(meta.error("字段仅接受一个 default"));
                }
                default = Some(meta.value()?.parse()?);
                Ok(())
            })?;
        }
    }
    let optional = match &field.ty {
        Type::Path(ty) => ty
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "Option"),
        _ => false,
    };
    if required && (optional || default.is_some() || keys.len() != 1) {
        return Err(Error::new_spanned(
            field,
            "必填字段须绑定单个环境变量且不能声明 Option 或默认值",
        ));
    }
    let fallback = default.map_or_else(
        || quote!(::core::default::Default::default()),
        |expr| {
            let value = if matches!(&expr, Expr::Lit(lit) if matches!(lit.lit, Lit::Str(_))) {
                quote!(::core::convert::Into::into(#expr))
            } else {
                quote!(#expr)
            };
            if optional {
                quote!(::core::option::Option::Some(#value))
            } else {
                value
            }
        },
    );
    let value = if keys.is_empty() {
        fallback
    } else {
        let read = quote!(::openrust::config::__read_section_env(environment, &[#(#keys),*])?);
        if required {
            let key = &keys[0];
            quote!(#read.ok_or_else(|| ::openrust::config::ConfigError::MissingEnvironment(#key))?)
        } else if optional {
            quote!(#read.or_else(|| #fallback))
        } else {
            quote!(#read.unwrap_or_else(|| #fallback))
        }
    };
    let cfg = field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    Ok(quote!(#(#cfg)* #name: #value))
}
