use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{
    Data, DeriveInput, Error, Fields, Ident, LitInt, LitStr, Meta, Path, Result, Type, Visibility,
    ext::IdentExt, spanned::Spanned,
};

use super::{Scalar, SearchMark};

pub(super) struct SearchableOptions {
    pub(super) span: Span,
    index: Option<LitStr>,
    document: Option<Path>,
    dimensions: Option<u32>,
}

impl SearchableOptions {
    pub(super) fn parse(meta: &Meta) -> Result<Self> {
        let mut options = Self {
            span: meta.span(),
            index: None,
            document: None,
            dimensions: None,
        };
        match meta {
            Meta::Path(_) => {}
            Meta::List(list) => list.parse_nested_meta(|option| {
                if option.path.is_ident("index") && options.index.is_none() {
                    options.index = Some(option.value()?.parse()?);
                } else if option.path.is_ident("document") && options.document.is_none() {
                    options.document = Some(option.value()?.parse()?);
                } else if option.path.is_ident("embedding") && options.dimensions.is_none() {
                    option.parse_nested_meta(|dimension| {
                        if !dimension.path.is_ident("dimensions") || options.dimensions.is_some() {
                            return Err(dimension.error("`embedding` 只接受一个 `dimensions`"));
                        }
                        let value: LitInt = dimension.value()?.parse()?;
                        let dimensions = value.base10_parse::<u32>()?;
                        if dimensions == 0 {
                            return Err(Error::new_spanned(value, "搜索向量维数必须为正整数"));
                        }
                        options.dimensions = Some(dimensions);
                        Ok(())
                    })?;
                    if options.dimensions.is_none() {
                        return Err(option.error("`embedding` 需要指定 `dimensions`"));
                    }
                } else {
                    return Err(option.error(
                        "`searchable` 支持 index、document 和 embedding，各选项只可指定一次",
                    ));
                }
                Ok(())
            })?,
            Meta::NameValue(_) => {
                return Err(Error::new_spanned(
                    meta,
                    "请使用 `searchable` 或 `searchable(...)`",
                ));
            }
        }
        Ok(options)
    }

