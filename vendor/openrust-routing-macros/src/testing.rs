use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Error, ItemFn, Path, Result, Token,
    parse::{Parse, ParseStream},
};

pub(crate) struct Arguments(Option<Path>);

impl Parse for Arguments {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.is_empty() {
            return Ok(Self(None));
        }
        let name: syn::Ident = input.parse()?;
        if name != "app" {
            return Err(Error::new(name.span(), "测试配置使用 app = 工厂路径"));
        }
        input.parse::<Token![=]>()?;
        let factory = input.parse()?;
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }
        if !input.is_empty() {
            return Err(input.error("只支持一个 app = 工厂路径"));
        }
        Ok(Self(Some(factory)))
    }
}

pub(crate) fn expand(Arguments(factory): Arguments, function: ItemFn) -> Result<TokenStream> {
    let signature = &function.sig;
    if signature.unsafety.is_some()
        || signature.constness.is_some()
        || signature.abi.is_some()
        || signature.variadic.is_some()
        || !signature.generics.params.is_empty()
        || signature.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            signature,
            "测试须为安全、非 const、无泛型的 Rust 函数",
        ));
    }
    if signature.inputs.len() > 1 || signature.receiver().is_some() {
        return Err(Error::new_spanned(
            &signature.inputs,
            "测试接受零个参数或一个 Application 参数",
        ));
    }
    let needs_app = !signature.inputs.is_empty() || factory.is_some();
    if !needs_app && signature.asyncness.is_none() {
        return Ok(quote! { #[::core::prelude::v1::test] #function });
    }

    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = function;
    let name = &sig.ident;
    let output = &sig.output;
    let await_test = sig.asyncness.as_ref().map(|_| quote!(.await));
    let run = if needs_app {
        let factory = factory.map_or_else(|| quote!(::app::testing::create), |path| quote!(#path));
        let application = syn::Ident::new("application", proc_macro2::Span::mixed_site());
        let (parameter, argument) = if sig.inputs.is_empty() {
            (quote!(_), None)
        } else {
            (quote!(#application), Some(quote!(#application)))
        };
        quote! {
            ::openrust::testing::__with_application(
                #factory(),
                ::core::concat!(::core::module_path!(), "::", ::core::stringify!(#name)),
                async move |#parameter| #name(#argument) #await_test,
            ).await
        }
    } else {
        quote!(#name().await)
    };
    Ok(quote! {
        #(#attrs)*
        #[::core::prelude::v1::test]
        #vis fn #name() #output {
            #sig #block
            ::openrust::testing::__run(async { #run })
        }
    })
}
