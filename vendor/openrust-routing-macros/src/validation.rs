use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, GenericArgument, ItemStruct, Lit, LitStr,
    Meta, PathArguments, Token, Type,
    ext::IdentExt as _,
    parse::{ParseStream, Parser, discouraged::Speculative},
    parse_quote,
    punctuated::Punctuated,
};

pub(super) fn expand_input(
    mut input: ItemStruct,
    fills: Option<syn::Path>,
) -> syn::Result<TokenStream> {
    if let Some(model) = fills {
        input
            .attrs
            .push(parse_quote!(#[derive(::openrust::model::Fill)]));
        input.attrs.push(parse_quote!(#[fills(#model)]));
    }
    if let Some(attribute) = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("transform"))
    {
        return Err(Error::new_spanned(attribute, "请在字段上声明 transform"));
    }
    let serde = serde_attributes(&input.attrs)?;
    let custom_serde_crate = serde
        .iter()
        .any(|attribute| attribute.path().is_ident("crate"));
    let inspectable = !serde.iter().any(|attribute| {
        ["from", "try_from", "transparent"]
            .iter()
            .any(|name| attribute.path().is_ident(name))
    });
    if inspectable {
        input
            .attrs
            .push(parse_quote!(#[validate(__inspect_decode)]));
    }
    let serde_crate = (!custom_serde_crate)
        .then(|| quote!(#[serde(crate = "openrust::validation::__private::serde")]));
    for field in &mut input.fields {
        if first_generic(&field.ty, "Sometimes").is_some()
            && !serde_attributes(&field.attrs)?
                .iter()
                .any(|attribute| attribute.path().is_ident("default"))
        {
            field.attrs.push(parse_quote!(#[serde(default)]));
        }
    }
    let transforms = take_transforms(&mut input.fields)?;
    if transforms.is_empty() {
        return Ok(quote! {
            #[derive(::openrust::validation::__private::serde::Deserialize, ::openrust::validation::Validate)]
            #serde_crate
            #input
        });
    }
    expand_transformed_input(input, serde_crate, transforms)
}

pub(super) fn expand_query(mut input: ItemStruct) -> syn::Result<TokenStream> {
    let Fields::Named(fields) = &mut input.fields else {
        return Err(Error::new_spanned(input, "query 需要具名字段结构体"));
    };
    let name = &input.ident;
    let rename_all = input_name(&input.attrs, "rename_all")?;
    let container_serde = serde_attributes(&input.attrs)?;
    let container_default = container_serde
        .iter()
        .any(|attribute| attribute.path().is_ident("default"));
    let deny_unknown_fields = container_serde
        .iter()
        .any(|attribute| attribute.path().is_ident("deny_unknown_fields"));
    let mut lenient = Vec::new();
    let mut defaults = Vec::new();
    let mut known_parameters = Vec::new();
    for field in &mut fields.named {
        let ident = field.ident.as_ref().expect("named struct field");
        let field_name = decoded_field_name(field, rename_all.as_ref())?;
        let field_serde = serde_attributes(&field.attrs)?;
        let cfg: Vec<_> = field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("cfg"))
            .cloned()
            .collect();
        if deny_unknown_fields
            && !field_serde.iter().any(|attribute| {
                let path = attribute.path();
                path.is_ident("flatten")
                    || path.is_ident("skip")
                    || path.is_ident("skip_deserializing")
            })
        {
            let aliases = field_aliases(&field_serde, &field_name)?;
            known_parameters.push(quote!(#(#cfg)* &[#field_name, #(#aliases),*]));
        }
        let serde_default = field_serde
            .iter()
            .any(|attribute| attribute.path().is_ident("default"));
        let mut attributes = field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("default"));
        if let Some(default) = attributes.next() {
            if serde_default || attributes.next().is_some() {
                return Err(Error::new_spanned(default, "查询字段只能声明一次默认值"));
            }
            let replacement = match &default.meta {
                Meta::Path(_) => parse_quote!(#[serde(default)]),
                Meta::NameValue(default) => {
                    if !input.generics.params.is_empty() {
                        return Err(Error::new_spanned(
                            &default.value,
                            "泛型查询使用 serde(default = \"函数\") 声明默认值",
                        ));
                    }
                    let method = generated_field_method("__query_default", ident);
                    let method_path = LitStr::new(&format!("{name}::{method}"), ident.span());
                    let value = &default.value;
                    let ty = &field.ty;
                    defaults.push(quote! {
                        #(#cfg)*
                        fn #method() -> #ty { #value }
                    });
                    parse_quote!(#[serde(default = #method_path)])
                }
                Meta::List(_) => {
                    return Err(Error::new_spanned(
                        default,
                        "使用 #[default] 或 #[default = 表达式]",
                    ));
                }
            };
            lenient.push(quote!(#(#cfg)* #field_name));
            field
                .attrs
                .retain(|attribute| !attribute.path().is_ident("default"));
            field.attrs.push(replacement);
        } else if serde_default
            || container_default
            || is_optional(&field.ty)
            || first_generic(&field.ty, "Sometimes").is_some()
        {
            lenient.push(quote!(#(#cfg)* #field_name));
        }
    }
    let mut generics = input.generics.clone();
    generics.make_where_clause().predicates.push(parse_quote!(
        Self: ::openrust::validation::__private::serde::de::DeserializeOwned + ::openrust::validation::Validate
    ));
    let (implementation, application, constraints) = generics.split_for_impl();
    let cfg = input
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("cfg"));
    let default_functions = (!defaults.is_empty()).then(|| {
        quote! {
            impl #name {
                #(#defaults)*
            }
        }
    });
    let empty_parameters = deny_unknown_fields.then(|| {
        quote! {
            fn drops_empty_parameter(name: &str) -> bool {
                let known: &[&[&str]] = &[#(#known_parameters),*];
                known.iter().any(|names| names.contains(&name))
            }
        }
    });
    let query_impl = quote! {
        #(#cfg)*
        const _: () = {
            #default_functions
            impl #implementation ::openrust::validation::QueryInput for #name #application #constraints {
                fn lenient_fields() -> &'static [&'static str] { &[#(#lenient),*] }
                #empty_parameters
            }
        };
    };
    let definition = expand_input(input, None)?;
    Ok(quote! { #definition #query_impl })
}

fn take_transforms(fields: &mut Fields) -> syn::Result<Vec<TokenStream>> {
    let Fields::Named(fields) = fields else {
        return Err(Error::new_spanned(fields, "input 需要具名字段结构体"));
    };
    let mut transforms = Vec::new();
    for field in &mut fields.named {
        let mut attributes = field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("transform"));
        let Some(attribute) = attributes.next() else {
            continue;
        };
        if let Some(duplicate) = attributes.next() {
            return Err(Error::new_spanned(duplicate, "字段只能声明一次 transform"));
        }
        let mode = attribute.parse_args::<syn::Ident>()?;
        let direction = transform_direction(&mode)?;
        if serde_attributes(&field.attrs)?.iter().any(|attribute| {
            attribute.path().is_ident("skip") || attribute.path().is_ident("skip_deserializing")
        }) {
            return Err(Error::new_spanned(
                attribute,
                "跳过输入的字段不能声明 transform",
            ));
        }
        let member = field.ident.as_ref().expect("named struct field");
        let cfg = field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("cfg"));
        transforms.push(quote! {
            #(#cfg)*
            ::openrust::validation::TransformText::transform_text(
                &mut value.#member, ::openrust::validation::TextTransform::#direction,
            );
        });
        field
            .attrs
            .retain(|attr| !attr.path().is_ident("transform"));
        field
            .attrs
            .push(parse_quote!(#[__openrust_transform(#mode)]));
    }
    Ok(transforms)
}

fn transform_direction(mode: &syn::Ident) -> syn::Result<TokenStream> {
    match mode.to_string().as_str() {
        "lowercase" => Ok(quote!(Lowercase)),
        "uppercase" => Ok(quote!(Uppercase)),
        _ => Err(Error::new_spanned(
            mode,
            "transform 支持 lowercase 或 uppercase",
        )),
    }
}

fn expand_transformed_input(
    input: ItemStruct,
    serde_crate: Option<TokenStream>,
    transforms: Vec<TokenStream>,
) -> syn::Result<TokenStream> {
    let name = &input.ident;
    let source_generics = &input.generics;
    let (_, type_generics, source_where) = source_generics.split_for_impl();
    let (bounds, serde_bound) = transformed_input_bounds(&input)?;
    let mut decoder_generics = source_generics.clone();
    decoder_generics.params.insert(0, parse_quote!('de));
    decoder_generics
        .make_where_clause()
        .predicates
        .extend(bounds);
    for parameter in source_generics.lifetimes() {
        let lifetime = &parameter.lifetime;
        decoder_generics
            .make_where_clause()
            .predicates
            .push(parse_quote!('de: #lifetime));
    }
    let (decoder_impl, _, decoder_where) = decoder_generics.split_for_impl();
    let remote = LitStr::new(&name.to_string(), name.span());
    let container_serde = input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("serde"));
    let cfg = input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    let mut fields = input.fields.clone();
    for field in &mut fields {
        field
            .attrs
            .retain(|attr| attr.path().is_ident("serde") || attr.path().is_ident("cfg"));
    }
    Ok(quote! {
        #[derive(::openrust::validation::Validate)]
        #serde_crate
        #input

        #(#cfg)*
        const _: () = {
            #[derive(::openrust::validation::__private::serde::Deserialize)]
            #serde_crate
            #[serde(remote = #remote)]
            #(#container_serde)*
            #serde_bound
            struct __InputDefinition #source_generics #source_where #fields

            impl #decoder_impl ::openrust::validation::__private::serde::Deserialize<'de>
                for #name #type_generics #decoder_where
            {
                fn deserialize<D>(deserializer: D) -> ::core::result::Result<Self, D::Error>
                where
                    D: ::openrust::validation::__private::serde::Deserializer<'de>,
                {
                    let mut value = __InputDefinition::deserialize(deserializer)?;
                    #(#transforms)*
                    Ok(value)
                }
            }
        };
    })
}

fn transformed_input_bounds(
    input: &ItemStruct,
) -> syn::Result<(Vec<syn::WherePredicate>, Option<TokenStream>)> {
    if input.generics.params.is_empty() {
        return Ok((Vec::new(), None));
    }
    let container = serde_attributes(&input.attrs)?;
    let explicit = deserialize_bound(&container)?;
    let mut inferred = Vec::new();
    let mut fields = Vec::new();
    if explicit.is_none() && has_bare_default(&container) {
        let name = &input.ident;
        let (_, arguments, _) = input.generics.split_for_impl();
        inferred.push(parse_quote!(#name #arguments: ::core::default::Default));
    }
    for field in &input.fields {
        let ty = &field.ty;
        let attrs = serde_attributes(&field.attrs)?;
        let bound = deserialize_bound(&attrs)?;
        if bound.is_none() && explicit.is_none() {
            let skip = attrs.iter().any(|attr| {
                attr.path().is_ident("skip") || attr.path().is_ident("skip_deserializing")
            });
            let custom = attrs.iter().any(|attr| {
                attr.path().is_ident("deserialize_with") || attr.path().is_ident("with")
            });
            if !skip && !custom {
                let name = &input.ident;
                let receiver = syn::Ident::new("Self", name.span());
                if mentions_generic(quote!(#ty), &[name, &receiver]) {
                    // 递归字段由本实现解码，只从其类型参数引入约束。
                    for parameter in input.generics.type_params() {
                        let name = &parameter.ident;
                        if mentions_generic(quote!(#ty), &[name]) {
                            inferred.push(parse_quote!(
                                #name: ::openrust::validation::__private::serde::Deserialize<'de>
                            ));
                        }
                    }
                } else {
                    inferred.push(parse_quote!(
                        #ty: ::openrust::validation::__private::serde::Deserialize<'de>
                    ));
                }
            }
            if has_bare_default(&attrs)
                || (skip && !attrs.iter().any(|attr| attr.path().is_ident("default")))
            {
                inferred.push(parse_quote!(#ty: ::core::default::Default));
            }
        }
        fields.extend(bound.into_iter().flatten());
    }
    let serde_bound = explicit.is_none().then(|| {
        let bounds = LitStr::new(&quote!(#(#inferred),*).to_string(), input.ident.span());
        quote!(#[serde(bound(deserialize = #bounds))])
    });
    fields.extend(explicit.unwrap_or(inferred));
    for field in &input.fields {
        if field
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident("__openrust_transform"))
        {
            let ty = &field.ty;
            fields.push(parse_quote!(#ty: ::openrust::validation::TransformText));
        }
    }
    Ok((fields, serde_bound))
}

fn has_bare_default(attrs: &[Meta]) -> bool {
    attrs
        .iter()
        .any(|attr| matches!(attr, Meta::Path(path) if path.is_ident("default")))
}

fn custom_decoder(serde: &[Meta]) -> syn::Result<Option<syn::ExprPath>> {
    for attr in serde {
        let Meta::NameValue(value) = attr else {
            continue;
        };
        let module = attr.path().is_ident("with");
        if module || attr.path().is_ident("deserialize_with") {
            let Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(path),
                ..
            }) = &value.value
            else {
                return Err(Error::new_spanned(
                    &value.value,
                    "请用字符串声明 Serde 解码路径",
                ));
            };
            let mut decoder = path.parse::<syn::ExprPath>()?;
            if module {
                decoder.path.segments.push(parse_quote!(deserialize));
            }
            return Ok(Some(decoder));
        }
    }
    Ok(None)
}

fn deserialize_bound(attrs: &[Meta]) -> syn::Result<Option<Vec<syn::WherePredicate>>> {
    for attribute in attrs.iter().filter(|attr| attr.path().is_ident("bound")) {
        let bound = match attribute {
            Meta::NameValue(bound) => bound.value.clone(),
            Meta::List(bound) => {
                let options =
                    bound.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                let Some(Meta::NameValue(deserialize)) = options
                    .into_iter()
                    .find(|option| option.path().is_ident("deserialize"))
                else {
                    continue;
                };
                deserialize.value
            }
            _ => return Err(Error::new_spanned(attribute, "serde bound 需要字符串")),
        };
        let Expr::Lit(bound) = bound else {
            return Err(Error::new_spanned(bound, "serde bound 需要字符串"));
        };
        let Lit::Str(bound) = bound.lit else {
            return Err(Error::new_spanned(bound, "serde bound 需要字符串"));
        };
        return bound
            .parse_with(Punctuated::<syn::WherePredicate, Token![,]>::parse_terminated)
            .map(|bounds| Some(bounds.into_iter().collect()));
    }
    Ok(None)
}

pub(super) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let Data::Struct(structure) = &input.data else {
        return Err(Error::new_spanned(input, "Validate 需要具名字段结构体"));
    };
    let Fields::Named(fields) = &structure.fields else {
        return Err(Error::new_spanned(input, "Validate 需要具名字段结构体"));
    };
    let mut form: Option<LitStr> = None;
    let mut authorization = None;
    let mut inspect_decode = false;
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("validate"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("__inspect_decode") {
                inspect_decode = true;
                return Ok(());
            }
            let authorization_method = if meta.path.is_ident("anyone") {
                Some(FormAuthorization::Anyone)
            } else if meta.path.is_ident("authenticated") {
                Some(FormAuthorization::Authenticated)
            } else if meta.path.is_ident("authorize") {
                Some(FormAuthorization::parse(&meta)?)
            } else {
                None
            };
            if let Some(method) = authorization_method {
                if authorization.is_some() {
                    return Err(meta.error("只能声明一种提交授权"));
                }
                authorization = Some(method);
                return Ok(());
            }
            if !meta.path.is_ident("form") || form.is_some() {
                return Err(meta.error("结构体支持 form、anyone、authenticated 或 authorize(...)"));
            }
            let value = meta.value()?.parse::<LitStr>()?;
            if value.value().trim().is_empty() {
                return Err(Error::new(value.span(), "表单名不能为空"));
            }
            form = Some(value);
            Ok(())
        })?;
    }
    let mut generics = input.generics.clone();
    let generic_names: Vec<_> = input
        .generics
        .params
        .iter()
        .map(|parameter| match parameter {
            syn::GenericParam::Lifetime(parameter) => &parameter.lifetime.ident,
            syn::GenericParam::Type(parameter) => &parameter.ident,
            syn::GenericParam::Const(parameter) => &parameter.ident,
        })
        .collect();
    let rename_all = input_name(&input.attrs, "rename_all")?;
    let mut rules = Vec::new();
    let mut data = Vec::new();
    let mut json_fields = Vec::new();
    let mut presentations = Vec::new();
    let mut upload_targets = Vec::new();
    let mut decimal_targets = Vec::new();
    let mut input_number_targets = Vec::new();
    let mut upload_projections = Vec::new();
    let mut inspections = Vec::new();
    let mut normalization = Vec::new();
    let mut secrets = Vec::new();
    let mut aliases_by_field = Vec::new();
    let mut field_methods = Vec::new();
    let mut condition_fields = Vec::new();
    let mut confirmation_fields = Vec::new();
    let mut flattened = false;
    let container_serde = serde_attributes(&input.attrs)?;
    let has_default = container_serde
        .iter()
        .any(|attr| attr.path().is_ident("default"));
    let inspect_order = inspect_decode
        && !container_serde.iter().any(|attr| {
            ["from", "try_from", "transparent"]
                .iter()
                .any(|name| attr.path().is_ident(name))
        });
    for field in &fields.named {
        let ident = field.ident.as_ref().expect("named struct field");
        let name = decoded_field_name(field, rename_all.as_ref())?;
        let ty = &field.ty;
        let serde = serde_attributes(&field.attrs)?;
        flattened |= serde.iter().any(|attr| attr.path().is_ident("flatten"));
        let aliases = field_aliases(&serde, &name)?;
        let transform = field
            .attrs
            .iter()
            .find(|attribute| attribute.path().is_ident("__openrust_transform"))
            .map(|attribute| transform_direction(&attribute.parse_args()?))
            .transpose()?;
        if transform.is_some() && mentions_generic(quote!(#ty), &generic_names) {
            generics.make_where_clause().predicates.push(parse_quote!(
                #ty: ::openrust::validation::__private::serde::de::DeserializeOwned
                    + ::openrust::validation::TransformText
                    + ::openrust::validation::__private::Serialize
            ));
        }
        let (confirmation_trait, confirmation_call) =
            match &transform {
                Some(transform) => (
                    quote!(ConfirmationRule),
                    quote!(field.transformed_confirmation(
                        ::openrust::validation::TextTransform::#transform,
                        field.is_confirmation_set(),
                    )),
                ),
                None => (
                    quote!(PlainConfirmationRule as _, ProjectedConfirmation),
                    quote!(field.projected_confirmation(
                        field.typed_confirmation(field.is_confirmation_set())
                    )),
                ),
            };
        let confirmation = quote! {{
            use ::openrust::validation::__private::{
                ConfirmationCollection as _, #confirmation_trait as _, FieldInput, StructuredField as _, ScalarField as _,
            };
            let field = &FieldInput::<#ty>::NEW;
            field.confirmation_order(#confirmation_call)
        }};
        let can_inspect = !serde.iter().any(|attr| {
            [
                "flatten",
                "skip",
                "skip_deserializing",
                "deserialize_with",
                "with",
            ]
            .iter()
            .any(|name| attr.path().is_ident(name))
        });
        let accepts_field = !serde.iter().any(|attr| {
            ["flatten", "skip", "skip_deserializing"]
                .iter()
                .any(|name| attr.path().is_ident(name))
        });
        if inspect_decode && accepts_field {
            if !aliases.is_empty() {
                aliases_by_field.push(quote!((#name, &[#(#aliases),*])));
            }
            let child = if can_inspect {
                quote!(|value, aliases| {
                    (&::openrust::validation::__private::FieldInput::<#ty>::NEW).normalize_child_aliases(value, aliases);
                })
            } else {
                quote!(|_, _| {})
            };
            if transform.is_some() {
                normalization.push(quote!(aliases.field_confirmation(#name, #confirmation);));
            } else {
                normalization.push(quote! {
                    if aliases.records_plain_confirmations() {
                        aliases.field_confirmation(#name, #confirmation);
                    }
                });
            }
            normalization.push(quote! {
                (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                    .register_comparison(aliases, #name);
                aliases.field(input, #name, &[#(#aliases),*], #child);
            });
        }
        if inspect_decode && accepts_field {
            let default = has_default || serde.iter().any(|attr| attr.path().is_ident("default"));
            if can_inspect {
                let children = probe_children(ty);
                inspections.push(quote! {
                    (&::openrust::validation::__private::DecodeField::<#ty>::NEW)
                        .inspect(input, probe, #name, &[#(#aliases),*], #default, #children);
                });
            } else if let Some(decoder) = custom_decoder(&serde)? {
                inspections.push(quote! {
                    probe.custom_field(
                        input, #name, &[#(#aliases),*], #default,
                        (
                            |source| #decoder(source).map(|_: #ty| ()),
                            |source| #decoder(source).map(|_: #ty| ()),
                        ),
                        |source| #decoder(source).map(|_: #ty| ()),
                    );
                });
            }
        }
        let type_tokens = quote!(#ty);
        let mut declared = Vec::new();
        let mut each = Vec::new();
        let mut label = None;
        let mut invalid = None;
        let mut item_presentations = Vec::new();
        let sometimes = first_generic(&field.ty, "Sometimes");
        let mut nested = false;
        let mut password = false;
        let mut password_item_depths = Vec::new();
        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("validate"))
        {
            if matches!(attr.meta, Meta::Path(_)) {
                if nested {
                    return Err(Error::new_spanned(attr, "只需声明一次嵌套验证"));
                }
                nested = true;
                continue;
            }
            let mut has_declaration = false;
            let entries = normalize_validation_entries(attr.meta.require_list()?.tokens.clone())?;
            syn::meta::parser(|meta| {
                has_declaration = true;
                if meta.path.is_ident("label") {
                    if label.is_some() {
                        return Err(meta.error("字段只能声明一个标签"));
                    }
                    label = Some(meta.value()?.parse::<LitStr>()?);
                } else if meta.path.is_ident("invalid") {
                    if invalid.is_some() {
                        return Err(meta.error("字段只能声明一个类型错误提示"));
                    }
                    invalid = Some(meta.value()?.parse::<LitStr>()?);
                } else if meta.path.is_ident("each") {
                    let declaration = each_rule(meta, &type_tokens, ident)?;
                    each.push(declaration.rule);
                    password_item_depths.extend(declaration.password_depths);
                    item_presentations.extend(declaration.presentations);
                } else if meta.path.is_ident("confirmed") {
                    if transform.is_none() && mentions_generic(type_tokens.clone(), &generic_names)
                    {
                        generics.make_where_clause().predicates.push(parse_quote!(
                            #ty: ::openrust::validation::__private::serde::de::DeserializeOwned
                                + ::openrust::validation::__private::Serialize
                        ));
                    }
                    declared.push(confirmation.clone());
                } else {
                    password |=
                        meta.path.is_ident("password") || meta.path.is_ident("current_password");
                    declared.push(declared_rule(meta, &type_tokens, ident, true)?);
                }
                Ok(())
            })
            .parse2(entries)?;
            if !has_declaration {
                return Err(Error::new_spanned(attr, "请为字段声明验证规则"));
            }
        }
        if accepts_field {
            decimal_targets.push(quote! {
                #name #(| #aliases)* => (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                    .accepts_child_decimal(rest),
            });
            input_number_targets.push(quote! {
                #name #(| #aliases)* => (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                    .accepts_child_input_number(rest),
            });
            upload_targets.push(quote! {
                #name #(| #aliases)* => (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                    .accepts_child_upload(rest),
            });
            secrets.push(quote! {
                paths.field(input, #name, &[#(#aliases),*], #password, |value, paths| {
                    (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                        .inspect_child_secrets(value, paths);
                    #(paths.declared_items(value, #password_item_depths);)*
                });
            });
        }
        let implicit_invalid = invalid
            .as_ref()
            .map_or_else(|| quote!(None), |template| quote!(Some(#template)));
        if let Some(invalid) = invalid {
            item_presentations.push(InputMessage {
                depth: 0,
                label: label.clone(),
                invalid,
            });
        }
        let mut depths = std::collections::BTreeSet::new();
        for presentation in &item_presentations {
            if !depths.insert(presentation.depth) {
                return Err(Error::new_spanned(
                    &presentation.invalid,
                    "同一级元素只能声明一个类型错误提示",
                ));
            }
        }
        let label =
            label.map(|label| quote!(::openrust::validation::__private::display_label(#label),));
        declared.extend(each);
        let projected = if nested {
            generics.make_where_clause().predicates.push(parse_quote!(
                #ty: ::openrust::validation::__private::NestedInput
            ));
            quote!(::openrust::validation::__private::NestedInput::nested_value(&self.#ident)?)
        } else {
            if mentions_generic(quote!(#ty), &generic_names) {
                generics.make_where_clause().predicates.push(parse_quote!(
                    #ty: ::openrust::validation::__private::Serialize
                ));
            }
            quote!((&::openrust::validation::__private::FieldInput::<#ty>::NEW).field_value(&self.#ident)?)
        };
        let nullable = (is_optional(&field.ty) || sometimes.is_some_and(is_optional))
            .then(|| quote!(::openrust::validation::Rule::nullable(),));
        let skip_missing = sometimes.map(|_| quote!(::openrust::validation::Rule::sometimes(),));
        let child = if nested {
            quote!(Some(::openrust::validation::__private::nested_rule::<#ty>()))
        } else {
            quote!((&::openrust::validation::__private::FieldInput::<#ty>::NEW).child_rule())
        };
        let child_presentation = if nested {
            quote!(<#ty as ::openrust::validation::__private::NestedInput>::nested_presentation(rest))
        } else {
            quote!((&::openrust::validation::__private::FieldInput::<#ty>::NEW).child_presentation(rest))
        };
        let shape = item_presentations.iter().map(InputMessage::match_depth);
        presentations.push(quote! {
            #name #(| #aliases)* => match rest.len() {
                #(#shape)*
                _ => #child_presentation,
            },
        });
        let mut field_path = String::new();
        for character in name.chars() {
            if matches!(character, '.' | '*' | '\\') {
                field_path.push('\\');
            }
            field_path.push(character);
        }
        if accepts_field {
            confirmation_fields.push(quote! {
                if let Some(child) = value.get_mut(#name) {
                    (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                        .order_child_confirmation(child);
                }
            });
            condition_fields.push(quote! {
                let actual_value = actual.get(#name).unwrap_or(&::openrust::validation::Value::Null);
                let expected_value = expected.get(#name).unwrap_or(&::openrust::validation::Value::Null);
                let field = ::openrust::validation::__private::FieldNav::<#ty>::NEW;
                let matches = if let Some(compare) = (&field).json_condition_matcher() {
                    compare(actual_value, expected_value)
                } else {
                    field.matches_field(actual_value, expected_value)
                };
                if !matches {
                    return false;
                }
            });
            let method = validation_field_method(ident);
            field_methods.push(quote! {
                pub fn #method(
                    self,
                    path: &mut ::std::vec::Vec<&'static str>,
                ) -> ::openrust::validation::__private::FieldNav<#ty> {
                    path.push(#field_path);
                    ::openrust::validation::__private::FieldNav::NEW
                }
            });
        }
        rules.push(quote! {
            let rules = {
                let field_rules = [#(#declared),*];
                let child = ::openrust::validation::__private::declared_child_rule(
                    #child, &field_rules, #can_inspect, #implicit_invalid,
                );
                let labels = [#label];
                if child.is_none() && field_rules.is_empty() && labels.is_empty() {
                    rules
                } else {
                    let flags = [#skip_missing #nullable];
                    let has_rules = child.is_some() || !field_rules.is_empty();
                    rules.field(#field_path, flags.into_iter().filter(|_| has_rules)
                        .chain(field_rules).chain(child).chain(labels))?
                }
            };
        });
        upload_projections.push(quote! {
            if let Some(index) = (&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                .project_child_uploads(&self.#ident, files)
            {
                indices.insert(#name.to_owned(), index);
            }
        });
        let insert = quote! {
            let value = match (&&&::openrust::validation::__private::FieldInput::<#ty>::NEW)
                .json_projection(&self.#ident)
            {
                Some(json) => json,
                None => #projected,
            };
            if let Some(value) = value {
                data.insert(#name.to_owned(), value);
            }
        };
        let inspect_field_order = inspect_order && can_inspect;
        let collect = quote! {
            let field = &::openrust::validation::__private::FieldInput::<#ty>::NEW;
            paths.under_input_field(#name, #inspect_field_order, |paths| {
                if let Some(matcher) = (&&field).json_matcher() {
                    paths.include_current(matcher);
                } else {
                    field.collect_child_json_fields(&self.#ident, paths);
                }
            });
        };
        // 可选字段的 None 表示缺失，其他类型仍可投影为明确的 null。
        let if_projected = |tokens| {
            if sometimes.is_some() {
                quote!(if !self.#ident.is_missing() { #tokens })
            } else if is_optional(ty) {
                quote!(if self.#ident.is_some() { #tokens })
            } else {
                tokens
            }
        };
        data.push(if_projected(insert));
        json_fields.push(if_projected(collect));
    }
    let name = input.ident;
    let (implementation, application, constraints) = generics.split_for_impl();
    let condition = (!flattened).then(|| {
        let compare = if condition_fields.is_empty() {
            quote!(actual.is_object() && expected.is_object())
        } else {
            quote! {
                use ::openrust::validation::__private::{ConditionField as _, JsonConditionField as _};
                let (Some(actual), Some(expected)) = (actual.as_object(), expected.as_object()) else {
                    return false;
                };
                #(#condition_fields)*
                true
            }
        };
        quote! {
            impl #implementation ::openrust::validation::__private::ConditionOperand
                for #name #application #constraints
            {
                fn matches(
                    actual: &::openrust::validation::Value,
                    expected: &::openrust::validation::Value,
                ) -> bool {
                    #compare
                }
            }
        }
    });
    let form = form.map(|form| quote!(fn form() -> &'static str { #form }));
    let inspect = (!inspections.is_empty()).then(|| quote! {
        fn inspect_input(
            input: &::openrust::validation::__private::Map<String, ::openrust::validation::Value>,
            probe: &mut ::openrust::validation::__private::InputProbe,
        ) {
            use ::openrust::validation::__private::{CheckField as _, InspectChildren as _};
            #(#inspections)*
        }
    });
    let request_validation = authorization.map(|method| {
        let authorize = method.authorize();
        quote! {
            impl #implementation ::openrust::validation::ValidatesRequest for #name #application #constraints {
                async fn authorize(request: &mut ::openrust::http::Request) -> Result<bool, ::openrust::http::HttpError> {
                    #authorize
                    Ok(true)
                }
            }
        }
    });
    let normalize = (!normalization.is_empty()).then(|| quote! {
        fn normalize_input_aliases(
            input: &mut ::openrust::validation::__private::Map<String, ::openrust::validation::Value>,
            aliases: &mut ::openrust::validation::__private::InputAliases,
        ) {
            use ::openrust::validation::__private::InspectChildren as _;
            #(#normalization)*
        }

        fn input_aliases() -> &'static [(&'static str, &'static [&'static str])] {
            &[#(#aliases_by_field),*]
        }
    });
    let inspect_secrets = (!secrets.is_empty()).then(|| quote! {
        fn inspect_input_secrets(
            input: &::openrust::validation::__private::Map<String, ::openrust::validation::Value>,
            paths: &mut ::openrust::validation::__private::SecretPaths,
        ) {
            use ::openrust::validation::__private::InspectChildren as _;
            #(#secrets)*
        }
    });
    let visibility = &input.vis;
    Ok(quote! {
        const _: () = {
            #visibility struct InputFields<T>(::core::marker::PhantomData<fn() -> T>);
            impl #implementation InputFields<#name #application> #constraints {
                #(#field_methods)*
            }
            impl #implementation ::openrust::validation::__private::ValidateFields
                for #name #application #constraints
            {
                type Fields = InputFields<Self>;

                fn fields() -> Self::Fields {
                    InputFields(::core::marker::PhantomData)
                }
            }
        };

        #condition

        impl #implementation ::openrust::validation::Validate for #name #application #constraints {
            fn declared_rules() -> ::openrust::validation::ValidationResult<::openrust::validation::RuleSet> {
                use ::openrust::validation::__private::{ScalarField as _, StructuredField as _};
                let rules = ::openrust::validation::RuleSet::new();
                #(#rules)*
                Ok(rules)
            }

            #form
            #inspect
            #normalize
            #inspect_secrets

            fn project_uploads(&self, files: &mut ::openrust::validation::__private::ProjectedUploads)
                -> Option<::openrust::validation::Value>
            {
                use ::openrust::validation::__private::{ScalarField as _, StructuredField as _};
                let mut indices = ::openrust::validation::__private::Map::new();
                #(#upload_projections)*
                (!indices.is_empty()).then_some(::openrust::validation::Value::Object(indices))
            }

            fn accepts_upload(path: &[String]) -> bool {
                use ::openrust::validation::__private::InspectChildren as _;
                let Some((field, rest)) = path.split_first() else {
                    return false;
                };
                match field.as_str() {
                    #(#upload_targets)*
                    _ => false,
                }
            }

            fn accepts_decimal(path: &[String]) -> bool {
                use ::openrust::validation::__private::InspectChildren as _;
                let Some((field, rest)) = path.split_first() else {
                    return false;
                };
                match field.as_str() {
                    #(#decimal_targets)*
                    _ => false,
                }
            }

            fn accepts_input_number(path: &[String]) -> bool {
                use ::openrust::validation::__private::InspectChildren as _;
                let Some((field, rest)) = path.split_first() else {
                    return false;
                };
                match field.as_str() {
                    #(#input_number_targets)*
                    _ => false,
                }
            }

            fn input_presentation(path: &[String]) -> Option<::openrust::validation::__private::InputPresentation> {
                use ::openrust::validation::__private::{ScalarField as _, StructuredField as _};
                let (field, rest) = path.split_first()?;
                match field.as_str() {
                    #(#presentations)*
                    _ => None,
                }
            }

            fn project_set_items(&self, paths: &mut ::openrust::validation::__private::JsonProjectionPaths) {
                ::openrust::validation::__private::NestedInput::collect_json_fields(self, paths);
            }

            fn validation_data(&self) -> ::openrust::validation::ValidationResult<::openrust::validation::Data> {
                use ::openrust::validation::__private::{ProjectJsonField as _, ScalarField as _, StructuredField as _};
                let mut data = ::openrust::validation::__private::Map::new();
                #(#data)*
                let mut paths = ::openrust::validation::__private::JsonProjectionPaths::default();
                ::openrust::validation::__private::NestedInput::collect_json_fields(self, &mut paths);
                Ok(::openrust::validation::Data::new(::openrust::validation::Value::Object(data))?
                    .with_json_projection(paths))
            }

            fn recovered_validation_data(&self) -> ::core::option::Option<::openrust::validation::Data> {
                <Self as ::openrust::validation::Validate>::validation_data(self).ok()
            }
        }
        impl #implementation ::openrust::validation::__private::InputShape for #name #application #constraints {
            fn inspect_secrets(
                value: Option<&::openrust::validation::Value>,
                paths: &mut ::openrust::validation::__private::SecretPaths,
            ) {
                <Self as ::openrust::validation::__private::NestedInput>::inspect_secrets(value, paths);
            }
        }

        impl #implementation ::openrust::validation::__private::NestedInput for #name #application #constraints {
            const NORMALIZE_COMPARISON: bool = true;

            fn order_confirmation(value: &mut ::openrust::validation::Value) {
                use ::openrust::validation::__private::InspectChildren as _;
                #(#confirmation_fields)*
            }

            fn collect_json_fields(&self, paths: &mut ::openrust::validation::__private::JsonProjectionPaths) {
                use ::openrust::validation::__private::{ProjectJsonField as _, ScalarField as _, StructuredField as _};
                #(#json_fields)*
            }

            fn project_uploads(&self, files: &mut ::openrust::validation::__private::ProjectedUploads)
                -> Option<::openrust::validation::Value>
            {
                <Self as ::openrust::validation::Validate>::project_uploads(self, files)
            }

            fn accepts_upload(path: &[String]) -> bool {
                <Self as ::openrust::validation::Validate>::accepts_upload(path)
            }

            fn accepts_decimal(path: &[String]) -> bool {
                <Self as ::openrust::validation::Validate>::accepts_decimal(path)
            }

            fn accepts_input_number(path: &[String]) -> bool {
                <Self as ::openrust::validation::Validate>::accepts_input_number(path)
            }

            fn inspect_secrets(value: Option<&::openrust::validation::Value>, paths: &mut ::openrust::validation::__private::SecretPaths) {
                if let Some(fields) = value.and_then(::openrust::validation::Value::as_object) {
                    <Self as ::openrust::validation::Validate>::inspect_input_secrets(fields, paths);
                }
            }
            fn normalize_nested_aliases(value: &mut ::openrust::validation::Value, aliases: &mut ::openrust::validation::__private::InputAliases) {
                if let Some(fields) = value.as_object_mut() {
                    <Self as ::openrust::validation::Validate>::normalize_input_aliases(fields, aliases);
                }
            }
            fn inspect_nested(value: &::openrust::validation::Value, probe: &mut ::openrust::validation::__private::InputProbe) {
                if let Some(fields) = value.as_object() {
                    <Self as ::openrust::validation::Validate>::inspect_input(fields, probe);
                }
            }
            fn nested_presentation(path: &[String]) -> Option<::openrust::validation::__private::InputPresentation> {
                <Self as ::openrust::validation::Validate>::input_presentation(path)
            }
            fn nested_rules() -> ::openrust::validation::ValidationResult<::openrust::validation::RuleSet> {
                <Self as ::openrust::validation::Validate>::declared_rules()
            }

            fn nested_value(&self) -> ::openrust::validation::ValidationResult<::core::option::Option<::openrust::validation::Value>> {
                let data = <Self as ::openrust::validation::Validate>::validation_data(self)?;
                Ok(Some(::openrust::validation::__private::data_value(data)))
            }
        }
        #request_validation
    })
}

enum FormAuthorization {
    Anyone,
    Authenticated,
    Policy {
        method: syn::Path,
        parameters: Vec<LitStr>,
    },
}

impl FormAuthorization {
    fn parse(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<Self> {
        let content;
        syn::parenthesized!(content in meta.input);
        let method = content.parse()?;
        let mut parameters = Vec::new();
        while !content.is_empty() {
            content.parse::<Token![,]>()?;
            if content.is_empty() {
                break;
            }
            let route = content.parse::<syn::Ident>()?;
            if route != "route" || parameters.len() == 3 {
                return Err(Error::new_spanned(
                    route,
                    "策略最多接收三个 route(路由参数名)",
                ));
            }
            let parameter;
            syn::parenthesized!(parameter in content);
            parameters.push(parameter.parse::<LitStr>()?);
            if !parameter.is_empty() {
                return Err(parameter.error("route 只接收一个参数名称"));
            }
        }
        Ok(Self::Policy { method, parameters })
    }

    fn authorize(self) -> TokenStream {
        match self {
            Self::Anyone => quote!(let _ = request;),
            Self::Authenticated => quote! {
                ::openrust::auth::__authenticated(request).await?;
            },
            Self::Policy { method, parameters } => {
                let bindings: Vec<_> = (0..parameters.len())
                    .map(|index| format_ident!("__policy_model_{index}"))
                    .collect();
                let arguments = match bindings.as_slice() {
                    [] => quote!(()),
                    [binding] => quote!(&*#binding),
                    _ => quote!((#(&*#bindings),*)),
                };
                let setup = match bindings.as_slice() {
                    [] => TokenStream::new(),
                    [binding] => quote! {
                        let #binding = ::openrust::auth::policy_method::policy_route_record(#method);
                    },
                    [_, _] => quote! {
                        let (#(#bindings),*) =
                            ::openrust::auth::policy_method::policy_route_records_2(#method);
                    },
                    _ => quote! {
                        let (#(#bindings),*) =
                            ::openrust::auth::policy_method::policy_route_records_3(#method);
                    },
                };
                let resolver = (!bindings.is_empty()).then(|| {
                    quote! {
                        use ::openrust::auth::policy_method::ResolveRouteRecord as _;
                    }
                });
                quote! {
                    #resolver
                    #setup
                    #(let #bindings = (&#bindings).resolve(request, #parameters).await?;)*
                    request.authorize(#method, #arguments).await?;
                }
            }
        }
    }
}

struct InputMessage {
    depth: usize,
    label: Option<LitStr>,
    invalid: LitStr,
}

impl InputMessage {
    fn match_depth(&self) -> TokenStream {
        let Self {
            depth,
            label,
            invalid,
        } = self;
        let label = label
            .as_ref()
            .map_or_else(|| quote!(None), |label| quote!(Some(#label)));
        quote!(#depth => Some(::openrust::validation::__private::InputPresentation {
            label: #label,
            invalid: #invalid,
        }),)
    }
}

struct EachDeclaration {
    rule: TokenStream,
    presentations: Vec<InputMessage>,
    password_depths: Vec<usize>,
}

fn each_rule(
    meta: syn::meta::ParseNestedMeta<'_>,
    ty: &TokenStream,
    field: &syn::Ident,
) -> syn::Result<EachDeclaration> {
    let mut items = Vec::new();
    let mut descendants = Vec::new();
    let mut presentations = Vec::new();
    let mut password_depths = Vec::new();
    let item_type = quote!(<#ty as ::openrust::validation::__private::CollectionInput>::Item);
    meta.parse_nested_meta(|item| {
        if item.path.is_ident("each") {
            let mut child = each_rule(item, &item_type, field)?;
            descendants.push(child.rule);
            for presentation in &mut child.presentations {
                presentation.depth += 1;
            }
            presentations.extend(child.presentations);
            password_depths.extend(child.password_depths.into_iter().map(|depth| depth + 1));
        } else {
            if item.path.is_ident("password") || item.path.is_ident("current_password") {
                password_depths.push(1);
            }
            items.push(declared_rule(item, &item_type, field, false)?);
        }
        Ok(())
    })?;
    if items.is_empty() && descendants.is_empty() {
        return Err(meta.error("each 至少需要一条规则"));
    }
    let mut label = None;
    let mut invalid = None;
    while let Some((name, value)) = validation_suffix(&meta)? {
        match name.to_string().as_str() {
            "label" if label.is_none() => label = Some(value),
            "invalid" if invalid.is_none() => invalid = Some(value),
            _ => {
                return Err(Error::new_spanned(
                    name,
                    "each 支持各声明一次 .label 和 .invalid",
                ));
            }
        }
    }
    if let Some(label) = &label {
        items.push(quote!(::openrust::validation::__private::display_label(#label)));
    }
    if let Some(invalid) = invalid {
        presentations.push(InputMessage {
            depth: 1,
            label,
            invalid,
        });
    }
    // 内层集合也先验证自身规则，再将规则展开到元素。
    items.extend(descendants);
    let rule = quote!(::openrust::validation::__private::each_rule(
        vec![#(#items),*]
    ));
    Ok(EachDeclaration {
        rule,
        presentations,
        password_depths,
    })
}

enum RuleFieldPath {
    Name(TokenStream),
    Typed(Vec<syn::Ident>),
}

impl RuleFieldPath {
    fn path(self) -> TokenStream {
        self.expression(|path, _| path)
    }

    fn expression(
        self,
        finish: impl FnOnce(TokenStream, Option<TokenStream>) -> TokenStream,
    ) -> TokenStream {
        match self {
            Self::Name(name) => finish(name, None),
            Self::Typed(fields) => {
                let steps = fields.iter().map(|field| {
                    let method = validation_field_method(field);
                    quote_spanned!(field.span()=>
                        let field = field.next().#method(&mut path);
                    )
                });
                let value = finish(quote!(path.join(".")), Some(quote!(field)));
                quote!({
                    let mut path = ::std::vec::Vec::new();
                    let field = ::openrust::validation::__private::FieldNav::<Self>::NEW;
                    #(#steps)*
                    let _ = &field;
                    #value
                })
            }
        }
    }
}

fn rule_field_path(
    input: syn::parse::ParseStream<'_>,
    on_struct: bool,
) -> syn::Result<RuleFieldPath> {
    if input.peek(LitStr) {
        let name = input.parse::<LitStr>()?;
        return Ok(RuleFieldPath::Name(quote!(#name)));
    }

    let mut fields = vec![input.call(syn::Ident::parse_any)?];
    while input.peek(Token![.]) {
        input.parse::<Token![.]>()?;
        fields.push(input.call(syn::Ident::parse_any)?);
    }
    if on_struct {
        Ok(RuleFieldPath::Typed(fields))
    } else {
        let name = fields
            .iter()
            .map(|field| field.unraw().to_string())
            .collect::<Vec<_>>()
            .join(".");
        Ok(RuleFieldPath::Name(quote!(#name)))
    }
}

fn validation_field_method(field: &syn::Ident) -> syn::Ident {
    generated_field_method("__field", field)
}

fn generated_field_method(prefix: &str, field: &syn::Ident) -> syn::Ident {
    let field_name = field.unraw().to_string();
    let stem = field_name.trim_start_matches('_');
    let leading = field_name.len() - stem.len();
    if leading == 0 {
        format_ident!("{prefix}_{stem}", span = field.span())
    } else {
        // 保留开头下划线的数量，避免 foo、_foo 和 __foo 共享生成的方法。
        format_ident!("{prefix}{leading}_{stem}", span = field.span())
    }
}

fn check_db_identifier(name: &LitStr) -> syn::Result<()> {
    let name_value = name.value();
    let mut segments = name_value.split('.');
    let valid = |segment: &str| {
        segment.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if !segments.next().is_some_and(valid)
        || !segments.next().is_none_or(valid)
        || segments.next().is_some()
    {
        return Err(Error::new_spanned(
            name,
            "请提供表名或列名，支持两段限定名称",
        ));
    }
    Ok(())
}

fn declared_unique_exclusion(
    input: Expr,
    column: Option<&syn::ExprPath>,
) -> syn::Result<TokenStream> {
    if matches!(&input, Expr::Path(path) if path.path.is_ident("user")) {
        return Ok(quote!(.ignore_user()));
    }
    let usage = || {
        Error::new_spanned(
            &input,
            "请指定 ignore = user、user(\"column\")、route(\"name\") 或 route::<Model>(\"name\")",
        )
    };
    let Expr::Call(call) = &input else {
        return Err(usage());
    };
    let Expr::Path(target) = call.func.as_ref() else {
        return Err(usage());
    };
    let Some(argument) = call.args.first().filter(|_| call.args.len() == 1) else {
        return Err(usage());
    };
    let Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(name),
        ..
    }) = argument
    else {
        return Err(usage());
    };
    if name.value().is_empty() {
        return Err(Error::new_spanned(name, "名称不能为空"));
    }
    if target.path.is_ident("user") {
        check_db_identifier(name)?;
        return Ok(quote!(.ignore_user().ignore_column(#name)));
    }
    if target.qself.is_none() && target.path.segments.len() == 1 {
        let segment = &target.path.segments[0];
        if segment.ident == "route" {
            if let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments
                && arguments.args.len() == 1
                && let Some(syn::GenericArgument::Type(model)) = arguments.args.first()
            {
                return Ok(quote!(.ignore_route::<#model>(#name)));
            }
            if matches!(segment.arguments, syn::PathArguments::None)
                && let Some(column) = column
            {
                return Ok(quote!(.ignore_route_of(#column, #name)));
            }
        }
    }
    Err(usage())
}

#[derive(Default)]
struct FilterRouteKeys {
    models: Vec<(syn::Type, LitStr)>,
    error: Option<Error>,
}

impl syn::visit_mut::VisitMut for FilterRouteKeys {
    fn visit_expr_mut(&mut self, expression: &mut Expr) {
        let Expr::Call(call) = expression else {
            return syn::visit_mut::visit_expr_mut(self, expression);
        };
        let Expr::Path(function) = call.func.as_ref() else {
            return syn::visit_mut::visit_expr_mut(self, expression);
        };
        if function.qself.is_some()
            || function.path.segments.len() != 1
            || function.path.segments[0].ident != "route"
        {
            return syn::visit_mut::visit_expr_mut(self, expression);
        }
        let model = match &function.path.segments[0].arguments {
            syn::PathArguments::AngleBracketed(arguments) if arguments.args.len() == 1 => {
                match arguments.args.first() {
                    Some(syn::GenericArgument::Type(model)) => Some(model),
                    _ => None,
                }
            }
            _ => None,
        };
        let parameter = match call.args.first() {
            Some(Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(name),
                ..
            })) if call.args.len() == 1 && !name.value().is_empty() => Some(name),
            _ => None,
        };
        let (Some(model), Some(parameter)) = (model, parameter) else {
            self.error.get_or_insert_with(|| {
                Error::new_spanned(
                    &*expression,
                    "路由过滤须声明已绑定的模型，如 route::<Project>(\"project\")",
                )
            });
            return;
        };
        let bound = filter_route_ident("bound", self.models.len());
        self.models.push((model.clone(), parameter.clone()));
        *expression = syn::parse_quote!(#bound);
    }
}

fn filter_route_ident(purpose: &str, index: usize) -> syn::Ident {
    format_ident!(
        "__openrust_filter_{purpose}_{index}",
        span = proc_macro2::Span::mixed_site()
    )
}

fn declared_database_filter(mut condition: Expr) -> syn::Result<TokenStream> {
    use syn::visit_mut::VisitMut as _;

    let mut routes = FilterRouteKeys::default();
    routes.visit_expr_mut(&mut condition);
    if let Some(error) = routes.error {
        return Err(error);
    }
    if routes.models.is_empty() {
        return Ok(quote!(.filter(#condition)));
    }
    let request = filter_route_ident("request", 0);
    let lookups = routes.models.iter().enumerate().map(|(index, (model, parameter))| {
        let pending = filter_route_ident("pending", index);
        quote!(let #pending = ::openrust::validation::__private::route_filter_key::<#model>(#request, #parameter);)
    });
    let bindings = (0..routes.models.len()).map(|index| {
        let bound = filter_route_ident("bound", index);
        let pending = filter_route_ident("pending", index);
        quote!(let #bound = #pending.await?;)
    });
    Ok(quote! {
        .filter_with_request(|#request| {
            #(#lookups)*
            ::std::boxed::Box::pin(async move {
                #(#bindings)*
                Ok(#condition)
            })
        })
    })
}

fn declared_password(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<TokenStream> {
    if !meta.input.peek(syn::token::Paren) {
        return Ok(quote!(::openrust::validation::Rule::password()));
    }
    let mut minimum = 8;
    let mut options = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    meta.parse_nested_meta(|option| {
        let ident = option
            .path
            .get_ident()
            .ok_or_else(|| option.error("需要密码规则选项"))?;
        let name = ident.to_string();
        if !seen.insert(name.clone()) {
            return Err(option.error("密码规则选项已声明"));
        }
        match name.as_str() {
            "min" | "max" => {
                let length: syn::LitInt = option.value()?.parse()?;
                let length = length.base10_parse::<usize>()?;
                if name == "min" {
                    minimum = length;
                } else {
                    options.push(quote!(.max(#length)));
                }
            }
            "letters" | "mixed_case" | "numbers" | "symbols" => {
                options.push(quote!(.#ident()));
            }
            _ => return Err(option.error("支持 min、max、letters、mixed_case、numbers 和 symbols")),
        }
        Ok(())
    })?;
    if seen.is_empty() {
        return Err(meta.error("需要至少一项密码规则设置，默认策略使用 password"));
    }
    Ok(quote!(::openrust::validation::Rule::from(
        ::openrust::validation::PasswordRule::min(#minimum) #(#options)*
    )))
}

fn declared_rule(
    meta: syn::meta::ParseNestedMeta<'_>,
    ty: &TokenStream,
    field: &syn::Ident,
    on_struct: bool,
) -> syn::Result<TokenStream> {
    let Some(rule) = meta.path.get_ident() else {
        return custom_rule(meta);
    };
    let expression = match rule.to_string().as_str() {
        "required" | "present" | "nullable" | "sometimes" | "string" | "integer" | "boolean"
        | "array" | "confirmed" | "list" | "alpha" | "alpha_num" | "alpha_dash" | "ascii"
        | "lowercase" | "uppercase" => {
            quote!(::openrust::validation::Rule::#rule())
        }
        "exists" | "unique" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let (table, model_column) = if content.peek(LitStr) {
                let table = content.parse::<LitStr>()?;
                check_db_identifier(&table)?;
                (Some(table), None)
            } else {
                (None, Some(content.parse::<syn::ExprPath>()?))
            };
            let mut column = None;
            let mut filter = None;
            let mut excluded = None;
            while !content.is_empty() {
                content.parse::<Token![,]>()?;
                if content.is_empty() {
                    break;
                }
                if table.is_some()
                    && column.is_none()
                    && filter.is_none()
                    && excluded.is_none()
                    && content.peek(LitStr)
                {
                    let name = content.parse::<LitStr>()?;
                    check_db_identifier(&name)?;
                    column = Some(name);
                } else {
                    let setting = content.parse::<syn::Ident>()?;
                    content.parse::<Token![=]>()?;
                    if setting == "filter" && filter.is_none() {
                        filter = Some(declared_database_filter(content.parse::<Expr>()?)?);
                    } else if setting == "ignore" && rule == "unique" && excluded.is_none() {
                        excluded = Some(declared_unique_exclusion(
                            content.parse()?,
                            model_column.as_ref(),
                        )?);
                    } else {
                        return Err(Error::new_spanned(setting, "不支持该选项或选项已声明"));
                    }
                }
            }
            let builder = if rule == "exists" {
                quote!(::openrust::validation::rules::Exists)
            } else {
                quote!(::openrust::validation::rules::Unique)
            };
            let lookup = if let Some(model_column) = model_column {
                quote!(#builder::for_field::<#ty, _, _>(#model_column))
            } else {
                let column =
                    column.unwrap_or_else(|| LitStr::new(&field.unraw().to_string(), field.span()));
                check_db_identifier(&column)?;
                quote!(#builder::for_table(#table, #column))
            };
            quote!(::openrust::validation::Rule::from(#lookup #filter #excluded))
        }
        "file" => quote!(::openrust::validation::Rule::uploaded_file()),
        "image" => quote!(::openrust::validation::Rule::image()),
        "mimes" | "extensions" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let formats = content.parse_terminated(|input| input.parse::<LitStr>(), Token![,])?;
            if formats.is_empty() {
                return Err(content.error("请提供至少一种文件格式"));
            }
            let formats = formats.iter();
            quote!(::openrust::validation::Rule::#rule([#(#formats),*]))
        }
        "email" => quote!(::openrust::validation::Rule::email_address()),
        "password" => declared_password(&meta)?,
        "current_password" => quote!(::openrust::validation::Rule::current_password(None)),
        "accepted" | "declined" | "filled" | "missing" | "prohibited" => {
            quote!(::openrust::validation::Rule::#rule())
        }
        "ulid" | "ipv4" | "ipv6" | "mac_address" | "hex_color" | "json" | "base64" => {
            quote!(::openrust::validation::Rule::#rule())
        }
        "ip" => quote!(::openrust::validation::Rule::parse("ip")?),
        "url" if !meta.input.peek(syn::token::Paren) => {
            quote!(::openrust::validation::Rule::url_schemes(["http", "https"]))
        }
        "url" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let schemes = content.parse_terminated(|input| input.parse::<Expr>(), Token![,])?;
            if schemes.is_empty() {
                return Err(content.error("请提供至少一种 URL 方案"));
            }
            let schemes = schemes.iter();
            quote!(::openrust::validation::Rule::url_schemes([#(#schemes),*]))
        }
        "uuid" if !meta.input.peek(syn::token::Paren) => {
            quote!(::openrust::validation::Rule::uuid_version(
                ::core::option::Option::<u8>::None
            ))
        }
        "uuid" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let version = content.parse::<Expr>()?;
            if !content.is_empty() {
                return Err(content.error("请提供一个 UUID 版本"));
            }
            quote!(::openrust::validation::Rule::uuid_version(#version))
        }
        "regex" | "not_regex" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let pattern = content.parse::<LitStr>()?;
            if !content.is_empty() {
                return Err(content.error("请提供一个正则表达式字符串"));
            }
            regex::Regex::new(&pattern.value())
                .map_err(|error| Error::new(pattern.span(), error.to_string()))?;
            let constructor = if rule == "regex" {
                quote!(rust_regex)
            } else {
                quote!(rust_not_regex)
            };
            quote!({
                static RULE: ::std::sync::OnceLock<::openrust::validation::Rule> =
                    ::std::sync::OnceLock::new();
                RULE.get_or_init(|| {
                    ::openrust::validation::Rule::#constructor(#pattern)
                        .expect("正则表达式已在编译期检查")
                }).clone()
            })
        }
        "date" => quote!(::openrust::validation::Rule::calendar_date()),
        "timezone" => quote!(::openrust::validation::Rule::iana_timezone()),
        "datetime" | "after_today" | "today_or_after" | "before_today" | "today_or_before" => {
            quote!(::openrust::validation::Rule::#rule())
        }
        "bail" => quote!(::openrust::validation::__private::declared_bail()),
        "distinct" => quote!({
            use ::openrust::validation::__private::{CollectionDistinct as _, InspectChildren as _};
            let field = &::openrust::validation::__private::FieldInput::<#ty>::NEW;
            field.distinct_projection(field.distinct_rule())
        }),
        "one_of" | "not_one_of" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let choices = content.parse_terminated(|input| input.parse::<Expr>(), Token![,])?;
            if choices.is_empty() {
                return Err(content.error("规则至少需要一个候选值"));
            }
            let choices = choices.iter();
            let excluded = rule == "not_one_of";
            quote!({
                use ::openrust::validation::__private::{ChoiceField as _, InspectChildren as _};
                let values = ::std::vec![#(::openrust::validation::Value::from(#choices)),*];
                let field = &::openrust::validation::__private::FieldInput::<#ty>::NEW;
                if field.accepts_child_decimal(&[]) {
                    field.decimal_choice_rule(values, #excluded)
                } else {
                    (&&field).choice_rule(values, #excluded)
                }
            })
        }
        "starts_with" | "ends_with" | "doesnt_start_with" | "doesnt_end_with" | "date_format" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let values = content.parse_terminated(|input| input.parse::<Expr>(), Token![,])?;
            if values.is_empty() {
                return Err(content.error("规则至少需要一个候选值"));
            }
            let values = values.iter();
            quote!(::openrust::validation::Rule::#rule([#(#values),*]))
        }
        "required_if" | "required_unless" | "prohibited_if" | "prohibited_unless"
        | "accepted_if" | "declined_if" | "present_if" | "present_unless" | "missing_if"
        | "missing_unless" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let field = rule_field_path(&content, on_struct)?;
            content.parse::<Token![,]>()?;
            let expected = content.parse::<Expr>()?;
            if content.peek(Token![,]) {
                content.parse::<Token![,]>()?;
            }
            if !content.is_empty() {
                return Err(content.error("请提供一个字段及其比较值"));
            }
            let name = rule.to_string();
            field.expression(|path, typed| match typed {
                Some(typed) => quote!({
                    use ::openrust::validation::__private::ConditionField as _;
                    #typed.condition_rule(
                        #name, #path, ::openrust::validation::Value::from(#expected),
                    )
                }),
                None => quote!(::openrust::validation::Rule::declared_condition(
                    #name, [::std::string::String::from(#path)],
                    Some(::openrust::validation::Value::from(#expected)),
                )),
            })
        }
        "required_if_accepted"
        | "required_if_declined"
        | "prohibited_if_accepted"
        | "prohibited_if_declined"
        | "required_with"
        | "required_with_all"
        | "required_without"
        | "required_without_all"
        | "prohibits"
        | "present_with"
        | "present_with_all"
        | "missing_with"
        | "missing_with_all" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let mut fields = Vec::new();
            while !content.is_empty() {
                fields.push(rule_field_path(&content, on_struct)?.path());
                if !content.is_empty() {
                    content.parse::<Token![,]>()?;
                }
            }
            let name = rule.to_string();
            let single_field = name.ends_with("_accepted") || name.ends_with("_declined");
            if fields.is_empty() || (single_field && fields.len() != 1) {
                return Err(content.error("请提供规则所依赖的字段"));
            }
            let fields = fields.iter();
            quote!(::openrust::validation::Rule::declared_condition(
                #name, [#(::std::string::String::from(#fields)),*], None,
            ))
        }
        "same" | "different" | "gt" | "gte" | "lt" | "lte" | "after" | "after_or_equal"
        | "before" | "before_or_equal" | "date_equals" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let name = rule_field_path(&content, on_struct)?.path();
            if !content.is_empty() {
                return Err(content.error("请提供一个字段名称"));
            }
            quote!(::openrust::validation::Rule::#rule(#name))
        }
        "digits_between" | "between" | "decimal_between" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let min = content.parse::<Expr>()?;
            content.parse::<Token![,]>()?;
            let max = content.parse::<Expr>()?;
            if !content.is_empty() {
                return Err(content.error("请提供两个边界"));
            }
            quote!(::openrust::validation::Rule::#rule(#min, #max))
        }
        "contains" | "doesnt_contain" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let items = content.parse_terminated(|input| input.parse::<Expr>(), Token![,])?;
            if items.is_empty() {
                return Err(content.error("请提供至少一个集合成员"));
            }
            let items = items.iter();
            let contains = rule == "contains";
            quote!({
                use ::openrust::validation::__private::MemberField as _;
                (&::openrust::validation::__private::FieldInput::<#ty>::NEW).member_rule(
                    ::std::vec![#(::openrust::validation::Value::from(#items)),*], #contains
                )
            })
        }
        "decimal" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let min = content.parse::<Expr>()?;
            if content.is_empty() {
                quote!(::openrust::validation::Rule::decimal(#min))
            } else {
                content.parse::<Token![,]>()?;
                let max = content.parse::<Expr>()?;
                if !content.is_empty() {
                    return Err(content.error("请提供一个或两个小数位数"));
                }
                quote!(::openrust::validation::Rule::decimal_between(#min, #max))
            }
        }
        "min_length" | "max_length" | "min_items" | "max_items" | "min_value" | "max_value"
        | "digits" | "min_digits" | "max_digits" | "multiple_of" | "min_kilobytes"
        | "max_kilobytes" | "rule" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let argument = content.parse::<Expr>()?;
            if !content.is_empty() {
                return Err(content.error("规则只接收一个参数"));
            }
            if rule == "rule" {
                quote!(::core::convert::Into::<::openrust::validation::Rule>::into(#argument))
            } else {
                quote!(::openrust::validation::Rule::#rule(#argument))
            }
        }
        "allowed_keys" | "required_keys" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let keys = content.parse_terminated(|input| input.parse::<LitStr>(), Token![,])?;
            if keys.is_empty() {
                return Err(content.error("请声明至少一个键"));
            }
            let keys = keys.iter();
            if rule == "allowed_keys" {
                quote!(::openrust::validation::Rule::allowed_keys([#(#keys),*]))
            } else {
                quote!(::openrust::validation::Rule::required_keys([#(#keys),*]))
            }
        }
        _ => return custom_rule(meta),
    };
    Ok(match validation_suffix(&meta)? {
        Some((name, template)) if name == "message" => {
            quote!(::openrust::validation::Rule::message(#expression, #template))
        }
        Some((name, _)) => return Err(Error::new_spanned(name, "规则支持 .message(字符串)")),
        None => expression,
    })
}

fn custom_rule(meta: syn::meta::ParseNestedMeta<'_>) -> syn::Result<TokenStream> {
    let path = &meta.path;
    let mut suffix = TokenStream::new();
    while !meta.input.is_empty() && !meta.input.peek(Token![,]) {
        suffix.extend([meta.input.parse::<TokenTree>()?]);
    }
    let expression: Expr = syn::parse2(quote!(#path #suffix))?;
    custom_expression(&expression)
}

fn custom_expression(expression: &Expr) -> syn::Result<TokenStream> {
    if let Expr::MethodCall(call) = expression
        && call.method == "message"
    {
        let Some(template) = call.args.first().filter(|_| call.args.len() == 1) else {
            return Err(Error::new_spanned(&call.args, "请提供一个提示模板"));
        };
        let rule = &call.receiver;
        return Ok(quote!(::openrust::validation::Rule::custom(#rule).message(#template)));
    }
    Ok(quote!(::openrust::validation::Rule::custom(#expression)))
}

// Rust 表达式可能有内层逗号或以路径以外的符号开头。先保留完整表达式，
// 再交给已有 rule(...) 入口；内置规则继续用各自的参数语法检查。
fn normalize_validation_entries(tokens: TokenStream) -> syn::Result<TokenStream> {
    (|input: ParseStream<'_>| {
        let mut output = TokenStream::new();
        while !input.is_empty() {
            let lookahead = input.fork();
            if let Ok(expression) = lookahead.parse::<Expr>()
                && (lookahead.is_empty() || lookahead.peek(Token![,]))
                && !meta_rule_expression(&expression)
            {
                let custom = custom_expression(&expression)?;
                input.advance_to(&lookahead);
                output.extend(quote!(rule(#custom)));
            } else {
                let mut entry = Vec::new();
                while !input.is_empty() && !input.peek(Token![,]) {
                    entry.push(input.parse::<TokenTree>()?);
                }
                if let [TokenTree::Ident(name), TokenTree::Group(arguments), ..] =
                    entry.as_mut_slice()
                    && name == "each"
                    && arguments.delimiter() == Delimiter::Parenthesis
                {
                    let mut nested = Group::new(
                        Delimiter::Parenthesis,
                        normalize_validation_entries(arguments.stream())?,
                    );
                    nested.set_span(arguments.span());
                    *arguments = nested;
                }
                output.extend(entry);
            }
            if !input.is_empty() {
                let comma = input.parse::<Token![,]>()?;
                output.extend(quote!(#comma));
            }
        }
        Ok(output)
    })
    .parse2(tokens)
}

fn meta_rule_expression(expression: &Expr) -> bool {
    match expression {
        Expr::Path(path) => {
            path.qself.is_none()
                && path
                    .path
                    .segments
                    .iter()
                    .all(|part| part.arguments.is_empty())
        }
        Expr::Call(call) => meta_rule_expression(&call.func),
        Expr::MethodCall(call) => call.turbofish.is_none() && meta_rule_expression(&call.receiver),
        Expr::Assign(assignment) => meta_rule_expression(&assignment.left),
        _ => false,
    }
}

fn validation_suffix(
    meta: &syn::meta::ParseNestedMeta<'_>,
) -> syn::Result<Option<(syn::Ident, LitStr)>> {
    if !meta.input.peek(Token![.]) {
        return Ok(None);
    }
    meta.input.parse::<Token![.]>()?;
    let method = meta.input.parse::<syn::Ident>()?;
    let content;
    syn::parenthesized!(content in meta.input);
    let value = content.parse::<LitStr>()?;
    if !content.is_empty() {
        return Err(content.error("只接受一个字符串"));
    }
    Ok(Some((method, value)))
}

fn mentions_generic(tokens: TokenStream, names: &[&syn::Ident]) -> bool {
    tokens.into_iter().any(|token| match token {
        proc_macro2::TokenTree::Ident(ident) => names.contains(&&ident),
        proc_macro2::TokenTree::Group(group) => mentions_generic(group.stream(), names),
        _ => false,
    })
}

fn is_optional(ty: &Type) -> bool {
    first_generic(ty, "Option").is_some()
}

pub(super) fn first_generic<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    generic_at(ty, name, 0)
}

fn generic_at<'a>(ty: &'a Type, name: &str, position: usize) -> Option<&'a Type> {
    let Type::Path(ty) = ty else {
        return None;
    };
    let segment = ty.path.segments.last()?;
    if segment.ident != name {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.iter().nth(position)? {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    }
}

fn probe_children(ty: &Type) -> TokenStream {
    for wrapper in ["Option", "Sometimes", "Box"] {
        if let Some(inner) = first_generic(ty, wrapper) {
            return probe_children(inner);
        }
    }
    let list = match ty {
        Type::Array(array) => Some(array.elem.as_ref()),
        _ => ["Vec", "BTreeSet", "HashSet", "IndexSet"]
            .iter()
            .find_map(|name| first_generic(ty, name)),
    };
    let map = ["BTreeMap", "HashMap", "IndexMap"]
        .iter()
        .find_map(|name| Some((first_generic(ty, name)?, generic_at(ty, name, 1)?)));
    if let Some(item) = list.or_else(|| map.map(|(_, item)| item)) {
        let nested = probe_children(item);
        let inspect = quote!(|item, probe| {
            (&::openrust::validation::__private::DecodeField::<#item>::NEW)
                .inspect_value(item, probe, #nested);
        });
        return match map {
            Some((key, _)) => quote!(|value, probe| {
                use ::openrust::validation::__private::CheckMap as _;
                (&::openrust::validation::__private::DecodeField::<#key>::NEW)
                    .inspect_map(value, probe, #inspect);
            }),
            None => quote!(|value, probe| probe.sequence(value, #inspect)),
        };
    }
    quote!(|value, probe| {
        (&::openrust::validation::__private::FieldInput::<#ty>::NEW).inspect_children(value, probe);
    })
}

fn decoded_field_name(field: &syn::Field, rename_all: Option<&LitStr>) -> syn::Result<String> {
    if let Some(rename) = input_name(&field.attrs, "rename")? {
        return Ok(rename.value());
    }
    let name = field
        .ident
        .as_ref()
        .expect("named struct field")
        .unraw()
        .to_string();
    match rename_all {
        Some(rule) => field_case(&name, rule),
        None => Ok(name),
    }
}

fn field_aliases(attributes: &[Meta], name: &str) -> syn::Result<Vec<LitStr>> {
    let mut seen = std::collections::BTreeSet::new();
    let mut aliases = Vec::new();
    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("alias"))
    {
        let alias = name_literal(attribute.clone())?;
        let text = alias.value();
        if text != name && seen.insert(text) {
            aliases.push(alias);
        }
    }
    Ok(aliases)
}

fn serde_attributes(attributes: &[Attribute]) -> syn::Result<Vec<Meta>> {
    let mut metadata = Vec::new();
    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("serde"))
    {
        let parsed = attribute.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
        metadata.extend(parsed);
    }
    Ok(metadata)
}

fn input_name(attributes: &[Attribute], key: &str) -> syn::Result<Option<LitStr>> {
    for attribute in serde_attributes(attributes)? {
        if !attribute.path().is_ident(key) {
            continue;
        }
        if let Meta::List(direction) = attribute {
            let branches =
                direction.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            let Some(decode) = branches
                .into_iter()
                .find(|branch| branch.path().is_ident("deserialize"))
            else {
                continue;
            };
            return name_literal(decode).map(Some);
        }
        return name_literal(attribute).map(Some);
    }
    Ok(None)
}

fn name_literal(meta: Meta) -> syn::Result<LitStr> {
    if let Meta::NameValue(entry) = &meta
        && let Expr::Lit(expression) = &entry.value
        && let Lit::Str(value) = &expression.lit
    {
        return Ok(value.clone());
    }
    Err(Error::new_spanned(meta, "Serde 字段大小写或名称需要字符串"))
}

fn field_case(name: &str, rule: &LitStr) -> syn::Result<String> {
    fn pascal(name: &str) -> String {
        let mut word_start = true;
        let mut result = String::new();
        for character in name.chars() {
            if character == '_' {
                word_start = true;
            } else {
                result.push(if word_start {
                    character.to_ascii_uppercase()
                } else {
                    character
                });
                word_start = false;
            }
        }
        result
    }
    Ok(match rule.value().as_str() {
        "lowercase" | "snake_case" => name.to_owned(),
        "UPPERCASE" | "SCREAMING_SNAKE_CASE" => name.to_ascii_uppercase(),
        "kebab-case" => name.replace('_', "-"),
        "SCREAMING-KEBAB-CASE" => name.to_ascii_uppercase().replace('_', "-"),
        "PascalCase" => pascal(name),
        "camelCase" => {
            let pascal = pascal(name);
            let mut letters = pascal.chars();
            match letters.next() {
                Some(first) => format!("{}{}", first.to_ascii_lowercase(), letters.as_str()),
                None => pascal,
            }
        }
        _ => return Err(Error::new(rule.span(), "未知的 Serde 字段大小写规则")),
    })
}
