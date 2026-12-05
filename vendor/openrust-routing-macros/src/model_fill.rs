use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{
    Data, DeriveInput, Error, ExprStruct, Field, Fields, Ident, LitStr, Member, Path, Result,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    spanned::Spanned,
};

#[derive(Default)]
pub(crate) struct InputOptions {
    pub(crate) fills: Option<Path>,
}

impl Parse for InputOptions {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.is_empty() {
            return Ok(Self::default());
        }
        let option: Ident = input.parse()?;
        if option != "fills" {
            return Err(Error::new_spanned(option, "使用 fills = 模型类型"));
        }
        input.parse::<syn::Token![=]>()?;
        Ok(Self {
            fills: Some(input.parse()?),
        })
    }
}

pub(crate) fn derive(input: DeriveInput) -> Result<TokenStream> {
    let mut models = input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("fills"));
    let (Some(model), None) = (models.next(), models.next()) else {
        return Err(Error::new_spanned(
            &input.ident,
            "请使用 #[fills(模型类型)] 指定目标模型",
        ));
    };
    let model: Path = model.parse_args()?;
    let Data::Struct(structure) = input.data else {
        return Err(Error::new_spanned(&input.ident, "Fill 需要具名字段结构体"));
    };
    let Fields::Named(fields) = structure.fields else {
        return Err(Error::new_spanned(&input.ident, "Fill 需要具名字段结构体"));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(&input.generics, "Fill 需要具体输入类型"));
    }
    let mut moved = Vec::new();
    let mut borrowed = Vec::new();
    let mut clone_types = Vec::new();
    let mut columns = BTreeSet::new();
    for field in fields.named {
        let member = field.ident.as_ref().expect("具名字段");
        let Some(column) = fill_column(&field)? else {
            continue;
        };
        if !columns.insert(column.to_string()) {
            return Err(Error::new_spanned(column, "同一个模型列只能填充一次"));
        }
        let setter = if super::validation::first_generic(&field.ty, "Sometimes").is_some() {
            Ident::new("__sometimes", field.span())
        } else {
            Ident::new("__set", field.span())
        };
        let ty = &field.ty;
        moved.push(quote_spanned! {ty.span()=>
            assignments.#setter(<#model>::#column, self.#member)?;
        });
        borrowed.push(quote! {
            assignments.#setter(<#model>::#column, ::core::clone::Clone::clone(&self.#member))?;
        });
        clone_types.push(field.ty);
    }
    let name = input.ident;
    Ok(quote! {
        impl ::openrust::model::Fill<#model> for #name {
            fn __fill(
                self, assignments: &mut ::openrust::model::Assignments<#model>
            ) -> ::openrust::database::DatabaseResult<()> {
                #(#moved)*
                Ok(())
            }
        }

        impl ::openrust::model::FillRef<#model> for #name
        where
            #(for<'__fill> #clone_types: ::core::clone::Clone,)*
        {
            fn __fill_ref(
                &self, assignments: &mut ::openrust::model::Assignments<#model>
            ) -> ::openrust::database::DatabaseResult<()> {
                #(#borrowed)*
                Ok(())
            }
        }
    })
}

fn fill_column(field: &Field) -> Result<Option<Ident>> {
    let mut skip = false;
    let mut column = None;
    for attr in field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("fill"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("skip") && !skip {
                skip = true;
            } else if meta.path.is_ident("column") && column.is_none() {
                column = Some(meta.value()?.parse::<LitStr>()?);
            } else {
                return Err(meta.error("使用 #[fill(skip)] 或 #[fill(column = \"列名\")]"));
            }
            Ok(())
        })?;
    }
    match (skip, column) {
        (true, Some(column)) => Err(Error::new_spanned(column, "已跳过的字段不能指定列")),
        (true, None) => Ok(None),
        (false, Some(column)) => constant(&column.value(), column.span()).map(Some),
        (false, None) => {
            let member = field.ident.as_ref().expect("具名字段");
            constant(&member.unraw().to_string(), member.span()).map(Some)
        }
    }
}

