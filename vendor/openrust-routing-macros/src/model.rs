use std::collections::{HashMap, HashSet};

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Attribute, Error, Expr, ExprLit, Field, Fields, GenericArgument, Ident, ItemStruct, Lit,
    LitStr, Meta, Path, PathArguments, Result, Token, Type,
    ext::IdentExt,
    parse::{Parse, ParseStream, Parser},
    punctuated::Punctuated,
    spanned::Spanned as _,
};

use super::join_row::{identifier, snake_case};

mod search_declaration;
use search_declaration::SearchableOptions;
pub(super) use search_declaration::derive_document;

#[derive(Default)]
pub(super) struct Options(HashMap<String, Expr>, Option<SearchableOptions>);

impl Parse for Options {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        Self::from_options(Punctuated::<Meta, Token![,]>::parse_terminated(input)?)
    }
}

impl Options {
    fn from_options(options: Punctuated<Meta, Token![,]>) -> Result<Self> {
        let mut items = HashMap::new();
        let mut searchable = None;
        for option in options {
            if option.path().is_ident("searchable") {
                let declaration = SearchableOptions::parse(&option)?;
                if searchable.replace(declaration).is_some() {
                    return Err(Error::new_spanned(option, "模型搜索声明重复"));
                }
                continue;
            }
            let (path, value) = match option {
                Meta::NameValue(option) => (option.path, option.value),
                Meta::Path(path) if path.is_ident("hooks") => (path, syn::parse_quote!(true)),
                option => return Err(Error::new_spanned(option, "请使用 `选项 = 值`")),
            };
            let ident = path
                .get_ident()
                .ok_or_else(|| Error::new_spanned(&path, "无效的模型选项"))?;
            if items.insert(ident.to_string(), value).is_some() {
                return Err(Error::new_spanned(ident, "模型选项重复"));
            }
        }
        Ok(Self(items, searchable))
    }

    fn validate(&self, allowed: &[&str]) -> Result<()> {
        if let Some(searchable) = &self.1
            && !allowed.contains(&"searchable")
        {
            return Err(Error::new(searchable.span, "只有模型支持 `searchable`"));
        }
        for (name, value) in &self.0 {
            if !allowed.contains(&name.as_str()) {
                return Err(Error::new_spanned(value, format!("不支持选项 `{name}`")));
            }
        }
        Ok(())
    }

    fn literal(&self, name: &str) -> Result<Option<LitStr>> {
        match self.0.get(name) {
            None => Ok(None),
            Some(Expr::Lit(ExprLit {
                lit: Lit::Str(value),
                ..
            })) => Ok(Some(value.clone())),
            Some(value) => Err(Error::new_spanned(value, format!("`{name}` 需要字符串"))),
        }
    }

    fn array(&self, option: &str) -> Result<Option<&syn::ExprArray>> {
        match self.0.get(option) {
            None => Ok(None),
            Some(Expr::Array(array)) => Ok(Some(array)),
            Some(value) => Err(Error::new_spanned(value, format!("`{option}` 需要数组"))),
        }
    }

    fn column_names(&self, option: &str) -> Result<Option<Vec<LitStr>>> {
        let Some(array) = self.array(option)? else {
            return Ok(None);
        };
        let names = array
            .elems
            .iter()
            .map(|value| match value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(name),
                    ..
                }) if identifier(&name.value()) => Ok(name.clone()),
                _ => Err(Error::new_spanned(
                    value,
                    format!("`{option}` 列名必须是 SQL 标识符字符串"),
                )),
            })
            .collect::<Result<_>>()?;
        Ok(Some(names))
    }

    fn flag(&self, name: &str) -> Result<bool> {
        match self.0.get(name) {
            None => Ok(false),
            Some(Expr::Lit(ExprLit {
                lit: Lit::Bool(value),
                ..
            })) => Ok(value.value),
            Some(value) => Err(Error::new_spanned(value, format!("`{name}` 需要布尔值"))),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    HasMany,
    HasOne,
    HasManyThrough,
    HasOneThrough,
    BelongsTo,
    BelongsToMany,
    MorphTo,
    MorphOne,
    MorphMany,
    MorphToMany,
    MorphedByMany,
}

impl Kind {
    fn of(attr: &Attribute) -> Option<Self> {
        match attr.path().get_ident()?.to_string().as_str() {
            "has_many" => Some(Self::HasMany),
            "has_one" => Some(Self::HasOne),
            "has_many_through" => Some(Self::HasManyThrough),
            "has_one_through" => Some(Self::HasOneThrough),
            "belongs_to" => Some(Self::BelongsTo),
            "belongs_to_many" => Some(Self::BelongsToMany),
            "morph_to" => Some(Self::MorphTo),
            "morph_one" => Some(Self::MorphOne),
            "morph_many" => Some(Self::MorphMany),
            "morph_to_many" => Some(Self::MorphToMany),
            "morphed_by_many" => Some(Self::MorphedByMany),
            _ => None,
        }
    }

    fn slot(self) -> &'static str {
        match self {
            Self::HasMany => "HasMany",
            Self::HasOne => "HasOne",
            Self::HasManyThrough => "HasManyThrough",
            Self::HasOneThrough => "HasOneThrough",
            Self::BelongsTo => "BelongsTo",
            Self::BelongsToMany => "BelongsToMany",
            Self::MorphTo => "MorphTo",
            Self::MorphOne => "MorphOne",
            Self::MorphMany => "MorphMany",
            Self::MorphToMany => "MorphToMany",
            Self::MorphedByMany => "MorphedByMany",
        }
    }

    fn options(self) -> &'static [&'static str] {
        match self {
            Self::HasMany | Self::HasOne => &["foreign_key", "local_key", "filter"],
            Self::HasManyThrough | Self::HasOneThrough => &["filter"],
            Self::BelongsTo => &["foreign_key", "owner_key", "filter"],
            Self::BelongsToMany => &["table", "foreign_join_key", "related_join_key", "filter"],
            Self::MorphTo => &[],
            Self::MorphOne | Self::MorphMany => &["local_key", "filter"],
            Self::MorphToMany => &["related_join_key", "filter"],
            Self::MorphedByMany => &["foreign_join_key", "filter"],
        }
    }

    fn is_one(self) -> bool {
        matches!(
            self,
            Self::HasOne | Self::HasOneThrough | Self::BelongsTo | Self::MorphTo | Self::MorphOne
        )
    }

    fn is_join(self) -> bool {
        matches!(
            self,
            Self::BelongsToMany | Self::MorphToMany | Self::MorphedByMany
        )
    }
}

struct Relation {
    field: Ident,
    kind: Kind,
    options: Options,
    related: Type,
    join: Option<Type>,
    optional: bool,
    inverse: Option<MorphInverse>,
    through: Option<ThroughPaths>,
    selection: Option<RelationSelection>,
}

struct MorphInverse {
    method: Path,
}

struct ThroughPaths {
    first: Path,
    second: Path,
}

struct RelationSelection {
    column: Option<Path>,
    maximum: bool,
}

