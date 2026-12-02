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
                    replace: false,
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

pub(super) fn expand_replacement(args: TokenStream, item: syn::ItemFn) -> syn::Result<TokenStream> {
    use syn::parse::Parser as _;

    let mut key = None::<LitStr>;
    syn::meta::parser(|meta| {
        if !meta.path.is_ident("key") || key.is_some() {
            return Err(meta.error("配置段替换仅接受一个 key"));
        }
        key = Some(meta.value()?.parse()?);
        Ok(())
    })
    .parse2(args)?;
    let key = key.ok_or_else(|| Error::new_spanned(&item.sig.ident, "配置段替换需要 key"))?;
    let sig = &item.sig;
    if sig.asyncness.is_some()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
        || sig.inputs.len() > 1
    {
        return Err(Error::new_spanned(
            sig,
            "配置段替换须使用无泛型的同步函数，最多接收一个环境参数",
        ));
    }
    let name = &sig.ident;
    let call = if sig.inputs.is_empty() {
        quote!(#name()?)
    } else {
        quote!(#name(environment)?)
    };
    let cfg = item.attrs.iter().filter(|attr| attr.path().is_ident("cfg"));
    Ok(quote! {
        #item
        #(#cfg)*
        const _: () = {
            ::openrust::config::__inventory::submit! {
                ::openrust::config::__SectionRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    key: #key,
                    replace: true,
                    load: |environment| ::openrust::config::__serialize_section(#key, #call),
                }
            }
        };
    })
}

fn field_value(field: &Field) -> syn::Result<TokenStream> {
    let name = field.ident.as_ref().expect("named field");
    let mut keys = Vec::<LitStr>::new();
    let mut required = false;
    let mut default = None::<Expr>;
    let mut format = None;
    for attr in &field.attrs {
        if attr.path().is_ident("env") {
            if !keys.is_empty() || format.is_some() {
                return Err(Error::new_spanned(attr, "字段仅接受一个 #[env]"));
            }
            attr.parse_args_with(|input: ParseStream<'_>| {
                while !input.is_empty() {
                    if input.peek(LitStr) {
                        keys.push(input.parse()?);
                    } else {
                        let option: Ident = input.parse()?;
                        match option.to_string().as_str() {
                            "seconds" if format.is_none() => format = Some(EnvFormat::Duration(1)),
                            "minutes" if format.is_none() => format = Some(EnvFormat::Duration(60)),
                            "separator" if format.is_none() => {
                                input.parse::<Token![=]>()?;
                                let separator: LitStr = input.parse()?;
                                if separator.value().is_empty() {
                                    return Err(Error::new_spanned(
                                        separator,
                                        "列表分隔符不能为空",
                                    ));
                                }
                                format = Some(EnvFormat::List(separator));
                            }
                            "with" if format.is_none() => {
                                input.parse::<Token![=]>()?;
                                format = Some(EnvFormat::Custom(input.parse()?));
                            }
                            "required" if !required => required = true,
                            "default" if default.is_none() => {
                                input.parse::<Token![=]>()?;
                                default = Some(input.parse()?);
                            }
                            _ => {
                                return Err(Error::new_spanned(option, "环境变量选项无效或重复"));
                            }
                        }
                    }
                    if !input.is_empty() {
                        input.parse::<Token![,]>()?;
                    }
                }
                if keys.is_empty() && !matches!(format, Some(EnvFormat::Custom(_))) {
                    return Err(input.error("预期环境变量名或 with = 函数"));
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
    if matches!(format, Some(EnvFormat::Custom(_))) && !keys.is_empty() {
        return Err(Error::new_spanned(field, "with 不能与环境变量名同用"));
    }
    if required && (optional || default.is_some() || keys.len() != 1 || format.is_some()) {
        return Err(Error::new_spanned(
            field,
            "必填字段须绑定单个环境变量且不能声明 Option 或默认值",
        ));
    }
    let fallback = default.map_or_else(
        || quote!(::core::default::Default::default()),
        |expr| {
            let value = if let Some(EnvFormat::Duration(multiplier)) = &format {
                if *multiplier == 1 {
                    quote!(::std::time::Duration::from_secs(#expr))
                } else {
                    quote!(::std::time::Duration::from_mins(#expr))
                }
            } else if matches!(&expr, Expr::Lit(lit) if matches!(lit.lit, Lit::Str(_))) {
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
    let value = if keys.is_empty() && format.is_none() {
        fallback
    } else {
        let read = match format {
            None => quote!(::openrust::config::__read_section_env(environment, &[#(#keys),*])?),
            Some(EnvFormat::List(separator)) => quote!(
                ::openrust::config::__read_section_list(environment, &[#(#keys),*], #separator)?
            ),
            Some(EnvFormat::Duration(multiplier)) => quote!(
                ::openrust::config::__read_section_duration(environment, &[#(#keys),*], #multiplier)?
            ),
            Some(EnvFormat::Custom(function)) => quote!(#function(environment)),
        };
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

enum EnvFormat {
    List(LitStr),
    Duration(u64),
    Custom(Path),
}
