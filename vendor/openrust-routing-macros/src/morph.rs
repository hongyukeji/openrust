use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{Error, Fields, ItemEnum, Result, spanned::Spanned};

use super::model::has_derive;

pub(super) fn expand(item: ItemEnum) -> Result<TokenStream> {
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(Error::new_spanned(&item.generics, "`morph` 需要具体枚举"));
    }
    let variants = item
        .variants
        .iter()
        .map(|variant| {
            let Fields::Unnamed(fields) = &variant.fields else {
                return Err(Error::new_spanned(variant, "多态变体必须只包含一个模型"));
            };
            if fields.unnamed.len() != 1 {
                return Err(Error::new_spanned(variant, "多态变体必须只包含一个模型"));
            }
            Ok((&variant.ident, &fields.unnamed[0].ty))
        })
        .collect::<Result<Vec<_>>>()?;
    let Some((_, first)) = variants.first() else {
        return Err(Error::new_spanned(&item.ident, "多态枚举至少声明一个模型"));
    };

    let name = &item.ident;
    let vis = &item.vis;
    let framework = quote!(::openrust::database::eloquent);
    let model = quote!(::openrust::model);
    let target = Ident::new("target", Span::mixed_site());
    let relation = Ident::new("relation", Span::mixed_site());
    let morph = Ident::new("morph", Span::mixed_site());
    let key = Ident::new("key", Span::mixed_site());
    let caller = Ident::new("caller", Span::mixed_site());
    let aliases: Vec<_> = variants
        .iter()
        .map(|(_, ty)| quote_spanned!(ty.span()=> <#ty as #framework::MorphModel>::__MORPH_NAME))
        .collect();
    let types = variants.iter().map(|(variant, ty)| {
        quote_spanned!(ty.span()=> Self::#variant(_) => #model::MorphType::of::<#ty>(),)
    });
    let keys = variants.iter().map(|(variant, ty)| {
        quote_spanned!(ty.span()=> Self::#variant(model) => <#ty as #framework::MorphModel>::__morph_key(model),)
    });
    let targets = variants.iter().map(|(_, ty)| quote_spanned! {ty.span()=>
        .target::<#ty>(<#ty as #framework::MorphModel>::__MORPH_NAME, <#ty as #model::Model>::__primary_key())
    });
    let loaded = variants.iter().map(|(variant, ty)| {
        quote_spanned! {ty.span()=>
            if #target.alias() == <#ty as #framework::MorphModel>::__MORPH_NAME {
                return #target.downcast_ref::<#ty>().cloned().map(Self::#variant);
            }
        }
    });
    let assignments = variants.iter().map(|(variant, ty)| {
        quote_spanned! {ty.span()=>
            Self::#variant(model) => #relation.__assignment(<#ty as #framework::MorphModel>::__MORPH_NAME, model),
        }
    });
    let searches = variants.iter().map(|(variant, ty)| {
        quote_spanned! {ty.span()=>
            if #morph.is::<#ty>() {
                return #framework::__find_morph::<#ty>(#key, #caller).await.map(|model| model.map(Self::#variant));
            }
        }
    });
    let conversions = variants.iter().map(|(variant, ty)| {
        quote_spanned! {ty.span()=>
            impl #framework::Variant<#ty> for #name {}

            impl ::core::convert::From<#ty> for #name {
                fn from(model: #ty) -> Self { Self::#variant(model) }
            }
        }
    });

    let clone = (!has_derive(&item.attrs, "Clone")).then(|| quote!(#[derive(Clone)]));
    let serialize = (!has_derive(&item.attrs, "Serialize")).then(|| {
        quote! {
            #[derive(::openrust::validation::__private::serde::Serialize)]
            #[serde(crate = "::openrust::validation::__private::serde", untagged)]
        }
    });
    let debug = (!has_derive(&item.attrs, "Debug")).then(|| {
        let fields = variants.iter().map(|(variant, _)| {
            quote! {
                Self::#variant(model) => output.debug_tuple(stringify!(#variant))
                    .field(&#model::Model::get_key(model)).finish(),
            }
        });
        quote! {
            impl ::core::fmt::Debug for #name {
                fn fmt(&self, output: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    match self { #(#fields)* }
                }
            }
        }
    });

    Ok(quote! {
        #clone
        #serialize
        #item
        #debug

        impl #model::Morph for #name {
            type Key = <#first as #model::Model>::Key;
            const __NAMES: &'static [&'static str] = &[#(#aliases),*];

            fn morph(&self) -> #model::MorphType<Self> {
                match self { #(#types)* }
            }

            fn key(&self) -> &Self::Key {
                match self { #(#keys)* }
            }

            fn __targets<M: #model::Model>(relation: #framework::relations::MorphTo<M>) -> #framework::relations::MorphTo<M> {
                relation.__declared() #(#targets)*
            }

            fn __from_target(#target: &#framework::relations::MorphTarget) -> ::core::option::Option<Self> {
                #(#loaded)*
                ::core::option::Option::None
            }

            fn __assignment<M: #model::Model>(&self, #relation: &#framework::relations::MorphTo<M>) -> ::openrust::database::DatabaseResult<#framework::relations::MorphAssignment> {
                match self { #(#assignments)* }
            }
        }

        impl<const OPTIONAL: bool> #model::IntoMorph<#name, OPTIONAL> for &#name {
            fn __morph(self) -> Option<#name> { Some(self.clone()) }
        }

        impl<const OPTIONAL: bool> #model::IntoMorphParent<#name, OPTIONAL> for &#name {
            fn __morph_parent(self) -> #framework::MorphParent<#name> {
                #framework::MorphParent::Existing(Some(self.clone()))
            }
        }

        impl #name {
            /// 查询别名及主键指向的模型。
            #[track_caller]
            #vis fn find(
                #morph: #model::MorphType<Self>,
                #key: <Self as #model::Morph>::Key,
            ) -> impl ::core::future::Future<Output = ::openrust::database::DatabaseResult<Option<Self>>> + Send {
                let #caller = ::core::panic::Location::caller();
                async move {
                    #(#searches)*
                    unreachable!("多态类型只能包含枚举声明的别名")
                }
            }
        }

        const _: () = #framework::__distinct_morphs(<#name as #model::Morph>::__NAMES);

        #(#conversions)*
    })
}