fn constant(name: &str, span: Span) -> Result<Ident> {
    let constant = name.to_uppercase();
    let mut ident = syn::parse_str::<Ident>(&constant)
        .map_err(|_| Error::new(span, "列名必须对应模型上的 Rust 列常量"))?;
    ident.set_span(span);
    Ok(ident)
}

pub(crate) fn create(input: syn::Expr) -> Result<TokenStream> {
    if let syn::Expr::Array(array) = input {
        if array.elems.is_empty() {
            return Err(Error::new_spanned(array, "create! 至少需要一条模型记录"));
        }
        let creates = array
            .elems
            .into_iter()
            .map(create_literal)
            .collect::<Result<Vec<_>>>()?;
        Ok(quote!(::openrust::database::eloquent::__create_many([#(#creates),*])))
    } else {
        create_literal(input)
    }
}

fn create_literal(input: syn::Expr) -> Result<TokenStream> {
    let syn::Expr::Struct(input) = input else {
        return Err(Error::new_spanned(
            input,
            "create! 需要声明式模型的结构体字面量",
        ));
    };
    let (model, assignments) = model_assignments(input)?;
    let constructor = Ident::new("__model_create", Span::mixed_site());
    Ok(quote! {{
        let #constructor = {
            #[allow(unused_imports)]
            use ::openrust::model::Model as _;
            <#model>::__create_from_literal
        };
        #constructor(#assignments)
    }})
}

pub(crate) fn row(input: syn::Expr) -> Result<TokenStream> {
    let row = |input| {
        let syn::Expr::Struct(input) = input else {
            return Err(Error::new_spanned(
                input,
                "row! 需要声明式模型的结构体字面量",
            ));
        };
        let (model, assignments) = model_assignments(input)?;
        Ok(
            quote!(<#model>::__row_from_assignments((#assignments).map(::openrust::model::Assignments::__attributes))),
        )
    };
    if let syn::Expr::Array(array) = input {
        if array.elems.is_empty() {
            return Err(Error::new_spanned(array, "row! 至少需要一条模型记录"));
        }
        let rows = array
            .elems
            .into_iter()
            .map(row)
            .collect::<Result<Vec<_>>>()?;
        Ok(quote!([#(#rows),*]))
    } else {
        row(input)
    }
}

fn model_assignments(input: ExprStruct) -> Result<(syn::Path, TokenStream)> {
    if input.qself.is_some() {
        return Err(Error::new_spanned(input.path, "模型写入需要具体模型类型"));
    }
    let model = input.path;
    let assignments = Ident::new("__openrust_assignments", Span::mixed_site());
    let mut values = Vec::new();
    let rest = input.rest.map(|value| {
        let local = Ident::new("__openrust_fill_input", Span::mixed_site());
        values.push(quote!(let #local = #value;));
        quote!(::openrust::model::Fill::__fill(#local, &mut #assignments)?;)
    });
    let mut fields = Vec::new();
    let mut columns = BTreeSet::new();
    for (index, field) in input.fields.into_iter().enumerate() {
        let Member::Named(member) = field.member else {
            return Err(Error::new_spanned(field, "模型写入需要具名列"));
        };
        let column = constant(&member.unraw().to_string(), member.span())?;
        if !columns.insert(column.to_string()) {
            return Err(Error::new_spanned(column, "同一个模型列只能声明一次"));
        }
        let value = field.expr;
        if matches!(&value, syn::Expr::Path(path) if path.qself.is_none() && path.path.is_ident("None"))
        {
            fields.push(quote!(#assignments.__clear(<#model>::#column);));
        } else {
            let local = Ident::new(&format!("__openrust_value_{index}"), Span::mixed_site());
            values.push(quote!(let #local = #value;));
            fields.push(quote!(#assignments.__set(<#model>::#column, #local)?;));
        }
    }
    let expression = quote! {{
        #(#values)*
        (|| -> ::openrust::database::DatabaseResult<_> {
            let mut #assignments = ::openrust::model::Assignments::<#model>::new();
            #rest
            #(#fields)*
            Ok(#assignments)
        })()
    }};
    Ok((model, expression))
}
