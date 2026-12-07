use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Fields, ItemStruct, Path};

pub(crate) fn expand(model: Path, item: ItemStruct) -> syn::Result<TokenStream> {
    if !matches!(item.fields, Fields::Unit) {
        return Err(syn::Error::new_spanned(
            item.fields,
            "`#[factory]` 需要无字段的单元结构体",
        ));
    }
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            item.generics,
            "`#[factory]` 不接受泛型结构体",
        ));
    }
    let ItemStruct {
        attrs, vis, ident, ..
    } = item;
    let eloquent = quote!(::openrust::database::eloquent);
    let factories = quote!(#eloquent::factories);
    let builder = quote!(<#model as #eloquent::CreateModel>::Builder);
    let enumeration = format_ident!("__FactoryMorph");

    Ok(quote! {
        #(#attrs)*
        #[derive(Clone, Debug)]
        #vis struct #ident(#factories::TypedFactory<#model>);

        impl #model {
            /// 返回本模型的具名工厂。
            #vis fn factory() -> #ident {
                #ident(#factories::TypedFactory::__new(|fake| {
                    #eloquent::IntoFactoryDefinition::__into_definition(
                        #ident::definition(fake),
                        ::core::panic::Location::caller(),
                    )
                }))
            }
        }

        impl #ident {
            /// 使用模型字段设置器修改创建草稿。
            #vis fn state(self, state: impl Fn(#builder, &mut #factories::Faker) -> #builder + Send + Sync + 'static) -> Self {
                Self(self.0.state(state))
            }

            /// 通过指定关系创建子模型。
            #[track_caller]
            #vis fn has<__Related: #eloquent::Model, __Input, __Kind>(
                self,
                relation: impl #factories::FactoryChildInput<#model, __Related, __Input, __Kind>,
                children: __Input,
            ) -> Self {
                Self(self.0.has(relation, children))
            }

            /// 为嵌套工厂提供可复用的模型。
            #vis fn recycle<__Related: #eloquent::Model>(self, models: impl #factories::IntoModels<__Related>) -> Self {
                Self(self.0.recycle(models))
            }

            /// 为各条记录指定已有或共享的所属工厂模型。
            #vis fn for_<__Related: #eloquent::Model, __Relation: #factories::FactoryParentRelation<#model, __Related>>(
                self,
                relation: impl Fn(&#model) -> __Relation + Send + Sync + 'static,
                parent: impl #factories::IntoFactoryParent<__Related>,
            ) -> Self {
                Self(self.0.for_(relation, parent))
            }

            /// 在事务提交前等待异步回调。
            #vis fn after_creating<__Callback, __Future>(self, callback: __Callback) -> Self
            where
                __Callback: Fn(#model) -> __Future + Send + Sync + 'static,
                __Future: ::core::future::Future<Output = ::openrust::database::DatabaseResult<()>> + Send + 'static,
            {
                Self(self.0.after_creating(callback))
            }

            /// 设置批次大小。
            #vis fn count(self, count: usize) -> #factories::TypedFactoryBatch<#model> {
                self.0.count(count)
            }

            /// 求值工厂，返回模型的类型化创建构建器。
            #[track_caller]
            #vis fn create(self) -> #builder {
                self.0.create()
            }
        }

        impl #eloquent::CreateTarget for #ident {
            type Related = #model;

            #[track_caller]
            fn __create_target(self) -> #builder {
                self.0.create()
            }
        }

        impl #eloquent::IntoParent<#model> for #ident {
            fn __parent(self) -> #eloquent::ParentInput<#model> {
                #eloquent::IntoParent::__parent(self.0)
            }
        }

        impl #factories::IntoFactoryParent<#model> for #ident {
            fn __shared_factory_parent(self) -> #factories::SharedFactoryParent<#model> {
                #factories::IntoFactoryParent::__shared_factory_parent(self.0)
            }
        }

        impl #factories::IntoTypedChildren<#model> for #ident {
            fn __typed_children(self) -> #factories::TypedChildren<#model> {
                #factories::IntoTypedChildren::__typed_children(self.0)
            }
        }

        impl<#enumeration, const OPTIONAL: bool> #eloquent::IntoMorphParent<#enumeration, OPTIONAL> for #ident
        where
            #enumeration: #eloquent::Morph + #eloquent::Variant<#model>,
        {
            fn __morph_parent(self) -> #eloquent::MorphParent<#enumeration> {
                <#factories::TypedFactory<#model> as #eloquent::IntoMorphParent<#enumeration, OPTIONAL>>::__morph_parent(self.0)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_requires_a_non_generic_unit_struct() {
        let model: Path = syn::parse_str("Delivery").unwrap();
        for (source, message) in [
            ("struct DeliveryFactory(String);", "需要无字段的单元结构体"),
            ("struct DeliveryFactory<T>;", "不接受泛型结构体"),
        ] {
            let error = expand(model.clone(), syn::parse_str(source).unwrap()).unwrap_err();
            assert!(error.to_string().contains(message));
        }
    }
}
