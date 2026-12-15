// JSON 派生的独立序列化／反序列化约束参考固定 Laravel Rust。
// 上游许可见 LICENSE.sql-template。
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{DeriveInput, GenericParam, Generics, Lifetime};

fn bound_lifetime(generics: &Generics) -> Lifetime {
    (0..)
        .map(|index| format!("'__query_value_bound_{index}"))
        .map(|name| Lifetime::new(&name, Span::mixed_site()))
        .find(|lifetime| generics.params.iter().all(|parameter| {
            !matches!(parameter, GenericParam::Lifetime(parameter) if parameter.lifetime.ident == lifetime.ident)
        }))
        .expect("可选择未使用的派生生命周期")
}

pub fn json(input: DeriveInput) -> TokenStream {
    let name = input.ident;
    let (implementation, types, constraints) = input.generics.split_for_impl();
    let predicates: Vec<_> = constraints
        .into_iter()
        .flat_map(|clause| &clause.predicates)
        .collect();
    let bound = bound_lifetime(&input.generics);

    quote! {
        impl #implementation ::openrust::database::QueryParameter for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonSerialize
        {
            fn query_value(&self) -> ::openrust::database::QueryValue<'_> {
                ::openrust::database::__query_json(self)
            }

            fn null_query_value() -> ::openrust::database::QueryValue<'static> {
                ::openrust::database::QueryValue::Json(None)
            }
        }

        impl #implementation ::openrust::database::JsonElement for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonSerialize
        {}

        impl #implementation ::openrust::database::eloquent::JsonColumnType for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonSerialize
        {}

        impl #implementation ::openrust::encryption::Encryptable for #name #types
        where
            #(#predicates,)*
            for<#bound> Self: ::openrust::database::__JsonSerialize + ::openrust::database::__JsonDeserializeOwned
                + ::core::marker::Send + ::core::marker::Sync + 'static,
        {
            fn __to_value(&self) -> ::openrust::database::DatabaseResult<::openrust::database::Value> {
                ::openrust::encryption::__encrypted_json_value(self)
            }

            fn __from_value(value: ::openrust::database::Value) -> ::openrust::database::DatabaseResult<Self> {
                ::openrust::encryption::__encrypted_json_from_value(value)
            }
        }

        impl #implementation ::openrust::validation::__private::JsonProjection for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonSerialize
        {}

        impl #implementation ::openrust::database::QueryDecode for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonDeserializeOwned
        {
            const RAW_JSON: bool = true;

            fn decode_query_value(
                value: ::openrust::database::Value,
            ) -> ::openrust::database::DatabaseResult<Self> {
                <::openrust::database::Json<Self> as ::openrust::database::QueryDecode>
                    ::decode_query_value(value).map(|decoded| decoded.0)
            }
        }
    }
}

pub(super) fn enum_binding(input: &DeriveInput) -> TokenStream {
    let name = &input.ident;
    let (implementation, types, constraints) = input.generics.split_for_impl();
    let predicates: Vec<_> = constraints
        .into_iter()
        .flat_map(|clause| &clause.predicates)
        .collect();
    let bound = bound_lifetime(&input.generics);

    quote! {
        impl #implementation ::core::convert::TryFrom<#name #types> for ::openrust::database::Value
        where #(#predicates,)* for<#bound> #name #types: ::openrust::database::__JsonSerialize
        {
            type Error = ::openrust::database::DatabaseError;

            fn try_from(value: #name #types) -> ::openrust::database::DatabaseResult<Self> {
                ::openrust::database::__enum_value(value)
            }
        }

        impl #implementation ::core::convert::TryFrom<&#name #types> for ::openrust::database::Value
        where #(#predicates,)* for<#bound> #name #types: ::openrust::database::__JsonSerialize
        {
            type Error = ::openrust::database::DatabaseError;

            fn try_from(value: &#name #types) -> ::openrust::database::DatabaseResult<Self> {
                ::openrust::database::__enum_value(value)
            }
        }

        impl #implementation ::openrust::database::QueryParameter for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonSerialize
        {
            fn query_value(&self) -> ::openrust::database::QueryValue<'_> {
                ::openrust::database::__query_enum(self)
            }

            fn null_query_value() -> ::openrust::database::QueryValue<'static> {
                ::openrust::database::QueryValue::Enum(None)
            }
        }

        impl #implementation ::openrust::database::JsonElement for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonSerialize
        {}

        impl #implementation ::openrust::database::QueryDecode for #name #types
        where #(#predicates,)* for<#bound> Self: ::openrust::database::__JsonDeserializeOwned
        {
            const POSTGRES_TEXT: bool = true;

            fn decode_query_value(
                value: ::openrust::database::Value,
            ) -> ::openrust::database::DatabaseResult<Self> {
                ::openrust::database::__decode_enum(value)
            }
        }
    }
}
