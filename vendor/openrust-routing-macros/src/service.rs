use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{
    Attribute, Error, Field, Fields, FnArg, GenericArgument, Ident, Item, ItemFn, ItemStruct,
    PathArguments, ReturnType, Type, parse::Parser, spanned::Spanned,
};

pub(super) fn expand(args: TokenStream, item: Item, singleton: bool) -> syn::Result<TokenStream> {
    let mut contracts = Vec::<Type>::new();
    syn::meta::parser(|meta| {
        if meta.path.is_ident("as") {
            contracts.push(meta.value()?.parse()?);
            Ok(())
        } else {
            Err(meta.error("仅支持 as = dyn Trait"))
        }
    })
    .parse2(args)?;
    match item {
        Item::Fn(item) => expand_function(item, &contracts, singleton),
        Item::Struct(item) => expand_struct(item, &contracts, singleton),
        _ => Err(Error::new_spanned(
            item,
            "服务属性须用于 async 函数或结构体",
        )),
    }
}

fn expand_function(item: ItemFn, contracts: &[Type], singleton: bool) -> syn::Result<TokenStream> {
    let sig = &item.sig;
    if sig.asyncness.is_none()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || sig.variadic.is_some()
        || !sig.generics.params.is_empty()
        || sig.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            sig,
            "服务工厂须为无泛型参数的安全 async 函数",
        ));
    }
    let service_type = (|| {
        let ReturnType::Type(_, output) = &sig.output else {
            return None;
        };
        let Type::Path(output) = output.as_ref() else {
            return None;
        };
        let PathArguments::AngleBracketed(args) = &output.path.segments.last()?.arguments else {
            return None;
        };
        let GenericArgument::Type(service) = args.args.first()? else {
            return None;
        };
        Some(service)
    })()
    .ok_or_else(|| {
        Error::new_spanned(
            &sig.output,
            "服务工厂须返回 Result<T, BindingResolutionError>",
        )
    })?;
    let name = &sig.ident;
    let dependencies = sig
        .inputs
        .iter()
        .map(|input| match input {
            // 工厂接收当前解析使用的容器借用，具体类型由编译器检查。
            FnArg::Typed(argument)
                if matches!(argument.ty.as_ref(), Type::Reference(ty) if ty.mutability.is_none()) =>
            {
                Ok(quote_spanned!(argument.ty.span()=> container))
            }
            FnArg::Typed(argument) => Ok(dependency(&argument.ty)),
            FnArg::Receiver(_) => Err(Error::new_spanned(input, "服务工厂不能使用 self 参数")),
        })
        .collect::<syn::Result<Vec<_>>>()?;
    let registration = registration(
        name,
        &quote!(#service_type),
        &item.attrs,
        contracts,
        singleton,
        quote!(#name(#(#dependencies),*).await?),
    );
    Ok(quote!(#item #registration))
}

fn expand_struct(
    mut item: ItemStruct,
    contracts: &[Type],
    singleton: bool,
) -> syn::Result<TokenStream> {
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(Error::new_spanned(
            &item.generics,
            "服务结构体不能使用泛型参数",
        ));
    }
    let name = &item.ident;
    let fields = match &mut item.fields {
        Fields::Named(fields) => {
            let fields = fields
                .named
                .iter_mut()
                .map(|field| {
                    let value = field_value(field)?;
                    let name = &field.ident;
                    let cfg = field
                        .attrs
                        .iter()
                        .filter(|attr| attr.path().is_ident("cfg"));
                    Ok(quote!(#(#cfg)* #name: #value))
                })
                .collect::<syn::Result<Vec<_>>>()?;
            quote!({ #(#fields),* })
        }
        Fields::Unnamed(fields) => {
            let fields = fields
                .unnamed
                .iter_mut()
                .map(|field| {
                    let value = field_value(field)?;
                    let cfg = field
                        .attrs
                        .iter()
                        .filter(|attr| attr.path().is_ident("cfg"));
                    Ok(quote!(#(#cfg)* #value))
                })
                .collect::<syn::Result<Vec<_>>>()?;
            quote!((#(#fields),*))
        }
        Fields::Unit => quote!(),
    };
    let registration = registration(
        name,
        &quote!(#name),
        &item.attrs,
        contracts,
        singleton,
        quote!(#name #fields),
    );
    Ok(quote!(#item #registration))
}

fn field_value(field: &mut Field) -> syn::Result<TokenStream> {
    let mut inject = false;
    for attr in field
        .attrs
        .extract_if(.., |attr| attr.path().is_ident("inject"))
    {
        if inject || !matches!(attr.meta, syn::Meta::Path(_)) {
            return Err(Error::new_spanned(attr, "字段仅接受一个无参数的 #[inject]"));
        }
        inject = true;
    }
    if inject {
        Ok(dependency(&field.ty))
    } else {
        let ty = &field.ty;
        Ok(quote_spanned!(ty.span()=> <#ty as ::core::default::Default>::default()))
    }
}

fn dependency(ty: &Type) -> TokenStream {
    quote_spanned!(ty.span()=> <#ty as ::openrust::container::__ServiceDependency>::resolve(container).await?)
}

fn registration(
    name: &Ident,
    service_type: &TokenStream,
    attrs: &[Attribute],
    contracts: &[Type],
    singleton: bool,
    build: TokenStream,
) -> TokenStream {
    let method = if singleton {
        quote!(singleton_async)
    } else {
        quote!(bind_async)
    };
    let cfg = attrs.iter().filter(|attr| attr.path().is_ident("cfg"));
    quote! {
        #(#cfg)*
        const _: () = {
            use ::openrust::contracts::container::Container as _;
            ::openrust::container::__inventory::submit! {
                ::openrust::container::__ServiceRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    name: ::core::concat!(::core::module_path!(), "::", ::core::stringify!(#name)),
                    keys: || ::std::vec![
                        ::std::any::TypeId::of::<#service_type>(),
                        #(::std::any::TypeId::of::<#contracts>()),*
                    ],
                    register: |container| ::std::boxed::Box::pin(async move {
                        container.#method::<#service_type, _>(|#[allow(unused_variables)] container| ::std::boxed::Box::pin(async move {
                            let service = #build;
                            ::core::result::Result::Ok(::std::sync::Arc::new(service))
                        })).await?;
                        #(container.#method::<#contracts, _>(|container| ::std::boxed::Box::pin(async move {
                            let service: ::std::sync::Arc<#contracts> =
                                container.make_async::<#service_type>().await?;
                            ::core::result::Result::Ok(service)
                        })).await?;)*
                        ::core::result::Result::Ok(())
                    }),
                }
            }
        };
    }
}
