use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields};

pub(super) fn expand_enum(input: DeriveInput) -> syn::Result<TokenStream> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(&input.ident, "Enum 需要无字段的枚举"));
    };
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new_spanned(variant, "Enum 的变体不能携带字段"));
        }
    }
    let binding = super::database_binding::enum_binding(&input);
    let project = scalar_projection(
        input,
        quote!(::openrust::validation::__private::field_value(self).map(Some)),
    );
    Ok(quote!(#project #binding))
}

pub(super) fn expand_newtype(input: DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(&input.generics, "Newtype 需要具体类型"));
    }
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(&input.ident, "Newtype 需要单字段结构体"));
    };
    let Some(field) = data.fields.iter().next().filter(|_| data.fields.len() == 1) else {
        return Err(Error::new_spanned(&input.ident, "Newtype 需要单字段结构体"));
    };
    let member = field
        .ident
        .as_ref()
        .map_or_else(|| quote!(0), |name| quote!(#name));
    let construct = field.ident.as_ref().map_or_else(
        || quote!(Self),
        |member| quote!(|value| Self { #member: value }),
    );
    let name = &input.ident;
    let ty = &field.ty;
    let fill = [quote!(#name), quote!(::core::option::Option<#name>)].into_iter().map(|target| {
        quote! {
            impl ::openrust::model::FillValue<#target> for #name
            where
                for<'__input> #ty: ::openrust::model::FillValue<#ty>,
                for<'__input> #name: ::core::marker::Send,
            {
                fn fill_value(self) -> ::openrust::database::DatabaseResult<::openrust::database::Value> {
                    <#ty as ::openrust::model::FillValue<#ty>>::fill_value(self.#member)
                }

                fn __validate_column<M: ::openrust::model::Model>(column: &str) -> ::openrust::database::DatabaseResult<()> {
                    <#ty as ::openrust::model::FillValue<#ty>>::__validate_column::<M>(column)
                }
            }
        }
    });
    let arithmetic = [
        (quote!(Increment), quote!(Add), quote!(__increment)),
        (quote!(Decrement), quote!(Sub), quote!(__decrement)),
    ]
    .into_iter()
    .map(|(operand, operator, setter)| {
        quote! {
            impl ::openrust::model::UpdateValue<#name> for ::openrust::model::#operand<#name>
            where for<'__input> #name: ::core::ops::#operator<Output = #name>
                + ::openrust::model::FillValue<#name>
                + ::openrust::database::QueryDecode
                + ::core::clone::Clone + 'static {
                fn __update<M: ::openrust::model::Model, U: ::openrust::model::Updates<M>>(
                    self, column: ::openrust::model::Column<M, #name>, update: U
                ) -> U {
                    update.#setter(column, self.0)
                }
            }
        }
    });
    let forward = quote! {
        #(#fill)*
        #(#arithmetic)*

        impl ::openrust::database::eloquent::__KeyGenerator for #name {
            fn __key_generator() -> ::core::option::Option<::openrust::database::eloquent::UniqueId> {
                use ::openrust::database::eloquent::{__KeyType, __ResolveKeyGenerator as _};
                (&&__KeyType::<#ty>::VALUE).__resolve_key_generator()
            }
        }

        impl ::openrust::validation::TransformText for #name
        where for<'__input> #ty: ::openrust::validation::TransformText {
            fn transform_text(&mut self, transform: ::openrust::validation::TextTransform) {
                ::openrust::validation::TransformText::transform_text(&mut self.#member, transform);
            }
        }

        impl ::openrust::url::RouteParam for #name
        where for<'__input> #ty: ::openrust::url::RouteParam {
            fn to_route_param(&self) -> ::std::string::String {
                ::openrust::url::RouteParam::to_route_param(&self.#member)
            }

            fn as_url_value(&self) -> ::openrust::routing::UrlValue<'_> {
                ::openrust::url::RouteParam::as_url_value(&self.#member)
            }

            fn into_url_value<'__route>(self) -> ::openrust::routing::UrlValue<'__route>
            where Self: '__route {
                ::openrust::url::RouteParam::into_url_value(self.#member)
            }
        }

        impl ::openrust::database::QueryParameter for #name
        where for<'__input> #ty: ::openrust::database::QueryParameter {
            fn query_value(&self) -> ::openrust::database::QueryValue<'_> {
                ::openrust::database::QueryParameter::query_value(&self.#member)
            }

            fn null_query_value() -> ::openrust::database::QueryValue<'static> {
                <#ty as ::openrust::database::QueryParameter>::null_query_value()
            }
        }

        impl ::openrust::database::QueryDecode for #name
        where for<'__input> #ty: ::openrust::database::QueryDecode {
            const NULLABLE: bool = <#ty as ::openrust::database::QueryDecode>::NULLABLE;
            const RAW_JSON: bool = <#ty as ::openrust::database::QueryDecode>::RAW_JSON;
            const POSTGRES_TEXT: bool = <#ty as ::openrust::database::QueryDecode>::POSTGRES_TEXT;
            const INTEGER: bool = <#ty as ::openrust::database::QueryDecode>::INTEGER;

            fn decode_query_value(
                value: ::openrust::database::Value,
            ) -> ::openrust::database::DatabaseResult<Self> {
                <#ty as ::openrust::database::QueryDecode>::decode_query_value(value)
                    .map(#construct)
            }

            fn decode_sqlite_value(
                value: ::openrust::database::Value,
            ) -> ::openrust::database::DatabaseResult<Self> {
                <#ty as ::openrust::database::QueryDecode>::decode_sqlite_value(value)
                    .map(#construct)
            }
        }

        impl ::core::convert::From<#name> for ::openrust::database::Value
        where for<'__input> (&'__input (), #ty): ::openrust::database::__NewtypeValue {
            fn from(value: #name) -> Self {
                ::openrust::database::__NewtypeValue::__into_value((&(), value.#member))
            }
        }

        impl ::core::convert::From<&#name> for ::openrust::database::Value
        where for<'__input> (&'__input #ty,): ::openrust::database::__NewtypeValue {
            fn from(value: &#name) -> Self {
                ::openrust::database::__NewtypeValue::__into_value((&value.#member,))
            }
        }

        impl ::openrust::model::Numeric for #name
        where for<'__input> #ty: ::openrust::model::Numeric {
            type Sum = <#ty as ::openrust::model::Numeric>::Sum;

            fn __decode_sum(value: ::openrust::database::Value) -> ::openrust::database::DatabaseResult<Self::Sum> {
                <#ty as ::openrust::model::Numeric>::__decode_sum(value)
            }
        }

        impl ::openrust::model::__Text for #name
        where for<'__input> #ty: ::openrust::model::__Text {}

        impl ::openrust::model::Ordered for #name
        where
            for<'__input> #ty: ::openrust::model::Ordered + ::openrust::database::QueryDecode,
            for<'__input> #name: ::openrust::database::__JsonSerialize
                + ::openrust::database::__JsonDeserializeOwned + ::core::marker::Send,
        {
            type Value = Self;
        }
    };
    let projection = scalar_projection(
        input,
        quote!(::openrust::validation::__private::field_value(&self.#member).map(Some)),
    );
    Ok(quote!(#projection #forward))
}

fn scalar_projection(input: DeriveInput, body: TokenStream) -> TokenStream {
    let name = input.ident;
    let (implementation, parameters, constraints) = input.generics.split_for_impl();
    quote! {
        impl #implementation ::openrust::validation::__private::InputShape for #name #parameters #constraints {}

        impl #implementation ::openrust::validation::__private::NestedInput for #name #parameters #constraints {
            const HAS_CHILD_RULES: bool = false;

            fn nested_rules() -> ::openrust::validation::ValidationResult<::openrust::validation::RuleSet> {
                Ok(::openrust::validation::RuleSet::new())
            }

            fn nested_value(&self) -> ::openrust::validation::ValidationResult<Option<::openrust::validation::Value>> {
                #body
            }
        }
    }
}
