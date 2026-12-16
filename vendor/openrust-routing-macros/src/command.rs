use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Error, FnArg, ItemFn, LitStr, Meta, Pat, Result, Token, Type,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

struct Options {
    name: Option<LitStr>,
    attributes: Punctuated<Meta, Token![,]>,
}

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let name = if input.peek(LitStr) {
            let name = input.parse()?;
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
            Some(name)
        } else {
            None
        };
        Ok(Self {
            name,
            attributes: Punctuated::parse_terminated(input)?,
        })
    }
}

pub(crate) fn expand(args: TokenStream, item: syn::Item) -> Result<TokenStream> {
    let options: Options = syn::parse2(args)?;
    let mut item = item;
    match &mut item {
        syn::Item::Fn(function) => console_lifetime(&mut function.sig),
        syn::Item::Impl(block) => {
            for item in &mut block.items {
                if let syn::ImplItem::Fn(method) = item
                    && method.sig.ident == "handle"
                {
                    console_lifetime(&mut method.sig);
                }
            }
        }
        _ => {}
    }
    match item {
        syn::Item::Fn(function) => expand_function(options, function),
        syn::Item::Impl(block) => expand_impl(options, block),
        _ => Err(Error::new_spanned(
            item,
            "命令宏需要异步函数或结构体的 impl 块",
        )),
    }
}

