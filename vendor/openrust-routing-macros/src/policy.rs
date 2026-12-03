use proc_macro2::{Span, TokenStream};
use quote::{ToTokens as _, format_ident, quote, quote_spanned};
use syn::{
    Error, FnArg, GenericArgument, Ident, ImplItem, ImplItemFn, ItemImpl, LitStr, PatType,
    PathArguments, Type, ext::IdentExt as _,
};

pub(super) fn expand(mut implementation: ItemImpl) -> syn::Result<TokenStream> {
    if let Some((_, source, _)) = &implementation.trait_ {
        return Err(Error::new_spanned(
            source,
            "policy 只能用于类型自身的 impl 块",
        ));
    }
    if !implementation.generics.params.is_empty() || implementation.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            &implementation.generics,
            "policy 的 impl 不能有泛型",
        ));
    }
    let before = implementation.items.iter().find_map(|item| match item {
        ImplItem::Fn(method) if method.sig.ident == "before" => Some(method),
        _ => None,
    });
    let before = before.map(Before::parse).transpose()?;
    let mut actor = before.as_ref().map(|before| before.actor.clone());
    let mut send_checks = Vec::new();

    for item in &mut implementation.items {
        let ImplItem::Fn(method) = item else { continue };
        if method.sig.ident == "before" {
            continue;
        }
        let (user, guest) = user_parameter(method, true)?;
        if method.sig.inputs.len() > 4 {
            return Err(Error::new_spanned(
                &method.sig.inputs,
                "策略方法在用户之后最多接收三个参数",
            ));
        }
        let user_type = user.to_token_stream().to_string();
        if let Some(expected) = &actor {
            if *expected != user_type {
                return Err(Error::new_spanned(
                    user,
                    format!("同一策略的用户类型必须一致，预期 {expected}"),
                ));
            }
        } else {
            actor = Some(user_type);
        }
        if method.sig.asyncness.is_some() {
            send_checks.push(send_check(method));
        }
        if let Some(before) = &before {
            prepend_before(method, before, guest);
        }
    }

    if !send_checks.is_empty() {
        implementation.items.push(ImplItem::Verbatim(quote! {
            #[doc(hidden)]
            #[allow(dead_code, reason = "用于编译期检查策略方法的 Future")]
            fn __openrust_check_policy_futures() {
                fn require_send<T: ::core::marker::Send>(_: T) {}
                #(#send_checks)*
            }
        }));
    }
    Ok(implementation.into_token_stream())
}

struct Before {
    actor: String,
    takes_ability: bool,
}

impl Before {
    fn parse(method: &ImplItemFn) -> syn::Result<Self> {
        if method.sig.asyncness.is_some() || method.sig.inputs.len() > 2 {
            return Err(Error::new_spanned(
                &method.sig,
                "策略 before 必须同步接收 &User，也可以接收能力名称 &str",
            ));
        }
        let (actor, _) = user_parameter(method, false)?;
        Ok(Self {
            actor: actor.to_token_stream().to_string(),
            takes_ability: method.sig.inputs.len() == 2,
        })
    }
}

fn user_parameter(method: &ImplItemFn, allow_guest: bool) -> syn::Result<(&Type, bool)> {
    let signature = &method.sig;
    if !super::plain_function(signature) {
        return Err(Error::new_spanned(
            signature,
            "策略方法必须是无泛型的安全关联函数",
        ));
    }
    let usage = if allow_guest {
        "策略方法的首个参数必须是 &User 或 Option<&User>"
    } else {
        "策略 before 的首个参数必须是 &User"
    };
    let Some(FnArg::Typed(first)) = signature.inputs.first() else {
        return Err(Error::new_spanned(signature, usage));
    };
    let guest = allow_guest.then(|| option_inner(&first.ty)).flatten();
    match guest.unwrap_or(&first.ty) {
        Type::Reference(reference) if reference.mutability.is_none() => {
            Ok((&reference.elem, guest.is_some()))
        }
        _ => Err(Error::new_spanned(&first.ty, usage)),
    }
}

fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    let segment = path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    if segment.ident == "Option"
        && let Some(GenericArgument::Type(inner)) = arguments.args.first()
    {
        return Some(inner);
    }
    None
}

fn prepend_before(method: &mut ImplItemFn, before: &Before, guest: bool) {
    let Some(FnArg::Typed(PatType { pat, .. })) = method.sig.inputs.first_mut() else {
        unreachable!("已检查用户参数");
    };
    let user = Ident::new("__policy_user", Span::mixed_site());
    let original = std::mem::replace(&mut **pat, syn::parse_quote!(#user));
    let name = LitStr::new(
        &method.sig.ident.unraw().to_string(),
        method.sig.ident.span(),
    );
    let name_argument = before.takes_ability.then(|| quote!(, #name));
    let call = |argument: &Ident| {
        quote! {
            if let ::core::option::Option::Some(allowed) = Self::before(#argument #name_argument) {
                return ::openrust::auth::policy_method::PolicyBeforeResult::from_before(allowed);
            }
        }
    };
    let hook = if guest {
        let member = Ident::new("__policy_member", Span::mixed_site());
        let call = call(&member);
        quote!(if let ::core::option::Option::Some(#member) = #user { #call })
    } else {
        call(&user)
    };
    let body = &method.block.stmts;
    method.block = syn::parse_quote!({
        #hook
        let #original = #user;
        #(#body)*
    });
}

fn send_check(method: &ImplItemFn) -> TokenStream {
    let name = &method.sig.ident;
    let cfg = method
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    let arguments = (0..method.sig.inputs.len())
        .map(|index| format_ident!("argument_{index}"))
        .collect::<Vec<_>>();
    let types = method.sig.inputs.iter().map(|argument| match argument {
        FnArg::Typed(argument) => &argument.ty,
        FnArg::Receiver(_) => unreachable!("已检查用户参数"),
    });
    quote_spanned! {name.span()=>
        #(#cfg)*
        let _ = |#(#arguments: #types),*| require_send(Self::#name(#(#arguments),*));
    }
}
