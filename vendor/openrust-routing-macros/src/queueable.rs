// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Attribute, Data, DeriveInput, ExprPath, Fields, Ident, Index, LitStr, Token, Type};

const SUPPORTED: &str =
    "a field may take `default`, `default = \"..\"`, `rename = \"..\"`, and `alias = \"..\"`";

/// How a field missing from a stored job gets its value.
enum Missing {
    Trait,
    Path(ExprPath),
}

/// The `#[serde(..)]` attributes `Queueable` reads on a field: those that keep jobs already
/// queued readable when a field is added or renamed.
#[derive(Default)]
struct FieldAttributes {
    default: Option<Missing>,
    rename: Option<String>,
    aliases: Vec<String>,
}

impl FieldAttributes {
    fn parse(attributes: &[Attribute]) -> syn::Result<Self> {
        let mut parsed = Self::default();
        for attribute in attributes
            .iter()
            .filter(|attribute| attribute.path().is_ident("serde"))
        {
            attribute.parse_nested_meta(|meta| {
                let name = path_name(&meta.path);
                let has_value = meta.input.peek(Token![=]);
                match name.as_str() {
                    "default" if parsed.default.is_some() => {
                        Err(meta.error("`default` is given twice"))
                    }
                    "default" if has_value => {
                        let path = meta.value()?.parse::<LitStr>()?;
                        parsed.default = Some(Missing::Path(path.parse()?));
                        Ok(())
                    }
                    "default" => {
                        parsed.default = Some(Missing::Trait);
                        Ok(())
                    }
                    "rename" if parsed.rename.is_some() => {
                        Err(meta.error("`rename` is given twice"))
                    }
                    "rename" if has_value => {
                        parsed.rename = Some(meta.value()?.parse::<LitStr>()?.value());
                        Ok(())
                    }
                    "alias" if has_value => {
                        parsed
                            .aliases
                            .push(meta.value()?.parse::<LitStr>()?.value());
                        Ok(())
                    }
                    _ => Err(meta.error(format!(
                        "`Queueable` doesn't support `#[serde({name})]`: {SUPPORTED}"
                    ))),
                }
            })?;
        }

        Ok(parsed)
    }
}

