// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::{FnArg, ImplItem, ImplItemFn, ItemImpl, ReturnType, Type, Visibility, parse_quote};

pub(crate) fn expand(mut implementation: ItemImpl) -> syn::Result<TokenStream> {
    if implementation.trait_.is_some() {
        return Err(syn::Error::new_spanned(
            &implementation,
            "`notification` 必须标注在固有实现上，如 `impl InvoicePaid { .. }`",
        ));
    }

    let mut messages = Vec::new();
    let mut channels = None;
    let mut notifiable: Option<TokenStream> = None;
    let mut remaining = Vec::new();
    for item in std::mem::take(&mut implementation.items) {
        let ImplItem::Fn(mut method) = item else {
            remaining.push(item);
            continue;
        };
        let name = method.sig.ident.to_string();
        let via = take_via(&mut method)?;
        let message = match via {
            Some(channel) => Some(Message::Via(channel)),
            None if name == "mail" => Some(Message::Mail),
            None if name == "sms" => Some(Message::Sms),
            None if name == "slack" => Some(Message::Via(quote!(::openrust::notification::Slack))),
            None if name == "channels" => None,
            None => {
                remaining.push(ImplItem::Fn(method));
                continue;
            }
        };

        let ty = notifiable_of(&method)?;
        match &notifiable {
            None => notifiable = Some(ty.to_token_stream()),
            Some(existing) if existing.to_string() == ty.to_token_stream().to_string() => {}
            Some(existing) => {
                return Err(syn::Error::new_spanned(
                    ty,
                    format!(
                        "所有方法必须使用相同接收人类型 `&{existing}`，其他类型请单独实现 `#[notification]`"
                    ),
                ));
            }
        }
        method.vis = Visibility::Inherited;
        match message {
            Some(message) => {
                wrap_in_result(&mut method);
                messages.push((message, method));
            }
            None => channels = Some(method),
        }
    }

    messages.sort_by_key(|(message, _)| match message {
        Message::Mail => 0,
        Message::Sms => 1,
        Message::Via(_) => 2,
    });
    let Some(notifiable) = notifiable.filter(|_| !messages.is_empty()) else {
        return Err(syn::Error::new_spanned(
            &implementation.self_ty,
            "通知需要 `mail`、`sms`、`slack` 或 `#[via(Channel)]` 方法",
        ));
    };

    let ty = implementation.self_ty.to_token_stream();
    let (impl_generics, _, where_clause) = implementation.generics.split_for_impl();
    let (impl_generics, where_clause) = (
        impl_generics.to_token_stream(),
        where_clause.to_token_stream(),
    );
    let listed: Vec<TokenStream> = messages
        .iter()
        .map(|(message, _)| match message {
            Message::Mail => quote!(::openrust::notification::Mail),
            Message::Sms => quote!(::openrust_sms::SmsNotification),
            Message::Via(channel) => channel.clone(),
        })
        .collect();
    let listed = match listed.as_slice() {
        [channel] => quote!(#channel),
        channels => quote!((#(#channels),*)),
    };
    let traits: Vec<TokenStream> = messages
        .into_iter()
        .map(|(message, mut method)| {
            let to = match message {
                Message::Mail => quote!(ToMail<#notifiable>),
                Message::Sms => {
                    method.sig.ident = syn::Ident::new("message", method.sig.ident.span());
                    quote!(ToChannel<::openrust_sms::SmsNotification, #notifiable>)
                }
                Message::Via(channel) => {
                    method.sig.ident = syn::Ident::new("message", method.sig.ident.span());
                    quote!(ToChannel<#channel, #notifiable>)
                }
            };
            quote! {
                #[allow(refining_impl_trait)]
                impl #impl_generics ::openrust::notification::#to for #ty #where_clause {
                    #method
                }
            }
        })
        .collect();
    let remaining = (!remaining.is_empty()).then(|| {
        implementation.items = remaining;
        quote!(#implementation)
    });

    Ok(quote! {
        #remaining

        impl #impl_generics ::openrust::notification::Notification<#notifiable> for #ty #where_clause {
            type Channels = #listed;

            #channels
        }

        #(#traits)*
    })
}

enum Message {
    Mail,
    Sms,
    Via(TokenStream),
}

fn take_via(method: &mut ImplItemFn) -> syn::Result<Option<TokenStream>> {
    let mut channel = None;
    let mut error = None;
    method.attrs.retain(|attribute| {
        if !attribute.path().is_ident("via") {
            return true;
        }
        match (attribute.parse_args::<syn::Path>(), &channel) {
            (Ok(path), None) => channel = Some(path.to_token_stream()),
            (Ok(_), Some(_)) => {
                error = Some(syn::Error::new_spanned(
                    attribute,
                    "每个方法只能指定一个通知渠道",
                ));
            }
            (Err(_), _) => {
                error = Some(syn::Error::new_spanned(
                    attribute,
                    "`via` 必须指定一个通知渠道，如 `#[via(Slack)]`",
                ));
            }
        }
        false
    });

    error.map_or(Ok(channel), Err)
}

fn wrap_in_result(method: &mut ImplItemFn) {
    let ReturnType::Type(_, ty) = &method.sig.output else {
        return;
    };
    if matches!(&**ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "Result"))
    {
        return;
    }
    let ty = ty.to_token_stream();
    let block = &method.block;
    let opaque = ty
        .clone()
        .into_iter()
        .any(|token| matches!(token, TokenTree::Ident(ident) if ident == "impl"));
    let closure = if opaque {
        quote!(|| #block)
    } else {
        quote!(|| -> #ty #block)
    };
    method.block = parse_quote!({ ::core::result::Result::Ok((#closure)()) });
    method.sig.output = parse_quote!(-> ::openrust::Result<#ty>);
}

fn notifiable_of(method: &ImplItemFn) -> syn::Result<&Type> {
    let name = &method.sig.ident;
    if let Some(asyncness) = &method.sig.asyncness {
        return Err(syn::Error::new_spanned(
            asyncness,
            format!("`{name}` 不能是异步方法，请在发送通知前加载数据"),
        ));
    }
    let mut inputs = method.sig.inputs.iter();
    let receiver = matches!(
        inputs.next(),
        Some(FnArg::Receiver(receiver)) if receiver.reference.is_some() && receiver.mutability.is_none()
    );
    let notifiable = match inputs.next() {
        Some(FnArg::Typed(argument)) => match &*argument.ty {
            Type::Reference(reference) if reference.mutability.is_none() => Some(&*reference.elem),
            _ => None,
        },
        _ => None,
    };

    match notifiable {
        Some(notifiable) if receiver => Ok(notifiable),
        _ => Err(syn::Error::new_spanned(
            &method.sig,
            format!("`{name}` 需要 `&self` 和接收人引用，如 `fn {name}(&self, user: &User)`"),
        )),
    }
}
