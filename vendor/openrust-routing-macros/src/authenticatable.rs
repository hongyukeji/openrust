use std::collections::BTreeMap;

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Data, DeriveInput, Error, Field, Fields, ext::IdentExt as _, spanned::Spanned as _};

pub(crate) fn expand(user: DeriveInput) -> syn::Result<TokenStream> {
    let name = &user.ident;
    let Data::Struct(data) = &user.data else {
        return Err(Error::new_spanned(
            name,
            "Authenticatable 需要具名字段结构体",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new_spanned(
            name,
            "Authenticatable 需要具名字段结构体",
        ));
    };
    let mut marked = BTreeMap::new();
    for field in &fields.named {
        for attribute in field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("auth"))
        {
            attribute.parse_nested_meta(|meta| {
                let role = meta
                    .path
                    .get_ident()
                    .map(ToString::to_string)
                    .ok_or_else(|| meta.error("认证字段角色需要一个名称"))?;
                if !matches!(
                    role.as_str(),
                    "id" | "password"
                        | "remember_token"
                        | "username"
                        | "email"
                        | "email_verified_at"
                ) {
                    return Err(meta.error(format!("未知认证字段角色 {role}")));
                }
                if marked.insert(role.clone(), field).is_some() {
                    return Err(meta.error(format!("只能声明一个 #[auth({role})] 字段")));
                }
                Ok(())
            })?;
        }
    }
    let find = |role: &str| {
        marked.get(role).copied().or_else(|| {
            fields
                .named
                .iter()
                .find(|field| field_name(field).unraw() == role)
        })
    };
    let required = |role: &str| {
        find(role).ok_or_else(|| {
            Error::new_spanned(
                name,
                format!("Authenticatable 需要 {role} 字段或 #[auth({role})] 标记"),
            )
        })
    };
    let id = required("id")?;
    let password = required("password")?;
    let token = required("remember_token")?;
    let username = marked
        .get("username")
        .copied()
        .or_else(|| find("email"))
        .map(|field| field_name(field).unraw().to_string());
    let (login_field, username) = match username {
        Some(name) => (
            quote!(const LOGIN_FIELD: &'static str = #name;),
            quote!(::core::option::Option::Some(#name)),
        ),
        None => (quote!(), quote!(::core::option::Option::None)),
    };

    let id_type = &id.ty;
    let id = field_name(id);
    let id_column = id.unraw().to_string();
    let password_type = &password.ty;
    let password = field_name(password);
    let password_column = password.unraw().to_string();
    let token_type = &token.ty;
    let token = field_name(token);
    let token_column = token.unraw().to_string();

    let password_value = quote_spanned! {password_type.span()=>
        ::openrust::auth::__private::PasswordField::password(&self.#password)
    };
    let token_value = quote_spanned! {token_type.span()=>
        ::openrust::auth::__private::RememberTokenField::token(&self.#token)
    };
    let (generics, usage, constraints) = user.generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #generics ::openrust::auth::Authenticatable for #name #usage #constraints {
            type Id = #id_type;
            #login_field

            fn auth_id(&self) -> Self::Id {
                ::core::clone::Clone::clone(&self.#id)
            }

            fn auth_password(&self) -> ::core::option::Option<&::openrust::hash::PasswordHash> {
                #password_value
            }

            fn remember_token(&self) -> ::core::option::Option<&str> {
                #token_value
            }
        }

        #[automatically_derived]
        impl #generics ::openrust::auth::__private::DerivedAuthenticatable for #name #usage #constraints {
            const USERNAME: ::core::option::Option<&'static str> = #username;

            fn set_password(&mut self, password: ::openrust::hash::PasswordHash) {
                ::openrust::auth::__private::PasswordField::set_password(&mut self.#password, password);
            }

            fn set_remember_token(&mut self, token: ::std::string::String) {
                ::openrust::auth::__private::RememberTokenField::set_token(&mut self.#token, ::core::option::Option::Some(token));
            }
        }

        #[automatically_derived]
        impl #generics ::openrust::contracts::auth::Authenticatable for #name #usage #constraints {
            fn username_field() -> &'static str {
                <Self as ::openrust::auth::Authenticatable>::LOGIN_FIELD
            }

            fn get_auth_identifier_name(&self) -> &str { #id_column }
            fn get_auth_password_name(&self) -> &str { #password_column }
            fn get_remember_token_name(&self) -> &str { #token_column }

            fn get_auth_identifier(&self) -> ::openrust::auth::AuthIdentifier {
                ::openrust::auth::__private::AuthId::identifier(<Self as ::openrust::auth::Authenticatable>::auth_id(self))
            }

            fn get_auth_password(&self) -> ::core::option::Option<&str> {
                <Self as ::openrust::auth::Authenticatable>::auth_password(self)
                    .map(::openrust::hash::PasswordHash::as_str)
            }

            fn get_remember_token(&self) -> ::core::option::Option<&str> {
                <Self as ::openrust::auth::Authenticatable>::remember_token(self)
            }

            fn set_remember_token(&mut self, token: ::core::option::Option<::std::string::String>) {
                ::openrust::auth::__private::RememberTokenField::set_token(&mut self.#token, token);
            }
        }
    })
}

fn field_name(field: &Field) -> &syn::Ident {
    field.ident.as_ref().expect("具名结构体的字段有名称")
}