fn path_name(path: &syn::Path) -> String {
    quote!(#path).to_string().replace(' ', "")
}

/// A `Field<T>` method's name, spanned at the field's type: the compiler reports a type that is
/// neither a model nor serializable where the method is called.
fn at_type(method: &str, ty: &Type) -> Ident {
    Ident::new(method, ty.span())
}

/// `#[derive(Queueable)]`: store each field through `ModelField` when its type is a model, an
/// `Option` or a `Vec` of them, and through `SerdeField` otherwise, chosen by autoref
/// specialization on `&Field<T>`.
pub(crate) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() || input.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a `Queueable` struct can't be generic: the worker restores it by its type",
        ));
    }
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Queueable` derives only for structs",
        ));
    };
    if let Some(attribute) = input
        .attrs
        .iter()
        .find(|attribute| attribute.path().is_ident("serde"))
    {
        let mut rejected = None;
        attribute.parse_nested_meta(|meta| {
            rejected.get_or_insert_with(|| path_name(&meta.path));
            let _ = meta.input.parse::<TokenStream>();
            Ok(())
        })?;
        return Err(syn::Error::new_spanned(
            attribute,
            format!(
                "`Queueable` doesn't support `#[serde({})]` on the struct: {SUPPORTED}",
                rejected.unwrap_or_default()
            ),
        ));
    }
    let name = &input.ident;
    let queueable = quote!(::openrust::queue::__queueable);

    let (store, collect) = match &data.fields {
        Fields::Unit => (
            quote!(::core::result::Result::Ok(#queueable::Value::Null)),
            quote!(::core::result::Result::Ok(#queueable::Pending::ready(#name))),
        ),
        Fields::Named(fields) => {
            let mut stores = Vec::new();
            let mut collects = Vec::new();
            let mut assigns = Vec::new();
            for field in &fields.named {
                let ident = field.ident.as_ref().expect("a named field");
                let ty = &field.ty;
                let attributes = FieldAttributes::parse(&field.attrs)?;
                let key = attributes
                    .rename
                    .unwrap_or_else(|| ident.unraw().to_string());
                let names = std::iter::once(&key).chain(&attributes.aliases);
                let pending = format_ident!("__queueable_field_{}", ident.unraw());
                let field = quote!((&#queueable::Field::<#ty>::new()));
                let [store, collect, kind] =
                    ["store", "collect", "kind"].map(|method| at_type(method, ty));
                let missing = match attributes.default {
                    None => {
                        quote!(#field.#collect(::core::option::Option::None, #key, __queueable_rows)?)
                    }
                    Some(Missing::Trait) => {
                        let default = quote_spanned!(ty.span()=> ::openrust::queue::__queueable::__default::<#ty, _>);
                        quote!(#default(#field.#kind()))
                    }
                    Some(Missing::Path(path)) => {
                        let default = quote_spanned!(ty.span()=> ::openrust::queue::__queueable::__default_with::<#ty, _>);
                        quote!(#default(#field.#kind(), #path))
                    }
                };
                stores.push(quote! {
                    __queueable_fields.insert(::std::string::String::from(#key), #field.#store(&self.#ident, #key, __queueable_rows)?);
                });
                collects.push(quote! {
                    let #pending = match __queueable_fields.take_any(&[#(#names),*]) {
                        ::core::option::Option::Some(__queueable_value) => {
                            #field.#collect(::core::option::Option::Some(__queueable_value), #key, __queueable_rows)?
                        }
                        ::core::option::Option::None => #missing,
                    };
                });
                assigns.push(quote!(#ident: #pending.finish(__queueable_rows)));
            }
            (
                quote! {
                    let mut __queueable_fields = #queueable::Map::new();
                    #(#stores)*
                    ::core::result::Result::Ok(#queueable::Value::Object(__queueable_fields))
                },
                quote! {
                    let mut __queueable_fields = #queueable::Fields::object(__queueable_stored)?;
                    #(#collects)*
                    ::core::result::Result::Ok(#queueable::Pending::models(move |__queueable_rows| #name {
                        #(#assigns),*
                    }))
                },
            )
        }
        Fields::Unnamed(fields) => {
            if let Some(attribute) = fields
                .unnamed
                .iter()
                .flat_map(|field| &field.attrs)
                .find(|attribute| attribute.path().is_ident("serde"))
            {
                return Err(syn::Error::new_spanned(
                    attribute,
                    "`Queueable` reads `#[serde(..)]` only on named fields: a tuple struct is stored by position",
                ));
            }
            let indices: Vec<_> = (0..fields.unnamed.len()).map(Index::from).collect();
            let types: Vec<_> = fields.unnamed.iter().map(|field| &field.ty).collect();
            let store = types.iter().map(|ty| at_type("store", ty));
            let collect = types.iter().map(|ty| at_type("collect", ty));
            let keys: Vec<_> = (0..fields.unnamed.len())
                .map(|index| index.to_string())
                .collect();
            let pending: Vec<_> = (0..fields.unnamed.len())
                .map(|index| format_ident!("__queueable_{index}"))
                .collect();
            let len = fields.unnamed.len();
            (
                quote! {
                    ::core::result::Result::Ok(#queueable::Value::Array(::std::vec![
                        #((&#queueable::Field::<#types>::new()).#store(&self.#indices, #keys, __queueable_rows)?),*
                    ]))
                },
                quote! {
                    let mut __queueable_fields = #queueable::Fields::array(__queueable_stored, #len)?;
                    #(
                        let #pending = (&#queueable::Field::<#types>::new())
                            .#collect(__queueable_fields.take(#keys), #keys, __queueable_rows)?;
                    )*
                    ::core::result::Result::Ok(#queueable::Pending::models(move |__queueable_rows| #name(
                        #(#pending.finish(__queueable_rows)),*
                    )))
                },
            )
        }
    };

    Ok(quote! {
        const _: () = {
            #[allow(unused_imports)]
            use #queueable::{ModelField as _, SerdeField as _};

            fn __queueable_collect(
                __queueable_stored: #queueable::Value,
                __queueable_rows: &mut #queueable::ModelRows,
            ) -> ::openrust::Result<#queueable::Pending<#name>> {
                let _ = (&__queueable_stored, &__queueable_rows);
                #collect
            }

            impl ::openrust::queue::Queueable for #name {
                fn __store(&self, __queueable_rows: &mut #queueable::ModelRows) -> ::openrust::Result<#queueable::Value> {
                    let _ = &__queueable_rows;
                    #store
                }

                fn __assemble(
                    __queueable_stored: #queueable::Value,
                    __queueable_rows: &#queueable::ModelRows,
                ) -> ::openrust::Result<Self> {
                    #queueable::__assemble(__queueable_stored, __queueable_collect, __queueable_rows)
                }

                async fn __restore(__queueable_stored: #queueable::Value) -> ::openrust::Result<Self> {
                    #queueable::__restore(__queueable_stored, __queueable_collect).await
                }
            }
        };
    })
}

#[cfg(test)]
mod tests {
    use super::expand;

    fn error(input: &str) -> String {
        expand(syn::parse_str(input).unwrap())
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn rejects_generic_and_non_struct_inputs() {
        assert!(error("struct Job<T> { value: T }").contains("can't be generic"));
        assert!(error("enum Job { A }").contains("only for structs"));
    }

    #[test]
    fn rejects_unsupported_serde_attributes() {
        for (input, expected) in [
            (
                "struct Job { #[serde(skip)] note: String }",
                "#[serde(skip)]",
            ),
            (
                "struct Job { #[serde(default, with = \"x\")] note: String }",
                "#[serde(with)]",
            ),
            (
                "struct Job { #[serde(flatten)] note: String }",
                "#[serde(flatten)]",
            ),
            (
                "#[serde(rename_all = \"camelCase\")] struct Job { note: String }",
                "on the struct",
            ),
            (
                "struct Job { #[serde(default, default)] note: String }",
                "given twice",
            ),
            (
                "struct Job { #[serde(rename = \"one\", rename = \"two\")] note: String }",
                "given twice",
            ),
            (
                "struct Job(#[serde(default)] String);",
                "only on named fields",
            ),
        ] {
            let actual = error(input);
            assert!(actual.contains(expected), "{input}: {actual}");
        }
    }
}