impl RelationSelection {
    fn parse(meta: &Meta) -> Result<Option<Self>> {
        let ident = meta.path();
        if ident.is_ident("of_many") {
            let Meta::List(list) = meta else {
                return Err(Error::new_spanned(
                    meta,
                    "请指定 of_many(模型::列, min 或 max)",
                ));
            };
            return list.parse_args_with(|input: ParseStream<'_>| {
                let column = input.parse()?;
                input.parse::<Token![,]>()?;
                let aggregate: Ident = input.parse()?;
                let maximum = match aggregate.to_string().as_str() {
                    "min" => false,
                    "max" => true,
                    _ => return Err(Error::new_spanned(aggregate, "聚合方式必须是 min 或 max")),
                };
                Ok(Some(Self {
                    column: Some(column),
                    maximum,
                }))
            });
        }
        let maximum = match ident.get_ident().map(ToString::to_string).as_deref() {
            Some("latest_of_many") => true,
            Some("oldest_of_many") => false,
            _ => return Ok(None),
        };
        let column = match meta {
            Meta::Path(_) => None,
            Meta::NameValue(option) => match &option.value {
                Expr::Path(value) => Some(value.path.clone()),
                _ => return Err(Error::new_spanned(&option.value, "请指定关联模型的列")),
            },
            _ => return Err(Error::new_spanned(meta, "请用 = 指定关联模型的列")),
        };
        Ok(Some(Self { column, maximum }))
    }

    fn tokens(
        &self,
        related: &Type,
        model: &TokenStream,
        descriptors: &TokenStream,
    ) -> TokenStream {
        let aggregate = if self.maximum {
            quote!(Max)
        } else {
            quote!(Min)
        };
        let column = self.column.as_ref().map_or_else(
            || quote!(<#related as #model>::__primary_key()),
            |path| quote!({ let column: ::openrust::model::Column<#related, _> = #path; column.name() }),
        );
        quote!(.of_many_by(#column, #descriptors::OneOfManyAggregate::#aggregate))
    }
}

fn relation_options(
    arguments: impl IntoIterator<Item = Meta>,
    can_select: bool,
) -> Result<(Options, Option<RelationSelection>)> {
    let mut selection = None;
    let mut options = Punctuated::new();
    for argument in arguments {
        if let Some(parsed) = RelationSelection::parse(&argument)? {
            if !can_select || selection.replace(parsed).is_some() {
                return Err(Error::new_spanned(
                    argument,
                    "只有单值子关系可指定一个选行条件",
                ));
            }
        } else {
            options.push(argument);
        }
    }
    Ok((Options::from_options(options)?, selection))
}

#[derive(Default)]
struct SearchMark {
    matching: Option<Ident>,
    weight: Option<syn::LitInt>,
    filterable: bool,
    sortable: bool,
}

impl SearchMark {
    fn parse(attribute: &Attribute) -> Result<Self> {
        let mut mark = Self::default();
        let mut text = matches!(attribute.meta, Meta::Path(_));
        if !text {
            attribute.parse_nested_meta(|option| {
                if option.path.is_ident("weight") {
                    let weight: syn::LitInt = option.value()?.parse()?;
                    if weight.base10_parse::<u32>()? == 0 {
                        return Err(option.error("搜索权重必须为正整数"));
                    }
                    if mark.weight.replace(weight).is_some() {
                        return Err(option.error("搜索列权重重复"));
                    }
                    return Ok(());
                }
                if option.path.is_ident("prefix") || option.path.is_ident("full_text") {
                    if mark.matching.is_some() {
                        return Err(option.error("搜索列只能指定一种前缀或全文匹配方式"));
                    }
                    let mode = if option.path.is_ident("prefix") {
                        "Prefix"
                    } else {
                        "FullText"
                    };
                    mark.matching = Some(Ident::new(mode, option.path.span()));
                    return Ok(());
                }
                let flag = if option.path.is_ident("text") {
                    &mut text
                } else if option.path.is_ident("filterable") {
                    &mut mark.filterable
                } else if option.path.is_ident("sortable") {
                    &mut mark.sortable
                } else {
                    return Err(option.error(
                        "搜索列支持 text、prefix、full_text、weight、filterable 和 sortable",
                    ));
                };
                if std::mem::replace(flag, true) {
                    return Err(option.error("搜索列标记重复"));
                }
                Ok(())
            })?;
        }
        if (text || mark.weight.is_some()) && mark.matching.is_none() {
            mark.matching = Some(Ident::new("Contains", attribute.path().span()));
        }
        if mark.matching.is_none() && !mark.filterable && !mark.sortable {
            return Err(Error::new_spanned(
                attribute,
                "请为搜索字段指定匹配方式、筛选或排序标记",
            ));
        }
        Ok(mark)
    }
}

struct Scalar {
    field: Ident,
    ty: Type,
    column: LitStr,
    key: bool,
    default: bool,
    hidden: bool,
    search: Option<SearchMark>,
}

fn field_parts(field: &mut Field, serde: bool) -> Result<(Option<Scalar>, Option<Relation>)> {
    let name = field.ident.as_ref().expect("具名字段").clone();
    let ty = &field.ty;
    let mut relation = None;
    let mut column = None;
    let mut key = false;
    let mut default = false;
    let mut hidden = false;
    let mut search = None;
    let mut retained = Vec::new();
    for attr in std::mem::take(&mut field.attrs) {
        if let Some(kind) = Kind::of(&attr) {
            if relation.is_some() {
                return Err(Error::new_spanned(attr, "字段只能声明一个关系"));
            }
            let (options, inverse, through, selection) =
                if matches!(kind, Kind::HasManyThrough | Kind::HasOneThrough) {
                    let arguments =
                        attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                    let mut arguments = arguments.into_iter();
                    let (Some(Meta::Path(first)), Some(Meta::Path(second))) =
                        (arguments.next(), arguments.next())
                    else {
                        return Err(Error::new_spanned(attr, "穿越关系需指定两个直接关系方法"));
                    };
                    if first.segments.len() < 2 || second.segments.len() < 2 {
                        return Err(Error::new_spanned(
                            attr,
                            "请为穿越关系的两跳指定模型方法路径",
                        ));
                    }
                    let (options, selection) =
                        relation_options(arguments, kind == Kind::HasOneThrough)?;
                    (
                        options,
                        None,
                        Some(ThroughPaths { first, second }),
                        selection,
                    )
                } else if matches!(
                    kind,
                    Kind::MorphOne | Kind::MorphMany | Kind::MorphToMany | Kind::MorphedByMany
                ) {
                    let arguments =
                        attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                    let mut arguments = arguments.into_iter();
                    let Some(Meta::Path(path)) = arguments.next() else {
                        return Err(Error::new_spanned(
                            attr,
                            if kind.is_join() {
                                "多态中间表关系需要指定 `Tagging::taggable` 这样的中间表字段"
                            } else {
                                "多态反向关系需要指定子模型的 morph_to 方法"
                            },
                        ));
                    };
                    let (options, selection) = relation_options(arguments, kind == Kind::MorphOne)?;
                    (
                        options,
                        Some(MorphInverse { method: path }),
                        None,
                        selection,
                    )
                } else if kind == Kind::HasOne && !matches!(attr.meta, Meta::Path(_)) {
                    let arguments =
                        attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                    let (options, selection) = relation_options(arguments, true)?;
                    (options, None, None, selection)
                } else {
                    let options = match &attr.meta {
                        Meta::Path(_) => Options::default(),
                        _ => attr.parse_args::<Options>()?,
                    };
                    (options, None, None, None)
                };
            options.validate(kind.options())?;
            relation = Some((kind, options, inverse, through, selection));
        } else if attr.path().is_ident("search") {
            if search.is_some() {
                return Err(Error::new_spanned(attr, "搜索字段重复声明"));
            }
            search = Some(SearchMark::parse(&attr)?);
        } else if attr.path().is_ident("column") {
            if column.is_some() {
                return Err(Error::new_spanned(attr, "列名重复声明"));
            }
            column = Some(attr.parse_args::<LitStr>()?);
        } else if attr.path().is_ident("key") {
            if key || !matches!(attr.meta, Meta::Path(_)) {
                return Err(Error::new_spanned(attr, "请使用单个 `#[key]`"));
            }
            key = true;
        } else if attr.path().is_ident("default") {
            if default || !matches!(attr.meta, Meta::Path(_)) {
                return Err(Error::new_spanned(attr, "请使用 `#[default]`"));
            }
            default = true;
        } else if attr.path().is_ident("serde") {
            let settings = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            let hides_field = |option: &Meta| matches!(option, Meta::Path(path) if path.is_ident("skip") || path.is_ident("skip_serializing"));
            hidden |= settings.iter().any(hides_field);
            if serde || !settings.iter().all(hides_field) {
                retained.push(attr);
            }
        } else {
            retained.push(attr);
        }
    }
    field.attrs = retained;
    if let Some((kind, options, inverse, through, selection)) = relation {
        if search.is_some() {
            return Err(Error::new_spanned(&name, "关系字段不能声明为模型搜索列"));
        }
        if key || column.is_some() || default {
            return Err(Error::new_spanned(
                &name,
                "关系字段不能声明列名、主键或列默认值",
            ));
        }
        let Type::Path(path) = ty else {
            return Err(Error::new_spanned(ty, "关系字段需要指定关联模型类型"));
        };
        let segment = path.path.segments.last().expect("类型路径");
        let PathArguments::AngleBracketed(args) = &segment.arguments else {
            return Err(Error::new_spanned(segment, "关系字段需要泛型参数"));
        };
        let mut args = args.args.iter();
        let (Some(GenericArgument::Type(target)), tail, None) =
            (args.next(), args.next(), args.next())
        else {
            return Err(Error::new_spanned(segment, "关系字段的泛型参数无效"));
        };
        let join = match tail {
            Some(GenericArgument::Type(join))
                if kind.is_join()
                    && !matches!(join, Type::Tuple(tuple) if tuple.elems.is_empty()) =>
            {
                Some(join.clone())
            }
            Some(GenericArgument::Type(Type::Tuple(tuple)))
                if kind.is_join() && tuple.elems.is_empty() =>
            {
                None
            }
            None => None,
            Some(_) => return Err(Error::new_spanned(segment, "此关系字段只接受关联模型类型")),
        };
        if segment.ident != kind.slot() {
            return Err(Error::new_spanned(
                segment,
                format!("关系字段类型应为 `{}`", kind.slot()),
            ));
        }
        if serde {
            field.attrs.push(syn::parse_quote!(#[serde(skip)]));
        }
        let related = if kind.is_one() {
            super::option_inner(target).unwrap_or(target)
        } else {
            target
        };
        return Ok((
            None,
            Some(Relation {
                field: name,
                kind,
                options,
                related: related.clone(),
                join,
                optional: super::option_inner(target).is_some(),
                inverse,
                through,
                selection,
            }),
        ));
    }
    let column = column.unwrap_or_else(|| LitStr::new(&name.unraw().to_string(), name.span()));
    if !identifier(&column.value()) {
        return Err(Error::new_spanned(&column, "列名必须是 SQL 标识符"));
    }
    Ok((
        Some(Scalar {
            field: name,
            ty: ty.clone(),
            column,
            key,
            default,
            hidden,
            search,
        }),
        None,
    ))
}

pub(super) fn has_derive(attrs: &[Attribute], name: &str) -> bool {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("derive"))
        .any(|attr| {
            attr.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                .is_ok_and(|derives| {
                    derives
                        .iter()
                        .any(|path| path.segments.last().is_some_and(|last| last.ident == name))
                })
        })
}

fn related_name(ty: &Type) -> Result<String> {
    match ty {
        Type::Path(path) => Ok(snake_case(
            &path
                .path
                .segments
                .last()
                .expect("类型路径")
                .ident
                .unraw()
                .to_string(),
        )),
        _ => Err(Error::new_spanned(ty, "关联模型必须为具名类型")),
    }
}

impl Relation {
    fn route_scope(&self, model: &Ident, factory: &Ident) -> Option<(TokenStream, TokenStream)> {
        if self.kind == Kind::MorphTo || self.selection.is_some() {
            return None;
        }

        let field = &self.field;
        let field_name = field.unraw().to_string();
        let name = format!("{model}::{field_name}");
        let related = &self.related;
        let method = format_ident!("__route_scope_{field_name}");
        let routing = quote!(::openrust::routing);
        let filtered = self.options.0.contains_key("filter");
        let (child, parent, parent_parameter, side, find) = if self.kind == Kind::BelongsTo {
            (
                quote!(#model),
                quote!(#related),
                quote!(|| {
                    use #routing::__RouteParentLookup as _;
                    (&&#routing::__RouteParent::<#related>::PROBE).parameter()
                }),
                quote!(Child),
                quote! {
                    use #routing::__RouteParentLookup as _;
                    let owner = (&&#routing::__RouteParent::<#related>::PROBE).load(lookup, parent).await?;
                    #routing::__scope_belongs_to(Self::#factory(), owner, condition, #filtered).await
                },
            )
        } else {
            (
                quote!(#related),
                quote!(#model),
                quote!(|| ::core::option::Option::Some(<#model as #routing::RouteModel>::PARAMETER)),
                quote!(Parent),
                quote! {
                    let owner = lookup.find::<Self>(parent).await?;
                    let record = owner.#field().query().filter(condition).first().await?;
                    ::core::result::Result::Ok(record.map(::openrust::container::ParameterValue::new))
                },
            )
        };
        let method_tokens = quote! {
            fn #method<'a>(
                lookup: &'a #routing::__RouteModelLookup,
                parent: &'a str,
                condition: ::openrust::database::query::Conditions,
            ) -> #routing::__RouteScopeFuture<'a> {
                ::std::boxed::Box::pin(async move { #find })
            }
        };
        let registration = quote! {
            #routing::__inventory::submit! {
                #routing::__RouteScope {
                    child: ::core::any::TypeId::of::<#child>,
                    parent: ::core::any::TypeId::of::<#parent>,
                    parent_parameter: #parent_parameter,
                    side: #routing::__RouteScopeSide::#side,
                    field: #field_name,
                    name: #name,
                    filtered: #filtered,
                    find: #model::#method,
                }
            }
        };
        Some((method_tokens, registration))
    }

    fn is_through_hop(&self) -> bool {
        matches!(
            self.kind,
            Kind::HasMany | Kind::HasOne | Kind::MorphMany | Kind::MorphOne
        ) && self.selection.is_none()
    }

    fn morph_columns<'a>(&self, columns: &'a [Scalar]) -> Result<(&'a Scalar, &'a Scalar)> {
        let name = self.field.unraw().to_string();
        let find = |suffix| {
            let expected = format!("{name}_{suffix}");
            columns
                .iter()
                .find(|column| column.field.unraw() == expected)
                .ok_or_else(|| {
                    Error::new_spanned(
                        &self.field,
                        format!("多态关系 `{name}` 需要字段 `{expected}`"),
                    )
                })
        };
        Ok((find("type")?, find("id")?))
    }

    fn factory(
        &self,
        parent: &str,
        columns: &[Scalar],
        primary: &Scalar,
        relations: &[Relation],
    ) -> Result<(Ident, TokenStream, TokenStream)> {
        let related = &self.related;
        let parent_ty = quote!(Self);
        let model = quote!(::openrust::model::Model);
        let descriptors = quote!(::openrust::database::eloquent::relations);
        let factory = format_ident!("__relation_{}", self.field.unraw());
        let kind = format_ident!("{}", self.kind.slot());
        let external_key = |name, default: String| -> Result<LitStr> {
            Ok(self
                .options
                .literal(name)?
                .unwrap_or_else(|| LitStr::new(&default, self.field.span())))
        };
        let local = self.options.literal("local_key")?.map_or_else(
            || quote!(<Self as #model>::__primary_key()),
            |key| quote!(#key),
        );
        let owner = self.options.literal("owner_key")?.map_or_else(
            || quote!(<#related as #model>::__primary_key()),
            |key| quote!(#key),
        );
        let selection = self
            .selection
            .as_ref()
            .map(|selection| selection.tokens(related, &model, &descriptors));
        let (descriptor, constructor) = match self.kind {
            Kind::HasManyThrough | Kind::HasOneThrough => {
                let through = self.through.as_ref().expect("穿越关系已检查路径");
                let first = &through.first;
                let second = &through.second;
                let first_name = &first.segments.last().expect("方法路径").ident;
                let local = relations
                    .iter()
                    .find(|relation| {
                        relation.field.unraw() == first_name.unraw() && relation.is_through_hop()
                    })
                    .ok_or_else(|| {
                        Error::new_spanned(
                            first,
                            "穿越关系的第一跳必须是当前模型未选行的直接或多态子关系",
                        )
                    })?;
                let middle = &local.related;
                let name = self.field.unraw().to_string();
                let via = second
                    .segments
                    .iter()
                    .map(|segment| segment.ident.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                let mut hop_check = second.clone();
                let method = &mut hop_check.segments.last_mut().expect("方法路径").ident;
                *method = format_ident!("__through_hop_{}", method.unraw());
                let base = quote!({
                    #hop_check();
                    #descriptors::HasManyThrough::<Self, #middle, #related>::__from_methods(#first, #second, #name, #via)
                });
                let constructor = if self.kind == Kind::HasOneThrough {
                    quote!(#base.one()#selection)
                } else {
                    base
                };
                (
                    quote!(#descriptors::#kind<Self, #middle, #related>),
                    constructor,
                )
            }
            Kind::HasMany | Kind::HasOne => {
                let foreign = external_key("foreign_key", format!("{parent}_id"))?;
                let name = self.field.unraw().to_string();
                (
                    quote!(#descriptors::#kind<#parent_ty, #related>),
                    quote!(#descriptors::#kind::new(#local, #foreign)#selection.__named_factory(#name)),
                )
            }
            Kind::BelongsTo => {
                let name = self.field.unraw().to_string();
                let foreign = external_key("foreign_key", format!("{name}_id"))?;
                (
                    quote!(#descriptors::#kind<#parent_ty, #related>),
                    quote!(#descriptors::#kind::new(#foreign, #owner).named(#name)),
                )
            }
            Kind::BelongsToMany => {
                let related_name = related_name(related)?;
                let foreign = external_key("foreign_join_key", format!("{parent}_id"))?;
                let key = external_key("related_join_key", format!("{related_name}_id"))?;
                let table = match (self.options.literal("table")?, &self.join) {
                    (Some(table), _) => quote!(#table),
                    (None, Some(join)) => quote!(<#join as ::openrust::model::JoinRow>::TABLE),
                    (None, None) => {
                        let mut names = [parent, related_name.as_str()];
                        names.sort_unstable();
                        let table = names.join("_");
                        quote!(#table)
                    }
                };
                let name = self.field.unraw().to_string();
                let base = quote!(#descriptors::BelongsToMany::new(#table, #foreign, #key, #local, #owner).__named_factory(#name));
                match &self.join {
                    Some(join) => (
                        quote!(#descriptors::JoinRelation<#parent_ty, #related, #join>),
                        quote!(#base.with_join_row::<#join>().expect("中间表关系声明不匹配")),
                    ),
                    None => (
                        quote!(#descriptors::BelongsToMany<#parent_ty, #related>),
                        base,
                    ),
                }
            }
            Kind::MorphToMany | Kind::MorphedByMany => {
                let name = self.field.unraw().to_string();
                let path = &self.inverse.as_ref().expect("多态中间表字段已检查").method;
                let (method, key) = if self.kind == Kind::MorphedByMany {
                    (
                        quote!(__morphed_by_many),
                        external_key("foreign_join_key", format!("{parent}_id"))?,
                    )
                } else {
                    let related_name = related_name(related)?;
                    (
                        quote!(__morph_to_many),
                        external_key("related_join_key", format!("{related_name}_id"))?,
                    )
                };
                let mut row = path.clone();
                if row.segments.len() < 2 {
                    return Err(Error::new_spanned(
                        path,
                        "请指定中间表字段路径，如 `Tagging::taggable`",
                    ));
                }
                row.segments.pop();
                row.segments.pop_punct();
                let join = self
                    .join
                    .as_ref()
                    .map_or_else(|| quote!(#row), |join| quote!(#join));
                let read = self.join.is_some();
                let relation =
                    quote!(#descriptors::JoinRelation<#parent_ty, #related, #join, #read>);
                (
                    relation.clone(),
                    quote!(<#relation>::#method(#path, #name, #key)),
                )
            }
            Kind::MorphTo => {
                let name = self.field.unraw().to_string();
                let (ty, key) = self.morph_columns(columns)?;
                let ty_field = &ty.field;
                let key_field = &key.field;
                let ty_column = &ty.column;
                let key_column = &key.column;
                let mut ty_ty = quote!(::openrust::model::MorphType<#related>);
                let mut key_ty = quote!(<#related as ::openrust::model::Morph>::Key);
                if self.optional {
                    ty_ty = quote!(::core::option::Option<#ty_ty>);
                    key_ty = quote!(::core::option::Option<#key_ty>);
                }
                (
                    quote!(#descriptors::MorphTo<Self>),
                    quote!({
                        let _: ::openrust::model::Column<Self, #ty_ty> = Self::#ty_field;
                        let _: ::openrust::model::Column<Self, #key_ty> = Self::#key_field;
                        <#related as ::openrust::model::Morph>::__targets(#descriptors::MorphTo::new(#ty_column, #key_column).named(#name))
                    }),
                )
            }
            Kind::MorphOne | Kind::MorphMany => {
                let name = self.field.unraw().to_string();
                let specification = self.inverse.as_ref().expect("多态反向关系已检查方法路径");
                let mut inverse = specification.method.clone();
                let method = inverse.segments.last_mut().expect("方法路径");
                method.ident = format_ident!("__morph_pair_{}", method.ident.unraw());
                let local = match self.options.literal("local_key")? {
                    Some(name) => columns
                        .iter()
                        .find(|column| column.field.unraw() == name.value())
                        .ok_or_else(|| {
                            Error::new_spanned(name, "找不到多态反向关系的本地键字段")
                        })?,
                    None => primary,
                };
                let local_field = &local.field;
                let mode = if self.kind == Kind::MorphOne {
                    format_ident!("one")
                } else {
                    format_ident!("many")
                };
                (
                    quote!(#descriptors::#kind<Self, #related>),
                    quote!(#inverse().#mode(Self::#local_field)#selection.__named_factory(#name)),
                )
            }
        };
        let constructor = match self.options.0.get("filter") {
            Some(filter @ Expr::Closure(_)) => {
                quote!(#descriptors::ConstrainableRelation::constrain_query(#constructor, #filter))
            }
            Some(filter) => {
                quote!(#descriptors::ConstrainableRelation::__declared_filter(#constructor, #filter))
            }
            None => constructor,
        };
        Ok((factory, descriptor, constructor))
    }
}

pub(super) fn expand(options: Options, mut item: ItemStruct) -> Result<TokenStream> {
    options.validate(&[
        "table",
        "connection",
        "route_key",
        "soft_deletes",
        "morph",
        "hooks",
        "hidden",
        "fillable",
        "casts",
        "searchable",
    ])?;
    let has_hooks = options.flag("hooks")?;
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(Error::new_spanned(&item.generics, "`model` 需要具体结构体"));
    }
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new_spanned(&item.ident, "`model` 需要具名字段"));
    };
    let name = &item.ident;
    let vis = &item.vis;
    let snake = snake_case(&name.unraw().to_string());
    let morph = options
        .literal("morph")?
        .unwrap_or_else(|| LitStr::new(&snake, name.span()));
    if morph.value().is_empty() {
        return Err(Error::new_spanned(morph, "模型的多态别名不能为空"));
    }
    let table = options
        .literal("table")?
        .unwrap_or_else(|| LitStr::new(&pluralizer::pluralize(&snake, 2, false), name.span()));
    if table.value().split('.').any(|part| !identifier(part)) {
        return Err(Error::new_spanned(&table, "模型表名必须是 SQL 标识符"));
    }
    let explicit_serialize = has_derive(&item.attrs, "Serialize");
    let auth = has_derive(&item.attrs, "Authenticatable");
    let serde = explicit_serialize || has_derive(&item.attrs, "Deserialize");
    let auto_clone = (!has_derive(&item.attrs, "Clone")).then(|| quote!(#[derive(Clone)]));
    let mut hidden_names = HashSet::new();
    let mut hidden = options.column_names("hidden")?.unwrap_or_default();
    hidden.retain(|name| hidden_names.insert(name.value()));
    let mut columns = Vec::new();
    let mut relations = Vec::new();
    let mut seen = HashSet::new();
    for field in &mut fields.named {
        let (scalar, relation) = field_parts(field, serde)?;
        if let Some(mut scalar) = scalar {
            if scalar.field == "__eloquent_state"
                || !seen.insert(scalar.column.value().to_ascii_lowercase())
            {
                return Err(Error::new_spanned(scalar.field, "模型字段已保留或列名重复"));
            }
            if hidden_names.contains(&scalar.column.value()) && !scalar.hidden {
                if explicit_serialize {
                    field
                        .attrs
                        .push(syn::parse_quote!(#[serde(skip_serializing)]));
                }
                scalar.hidden = true;
            }
            if scalar.hidden && hidden_names.insert(scalar.column.value()) {
                hidden.push(scalar.column.clone());
            }
            // model 已消费 column 标记，认证派生仍需区分表单字段和数据库列。
            if auth && scalar.field.unraw() != scalar.column.value() {
                let column = &scalar.column;
                field
                    .attrs
                    .push(syn::parse_quote!(#[__auth_column(#column)]));
            }
            columns.push(scalar);
        }
        relations.extend(relation);
    }
    let explicit_keys: Vec<_> = columns.iter().filter(|column| column.key).collect();
    if explicit_keys.len() > 1 {
        return Err(Error::new_spanned(name, "模型只能声明一个主键"));
    }
    let key = explicit_keys
        .first()
        .copied()
        .or_else(|| columns.iter().find(|column| column.field == "id"))
        .ok_or_else(|| Error::new_spanned(name, "模型需要 `id` 列或 `#[key]` 字段"))?;
    let primary = &key.column;
    let soft_deletes = options
        .literal("soft_deletes")?
        .map(|name| {
            let column = columns
                .iter()
                .find(|column| column.column.value() == name.value())
                .ok_or_else(|| Error::new_spanned(&name, "软删除列必须在模型中声明"))?;
            if column.field == key.field || super::option_inner(&column.ty).is_none() {
                return Err(Error::new_spanned(
                    &name,
                    "软删除列必须是主键以外的可空字段",
                ));
            }
            Ok(quote!(.soft_deletes(#name)))
        })
        .transpose()?;
    let key_ty = &key.ty;
    let key_field = &key.field;
    let search_declaration = options
        .1
        .as_ref()
        .map(|searchable| searchable.expand(name, vis, &table, key, &columns))
        .transpose()?;
    let search_schema = options.1.as_ref().map(|_| {
        quote! {
            fn __search_schema() -> ::core::option::Option<::openrust::search::__Schema> {
                ::core::option::Option::Some(::openrust::search::__Schema::of::<Self>())
            }
        }
    });
    let integer_key = matches!(&key.ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| matches!(segment.ident.to_string().as_str(), "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64")));
    let route = options
        .literal("route_key")?
        .map(|name| {
            columns
                .iter()
                .find(|column| column.field.unraw() == name.value())
                .ok_or_else(|| Error::new_spanned(name, "找不到路由键字段"))
        })
        .transpose()?;
    let route_key = route.unwrap_or(key);
    let route_ty = &route_key.ty;
    let route_field = &route_key.field;
    let route_field_name = route_field.unraw().to_string();
    let route_patterns: Vec<_> = columns
        .iter()
        .map(|column| {
            let field = &column.field;
            let name = field.unraw().to_string();
            let sql = &column.column;
            let pattern = if columns
                .iter()
                .any(|column| column.field.unraw() == sql.value())
            {
                quote!(#name)
            } else {
                quote!(#name | #sql)
            };
            (field, pattern)
        })
        .collect();
    let route_conditions = route_patterns.iter().map(|(field, pattern)| {
        quote! {
            ::core::option::Option::Some(#pattern) =>
                (&&::openrust::routing::__RouteColumn(Self::#field)).condition(parameter),
        }
    });
    let route_parameters = route_patterns.iter().map(|(field, pattern)| {
        quote! {
            ::core::option::Option::Some(field @ (#pattern)) =>
                (&&::openrust::routing::__RouteColumn(Self::#field)).parameter(field, &self.#field),
        }
    });
    let serde_skip = serde.then(|| quote!(#[serde(skip)]));
    fields.named.push(Field::parse_named.parse2(
        quote!(#serde_skip __eloquent_state: ::openrust::database::eloquent::ModelState),
    )?);

    let framework = quote!(::openrust::database::eloquent);
    let default_hooks = (!has_hooks).then(|| quote!(impl #framework::Hooks for #name {}));
    let delete_hook = has_hooks.then(|| {
        quote! {
            fn __deleting(&self) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<()>
            > + ::core::marker::Send {
                <Self as #framework::Hooks>::deleting(self)
            }
        }
    });
    let create_hook = has_hooks.then(|| {
        let draft_columns = columns.iter().map(|Scalar { field, column, .. }| {
            quote! {
                if !untyped.contains(#column)
                    && let ::core::option::Option::Some(value) = attributes.get(#column)
                        .or_else(|| resolved_parents.and_then(|parents| parents.get(#column)))
                {
                    draft.__include(Self::#field, value);
                }
            }
        });
        quote! {
            async fn __creating(
                attributes: &#framework::Attributes,
                untyped: &::std::collections::HashSet<&'static str>,
                resolved_parents: ::core::option::Option<&#framework::Attributes>,
            ) -> ::openrust::database::DatabaseResult<#framework::Attributes> {
                let mut draft = #framework::Draft::default();
                #(#draft_columns)*
                <Self as #framework::Hooks>::creating(&mut draft).await?;
                draft.__changes()
            }
        }
    });
    let update_hook = has_hooks.then(|| {
        quote! {
            fn __has_update_hook() -> bool {
                true
            }

            async fn __updating(
                &mut self,
                changes: &#framework::Changes<Self>,
            ) -> ::openrust::database::DatabaseResult<()> {
                <Self as #framework::Hooks>::updating(self, changes).await
            }
        }
    });
    let delete_key = quote!(|model: &Self| {
        use #framework::__BindDeclaredKey as _;
        (&&#framework::__DeclaredKey(&model.#key_field)).__bind_declared_key()
    });
    let bound_key = quote!({
        use #framework::__BindDeclaredKey as _;
        (&&#framework::__DeclaredKey(&self.#key_field)).__bind_declared_key()
    });
    let loading =
        quote!(::openrust::database::DatabaseFuture<'_, ::openrust::database::DatabaseResult<()>>);
    let relation_loaders = [
        ("load", "IntoEager", "加载指定的关系和子关系。"),
        ("load_missing", "IntoEager", "补载缺失的关系和子关系。"),
        ("load_count", "IntoCount", "加载指定关系的计数。"),
        ("load_exists", "IntoCount", "检查指定关系是否存在匹配记录。"),
    ]
    .map(|(method, bound, doc)| {
        let (method, bound) = (format_ident!("{method}"), format_ident!("{bound}"));
        quote! {
            #[doc = #doc]
            #[track_caller]
            #vis fn #method(&mut self, relations: impl ::openrust::model::#bound<Self>) -> #loading {
                ::openrust::model::ModelList::#method(::core::slice::from_mut(self), relations)
            }
        }
    });
    let aggregate_loaders = [
        ("load_sum", "Numeric", "加载关联列的总和。"),
        ("load_avg", "Numeric", "加载关联列的平均值。"),
        ("load_min", "Ordered", "加载关联列的最小值。"),
        ("load_max", "Ordered", "加载关联列的最大值。"),
    ]
    .map(|(method, bound, doc)| {
        let (method, bound) = (format_ident!("{method}"), format_ident!("{bound}"));
        quote! {
            #[doc = #doc]
            #[track_caller]
            #vis fn #method<R, C, T>(&mut self, relation: R, column: ::openrust::model::Column<C, T>) -> #loading
            where
                R: ::openrust::model::IntoAggregate<Self>,
                C: ::openrust::model::QueryTable<R::Related>,
                T: ::openrust::model::#bound,
            {
                ::openrust::model::ModelList::#method(::core::slice::from_mut(self), relation, column)
            }
        }
    });
    let mut methods = Vec::new();
    let mut registrations = Vec::new();
    let mut empty = Vec::new();
    let mut project = Vec::new();
    let mut loaded_relations = Vec::new();
    let mut validate = Vec::new();
    let mut writable_relations = Vec::new();
    let mut morph_updates = Vec::new();
    let mut inverse_relations = Vec::new();
    let mut route_scopes = Vec::new();
    for relation in &relations {
        let field = &relation.field;
        let relation_name = field.unraw().to_string();
        loaded_relations.push(quote!(self.#field.is_loaded().then_some(#relation_name)));
        let (factory, descriptor, constructor) =
            relation.factory(&snake, &columns, key, &relations)?;
        if let Some((method, registration)) = relation.route_scope(name, &factory) {
            methods.push(method);
            route_scopes.push(registration);
        }
        let write = match relation.kind {
            Kind::HasManyThrough | Kind::HasOneThrough => None,
            Kind::BelongsTo => {
                let related = &relation.related;
                let foreign = relation
                    .options
                    .literal("foreign_key")?
                    .map_or_else(|| format!("{relation_name}_id"), |column| column.value());
                inverse_relations.push(quote! {
                    if parent == ::core::any::TypeId::of::<#related>() && foreign == #foreign {
                        return Some(#relation_name);
                    }
                });
                Some((
                    quote!(#framework::CreateParent<Self, #related>),
                    quote!(#framework::CreateParent),
                    quote!(::openrust::model::IntoParent<#related>),
                ))
            }
            Kind::HasOne
            | Kind::HasMany
            | Kind::BelongsToMany
            | Kind::MorphOne
            | Kind::MorphMany
            | Kind::MorphToMany
            | Kind::MorphedByMany => {
                let related = &relation.related;
                let input = if matches!(relation.kind, Kind::HasOne | Kind::MorphOne) {
                    quote!(::openrust::model::IntoCreate<#related>)
                } else {
                    quote!(#framework::IntoChildCreates<#related>)
                };
                Some((
                    quote!(#framework::CreateChildren<Self, #descriptor>),
                    quote!(#framework::CreateChildren),
                    input,
                ))
            }
            Kind::MorphTo => {
                let related = &relation.related;
                let optional = relation.optional;
                let constructor =
                    quote!(#framework::MorphParentField::<#name, #related, #optional>);
                morph_updates.push(quote! {
                    #[track_caller]
                    #vis fn #field(self, related: impl ::openrust::model::IntoMorph<#related, #optional>) -> Self {
                        Self(self.0.__set_morph(#constructor::new(#relation_name, #name::#factory), related))
                    }
                });
                Some((
                    quote!(#framework::MorphParentField<Self, #related, #optional>),
                    constructor,
                    quote!(::openrust::model::IntoMorphParent<#related, #optional>),
                ))
            }
        };
        if let Some((marker, constructor, input)) = write {
            writable_relations.push((
                field,
                relation_name.clone(),
                factory.clone(),
                marker,
                constructor,
                input,
            ));
        }
        if relation.kind == Kind::MorphTo {
            let related = &relation.related;
            let (ty, id) = relation.morph_columns(&columns)?;
            let (ty_field, id_field) = (&ty.field, &id.field);
            let (ty_column, id_column) = (&ty.column, &id.column);
            let pair = format_ident!("__morph_pair_{relation_name}");
            methods.push(quote! {
                #vis fn #field(&self) -> #framework::MorphQuery<Self, #related> {
                    #framework::MorphQuery::__new(self, Self::#factory(), &self.#ty_field, &self.#id_field)
                }

                #[doc(hidden)]
                #vis const fn #pair() -> #framework::MorphPair<Self, #related> {
                    #framework::MorphPair::new(#relation_name, #ty_column, #id_column)
                }
            });
            registrations.push(
                quote!(.__declared_morph_to_method(#relation_name, Self::#field, Self::#factory)),
            );
            validate.push(quote!(self.#field.__validate::<Self>()?;));
        } else if matches!(
            relation.kind,
            Kind::HasMany
                | Kind::HasOne
                | Kind::MorphMany
                | Kind::MorphOne
                | Kind::HasManyThrough
                | Kind::HasOneThrough
        ) {
            methods.push(quote! {
                #vis fn #field(&self) -> #framework::ChildQuery<#descriptor> {
                    Self::#factory().__bound_child_query(self)
                }
            });
            registrations
                .push(quote!(.__child_query_method(#relation_name, Self::#field, Self::#factory)));
            if relation.kind.is_one() {
                validate.push(quote!(self.#field.__validate()?;));
            }
        } else if relation.kind.is_join() {
            methods.push(quote! {
                #vis fn #field(&self) -> #framework::ManyToMany<#descriptor> {
                    #framework::ManyToMany::__new(Self::#factory().__bind_model(self))
                }
            });
            registrations
                .push(quote!(.__join_query_method(#relation_name, Self::#field, Self::#factory)));
        } else {
            methods.push(quote! {
                #vis fn #field(&self) -> #descriptor { Self::#factory().__bind_model(self) }
            });
            registrations
                .push(quote!(.nested_method(#relation_name, Self::#field, Self::#factory)));
            if relation.kind.is_one() {
                validate.push(quote!(self.#field.__validate()?;));
            }
        }
        methods.push(quote!(fn #factory() -> #descriptor { #constructor }));
        if relation.is_through_hop() {
            let hop = format_ident!("__through_hop_{}", field.unraw());
            methods.push(quote!(#[doc(hidden)] #vis fn #hop() {}));
        }
        let slot = format_ident!("{}", relation.kind.slot());
        empty.push(quote!(#field: ::openrust::model::#slot::__unloaded(#relation_name)));
        project
            .push(quote!(self.#field = ::openrust::model::#slot::__project(self, #relation_name);));
    }
    let mut associated_names: HashSet<_> = columns
        .iter()
        .map(|column| column.field.unraw().to_string())
        .chain(
            relations
                .iter()
                .map(|relation| relation.field.unraw().to_string()),
        )
        .collect();
    let mut constants = Vec::new();
    for Scalar {
        field, ty, column, ..
    } in &columns
    {
        let accessor = super::join_row::column_accessor(field)?;
        let name = field.unraw().to_string().to_uppercase();
        let value =
            quote!(::openrust::model::Column::__declared(#table, #column, |model| &model.#field));
        let column_type = quote!(::openrust::model::Column<Self, #ty>);
        if associated_names.insert(name.clone()) {
            let constant = format_ident!("{name}");
            constants.push(quote! {
                #vis const #constant: #column_type = #value;
                #vis const #accessor: #column_type = Self::#constant;
            });
        } else {
            constants.push(quote!(#vis const #accessor: #column_type = #value;));
        }
    }
    let relation_aliases =
        writable_relations
            .iter()
            .filter_map(|(_, field, factory, marker, constructor, _)| {
                let alias = field.to_uppercase();
                associated_names.insert(alias.clone()).then(|| {
                    let alias = format_ident!("{alias}");
                    quote! {
                        #[doc(hidden)]
                        #vis const #alias: #marker = #constructor::new(#field, Self::#factory);
                    }
                })
            });
    let decode = columns.iter().map(|Scalar { field, ty, column, .. }| quote!(
        #field: ::openrust::model::__model_column::<#ty>(&state, #table, #column, false).unwrap_or_default(),
    ));
    let strict = columns.iter().map(
        |Scalar {
             field, ty, column, ..
         }| {
            quote!(
                #field: ::openrust::model::__model_column::<#ty>(&state, #table, #column, true)?,
            )
        },
    );
    let changes = columns.iter().map(|Scalar { field, column, hidden, .. }| {
        if *hidden {
            quote!({
                use #framework::__TrackHiddenColumn as _;
                (&&#framework::__HiddenColumn(&self.#field)).__track(&self.__eloquent_state, &mut changes, #column)?;
            })
        } else {
            quote!(::openrust::model::__declared_column_changes(&self.__eloquent_state, &mut changes, #column, &self.#field)?;)
        }
    });
    let replica_columns = columns.iter()
        .filter(|column| column.field != key.field && column.field != "created_at" && column.field != "updated_at")
        .map(|Scalar { field, column, .. }| quote! {
            if !except.contains(&#column) {
                (&&#framework::__ReplicaColumn(&source.#field)).__copy_to(source, Self::#field, target)?;
            }
        });
    let refresh = || {
        columns.iter().map(|Scalar { field, ty, column, .. }| quote!(
        #column => { self.#field = ::openrust::model::__model_column::<#ty>(&self.__eloquent_state, #table, #column, false).unwrap_or_default(); }
    ))
    };
    let refresh_match = refresh();
    let refresh_all = columns.iter().map(|column| &column.column);
    let row_columns = refresh_all.clone();
    let declared_columns = refresh_all.clone();
    let required = columns.iter().filter_map(|column| {
        if column.field == key.field {
            return (!integer_key).then_some(&column.column);
        }
        (!column.default
            && super::option_inner(&column.ty).is_none()
            && column.field != "created_at"
            && column.field != "updated_at")
            .then_some(&column.column)
    });
    let create = format_ident!("{}Create", name);
    let row = format_ident!("{}Row", name);
    let update = format_ident!("{}Update", name);
    let mass_update = format_ident!("{}MassUpdate", name);
    let relation_setters = writable_relations.iter().map(|(field, field_name, factory, _, constructor, input)| {
        quote! {
            #[track_caller]
            #vis fn #field(self, related: impl #input) -> Self {
                Self(self.0.__set_field(#constructor::new(#field_name, #name::#factory), related))
            }
        }
    }).collect::<TokenStream>();
    let builders = write_builders(
        name,
        vis,
        &create,
        &update,
        &mass_update,
        &columns,
        (relation_setters, &morph_updates),
    );
    let search_fields = columns
        .iter()
        .any(|column| column.search.is_some())
        .then(|| {
            let text = columns.iter().filter_map(|column| {
                let matching = column.search.as_ref()?.matching.as_ref()?;
                let name = &column.column;
                Some(quote!(::openrust::database::eloquent::SearchColumn::#matching(#name)))
            });
            let filterable = columns
                .iter()
                .filter_map(|column| column.search.as_ref()?.filterable.then_some(&column.column));
            let sortable = columns
                .iter()
                .filter_map(|column| column.search.as_ref()?.sortable.then_some(&column.column));
            quote!(.search_fields(&[#(#text),*], &[#(#filterable),*], &[#(#sortable),*]))
        });
    let fillable = options.column_names("fillable")?.unwrap_or_else(|| {
        columns
            .iter()
            .filter(|column| column.field != key.field)
            .map(|column| column.column.clone())
            .collect()
    });
    let casts = options.array("casts")?.map(|values| {
        quote! {
            fn casts() -> &'static [(&'static str, #framework::casts::AttributeCast)] {
                &#values
            }
        }
    });
    let timestamp = |name: &str| {
        columns
            .iter()
            .find(|column| column.field == name)
            .map_or_else(
                || quote!(None),
                |column| {
                    let column = &column.column;
                    quote!(Some(#column))
                },
            )
    };
    let created_at = timestamp("created_at");
    let updated_at = timestamp("updated_at");
    let connection = options
        .literal("connection")?
        .map(|connection| quote!(.connection(#connection)));
    let route = route.map(|route| {
        let column = &route.column;
        quote!(fn get_route_key_name() -> &'static str { #column })
    });
    let inverse_lookup = (!inverse_relations.is_empty()).then(|| quote! {
        fn __inverse_belongs_to(parent: ::core::any::TypeId, foreign: &str) -> Option<&'static str> {
            #(#inverse_relations)*
            None
        }
    });
    let serialize = (!explicit_serialize).then(|| quote! {
        impl ::openrust::validation::__private::serde::Serialize for #name {
            fn serialize<S: ::openrust::validation::__private::serde::Serializer>(&self, serializer: S) -> ::core::result::Result<S::Ok, S::Error> {
                use ::openrust::validation::__private::serde::{Serialize, ser::Error};
                <Self as ::openrust::model::Model>::to_array(self).map_err(S::Error::custom)?.serialize(serializer)
            }
        }
    });
    Ok(quote! {
        #auto_clone
        #item
        #serialize
        #builders

        /// 一条可交给声明式模型批量插入或更新的记录。
        #[must_use = "记录由 insert 或 upsert 写入"]
        #vis struct #row(::openrust::database::DatabaseResult<#framework::Assignments<#name>>);

        impl ::openrust::model::IntoRow<#name> for #row {
            fn __into_row(self) -> ::openrust::database::DatabaseResult<#framework::Attributes> {
                self.0?.__attributes()
            }

            fn __into_row_fields(self) -> ::openrust::database::DatabaseResult<#framework::Assignments<#name>> {
                self.0
            }
        }

        impl ::openrust::database::FromRow for #name {
            fn from_row(row: &::openrust::database::Row) -> ::openrust::database::DatabaseResult<Self> {
                let state = #framework::ModelState::__from_query_row(row, Self::__MODEL_COLUMNS)?;
                <Self as ::openrust::model::Model>::__hydrate(state)
            }

            fn __read_from(&mut self, connection: &::openrust::database::Connection) {
                self.__eloquent_state.__read_from(connection);
            }
        }

        impl #name {
            const __MODEL_COLUMNS: &'static [&'static str] = &[#(#row_columns),*];
            const __REQUIRED_CREATE_COLUMNS: &'static [&'static str] = &[#(#required),*];
            #(#constants)*
            #(#relation_aliases)*
            #(#methods)*
            #vis fn query() -> #framework::DeclaredBuilder<Self> {
                <Self as ::openrust::model::Model>::__declared_query().__declared_writes()
            }

            /// 查询所有符合模型作用域的记录。
            #[track_caller]
            #vis fn all() -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<::std::vec::Vec<Self>>
            > + ::core::marker::Send {
                Self::query().get()
            }

            /// 按声明的主键类型查找模型。
            #[track_caller]
            #vis fn find<K: ::openrust::model::IntoColumnOperand<#key_ty, Kind>, Kind>(
                key: K,
            ) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<::core::option::Option<Self>>
            > + ::core::marker::Send + use<K, Kind> {
                Self::query().find(key)
            }

            /// 按主键查找模型，缺失时返回错误。
            #[track_caller]
            #vis fn find_or_fail<K: ::openrust::model::IntoColumnOperand<#key_ty, Kind>, Kind>(
                key: K,
            ) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<Self>
            > + ::core::marker::Send + use<K, Kind> {
                Self::query().find_or_fail(key)
            }

            /// 按查询顺序返回指定主键匹配的模型。
            #[track_caller]
            #vis fn find_many<K>(
                keys: K,
            ) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<::std::vec::Vec<Self>>
            > + ::core::marker::Send + use<K>
            where
                K: ::core::iter::IntoIterator<Item:
                    ::core::borrow::Borrow<#key_ty>
                    + ::core::convert::TryInto<::openrust::database::Value, Error:
                        ::core::convert::Into<::openrust::database::DatabaseError>>
                >,
            {
                Self::query().find_many(keys)
            }

            /// 使用结构化条件查询首条匹配记录。
            #[track_caller]
            #vis fn first_where<C: ::openrust::database::query::IntoCondition>(
                condition: C,
            ) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<::core::option::Option<Self>>
            > + ::core::marker::Send + use<C> {
                Self::query().filter(condition).first()
            }

            /// 按当前主键从写连接取得独立的最新实例。
            #[track_caller]
            #vis fn fresh(&self) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<::core::option::Option<Self>>
            > + ::core::marker::Send + use<> {
                #framework::__fresh_declared(self, #bound_key)
            }

            /// 重新读取模型和已经加载的关系，再整体替换当前实例。
            #[track_caller]
            #vis fn refresh(&mut self) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<()>
            > + ::core::marker::Send + '_ {
                let read = self.fresh();
                let loaded = [#(#loaded_relations),*];
                #framework::__refresh_declared(self, read, &loaded)
            }

            /// 直接更新当前主键对应的记录，然后回读模型及已加载的关系。
            #[track_caller]
            #vis fn update_values(&mut self, values: ::openrust::database::Values) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<()>
            > + ::core::marker::Send + '_ {
                let write = #framework::__update_declared_values(self, #bound_key, values);
                let refresh = self.refresh();
                async move {
                    write.await?;
                    refresh.await
                }
            }

            /// 按当前主键和预期版本原子更新。未命中时保留实例；命中时递增版本并回读。
            #[track_caller]
            #vis fn update_if_version(&mut self, column: &str, expected: i64, values: ::openrust::database::Values) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<bool>
            > + ::core::marker::Send + '_ {
                let write = #framework::__update_declared_version(self, #bound_key, column, expected, values);
                let refresh = self.refresh();
                async move {
                    if write.await? == 0 { return Ok(false); }
                    refresh.await?;
                    Ok(true)
                }
            }

            /// 判断两个实例的当前主键和数据库连接是否相同。
            #[must_use]
            #vis fn is(&self, other: &Self) -> bool {
                use #framework::__CompareDeclaredKey as _;
                #framework::__same_declared_connection(self, other)
                    && (&&#framework::__DeclaredKey(&self.#key_field)).__compare_declared_key(&other.#key_field)
            }

            /// 判断两个实例是否指向不同的数据库记录。
            #[must_use]
            #vis fn is_not(&self, other: &Self) -> bool {
                !self.is(other)
            }

            /// 复制模型字段及连接，并清除副本中的关联和聚合投影。
            #[must_use]
            #vis fn without_relations(&self) -> Self {
                #framework::__copy_declared_without_relations(self)
            }

            /// 将当前列值作为创建输入，省略主键、时间戳和已加载的关联。
            #vis fn replicate(&self) -> ::openrust::model::Replica<'_, Self> {
                ::openrust::model::Replica::__new(self, |source, except, target| {
                    use #framework::__FillReplicaColumn as _;
                    let _ = (source, except, &target);
                    #(#replica_columns)*
                    Ok(())
                })
            }

            #(#relation_loaders)*
            #(#aggregate_loaders)*

            #[track_caller]
            #vis fn create() -> #create {
                #create(<Self as ::openrust::model::Model>::__create_builder())
            }

            #[doc(hidden)]
            #[track_caller]
            #vis fn __create_from_literal(
                assignments: ::openrust::database::DatabaseResult<#framework::CreateFields<Self>>,
            ) -> #create {
                #create(<Self as ::openrust::model::Model>::__create_builder().__with_assignments(assignments))
            }

            #[doc(hidden)]
            #vis fn __row_from_assignments(attributes: ::openrust::database::DatabaseResult<#framework::Assignments<Self>>) -> #row {
                #row(attributes)
            }

            /// 按声明的主键逐个删除记录，保留删除事件并返回删除数量。
            #[track_caller]
            #vis fn destroy<K>(
                keys: K,
            ) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<u64>
            > + ::core::marker::Send + use<K>
            where
                K: ::core::iter::IntoIterator<Item:
                    ::core::borrow::Borrow<#key_ty>
                    + ::core::convert::TryInto<::openrust::database::Value, Error:
                        ::core::convert::Into<::openrust::database::DatabaseError>>
                >,
            {
                #framework::__destroy(Self::find_many(keys), #delete_key)
            }

            /// 删除当前主键对应的记录，并消耗当前实例。
            #[track_caller]
            #vis fn delete(self) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<()>
            > + ::core::marker::Send {
                #framework::__delete_declared(self, #delete_key)
            }

            /// 删除记录并抑制模型事件，仍执行模型的删除钩子。
            #[track_caller]
            #vis fn delete_quietly(self) -> impl ::core::future::Future<
                Output = ::openrust::database::DatabaseResult<()>
            > + ::core::marker::Send {
                <Self as #framework::Model>::without_events(
                    #framework::__delete_declared(self, #delete_key)
                )
            }

            /// 查找首条匹配记录，未找到时根据条件和输入创建。
            #[track_caller]
            #vis fn first_or_create(
                condition: impl ::openrust::database::query::IntoCondition,
                values: impl ::openrust::model::IntoCreate<Self>,
            ) -> ::openrust::model::FindOrCreate<Self> {
                #framework::__first_or_create(condition, values)
            }

            /// 根据输入更新首条匹配记录，未找到时创建。
            #[track_caller]
            #vis fn update_or_create(
                condition: impl ::openrust::database::query::IntoCondition,
                values: impl ::openrust::model::IntoCreate<Self>,
            ) -> ::openrust::model::FindOrCreate<Self> {
                #framework::__update_or_create(condition, values)
            }

            /// 批量插入类型化记录，返回数据库插入的行数。
            #[track_caller]
            #vis fn insert<V: ::openrust::model::IntoRow<Self>>(
                rows: impl ::core::iter::IntoIterator<Item = V>,
            ) -> ::openrust::database::DatabaseFuture<'static, ::openrust::database::DatabaseResult<u64>> {
                #framework::__insert_rows::<Self, V>(rows, Self::__REQUIRED_CREATE_COLUMNS)
            }

            /// 插入类型化记录或更新冲突行的指定列，返回数据库影响的行数。
            #[track_caller]
            #vis fn upsert<V: ::openrust::model::IntoRow<Self>>(
                rows: impl ::core::iter::IntoIterator<Item = V>,
                unique_by: impl ::openrust::model::Columns<Self>,
                updates: impl ::openrust::model::Columns<Self>,
            ) -> ::openrust::database::DatabaseFuture<'static, ::openrust::database::DatabaseResult<u64>> {
                #framework::__upsert_rows::<Self, V>(rows, unique_by, updates, Self::__REQUIRED_CREATE_COLUMNS)
            }

            /// 开始更新实例。写入前出错时保留实例原有值，写入成功后保留新值。
            #[track_caller]
            #vis fn update(&mut self) -> #update<'_> {
                #update(#framework::UpdateBuilder::__new(self))
            }
        }

        impl #framework::CreateModel for #name {
            type Builder = <Self as ::openrust::model::Model>::Create;
        }

        impl #framework::MorphModel for #name {
            const __MORPH_NAME: &'static str = #morph;

            fn __morph_key(&self) -> &Self::Key { &self.#key_field }
        }

        #default_hooks

        #search_declaration
        #(#route_scopes)*

        impl ::openrust::url::RouteParam for #name {
            fn __to_route_field(
                &self,
                field: ::std::option::Option<&str>,
            ) -> ::std::result::Result<::std::string::String, ::std::string::String> {
                ::openrust::url::RouteParam::__to_route_field(&::openrust::url::model(self), field)
            }

            fn to_route_param(&self) -> ::std::string::String {
                ::openrust::url::RouteParam::to_route_param(&::openrust::url::model(self))
            }

            fn as_url_value(&self) -> ::openrust::routing::UrlValue<'_> {
                ::openrust::routing::UrlValue::Model(self)
            }

            fn into_url_value<'a>(self) -> ::openrust::routing::UrlValue<'a>
            where
                Self: 'a,
            {
                ::openrust::routing::UrlValue::OwnedModel(::std::sync::Arc::new(self))
            }
        }

        impl ::openrust::routing::RouteModel for #name {
            const PARAMETER: &'static str = #snake;
            type Key = #route_ty;

            async fn find(key: Self::Key) -> ::core::result::Result<
                ::core::option::Option<Self>, ::openrust::http::HttpError,
            > {
                let record = <Self as ::openrust::model::Model>::query()?
                    .filter(Self::#route_field.eq(key))
                    .first()
                    .await?;
                ::core::result::Result::Ok(record)
            }

            async fn __find_with_lookup<'a>(
                parameter: &'a ::openrust::routing::__Parameter,
                parents: &'a [::openrust::routing::__Parameter],
                lookup: &'a ::openrust::routing::__RouteModelLookup,
            ) -> ::core::result::Result<::core::option::Option<Self>, ::openrust::http::HttpError> {
                use ::openrust::routing::__RouteColumnCondition as _;

                let condition = match parameter.field.as_deref() {
                    ::core::option::Option::None =>
                        (&&::openrust::routing::__RouteColumn(Self::#route_field)).condition(parameter),
                    #(#route_conditions)*
                    ::core::option::Option::Some(field) =>
                        ::core::result::Result::Err(::openrust::routing::__unknown_route_field::<Self>(field)),
                };
                ::openrust::routing::__find_declared_route_model(condition?, parameter, parents, lookup).await
            }
        }

        impl ::openrust::http::FromRequestParts for #name {
            async fn from_request_parts(parts: &mut ::openrust::http::RequestParts)
                -> ::core::result::Result<Self, ::openrust::http::HttpError>
            {
                ::openrust::routing::__extract_route_model(parts).await
            }
        }

        ::openrust::queue::__inventory::submit! {
            ::openrust::queue::__ModelName(::core::stringify!(#name))
        }

        #framework::__inventory::submit! {
            #framework::__ModelDescription::new::<#name>(::core::module_path!(), ::core::stringify!(#name), #name::__MODEL_COLUMNS)
        }

        impl ::openrust::model::Model for #name {
            type Key = #key_ty;
            type Create = #create;

            #search_schema

            fn metadata() -> &'static #framework::ModelMetadata {
                static META: #framework::ModelMetadata = #framework::ModelMetadata::new(#table)
                    .primary_key(#primary).incrementing(#integer_key).timestamps(#created_at, #updated_at)
                    .fillable(&[#(#fillable),*]).hidden(&[#(#hidden),*]) #search_fields #connection #soft_deletes;
                &META
            }
            fn __route_parameter(
                &self, field: ::core::option::Option<&str>,
            ) -> ::openrust::routing::UrlResult<::core::option::Option<::openrust::routing::UrlValue<'static>>> {
                use ::openrust::routing::__RouteColumnCondition as _;
                match field {
                    #(#route_parameters)*
                    ::core::option::Option::None =>
                        (&&::openrust::routing::__RouteColumn(Self::#route_field))
                            .parameter(#route_field_name, &self.#route_field),
                    ::core::option::Option::Some(field) => ::core::result::Result::Err(
                        ::openrust::routing::UrlError::ModelRouteField(::openrust::routing::__unknown_model_field::<Self>(field))
                    ),
                }
            }
            #casts
            #route
            #inverse_lookup
            #delete_hook
            #create_hook
            #update_hook
            fn __update_snapshot(&self) -> ::core::option::Option<Self> {
                ::core::option::Option::Some(::core::clone::Clone::clone(self))
            }
            fn __update_key(&self) -> ::openrust::database::DatabaseResult<::openrust::database::Value> {
                #bound_key
            }
            #[track_caller]
            fn __create_from_assignments(
                attributes: #framework::Attributes,
            ) -> ::openrust::database::DatabaseFuture<'static, ::openrust::database::DatabaseResult<Self>> {
                #framework::CreateBuilder::<Self>::__save_attributes(
                    attributes, Self::__MODEL_COLUMNS, Self::__REQUIRED_CREATE_COLUMNS
                )
            }
            fn from_state(state: #framework::ModelState) -> Self {
                let mut model = Self { #(#decode)* #(#empty,)* __eloquent_state: state };
                <Self as ::openrust::model::Model>::__sync_declared_relations(&mut model);
                model
            }
            fn __hydrate(state: #framework::ModelState) -> ::openrust::database::DatabaseResult<Self> {
                let mut model = Self { #(#strict)* #(#empty,)* __eloquent_state: state };
                <Self as ::openrust::model::Model>::__sync_declared_relations(&mut model);
                Ok(model)
            }
            fn state(&self) -> &#framework::ModelState { &self.__eloquent_state }
            fn state_mut(&mut self) -> &mut #framework::ModelState { &mut self.__eloquent_state }
            fn named_relations() -> #framework::NamedRelations<Self> {
                #framework::NamedRelations::default() #(#registrations)*
            }
            fn __sync_declared_relations(&mut self) { #(#project)* }
            fn __validate_declared_relations(&self) -> ::openrust::database::DatabaseResult<()> { #(#validate)* Ok(()) }
            fn __refresh_declared_column(&mut self, name: &str) {
                match name { #(#refresh_match)* _ => {} }
            }
            fn __refresh_declared_columns(&mut self) { #(self.__refresh_declared_column(#refresh_all);)* }
            fn __declared_columns() -> &'static [&'static str] { &[#(#declared_columns),*] }
            fn __required_create_columns() -> &'static [&'static str] { Self::__REQUIRED_CREATE_COLUMNS }
            fn __key_generator() -> ::core::option::Option<#framework::UniqueId> {
                use #framework::__ResolveKeyGenerator as _;
                (&&#framework::__KeyType::<#key_ty>::VALUE).__resolve_key_generator()
            }
            fn __declared_column_changes(&self) -> ::openrust::database::DatabaseResult<#framework::Attributes> {
                let mut changes = #framework::Attributes::new();
                #(#changes)*
                Ok(changes)
            }
        }
    })
}

fn write_builders(
    name: &Ident,
    vis: &syn::Visibility,
    create: &Ident,
    update: &Ident,
    mass_update: &Ident,
    columns: &[Scalar],
    (relation_setters, morph_updates): (TokenStream, &[TokenStream]),
) -> TokenStream {
    let framework = quote!(::openrust::database::eloquent);
    let morph_enum = format_ident!("__{}MorphEnum", name.unraw());
    let setters = columns.iter().map(|Scalar { field, ty, .. }| {
        quote! {
            #vis fn #field(self, value: impl ::openrust::model::FillValue<#ty>) -> Self {
                Self(self.0.__set(#name::#field, value))
            }
        }
    });
    let update_setters = columns.iter().map(|Scalar { field, ty, .. }| {
        quote! {
            #vis fn #field(self, value: impl ::openrust::model::UpdateValue<#ty>) -> Self {
                Self(::openrust::model::UpdateValue::__update(value, #name::#field, self.0))
            }
        }
    });
    let mass_setters = update_setters.clone();
    quote! {
        #[must_use = "创建在等待构建器时执行"]
        #vis struct #create(#framework::CreateBuilder<#name>);

        #[allow(clippy::wrong_self_convention)]
        impl #create {
            #(#setters)*
            #relation_setters

            #vis fn fill(self, input: impl ::openrust::model::Fill<#name>) -> Self {
                Self(self.0.fill(input))
            }

            #vis fn quietly(self) -> Self {
                Self(self.0.quietly())
            }

            /// 将已有模型加入本次工厂创建共享的复用池。
            #[track_caller]
            #vis fn recycle<__N: ::openrust::model::Model>(self, models: impl ::openrust::model::IntoModels<__N>) -> Self {
                Self(self.0.recycle(models))
            }

            /// 通过指定关系创建子模型工厂的记录。
            #[track_caller]
            #vis fn has<__N: ::openrust::model::Model, __I, __K>(
                self,
                relation: impl #framework::factories::FactoryChildInput<#name, __N, __I, __K>,
                children: __I,
            ) -> Self {
                Self(self.0.has(relation, children))
            }
        }

        impl ::core::future::IntoFuture for #create {
            type Output = ::openrust::database::DatabaseResult<#name>;
            type IntoFuture = ::openrust::database::DatabaseFuture<'static, Self::Output>;

            fn into_future(self) -> Self::IntoFuture {
                ::core::future::IntoFuture::into_future(self.0)
            }
        }

        impl ::core::convert::From<#framework::CreateBuilder<#name>> for #create {
            fn from(builder: #framework::CreateBuilder<#name>) -> Self { Self(builder) }
        }

        impl ::core::convert::From<#create> for #framework::CreateBuilder<#name> {
            fn from(builder: #create) -> Self { builder.0 }
        }

        impl ::openrust::model::IntoCreate<#name> for #create {
            fn __into_create(self, _location: &'static ::core::panic::Location<'static>) -> #framework::CreateBuilder<#name> {
                self.0
            }
        }

        impl ::openrust::model::IntoParent<#name> for #create {
            fn __parent(self) -> #framework::ParentInput<#name> {
                #framework::ParentInput::Create(::std::boxed::Box::new(self.0))
            }
        }

        impl<#morph_enum, const OPTIONAL: bool> ::openrust::model::IntoMorphParent<#morph_enum, OPTIONAL> for #create
        where #morph_enum: ::openrust::model::Morph + #framework::Variant<#name> {
            fn __morph_parent(self) -> #framework::MorphParent<#morph_enum> {
                #framework::MorphParent::__create(self.0)
            }
        }

        #[must_use = "更新在等待构建器时执行"]
        #vis struct #update<'a>(#framework::UpdateBuilder<'a, #name>);

        #[allow(clippy::wrong_self_convention)]
        impl #update<'_> {
            #(#update_setters)*
            #(#morph_updates)*

            #vis fn fill(self, input: impl ::openrust::model::Fill<#name>) -> Self {
                Self(self.0.fill(input))
            }

            #vis fn increment<T>(self, column: ::openrust::model::Column<#name, T>, amount: T) -> Self
            where T: ::core::ops::Add<Output = T> + ::openrust::model::FillValue<T>
                + ::openrust::database::QueryDecode + ::core::clone::Clone + 'static {
                Self(self.0.increment(column, amount))
            }

            #vis fn decrement<T>(self, column: ::openrust::model::Column<#name, T>, amount: T) -> Self
            where T: ::core::ops::Sub<Output = T> + ::openrust::model::FillValue<T>
                + ::openrust::database::QueryDecode + ::core::clone::Clone + 'static {
                Self(self.0.decrement(column, amount))
            }

            #vis fn quietly(self) -> Self {
                Self(self.0.quietly())
            }
        }

        impl<'a> ::core::future::IntoFuture for #update<'a> {
            type Output = ::openrust::database::DatabaseResult<()>;
            type IntoFuture = ::openrust::database::DatabaseFuture<'a, Self::Output>;

            fn into_future(self) -> Self::IntoFuture {
                ::core::future::IntoFuture::into_future(self.0)
            }
        }

        #[must_use = "批量更新在等待构建器时执行"]
        #vis struct #mass_update(#framework::MassUpdateBuilder<#name>);

        #[allow(clippy::wrong_self_convention)]
        impl #mass_update {
            #(#mass_setters)*
            #(#morph_updates)*

            #vis fn fill(self, input: impl ::openrust::model::Fill<#name>) -> Self {
                Self(self.0.fill(input))
            }

            #vis fn increment<T>(self, column: ::openrust::model::Column<#name, T>, amount: T) -> Self
            where T: ::core::ops::Add<Output = T> + ::openrust::model::FillValue<T> {
                Self(self.0.increment(column, amount))
            }

            #vis fn decrement<T>(self, column: ::openrust::model::Column<#name, T>, amount: T) -> Self
            where T: ::core::ops::Sub<Output = T> + ::openrust::model::FillValue<T> {
                Self(self.0.decrement(column, amount))
            }
        }

        impl ::core::convert::From<#framework::MassUpdateBuilder<#name>> for #mass_update {
            fn from(builder: #framework::MassUpdateBuilder<#name>) -> Self {
                Self(builder)
            }
        }

        impl ::core::future::IntoFuture for #mass_update {
            type Output = ::openrust::database::DatabaseResult<u64>;
            type IntoFuture = ::openrust::database::DatabaseFuture<'static, Self::Output>;

            fn into_future(self) -> Self::IntoFuture {
                ::core::future::IntoFuture::into_future(self.0)
            }
        }

        impl #framework::MassUpdateModel for #name {
            type MassUpdate = #mass_update;
        }
    }
}
