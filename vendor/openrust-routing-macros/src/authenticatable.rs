use std::collections::BTreeMap;

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Data, DeriveInput, Error, Field, Fields, ext::IdentExt as _, spanned::Spanned as _};

struct UserFields<'a> {
    user: &'a syn::Ident,
    derive: &'static str,
    named: &'a syn::FieldsNamed,
    marked: BTreeMap<String, &'a Field>,
}

impl<'a> UserFields<'a> {
    fn parse(user: &'a DeriveInput, derive: &'static str) -> syn::Result<Self> {
        let named = match &user.data {
            Data::Struct(data) => match &data.fields {
                Fields::Named(fields) => Some(fields),
                _ => None,
            },
            _ => None,
        };
        let Some(named) = named else {
            return Err(Error::new_spanned(
                &user.ident,
                format!("{derive} 需要具名字段结构体"),
            ));
        };
        let mut marked = BTreeMap::new();
        for field in &named.named {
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
        Ok(Self {
            user: &user.ident,
            derive,
            named,
            marked,
        })
    }

    fn find(&self, role: &str) -> Option<&'a Field> {
        self.marked.get(role).copied().or_else(|| {
            self.named
                .named
                .iter()
                .find(|field| field_name(field).unraw() == role)
        })
    }

    fn require(&self, role: &str) -> syn::Result<&'a Field> {
        self.find(role).ok_or_else(|| {
            Error::new_spanned(
                self.user,
                format!("{} 需要 {role} 字段或 #[auth({role})] 标记", self.derive),
            )
        })
    }
}

pub(crate) fn expand(user: DeriveInput) -> syn::Result<TokenStream> {
    let name = &user.ident;
    let mut manual_contract = false;
    for attribute in user
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("auth"))
    {
        attribute.parse_nested_meta(|meta| {
            if !meta.path.is_ident("manual_contract")
                || std::mem::replace(&mut manual_contract, true)
            {
                return Err(meta.error("结构体仅接受一个 #[auth(manual_contract)]"));
            }
            Ok(())
        })?;
    }
    let fields = UserFields::parse(&user, "Authenticatable")?;
    let id = fields.require("id")?;
    let password = fields.require("password")?;
    let token = fields.require("remember_token")?;
    let email = fields.find("email");
    let username = fields.marked.get("username").copied().or(email);
    let username_column = username
        .map(column_name)
        .transpose()?
        .unwrap_or_else(|| "email".into());
    let username = username.map(|field| field_name(field).unraw().to_string());
    let (login_field, username) = match username {
        Some(name) => (
            quote!(const LOGIN_FIELD: &'static str = #name;),
            quote!(::core::option::Option::Some(#name)),
        ),
        None => (quote!(), quote!(::core::option::Option::None)),
    };
    let email_column = match email {
        Some(field) => {
            let column = column_name(field)?;
            quote!(::core::option::Option::Some(#column))
        }
        None => quote!(::core::option::Option::None),
    };
    let email = match email {
        Some(field) => {
            let name = field_name(field).unraw().to_string();
            quote!(::core::option::Option::Some(#name))
        }
        None => quote!(::core::option::Option::None),
    };

    let id_type = &id.ty;
    let id_column = column_name(id)?;
    let id = field_name(id);
    let password_type = &password.ty;
    let password_column = column_name(password)?;
    let password = field_name(password);
    let token_type = &token.ty;
    let token_column = column_name(token)?;
    let token = field_name(token);

    let password_value = quote_spanned! {password_type.span()=>
        ::openrust::auth::__private::PasswordField::password(&self.#password)
    };
    let token_value = quote_spanned! {token_type.span()=>
        ::openrust::auth::__private::RememberTokenField::token(&self.#token)
    };
    let (generics, usage, constraints) = user.generics.split_for_impl();
    let native = quote! {
        #[automatically_derived]
        impl #generics ::openrust::auth::Authenticatable for #name #usage #constraints {
            type Id = #id_type;
            #login_field
            const RESET_EMAIL_FIELD: ::core::option::Option<&'static str> = #email;

            fn __session_user(self) -> ::openrust::auth::AuthResult<
                ::std::boxed::Box<dyn ::openrust::contracts::auth::Authenticatable>
            > {
                Ok(::std::boxed::Box::new(self))
            }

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
            const EMAIL: ::core::option::Option<&'static str> = #email;

            fn set_password(&mut self, password: ::openrust::hash::PasswordHash) {
                ::openrust::auth::__private::PasswordField::set_password(&mut self.#password, password);
            }

            fn set_remember_token(&mut self, token: ::std::string::String) {
                ::openrust::auth::__private::RememberTokenField::set_token(&mut self.#token, ::core::option::Option::Some(token));
            }
        }

    };
    let legacy = (!manual_contract).then(|| quote! {
        #[automatically_derived]
        impl #generics ::openrust::contracts::auth::Authenticatable for #name #usage #constraints {
            fn username_field() -> &'static str {
                <Self as ::openrust::auth::Authenticatable>::LOGIN_FIELD
            }

            fn username_column() -> &'static str {
                #username_column
            }

            fn password_reset_email_field() -> ::core::option::Option<&'static str> {
                #email_column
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
    });
    Ok(quote!(#native #legacy))
}

fn column_name(field: &Field) -> syn::Result<String> {
    match field
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("__auth_column"))
    {
        Some(attr) => Ok(attr.parse_args::<syn::LitStr>()?.value()),
        None => Ok(field_name(field).unraw().to_string()),
    }
}

fn field_name(field: &Field) -> &syn::Ident {
    field.ident.as_ref().expect("具名结构体的字段有名称")
}

pub(crate) fn expand_must_verify_email(user: DeriveInput) -> syn::Result<TokenStream> {
    let name = &user.ident;
    if !user.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &user.generics,
            "MustVerifyEmail 需要具体的非泛型用户类型",
        ));
    }
    let fields = UserFields::parse(&user, "MustVerifyEmail")?;
    let email = fields.require("email")?;
    let verified = fields.require("email_verified_at")?;
    let email_value = field_name(email);
    let verification_value = field_name(verified);
    let email_read = quote_spanned! {email.ty.span()=>
        ::core::convert::AsRef::<str>::as_ref(&self.#email_value)
    };
    let verified_read = quote_spanned! {verified.ty.span()=>
        ::openrust::auth::__private::EmailVerifiedField::verified(&self.#verification_value)
    };
    let verify = quote_spanned! {verified.ty.span()=>
        ::openrust::auth::__private::EmailVerifiedField::verify(&mut user.#verification_value)
    };

    Ok(quote! {
        #[automatically_derived]
        impl ::openrust::auth::MustVerifyEmail for #name {
            fn email_for_verification(&self) -> &str { #email_read }
            fn has_verified_email(&self) -> bool { #verified_read }
        }

        #[automatically_derived]
        impl ::openrust::auth::__private::DerivedMustVerifyEmail for #name {}

        ::openrust::auth::__inventory::submit! {
            ::openrust::auth::__VerifiedUser {
                user: ::core::any::TypeId::of::<#name>,
                verified: |user| user.downcast_ref::<#name>()
                    .is_some_and(<#name as ::openrust::auth::MustVerifyEmail>::has_verified_email),
                verify: |user| {
                    if let ::core::option::Option::Some(user) = user.downcast_mut::<#name>() {
                        #verify;
                    }
                },
            }
        }
    })
}