// 异步函数参数中的 Console 借用输出流，补全省略的生命周期。
fn console_lifetime(signature: &mut syn::Signature) {
    for input in &mut signature.inputs {
        if let FnArg::Typed(argument) = input
            && let Type::Reference(reference) = argument.ty.as_mut()
            && reference.mutability.is_some()
            && let Type::Path(path) = reference.elem.as_mut()
            && let Some(segment) = path.path.segments.last_mut()
            && (segment.ident == "Console" || segment.ident == "CommandIo")
            && segment.arguments.is_none()
        {
            segment.arguments = syn::PathArguments::AngleBracketed(syn::parse_quote!(<'_>));
        }
    }
}

fn expand_impl(options: Options, block: syn::ItemImpl) -> Result<TokenStream> {
    if block.trait_.is_some() || !block.generics.params.is_empty() {
        return Err(Error::new_spanned(&block, "命令需要非泛型的固有 impl 块"));
    }
    if let Some(name) = options.name {
        return Err(Error::new_spanned(name, "请在结构体上用 Clap 声明命令名称"));
    }
    let mut long_running = false;
    let mut ticks = false;
    for attr in options.attributes {
        match attr {
            Meta::Path(path) if path.is_ident("long_running") => long_running = true,
            Meta::Path(path) if path.is_ident("with_ticks") => ticks = true,
            _ => {
                return Err(Error::new_spanned(
                    attr,
                    "命令 impl 仅支持 long_running 和 with_ticks",
                ));
            }
        }
    }
    let handler = block
        .items
        .iter()
        .find_map(|item| match item {
            syn::ImplItem::Fn(method) if method.sig.ident == "handle" => Some(method),
            _ => None,
        })
        .ok_or_else(|| Error::new_spanned(&block.self_ty, "命令必须提供 async fn handle(self)"))?;
    let sig = &handler.sig;
    if sig.asyncness.is_none()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
        || !matches!(sig.receiver(), Some(receiver) if receiver.reference.is_none() && receiver.colon_token.is_none())
    {
        return Err(Error::new_spanned(
            sig,
            "命令需要非泛型的安全异步方法 handle(self, ...)",
        ));
    }
    let mut console = false;
    let mut setup = Vec::new();
    let mut arguments = Vec::new();
    for (index, arg) in sig.inputs.iter().skip(1).enumerate() {
        let FnArg::Typed(arg) = arg else {
            return Err(Error::new_spanned(arg, "self 必须是首个参数"));
        };
        let ty = arg.ty.as_ref();
        let binding = quote::format_ident!("command_argument_{index}");
        let value = match ty {
            Type::Reference(reference) => match type_name(&reference.elem).as_deref() {
                Some("Application") if reference.mutability.is_none() => quote!(&app),
                Some("Console" | "CommandIo") if reference.mutability.is_some() && !console => {
                    console = true;
                    quote!(__console)
                }
                _ => {
                    return Err(Error::new_spanned(
                        ty,
                        "命令只支持借用 &Application 或一个 &mut Console",
                    ));
                }
            },
            _ => {
                setup.push(quote! {
                    let #binding = <#ty as ::openrust::container::__ServiceDependency>::resolve(
                        ::openrust::contracts::foundation::Application::container(&app)
                    ).await.map_err(::openrust::console::ConsoleError::from_source)?;
                });
                quote!(#binding)
            }
        };
        arguments.push(value);
    }
    let ty = &block.self_ty;
    let cfg = handler
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    let long_running = long_running || ticks;
    let application = (sig.inputs.len() > 1 + usize::from(console)).then(|| {
        quote! {
            let app = ::openrust::foundation::console::__command_application()?;
        }
    });
    Ok(quote! {
        #block

        #(#cfg)*
        impl ::openrust::console::Command for #ty {
            const LONG_RUNNING: bool = #long_running;
            const TICKS: bool = #ticks;

            async fn handle(
                self,
                __console: &mut ::openrust::console::Console<'_>,
            ) -> ::openrust::Result<u8> {
                #application
                #(#setup)*
                let result = <#ty>::handle(self, #(#arguments),*).await;
                ::openrust::console::CommandResult::into_result(result)
            }
        }
    })
}

fn expand_function(options: Options, mut function: ItemFn) -> Result<TokenStream> {
    let signature = &mut function.sig;
    if signature.asyncness.is_none()
        || signature.unsafety.is_some()
        || !signature.generics.params.is_empty()
        || signature.abi.is_some()
    {
        return Err(Error::new_spanned(
            signature,
            "Artisan 命令必须是安全的非泛型异步函数",
        ));
    }

    let mut long_running = false;
    let mut ticks = false;
    let attributes: Vec<_> = options
        .attributes
        .into_iter()
        .filter(|attribute| {
            if matches!(attribute, Meta::Path(path) if path.is_ident("long_running")) {
                long_running = true;
                false
            } else if matches!(attribute, Meta::Path(path) if path.is_ident("with_ticks")) {
                ticks = true;
                false
            } else {
                true
            }
        })
        .collect();
    let name = signature.ident.clone();
    if options.name.is_none()
        && !attributes.iter().any(
            |attribute| matches!(attribute, Meta::NameValue(value) if value.path.is_ident("name")),
        )
    {
        return Err(Error::new_spanned(
            name,
            "Artisan 命令必须指定名称，例如 #[command(\"reports:count\")]",
        ));
    }
    let command_name = options.name.iter().map(|name| quote!(name = #name));
    let mut fields = Vec::new();
    let mut setup = Vec::new();
    let mut arguments = Vec::new();
    let mut console = false;
    for (index, argument) in signature.inputs.iter_mut().enumerate() {
        let FnArg::Typed(argument) = argument else {
            return Err(Error::new_spanned(argument, "Artisan 命令函数不接收 self"));
        };
        let ty = argument.ty.as_ref();
        let mut field_attrs = Vec::new();
        argument.attrs.retain(|attr| {
            if ["doc", "arg", "command", "clap", "value"]
                .iter()
                .any(|name| attr.path().is_ident(name))
            {
                field_attrs.push(attr.clone());
                false
            } else {
                true
            }
        });
        if let Some(condition) = argument
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cfg"))
        {
            return Err(Error::new_spanned(
                condition,
                "请将 #[cfg(...)] 放在 Artisan 命令函数上",
            ));
        }
        let binding = quote::format_ident!("command_argument_{index}");
        let value = match ty {
            Type::Reference(reference) => match type_name(&reference.elem).as_deref() {
                Some("Application") if reference.mutability.is_none() => quote!(app),
                Some("Console" | "CommandIo") if reference.mutability.is_some() && !console => {
                    console = true;
                    setup.push(quote!(let mut #binding = input.io(output);));
                    quote!(&mut #binding)
                }
                _ => {
                    return Err(Error::new_spanned(
                        ty,
                        "命令只支持借用 &Application 或一个 &mut Console",
                    ));
                }
            },
            _ if matches!(type_name(ty).as_deref(), Some("Inject" | "Section")) => {
                setup.push(quote! {
                    let #binding = <#ty as ::openrust::container::__ServiceDependency>::resolve(
                        ::openrust::contracts::foundation::Application::container(app)
                    ).await.map_err(::openrust::console::ConsoleError::from_source)?;
                });
                quote!(#binding)
            }
            _ => {
                let Pat::Ident(field) = argument.pat.as_ref() else {
                    return Err(Error::new_spanned(
                        &argument.pat,
                        "命令参数必须有具名标识符",
                    ));
                };
                let field = &field.ident;
                fields.push(quote!(#(#field_attrs)* #field: #ty));
                arguments.push(quote!(command_args.#field));
                continue;
            }
        };
        if let Some(attribute) = field_attrs.first() {
            return Err(Error::new_spanned(
                attribute,
                "仅命令行参数支持 Clap 属性和参数说明",
            ));
        }
        arguments.push(value);
    }

    let cfg: Vec<_> = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .collect();
    let docs: Vec<_> = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .collect();
    let long_running = (long_running || ticks).then(|| quote!(.long_running()));
    let ticks = ticks.then(|| quote!(.with_ticks()));
    Ok(quote! {
        #function

        #(#cfg)*
        const _: () = {
            use ::openrust::console::clap;

            #(#docs)*
            #[derive(clap::Parser)]
            #[command(#(#command_name,)* #(#attributes),*)]
            #[group(skip)]
            struct CommandArguments {
                #(#fields,)*
            }

            struct DiscoveredCommand(::openrust::console::CommandDefinition);

            impl ::openrust::console::ArtisanCommand for DiscoveredCommand {
                fn definition(&self) -> &::openrust::console::CommandDefinition {
                    &self.0
                }

                fn handle<'a>(
                    &'a self,
                    app: &'a ::openrust::Application,
                    input: &'a ::openrust::console::Input,
                    output: &'a mut ::openrust::console::Output,
                ) -> ::openrust::console::ConsoleFuture<'a, Result<i32, ::openrust::console::ConsoleError>> {
                    Box::pin(async move {
                        let command_args = <CommandArguments as clap::FromArgMatches>::from_arg_matches(input.matches())
                            .map_err(::openrust::console::ConsoleError::from_source)?;
                        #(#setup)*
                        ::openrust::console::__CommandResult::into_exit_code(#name(#(#arguments),*).await)
                    })
                }
            }

            ::openrust::console::__inventory::submit! {
                ::openrust::console::__CommandRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    name: || ::std::any::type_name_of_val(&#name),
                    build: || {
                        let definition = ::openrust::console::CommandDefinition::new(
                            <CommandArguments as clap::CommandFactory>::command()
                        ) #long_running #ticks;
                        Box::new(DiscoveredCommand(definition))
                    },
                }
            }
        };
    })
}

fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
        _ => None,
    }
}
