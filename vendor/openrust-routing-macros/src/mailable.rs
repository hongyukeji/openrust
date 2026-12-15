// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields, Ident, LitStr};

pub(crate) fn expand(mailable: DeriveInput) -> syn::Result<TokenStream> {
    let options = Options::parse(&mailable)?;
    let name = &mailable.ident;
    let fields = match &mailable.data {
        Data::Struct(data) if matches!(data.fields, Fields::Named(_) | Fields::Unit) => {
            &data.fields
        }
        _ => {
            return Err(syn::Error::new_spanned(
                name,
                "`Mailable` 仅支持具名字段结构体或单元结构体",
            ));
        }
    };

    let mut inserts = Vec::new();
    let mut recipients = Vec::new();
    let mut attachments = Vec::new();
    for field in fields {
        let ident = field.ident.as_ref().expect("the struct has named fields");
        let span = field.ty.span();
        let role = Role::parse(field)?;
        if let Role::Attach = role {
            attachments
                .push(quote_spanned!(span=> .attach(::std::clone::Clone::clone(&self.#ident))));
            continue;
        }

        let key = ident.unraw().to_string();
        inserts.push(quote_spanned! {span=>
            #[allow(clippy::needless_borrows_for_generic_args)]
            __mail_data.insert(#key.into(), ::openrust::mail::__view_field(&self.#ident)?);
        });
        if let Role::Recipient(method) = role {
            recipients.push(quote_spanned!(span=> .#method(&self.#ident)));
        }
    }

    let data = if inserts.is_empty() {
        quote!(::openrust::view::ViewData::new())
    } else {
        quote! {{
            let mut __mail_data = ::openrust::view::ViewData::new();
            #(#inserts)*
            __mail_data
        }}
    };
    let words = words(&name.unraw().to_string());
    let subject = match options.subject {
        Some(subject) => {
            let fields = fields.iter().map(|field| &field.ident);
            quote! {{
                #[allow(unused_variables)]
                let Self { #(#fields),* } = self;
                ::std::format!(#subject)
            }}
        }
        None => {
            let subject = words.join(" ");
            quote!(#subject)
        }
    };
    let body = match (options.view, options.text) {
        (view, None) => {
            let view = view.unwrap_or_else(|| {
                LitStr::new(
                    &format!("mail.{}", words.join("-").to_lowercase()),
                    name.span(),
                )
            });
            quote!(let __mail_message = __mail_message.view(::openrust::view::view(#view, #data));)
        }
        (None, Some(text)) => {
            quote!(let __mail_message = __mail_message.text(::openrust::view::view(#text, #data));)
        }
        (Some(view), Some(text)) => quote! {
            let __mail_data = #data;
            let __mail_message = __mail_message
                .view(::openrust::view::view(#view, ::std::clone::Clone::clone(&__mail_data)))
                .text(::openrust::view::view(#text, __mail_data));
        },
    };
    let (impl_generics, type_generics, where_clause) = mailable.generics.split_for_impl();

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::openrust::mail::Mailable for #name #type_generics #where_clause {
            fn envelope(&self) -> ::openrust::mail::MailResult<::openrust::mail::mailables::Envelope> {
                let message = ::openrust::mail::Message::new().subject(#subject) #(#recipients)*;
                ::openrust::mail::Mailable::envelope(&message)
            }

            fn content(&self) -> ::openrust::mail::MailResult<::openrust::mail::mailables::Content> {
                let __mail_message = ::openrust::mail::Message::new();
                #body
                ::openrust::mail::Mailable::content(&__mail_message)
            }

            fn attachment_sources(&self) -> ::openrust::mail::MailResult<::std::vec::Vec<::openrust::mail::Attachment>> {
                let message = ::openrust::mail::Message::new() #(#attachments)*;
                ::openrust::mail::Mailable::attachment_sources(&message)
            }

            fn build(&self) -> ::openrust::Result<::openrust::mail::Message> {
                let __mail_message = ::openrust::mail::Message::new().subject(#subject) #(#recipients)*;
                #body
                ::std::result::Result::Ok(__mail_message #(#attachments)*)
            }
        }

        #[automatically_derived]
        impl #impl_generics ::openrust::http::IntoResponse for #name #type_generics #where_clause {
            fn into_response(self) -> ::openrust::http::Response {
                match ::openrust::mail::render(self) {
                    ::std::result::Result::Ok(email) => ::openrust::http::IntoResponse::into_response(email),
                    ::std::result::Result::Err(error) => ::openrust::http::IntoResponse::into_response(error),
                }
            }
        }
    })
}

#[derive(Default)]
struct Options {
    view: Option<LitStr>,
    text: Option<LitStr>,
    subject: Option<LitStr>,
}

impl Options {
    fn parse(mailable: &DeriveInput) -> syn::Result<Self> {
        let mut options = Self::default();
        for attribute in mailable
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("mail"))
        {
            attribute.parse_nested_meta(|meta| {
                let slot = if meta.path.is_ident("view") {
                    &mut options.view
                } else if meta.path.is_ident("text") {
                    &mut options.text
                } else if meta.path.is_ident("subject") {
                    &mut options.subject
                } else {
                    return Err(meta.error("需要 `view`, `text`, or `subject`"));
                };
                if slot.is_some() {
                    return Err(meta.error("重复的邮件选项"));
                }
                *slot = Some(meta.value()?.parse()?);
                Ok(())
            })?;
        }

        Ok(options)
    }
}

enum Role {
    Data,
    Recipient(Ident),
    Attach,
}

impl Role {
    fn parse(field: &syn::Field) -> syn::Result<Self> {
        let mut role = Self::Data;
        for attribute in field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("mail"))
        {
            attribute.parse_nested_meta(|meta| {
                if !matches!(role, Self::Data) {
                    return Err(meta.error("每个字段只能有一个邮件选项"));
                }
                role = match meta.path.get_ident() {
                    Some(ident)
                        if ["to", "cc", "bcc", "reply_to"]
                            .iter()
                            .any(|name| ident == name) =>
                    {
                        Self::Recipient(ident.clone())
                    }
                    Some(ident) if ident == "attach" => Self::Attach,
                    _ => return Err(meta.error("需要 `to`, `cc`, `bcc`, `reply_to`, or `attach`")),
                };
                Ok(())
            })?;
        }

        Ok(role)
    }
}

fn words(name: &str) -> Vec<String> {
    let characters: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    for (index, &character) in characters.iter().enumerate() {
        if character == '_' {
            words.push(String::new());
            continue;
        }
        let previous = index.checked_sub(1).map(|index| characters[index]);
        let next = characters.get(index + 1);
        let starts_word = character.is_uppercase()
            && previous.is_some_and(|previous| {
                previous.is_lowercase()
                    || previous.is_ascii_digit()
                    || (previous.is_uppercase() && next.is_some_and(|next| next.is_lowercase()))
            });
        match words.last_mut() {
            Some(word) if !starts_word => word.push(character),
            _ => words.push(character.to_string()),
        }
    }
    words.retain(|word| !word.is_empty());

    words
}