    pub(super) fn expand(
        &self,
        name: &Ident,
        visibility: &Visibility,
        table: &LitStr,
        key: &Scalar,
        columns: &[Scalar],
    ) -> Result<TokenStream> {
        let index = self.index.as_ref().unwrap_or(table);
        let dimensions = self
            .dimensions
            .map_or_else(|| quote!(None), |dimensions| quote!(Some(#dimensions)));
        let (key_ty, key_column, key_field) = (&key.ty, &key.column, &key.field);
        let sql_columns = columns.iter().map(|column| &column.column);
        let marked = columns
            .iter()
            .filter_map(|column| {
                Some(Marked {
                    field: &column.field,
                    ty: &column.ty,
                    column: column.column.clone(),
                    mark: column.search.as_ref()?,
                })
            })
            .collect::<Vec<_>>();
        let (fields, values, document_name, checks) = if let Some(document) = &self.document {
            if let Some(marked) = marked.first() {
                return Err(Error::new_spanned(
                    marked.field,
                    "指定自定义搜索文档后，请在文档中声明搜索字段",
                ));
            }
            let document_name = document
                .segments
                .last()
                .expect("文档类型路径不能为空")
                .ident
                .to_string();
            (
                quote!(<#document as ::openrust::search::__Document>::__FIELDS),
                quote!(<#document as ::openrust::search::__Document>::__fields(&<#document as ::core::convert::From<&Self>>::from(self))),
                quote!(Some(#document_name)),
                quote!(const _: () = ::openrust::search::__check_document::<#name, #document>();),
            )
        } else {
            require_text(&marked, name)?;
            if let Some(field) = marked
                .iter()
                .find(|field| field.field == key_field && field.mark.matching.is_some())
            {
                return Err(Error::new_spanned(
                    field.field,
                    "模型主键不能声明为搜索文本",
                ));
            }
            let fields = marked.iter().map(Marked::definition);
            let values = marked.iter().map(Marked::value);
            let text_checks = marked
                .iter()
                .filter(|field| field.mark.matching.is_some())
                .map(|field| {
                    let ty = field.ty;
                    quote_spanned!(ty.span()=> ::openrust::search::__text::<#ty>();)
                });
            (
                quote!(&[#(#fields),*]),
                quote!([#(#values),*].into_iter().collect()),
                quote!(None),
                quote!(const _: () = { #(#text_checks)* };),
            )
        };
        let model = name.unraw().to_string();
        Ok(quote! {
            impl ::openrust::search::__Declared for #name {
                const __NAME: &'static str = #model;
                const __INDEX: &'static str = #index;
                const __KEY: ::openrust::search::Kind = <#key_ty as ::openrust::search::__FieldType>::KIND;
                const __KEY_NAME: &'static str = #key_column;
                const __FIELDS: &'static [::openrust::search::Field] = #fields;
                const __COLUMNS: &'static [&'static str] = &[#(#sql_columns),*];
                const __DOCUMENT: ::core::option::Option<&'static str> = #document_name;
                const __DIMENSIONS: ::core::option::Option<u32> = #dimensions;

                fn __document(&self) -> ::openrust::search::Document {
                    let key = <#key_ty as ::openrust::search::__FieldType>::__json(&self.#key_field);
                    ::openrust::search::Document::__new(key, #values)
                }

                fn __key_json(value: ::openrust::database::Value) -> ::openrust::database::DatabaseResult<::openrust::config::Value> {
                    let key = <#key_ty as ::openrust::database::QueryDecode>::decode_query_value(value)?;
                    ::core::result::Result::Ok(<#key_ty as ::openrust::search::__FieldType>::__json(&key))
                }
            }

            #checks

            impl #name {
                #visibility fn search(terms: impl ::core::convert::Into<::std::string::String>) -> ::openrust::search::Query<Self> {
                    ::openrust::search::Query::__declared(terms)
                }
            }

            ::openrust::search::__inventory::submit! {
                ::openrust::search::__Registration::new::<#name>()
            }
        })
    }
}

struct Marked<'a> {
    field: &'a Ident,
    ty: &'a Type,
    column: LitStr,
    mark: &'a SearchMark,
}

impl Marked<'_> {
    fn definition(&self) -> TokenStream {
        let Self {
            ty, column, mark, ..
        } = self;
        let text = mark.matching.as_ref().map_or_else(
            || quote!(None),
            |mode| quote!(Some(::openrust::search::Text::#mode)),
        );
        let weight = mark
            .weight
            .as_ref()
            .map_or_else(|| quote!(1), |value| quote!(#value));
        let (filter, sort) = (mark.filterable, mark.sortable);
        quote! {
            ::openrust::search::Field {
                name: #column,
                kind: <#ty as ::openrust::search::__FieldType>::KIND,
                optional: <#ty as ::openrust::search::__FieldType>::OPTIONAL,
                text: #text,
                weight: #weight,
                filter: #filter,
                sort: #sort,
            }
        }
    }

    fn value(&self) -> TokenStream {
        let Self {
            field, ty, column, ..
        } = self;
        quote!((#column.into(), <#ty as ::openrust::search::__FieldType>::__json(&self.#field)))
    }
}

fn require_text(marked: &[Marked<'_>], name: &Ident) -> Result<()> {
    if !marked.iter().any(|field| field.mark.matching.is_some()) {
        return Err(Error::new_spanned(name, "搜索声明至少需要一个文本字段"));
    }
    Ok(())
}

pub(crate) fn derive_document(item: DeriveInput) -> Result<TokenStream> {
    let Data::Struct(structure) = &item.data else {
        return Err(Error::new_spanned(&item.ident, "`Document` 需要具名结构体"));
    };
    let Fields::Named(fields) = &structure.fields else {
        return Err(Error::new_spanned(&item.ident, "`Document` 需要具名字段"));
    };
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(Error::new_spanned(
            &item.generics,
            "`Document` 需要具体结构体",
        ));
    }
    let mut inputs = Vec::new();
    for field in &fields.named {
        let mut attributes = field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("search"));
        let Some(attribute) = attributes.next() else {
            continue;
        };
        if let Some(repeated) = attributes.next() {
            return Err(Error::new_spanned(
                repeated,
                "搜索字段应合并为一个 `#[search]`",
            ));
        }
        let name = field.ident.as_ref().expect("具名字段必须有名称");
        inputs.push((name, &field.ty, SearchMark::parse(attribute)?));
    }
    let name = &item.ident;
    let marked = inputs
        .iter()
        .map(|(field, ty, mark)| Marked {
            field,
            ty,
            column: LitStr::new(&field.unraw().to_string(), field.span()),
            mark,
        })
        .collect::<Vec<_>>();
    require_text(&marked, name)?;
    let fields = marked.iter().map(Marked::definition);
    let values = marked.iter().map(Marked::value);
    Ok(quote! {
        impl ::openrust::search::__Document for #name {
            const __FIELDS: &'static [::openrust::search::Field] = &[#(#fields),*];

            fn __fields(&self) -> ::openrust::search::__Values {
                [#(#values),*].into_iter().collect()
            }
        }
    })
}
