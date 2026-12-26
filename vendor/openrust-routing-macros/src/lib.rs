use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, ExprLit, GenericArgument, Ident, ImplItem, ItemImpl, Lit, LitStr,
    PathArguments, Result, Token, Type,
    parse::{Parse, ParseStream},
    parse_macro_input,
    punctuated::Punctuated,
};

// 函数式声明同时提供类型和构造器。用 Rust 类型名声明，再按函数名重导出两者。
fn generated_type(prefix: &str, name: &Ident) -> Ident {
    use syn::ext::IdentExt;
    let mut ty = String::from(prefix);
    for part in name.unraw().to_string().split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            ty.extend(first.to_uppercase());
            ty.extend(chars);
        }
    }
    quote::format_ident!("{ty}")
}

mod authenticatable;
mod command;
mod database_binding;
mod database_row;
mod embed;
mod event;
mod factory;
mod feature;
mod input_scalar;
mod job;
mod job_middleware;
mod join_row;
mod middleware;
mod migrations;
mod model;
mod model_fill;
mod model_update;
mod morph;
mod once;
mod policy;
mod queue_callback;
mod queueable;
mod resource;
mod schedule;
mod schema;
mod section;
mod seeder;
mod service;
mod sql_template;
mod status;
mod testing;
mod validation;
mod workflow;

