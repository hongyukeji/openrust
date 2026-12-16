//! 安装器只修改明确识别的 User 接入，保留其他源码及用户定制。
use crate::console::ConsoleError;
use syn::{
    Attribute, Expr, Item, ItemStruct, Meta, Stmt, Token, Type, UseTree, punctuated::Punctuated,
};

pub struct UserModelSource<'a> {
    source: &'a str,
    file: syn::File,
}
fn is_user(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.qself.is_none() && p.path.is_ident("User"))
}
const MODEL_PATH: &[&str] = &["openrust", "model", "model"];

pub(super) fn model_attribute(file: &syn::File, attribute: &Attribute) -> bool {
    let path = attribute.path();
    path.segments.len() == MODEL_PATH.len()
        && path
            .segments
            .iter()
            .zip(MODEL_PATH)
            .all(|(segment, name)| segment.ident == *name)
        || path.get_ident().is_some_and(|binding| {
            file.items.iter().any(|item| {
            matches!(item, Item::Use(import) if imports_model(&import.tree, binding, MODEL_PATH))
        })
        })
}

fn imports_model(tree: &UseTree, binding: &syn::Ident, path: &[&str]) -> bool {
    match (tree, path) {
        (UseTree::Group(group), _) => group
            .items
            .iter()
            .any(|item| imports_model(item, binding, path)),
        (UseTree::Path(tree), [part, rest @ ..]) if tree.ident == *part => {
            imports_model(&tree.tree, binding, rest)
        }
        (UseTree::Name(tree), [name]) => &tree.ident == binding && tree.ident == *name,
        (UseTree::Rename(tree), [name]) => &tree.rename == binding && tree.ident == *name,
        _ => false,
    }
}
fn returned_static(expr: &Expr) -> Option<&syn::Ident> {
    match expr {
        Expr::Reference(r) => match r.expr.as_ref() {
            Expr::Path(p) => p.path.get_ident(),
            _ => None,
        },
        Expr::Paren(p) => returned_static(&p.expr),
        Expr::Return(r) => r.expr.as_deref().and_then(returned_static),
        _ => None,
    }
}
fn metadata_chain(expr: &Expr) -> bool {
    match expr {
        Expr::MethodCall(c) => metadata_chain(&c.receiver),
        Expr::Call(c) => {
            matches!(c.func.as_ref(), Expr::Path(p) if p.path.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().ends_with(&["ModelMetadata".into(), "new".into()]))
        }
        _ => false,
    }
}
fn hidden(expr: &Expr) -> Option<&syn::ExprArray> {
    let Expr::MethodCall(c) = expr else {
        return None;
    };
    if c.method != "hidden" {
        return hidden(&c.receiver);
    }
    if c.args.len() != 1 {
        return None;
    }
    let Expr::Reference(r) = c.args.first()? else {
        return None;
    };
    let Expr::Array(a) = r.expr.as_ref() else {
        return None;
    };
    Some(a)
}
fn unsupported() -> ConsoleError {
    ConsoleError::new("无法安全识别 User 的声明或隐藏字段，请手动完成模型接入。")
}
impl<'a> UserModelSource<'a> {
    pub fn parse(source: &'a str) -> Result<Self, ConsoleError> {
        let tokens: proc_macro2::TokenStream = source
            .parse()
            .map_err(|e| ConsoleError::new(format!("User 源码词法解析失败：{e}")))?;
        let file = syn::parse2(tokens)
            .map_err(|e| ConsoleError::new(format!("User 源码语法解析失败：{e}")))?;
        Ok(Self { source, file })
    }
    pub fn implements(&self, name: &str) -> bool {
        self.file.items.iter().any(|item| matches!(item, Item::Impl(i) if is_user(&i.self_ty)
            && i.trait_.as_ref().is_some_and(|(negative,p,_)| negative.is_none() && p.segments.iter().map(|s|s.ident.to_string()).eq(name.split("::").map(str::to_owned)))))
    }
    /// 在唯一 User trait 实现中补入默认方法；已有自定义方法须手动接线。
    pub fn with_trait_method(
        &self,
        template: &str,
        trait_name: &str,
        method_name: &str,
    ) -> Result<String, ConsoleError> {
        let template_file = syn::parse_file(template).map_err(|_| unsupported())?;
        let short_name = trait_name.rsplit("::").next().ok_or_else(unsupported)?;
        for item in &self.file.items {
            if let Item::Impl(value) = item
                && is_user(&value.self_ty)
                && let Some((_, path, _)) = &value.trait_
                && path
                    .segments
                    .last()
                    .is_some_and(|segment| segment.ident == short_name)
            {
                let actual = path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                // 两个官方令牌契约使用同名 trait，完整安装可同时接入。
                let separate_token_contract = matches!(
                    (trait_name, actual.as_str()),
                    (
                        "openrust::sanctum::HasApiTokens",
                        "openrust_passport::HasApiTokens"
                    ) | (
                        "openrust_passport::HasApiTokens",
                        "openrust::sanctum::HasApiTokens"
                    )
                );
                if actual != trait_name && !separate_token_contract {
                    return Err(unsupported());
                }
            }
        }
        let implementations: Vec<_> = self
            .file
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Impl(value)
                    if is_user(&value.self_ty)
                        && value.trait_.as_ref().is_some_and(|(negative, path, _)| {
                            negative.is_none()
                                && path
                                    .segments
                                    .iter()
                                    .map(|segment| segment.ident.to_string())
                                    .eq(trait_name.split("::").map(str::to_owned))
                        }) =>
                {
                    Some(value)
                }
                _ => None,
            })
            .collect();
        let methods: Vec<_> = template_file
            .items
            .iter()
            .filter_map(|item| {
                if let Item::Impl(value) = item {
                    Some(value)
                } else {
                    None
                }
            })
            .flat_map(|value| value.items.iter())
            .filter_map(|item| match item {
                syn::ImplItem::Fn(value) if value.sig.ident == method_name => Some(value),
                _ => None,
            })
            .collect();
        if methods.len() != 1 || implementations.len() > 1 {
            return Err(unsupported());
        }
        let newline = if self.source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let Some(implementation) = implementations.first() else {
            let mut updated = self.source.to_owned();
            updated.push_str(newline);
            updated.push_str(&template.replace("\r\n", "\n").replace('\n', newline));
            return Ok(updated);
        };
        if implementation
            .items
            .iter()
            .any(|item| matches!(item,syn::ImplItem::Fn(value) if value.sig.ident == method_name))
        {
            return super::replace_generated_method(
                self.source,
                template,
                template,
                short_name,
                method_name,
            );
        }
        let method = methods[0];
        let start = method.attrs.first().map_or_else(
            || super::generated_function::signature_start(&method.sig),
            |attribute| attribute.pound_token.span.byte_range().start,
        );
        let end = method.block.brace_token.span.close().byte_range().end;
        let method = template[start..end]
            .replace("\r\n", "\n")
            .replace('\n', newline);
        let mut updated = self.source.to_owned();
        updated.insert_str(
            implementation.brace_token.span.close().byte_range().start,
            &format!("{newline}{method}{newline}"),
        );
        Ok(updated)
    }
    pub fn with_clone(&self) -> Result<String, ConsoleError> {
        let user = self.user()?.ok_or_else(unsupported)?;
        if self.declared_model(user)?.is_some() {
            return Ok(self.source.into());
        }
        let derives_clone = user
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("derive"))
            .any(|a| {
                a.parse_args_with(
                    syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
                )
                .is_ok_and(|paths| {
                    paths.iter().any(|p| {
                        p.is_ident("Clone")
                            || p.segments
                                .iter()
                                .map(|s| s.ident.to_string())
                                .eq(["std", "clone", "Clone"].map(str::to_owned))
                            || p.segments
                                .iter()
                                .map(|s| s.ident.to_string())
                                .eq(["core", "clone", "Clone"].map(str::to_owned))
                    })
                })
            });
        if derives_clone
            || ["Clone", "std::clone::Clone", "core::clone::Clone"]
                .iter()
                .any(|p| self.implements(p))
        {
            return Ok(self.source.into());
        }
        // 不为任意自定义字段推断 Clone，只自动接入已知的 ModelState 包装。
        if !matches!(&user.fields, syn::Fields::Unnamed(f) if f.unnamed.len()==1 && matches!(&f.unnamed[0].ty, Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident=="ModelState")))
        {
            return Err(unsupported());
        }
        let span = match &user.vis {
            syn::Visibility::Public(v) => v.span,
            syn::Visibility::Restricted(v) => v.pub_token.span,
            _ => user.struct_token.span,
        };
        let mut result = self.source.to_owned();
        result.insert_str(span.byte_range().start, "#[derive(Clone)]\n");
        Ok(result)
    }
    /// 声明式模型仅查询已声明列；动态 ModelState 无需追加字段。
    pub fn with_private_columns(&self, columns: &[(&str, &str)]) -> Result<String, ConsoleError> {
        let user = self.user()?.ok_or_else(unsupported)?;
        if self.declared_model(user)?.is_none() {
            return Ok(self.source.into());
        }
        let syn::Fields::Named(fields) = &user.fields else {
            return Err(unsupported());
        };
        let newline = if self.source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut additions = String::new();
        for &(name, ty) in columns {
            let ident = syn::parse_str::<syn::Ident>(name).map_err(|_| unsupported())?;
            if fields
                .named
                .iter()
                .any(|f| f.ident.as_ref() == Some(&ident))
            {
                continue;
            }
            syn::parse_str::<Type>(ty).map_err(|_| unsupported())?;
            additions.push_str(&format!(
                "{newline}    #[serde(skip)]{newline}    pub {name}: Option<{ty}>,"
            ));
        }
        let mut result = self.source.to_owned();
        result.insert_str(fields.brace_token.span.open().byte_range().end, &additions);
        Ok(result)
    }

    pub fn with_hidden(&self, required: &[&str]) -> Result<String, ConsoleError> {
        if let Some(user) = self.user()?
            && let Some(attribute) = self.declared_model(user)?
        {
            return self.with_declared_hidden(attribute, required);
        }
        let mut arrays = Vec::new();
        for item in &self.file.items {
            let Item::Impl(i) = item else { continue };
            if !is_user(&i.self_ty)
                || !i.trait_.as_ref().is_some_and(|(neg, p, _)| {
                    neg.is_none() && p.segments.last().is_some_and(|s| s.ident == "Model")
                })
            {
                continue;
            }
            for item in &i.items {
                let syn::ImplItem::Fn(f) = item else { continue };
                if f.sig.ident != "metadata" {
                    continue;
                }
                let Some(Stmt::Expr(expr, _)) = f.block.stmts.last() else {
                    continue;
                };
                let Some(name) = returned_static(expr) else {
                    continue;
                };
                for stmt in &f.block.stmts {
                    let Stmt::Item(Item::Static(s)) = stmt else {
                        continue;
                    };
                    if s.ident == *name
                        && matches!(&*s.ty, Type::Path(p) if p.path.segments.last().is_some_and(|s|s.ident=="ModelMetadata"))
                        && metadata_chain(&s.expr)
                        && let Some(array) = hidden(&s.expr)
                    {
                        arrays.push(array);
                    }
                }
            }
        }
        if arrays.len() != 1 {
            return Err(unsupported());
        }
        Ok(self.with_hidden_array(arrays[0], required))
    }

    fn user(&self) -> Result<Option<&ItemStruct>, ConsoleError> {
        let mut structs = self.file.items.iter().filter_map(|item| match item {
            Item::Struct(user) if user.ident == "User" => Some(user),
            _ => None,
        });
        let user = structs.next();
        if structs.next().is_some() {
            return Err(unsupported());
        }
        Ok(user)
    }

    fn declared_model<'b>(
        &self,
        user: &'b ItemStruct,
    ) -> Result<Option<&'b Attribute>, ConsoleError> {
        let mut attributes = user
            .attrs
            .iter()
            .filter(|attribute| model_attribute(&self.file, attribute));
        let attribute = attributes.next();
        if attributes.next().is_some()
            || (attribute.is_some() && !matches!(user.fields, syn::Fields::Named(_)))
        {
            return Err(unsupported());
        }
        Ok(attribute)
    }

    fn with_declared_hidden(
        &self,
        attribute: &Attribute,
        required: &[&str],
    ) -> Result<String, ConsoleError> {
        if required.is_empty() {
            return Ok(self.source.into());
        }
        let names = required
            .iter()
            .map(|name| format!("{name:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        match &attribute.meta {
            Meta::Path(path) => {
                let name = &path.segments.last().expect("属性路径").ident;
                Ok(self.insert(
                    name.span().byte_range().end,
                    &format!("(hidden = [{names}])"),
                ))
            }
            Meta::List(list) => {
                let syn::MacroDelimiter::Paren(parenthesis) = &list.delimiter else {
                    return Err(unsupported());
                };
                let options = list
                    .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    .map_err(|_| unsupported())?;
                let mut hidden = options
                    .iter()
                    .filter(|option| option.path().is_ident("hidden"));
                if let Some(option) = hidden.next() {
                    let Meta::NameValue(option) = option else {
                        return Err(unsupported());
                    };
                    let Expr::Array(array) = &option.value else {
                        return Err(unsupported());
                    };
                    if hidden.next().is_some() || array.elems.iter().any(|expr| !matches!(expr, Expr::Lit(literal) if matches!(literal.lit, syn::Lit::Str(_)))) {
                        return Err(unsupported());
                    }
                    return Ok(self.with_hidden_array(array, required));
                }
                let comma = if !options.is_empty() && !options.trailing_punct() {
                    ","
                } else {
                    ""
                };
                Ok(self.insert(
                    parenthesis.span.close().byte_range().start,
                    &format!("{comma} hidden = [{names}],"),
                ))
            }
            _ => Err(unsupported()),
        }
    }

    fn with_hidden_array(&self, array: &syn::ExprArray, required: &[&str]) -> String {
        let missing:Vec<_>=required.iter().filter(|name| !array.elems.iter().any(|e| matches!(e,Expr::Lit(l) if matches!(&l.lit,syn::Lit::Str(s) if s.value()==**name)))).collect();
        if missing.is_empty() {
            return self.source.into();
        }
        let mut addition = String::new();
        if !array.elems.is_empty() && !array.elems.trailing_punct() {
            addition.push(',');
        }
        for name in missing {
            addition.push_str(&format!(" {name:?},"));
        }
        self.insert(
            array.bracket_token.span.close().byte_range().start,
            &addition,
        )
    }

    fn insert(&self, offset: usize, addition: &str) -> String {
        let mut result = self.source.to_owned();
        result.insert_str(offset, addition);
        result
    }
}