/// 声明由应用启动过程发现的 Artisan 命令函数。
#[proc_macro_attribute]
pub fn command(args: TokenStream, input: TokenStream) -> TokenStream {
    command::expand(args.into(), parse_macro_input!(input as syn::Item))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 从模块登记常规资源处理器，可显式列出动作。
#[proc_macro]
pub fn resource(input: TokenStream) -> TokenStream {
    resource::expand(&parse_macro_input!(input as syn::UseTree))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明应用启动时发现的计划任务。
#[proc_macro_attribute]
pub fn schedule_tasks(args: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    schedule::expand(parse_macro_input!(input as syn::ItemFn))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 将异步函数的结果按其参数记忆化到当前应用执行作用域。
#[proc_macro_attribute]
pub fn once(args: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    once::expand(parse_macro_input!(input as syn::ItemFn))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_attribute]
pub fn listener(args: TokenStream, input: TokenStream) -> TokenStream {
    event::listener(args.into(), parse_macro_input!(input as syn::Item))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(Event, attributes(event))]
pub fn derive_event(input: TokenStream) -> TokenStream {
    event::derive(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

mod mailable;
mod notification;
mod notification_channel;
mod slack_markdown;

#[proc_macro_derive(Mailable, attributes(mail))]
pub fn derive_mailable(input: TokenStream) -> TokenStream {
    mailable::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 根据接收人和消息方法生成类型化通知实现。
#[proc_macro_attribute]
pub fn notification(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(proc_macro2::Span::call_site(), "通知属性不接受参数")
            .into_compile_error()
            .into();
    }
    notification::expand(parse_macro_input!(input as ItemImpl))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 注册类型化通知渠道和对应的投递任务。
#[proc_macro_attribute]
pub fn notification_channel(args: TokenStream, input: TokenStream) -> TokenStream {
    notification_channel::expand(args.into(), parse_macro_input!(input as ItemImpl))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 格式化 Slack 消息，转义普通参数，保留显式 Markdown。
#[proc_macro]
pub fn slack_markdown(input: TokenStream) -> TokenStream {
    slack_markdown::expand_markdown(parse_macro_input!(input as slack_markdown::Markdown))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 注册 Slack 交互及其加密队列任务。
#[proc_macro_attribute]
pub fn slack_action(args: TokenStream, input: TokenStream) -> TokenStream {
    job::slack_action(args.into(), parse_macro_input!(input as ItemImpl))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明类型化队列任务并注册 Worker 处理器。
#[proc_macro_attribute]
pub fn job(args: TokenStream, input: TokenStream) -> TokenStream {
    job::expand(args.into(), parse_macro_input!(input as ItemImpl))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明函数式队列任务中间件。
#[proc_macro_attribute]
pub fn job_middleware(args: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    job_middleware::expand(parse_macro_input!(input as syn::ItemFn))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明类型化队列回调。
#[proc_macro_attribute]
pub fn queue_callback(args: TokenStream, input: TokenStream) -> TokenStream {
    queue_callback::expand(args.into(), parse_macro_input!(input as syn::Item))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 将队列输入字段编码为 JSON，模型字段保存其主键。
#[proc_macro_derive(Queueable, attributes(serde))]
pub fn derive_queueable(input: TokenStream) -> TokenStream {
    queueable::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明并注册持久化工作流。
#[proc_macro_attribute]
pub fn workflow(args: TokenStream, input: TokenStream) -> TokenStream {
    workflow::expand(args.into(), parse_macro_input!(input as ItemImpl))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 将函数声明为具有作用域和返回值类型的特性开关。
#[proc_macro_attribute]
pub fn flag(args: TokenStream, input: TokenStream) -> TokenStream {
    feature::expand(parse_macro_input!(args), parse_macro_input!(input))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[doc(hidden)]
#[proc_macro]
pub fn __migration_build(input: TokenStream) -> TokenStream {
    let _: syn::parse::Nothing = parse_macro_input!(input as syn::parse::Nothing);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("编译时间早于 Unix 纪元");
    let build = time.as_secs().rotate_left(32)
        ^ u64::from(time.subsec_nanos())
        ^ u64::from(std::process::id());
    quote!(#build).into()
}

/// 在模块级声明一组编译嵌入的迁移。
#[proc_macro]
pub fn migrations(input: TokenStream) -> TokenStream {
    migrations::expand(parse_macro_input!(input))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[doc(hidden)]
#[proc_macro]
pub fn __package_migration_assets(input: TokenStream) -> TokenStream {
    migrations::expand_package(parse_macro_input!(input))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 编译嵌入指定目录的连接 Schema 快照。
#[proc_macro]
pub fn schema(input: TokenStream) -> TokenStream {
    schema::expand(parse_macro_input!(input as LitStr))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 编译 SQL 字面量中的值、列表和行展开。
#[proc_macro]
pub fn database_query(input: TokenStream) -> TokenStream {
    sql_template::expand(parse_macro_input!(input as sql_template::Input))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 编译查询构建器中的 SQL 表达式。
#[proc_macro]
pub fn database_raw(input: TokenStream) -> TokenStream {
    sql_template::expand_raw(parse_macro_input!(input as Expr))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 将具名数据库列映射到结构体字段。
#[proc_macro_derive(FromRow, attributes(db))]
pub fn derive_database_row(input: TokenStream) -> TokenStream {
    database_row::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 在中立查询中将应用类型用作 JSON 参数和列值。
#[proc_macro_derive(Json)]
pub fn derive_database_json(input: TokenStream) -> TokenStream {
    database_binding::json(parse_macro_input!(input as syn::DeriveInput)).into()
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

/// 声明多对多关系的中间表列与列值构建器。
#[proc_macro_attribute]
pub fn join_row(args: TokenStream, input: TokenStream) -> TokenStream {
    join_row::expand(
        parse_macro_input!(args as join_row::Options),
        parse_macro_input!(input as syn::ItemStruct),
    )
    .unwrap_or_else(Error::into_compile_error)
    .into()
}

/// 以结构体字段语法构造一次中间表写入的列值。
#[proc_macro]
pub fn joined(input: TokenStream) -> TokenStream {
    join_row::expand_values(parse_macro_input!(input as syn::ExprStruct))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明带类型化列和关系字段的 Eloquent 模型。
#[proc_macro_attribute]
pub fn model(args: TokenStream, input: TokenStream) -> TokenStream {
    model::expand(
        parse_macro_input!(args as model::Options),
        parse_macro_input!(input as syn::ItemStruct),
    )
    .unwrap_or_else(Error::into_compile_error)
    .into()
}

/// 声明自定义搜索文档中的索引字段。
#[proc_macro_derive(Document, attributes(search))]
pub fn derive_search_document(input: TokenStream) -> TokenStream {
    model::derive_document(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明返回模型类型化创建草稿的工厂。
#[proc_macro_attribute]
pub fn factory(args: TokenStream, input: TokenStream) -> TokenStream {
    factory::expand(
        parse_macro_input!(args as syn::Path),
        parse_macro_input!(input as syn::ItemStruct),
    )
    .unwrap_or_else(Error::into_compile_error)
    .into()
}

/// 声明多态关系允许的模型枚举。
#[proc_macro_attribute]
pub fn morph(args: TokenStream, input: TokenStream) -> TokenStream {
    let _: syn::parse::Nothing = parse_macro_input!(args);
    morph::expand(parse_macro_input!(input as syn::ItemEnum))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 编译嵌入相对于当前包目录的一组资源文件。
#[proc_macro]
pub fn embed(input: TokenStream) -> TokenStream {
    embed::expand(parse_macro_input!(input as LitStr))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明独立单元测试或在应用作用域中运行的测试。
#[proc_macro_attribute]
pub fn test(args: TokenStream, input: TokenStream) -> TokenStream {
    testing::expand(
        parse_macro_input!(args as testing::Arguments),
        parse_macro_input!(input as syn::ItemFn),
    )
    .unwrap_or_else(Error::into_compile_error)
    .into()
}

/// 根据具名字段生成用户身份和凭据访问。
#[proc_macro_derive(Authenticatable, attributes(auth, __auth_column))]
pub fn derive_authenticatable(input: TokenStream) -> TokenStream {
    authenticatable::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 标记具有邮箱验证地址及状态的具体用户类型。
#[proc_macro_derive(MustVerifyEmail, attributes(auth))]
pub fn derive_must_verify_email(input: TokenStream) -> TokenStream {
    authenticatable::expand_must_verify_email(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 标记认证跳转所用的异步页面处理器。
#[proc_macro_attribute]
pub fn auth_page(args: TokenStream, input: TokenStream) -> TokenStream {
    let page = parse_macro_input!(args as Ident);
    let function = parse_macro_input!(input as syn::ItemFn);
    let kind = match page.to_string().as_str() {
        "login" => quote!(Login),
        "home" => quote!(Home),
        "reset_password" => quote!(ResetPassword),
        "verification_notice" => quote!(VerificationNotice),
        "verify_email" => quote!(VerifyEmail),
        _ => {
            return Error::new_spanned(
                page,
                "认证页面类型须为 login、home、reset_password、verification_notice 或 verify_email",
            )
            .into_compile_error()
            .into();
        }
    };
    if !plain_async_handler(&function.sig) {
        return Error::new_spanned(&function.sig, "page 需要无泛型的安全异步函数")
            .into_compile_error()
            .into();
    }
    let name = &function.sig.ident;
    quote! {
        #function

        ::openrust::auth::__inventory::submit! {
            ::openrust::auth::__Page {
                crate_name: ::core::env!("CARGO_CRATE_NAME"),
                kind: ::openrust::auth::__PageKind::#kind,
                handler: || ::openrust::routing::HandlerId::of(#name),
                location: ::core::concat!(::core::file!(), ":", ::core::line!()),
            }
        }
    }
    .into()
}

/// 在处理器定义处检查实际的路由注册约束。
#[proc_macro_attribute]
pub fn debug_handler(args: TokenStream, input: TokenStream) -> TokenStream {
    use syn::spanned::Spanned as _;

    let function = parse_macro_input!(input as syn::ItemFn);
    let signature = &function.sig;
    if !args.is_empty() || !plain_async_handler(signature) {
        return Error::new_spanned(
            signature,
            "debug_handler 需要无属性参数、无泛型的安全异步函数",
        )
        .into_compile_error()
        .into();
    }

    let debug = quote!(::openrust::routing::__debug);
    let last = signature.inputs.len().checked_sub(1);
    let arguments = signature.inputs.iter().enumerate().map(|(index, input)| {
        let syn::FnArg::Typed(argument) = input else {
            unreachable!("plain_async_handler 已排除 self 参数");
        };
        let ty = &argument.ty;
        if Some(index) == last {
            quote_spanned!(ty.span()=> #debug::last_argument::<#ty, _>();)
        } else {
            quote_spanned!(ty.span()=> #debug::argument::<#ty, _>();)
        }
    });
    let name = &signature.ident;
    let values = signature.inputs.iter().map(|_| quote!(#debug::value()));
    let call = quote_spanned!(name.span()=> #name(#(#values),*));
    let future = Ident::new("__route_handler_future", proc_macro2::Span::mixed_site());
    let (output_type, output_span) = match &signature.output {
        syn::ReturnType::Default => (quote!(()), name.span()),
        syn::ReturnType::Type(_, ty) => {
            use syn::visit_mut::VisitMut as _;

            let mut ty = *ty.clone();
            let span = ty.span();
            InferOpaqueReturnTypes.visit_type_mut(&mut ty);
            (quote!(#ty), span)
        }
    };
    let output_check = if last.is_some() {
        "output"
    } else {
        "output_without_arguments"
    };
    let output_check = Ident::new(output_check, output_span);
    let mut output_future = future.clone();
    output_future.set_span(output_span.resolved_at(future.span()));
    let output = quote_spanned!(output_span=>
        #debug::#output_check::<#output_type, _>(&#output_future);
    );
    let send = quote_spanned!(name.span()=> #debug::send(#call););
    let handler = quote_spanned!(name.span()=> #debug::handler(#name););

    quote! {
        #function

        const _: fn() = || {
            #(#arguments)*
            let #future = #call;
            #output
            #send
            #handler
        };
    }
    .into()
}

struct InferOpaqueReturnTypes;

impl syn::visit_mut::VisitMut for InferOpaqueReturnTypes {
    fn visit_type_mut(&mut self, ty: &mut Type) {
        use syn::spanned::Spanned as _;

        // 由实际 Future 推断 impl Trait。类型宏也可能展开为 impl Trait。
        if matches!(ty, Type::ImplTrait(_) | Type::Macro(_)) {
            *ty = syn::parse_quote_spanned!(ty.span()=> _);
        } else {
            syn::visit_mut::visit_type_mut(self, ty);
        }
    }
}

fn plain_async_handler(signature: &syn::Signature) -> bool {
    signature.asyncness.is_some() && plain_function(signature)
}

fn plain_function(signature: &syn::Signature) -> bool {
    signature.unsafety.is_none()
        && signature.constness.is_none()
        && signature.abi.is_none()
        && signature.variadic.is_none()
        && signature.receiver().is_none()
        && signature.generics.params.is_empty()
        && signature.generics.where_clause.is_none()
}

/// 检查类型化策略方法，并将 before 钩子接入各项能力。
#[proc_macro_attribute]
pub fn policy(args: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    policy::expand(parse_macro_input!(input as ItemImpl))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 把包含类型化参数的异步函数接入 HTTP 中间件管线。
#[proc_macro_attribute]
pub fn middleware(args: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    middleware::expand(parse_macro_input!(input as syn::ItemFn))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 登记可由 Artisan 调用的播种函数。
#[proc_macro_attribute]
pub fn seeder(args: TokenStream, input: TokenStream) -> TokenStream {
    seeder::expand(args.into(), parse_macro_input!(input as syn::ItemFn))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// 为结构体声明独立于 HTTP 的验证规则。
#[proc_macro_derive(Validate, attributes(validate, serde, __openrust_transform))]
pub fn derive_validate(input: TokenStream) -> TokenStream {
    validation::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 验证时按 Serde 声明的名称比较无字段枚举。
#[proc_macro_derive(Enum)]
pub fn derive_enum(input: TokenStream) -> TokenStream {
    input_scalar::expand_enum(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 验证时使用单字段包装类型的内部值。
#[proc_macro_derive(Newtype)]
pub fn derive_newtype(input: TokenStream) -> TokenStream {
    input_scalar::expand_newtype(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 为请求输入结构体派生反序列化和验证声明。
#[proc_macro_attribute]
pub fn input(args: TokenStream, input: TokenStream) -> TokenStream {
    let options = parse_macro_input!(args as model_fill::InputOptions);
    validation::expand_input(parse_macro_input!(input as syn::ItemStruct), options.fills)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 为输入结构体声明类型化模型填充。
#[proc_macro_derive(Fill, attributes(fills, fill))]
pub fn derive_fill(input: TokenStream) -> TokenStream {
    model_fill::derive(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 使用模型列和填充结构体创建记录。
#[proc_macro]
pub fn create(input: TokenStream) -> TokenStream {
    model_fill::create(parse_macro_input!(input as model_fill::CreateInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 使用模型列和填充结构体准备一条或多条批量写入记录。
#[proc_macro]
pub fn row(input: TokenStream) -> TokenStream {
    model_fill::row(parse_macro_input!(input as syn::Expr))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 以结构体语法组装声明式模型的更新构建器。
#[proc_macro]
pub fn update(input: TokenStream) -> TokenStream {
    model_update::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// 声明只从 URL 查询字符串读取的类型化输入。
#[proc_macro_attribute]
pub fn query(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(proc_macro2::Span::call_site(), "query 接收无参数声明")
            .into_compile_error()
            .into();
    }
    validation::expand_query(parse_macro_input!(input as syn::ItemStruct))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明错误类型的 HTTP 响应状态。
#[proc_macro_derive(Status, attributes(status))]
pub fn derive_status(input: TokenStream) -> TokenStream {
    status::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 将结构体关联到应用配置键，并可声明一个启动加载函数。
#[proc_macro_derive(Section, attributes(section, env))]
pub fn derive_section(input: TokenStream) -> TokenStream {
    section::expand(parse_macro_input!(input as syn::DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明一个替换配置仓库中整段配置的加载函数。
#[proc_macro_attribute]
pub fn section(args: TokenStream, input: TokenStream) -> TokenStream {
    section::expand_replacement(args.into(), parse_macro_input!(input as syn::ItemFn))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明一个可在启动时发现的共享服务工厂。
#[proc_macro_attribute]
pub fn singleton(args: TokenStream, input: TokenStream) -> TokenStream {
    service::expand(args.into(), parse_macro_input!(input as syn::Item), true)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 声明一个可在启动时发现的瞬态服务工厂。
#[proc_macro_attribute]
pub fn bind(args: TokenStream, input: TokenStream) -> TokenStream {
    service::expand(args.into(), parse_macro_input!(input as syn::Item), false)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// 收集控制器和各动作的中间件属性。
#[proc_macro_attribute]
pub fn controller(args: TokenStream, input: TokenStream) -> TokenStream {
    let args = parse_macro_input!(args as ControllerArgs);
    let implementation = parse_macro_input!(input as ItemImpl);
    expand_controller(args, implementation)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[derive(Default)]
struct ControllerArgs {
    base: Option<syn::Type>,
}

impl Parse for ControllerArgs {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.is_empty() {
            return Ok(Self::default());
        }
        let key: Ident = input.parse()?;
        if key != "base" {
            return Err(Error::new(key.span(), "仅支持 base 参数"));
        }
        input.parse::<Token![=]>()?;
        Ok(Self {
            base: Some(input.parse()?),
        })
    }
}

fn expand_controller(args: ControllerArgs, mut implementation: ItemImpl) -> Result<Tokens> {
    if implementation.trait_.is_some() {
        return Err(Error::new_spanned(
            &implementation,
            "请在控制器的固有 impl 上使用此属性",
        ));
    }
    let mut declarations = Vec::new();
    read_declarations(&mut implementation.attrs, None, &mut declarations)?;
    for item in &mut implementation.items {
        if let ImplItem::Fn(method) = item {
            let name = method.sig.ident.to_string();
            let start = declarations.len();
            read_declarations(&mut method.attrs, Some(&name), &mut declarations)?;
            let cfg = method
                .attrs
                .iter()
                .filter(|attr| attr.path().is_ident("cfg"));
            let cfg = quote!(#(#cfg)*);
            for declaration in &mut declarations[start..] {
                *declaration = quote!(#cfg { entries.push(#declaration); });
            }
        }
    }
    let declaration_count = declarations.len();
    let inherited = args.base.map(|base| {
        quote! {
            entries.extend(<#base as ::openrust::routing::HasMiddleware>::middleware());
        }
    });
    let controller_type = &implementation.self_ty;
    let (generics, _, constraints) = implementation.generics.split_for_impl();
    let cfg = implementation
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    Ok(quote! {
        #implementation
        #(#cfg)*
        impl #generics ::openrust::routing::HasMiddleware for #controller_type #constraints {
            fn middleware() -> ::std::vec::Vec<::openrust::routing::ControllerMiddleware> {
                #[allow(unused_mut)]
                let mut entries = ::std::vec::Vec::with_capacity(#declaration_count);
                #inherited
                #(#declarations)*
                entries
            }
        }
    })
}

fn read_declarations(
    attributes: &mut Vec<Attribute>,
    action: Option<&str>,
    output: &mut Vec<Tokens>,
) -> Result<()> {
    let mut other = Vec::new();
    for attribute in std::mem::take(attributes) {
        let path = attribute.path();
        let mut declaration = if path.is_ident("middleware") || path.is_ident("without_middleware")
        {
            let spec = attribute.parse_args::<MiddlewareSpec>()?;
            if action.is_some() && (spec.only.is_some() || spec.except.is_some()) {
                return Err(Error::new_spanned(attribute, "动作属性已经限定了动作范围"));
            }
            spec.expand(path.is_ident("without_middleware"))?
        } else if path.is_ident("authorize") {
            let spec = attribute.parse_args::<AuthorizationSpec>()?;
            spec.expand()
        } else {
            other.push(attribute);
            continue;
        };
        if let Some(name) = action {
            declaration = quote!(#declaration.only(&[#name]));
        } else {
            declaration = quote!(entries.push(#declaration););
        }
        output.push(declaration);
    }
    *attributes = other;
    Ok(())
}

struct MiddlewareSpec {
    value: Expr,
    only: Option<syn::ExprArray>,
    except: Option<syn::ExprArray>,
}

impl Parse for MiddlewareSpec {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut spec = Self {
            value: input.parse()?,
            only: None,
            except: None,
        };
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let filter: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            let target = match filter.to_string().as_str() {
                "only" => &mut spec.only,
                "except" => &mut spec.except,
                _ => return Err(Error::new(filter.span(), "仅支持 only 和 except")),
            };
            if target.is_some() {
                return Err(Error::new(filter.span(), "重复的动作过滤条件"));
            }
            *target = Some(input.parse()?);
        }
        Ok(spec)
    }
}

impl MiddlewareSpec {
    fn expand(self, exclude: bool) -> Result<Tokens> {
        let value = self.value;
        let middleware = quote!(::openrust::routing::ControllerMiddleware);
        let mut declaration = match (&value, exclude) {
            (
                Expr::Lit(ExprLit {
                    lit: Lit::Str(_), ..
                }),
                true,
            ) => quote!(#middleware::without([#value])),
            (Expr::Array(_), true) => quote!(#middleware::without(#value)),
            (_, true) => return Err(Error::new_spanned(value, "请提供中间件名称或名称数组")),
            (
                Expr::Lit(ExprLit {
                    lit: Lit::Str(_), ..
                }),
                false,
            ) => quote!(#middleware::named(#value)),
            (Expr::Closure(_), false) => quote!(#middleware::from_fn(#value)),
            (Expr::Array(array), false) => {
                let names = array.elems.iter();
                quote!(#middleware::new([#((#names).into()),*]))
            }
            (_, false) => quote!(#value),
        };
        if let Some(only) = self.only {
            declaration = quote!(#declaration.only(&#only));
        }
        if let Some(except) = self.except {
            declaration = quote!(#declaration.except(&#except));
        }
        Ok(declaration)
    }
}

struct AuthorizationSpec {
    ability: LitStr,
    arguments: Punctuated<Expr, Token![,]>,
}

impl Parse for AuthorizationSpec {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let ability = input.parse()?;
        let arguments = if input.is_empty() {
            Punctuated::new()
        } else {
            input.parse::<Token![,]>()?;
            Punctuated::parse_terminated(input)?
        };
        Ok(Self { ability, arguments })
    }
}

impl AuthorizationSpec {
    fn expand(self) -> Tokens {
        let ability = self.ability;
        let arguments = self.arguments.iter().map(|arg| match arg {
            Expr::Lit(ExprLit {
                lit: Lit::Str(_), ..
            }) => quote!(.with_route_parameter(#arg)),
            _ => quote!(.with_argument(#arg)),
        });
        quote! {
            ::openrust::routing::ControllerMiddleware::authorize(
                ::openrust::auth::middleware::Authorize::new(#ability, ::std::iter::empty::<&str>())
                #(#arguments)*
            )
        }
    }
}

/// 声明模型的扩展实现或由扩展提供的重载方法。
#[proc_macro_attribute]
pub fn extension(args: TokenStream, item: TokenStream) -> TokenStream {
    let package = parse_macro_input!(args as LitStr);
    let item = Tokens::from(item);
    quote!(#[cfg(feature = #package)] #item).into()
}
