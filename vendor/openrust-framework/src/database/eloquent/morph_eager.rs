use std::{
    any::{Any, TypeId},
    marker::PhantomData,
    sync::Arc,
};

use indexmap::IndexMap;

use crate::database::{DatabaseError, DatabaseFuture, DatabaseResult, Transaction};

use super::{
    Builder, EagerLoads, IntoEager, Model, NamedRelations,
    concerns::has_relationships::{
        EagerLoad, load_missing_eager, load_with_transaction, match_eager,
    },
    eager::relation_from,
    morph_field::{AcceptsMorphTarget, RegisteredMorphTargets},
    named_relations::{Descriptor, load_missing_models_using},
    relations::{MorphTarget, MorphTo},
};

/// 按目标模型类型配置已注册的反向多态关系。
/// 声明式关系的每个链式调用只接受所属枚举中的模型。
///
/// ```compile_fail,E0277
/// use openrust::model::{MorphRelation as _, MorphTo, MorphType, model, morph};
///
/// # #[model]
/// # pub struct Article { pub id: i64 }
/// # #[model]
/// # pub struct Video { pub id: i64 }
/// # #[morph]
/// # pub enum Subject { Article(Article) }
/// # #[model]
/// # pub struct Activity {
/// #     pub id: i64,
/// #     pub subject_type: MorphType<Subject>,
/// #     pub subject_id: i64,
/// #     #[morph_to]
/// #     pub subject: MorphTo<Subject>,
/// # }
/// let _ = Activity::subject
///     .query::<Article>(|articles| articles)
///     .query::<Video>(|videos| videos);
/// ```
#[must_use]
pub struct MorphEager<M: Model, Targets = RegisteredMorphTargets> {
    name: &'static str,
    descriptor: Arc<Descriptor>,
    targets: IndexMap<TypeId, Arc<dyn TargetLoad<M>>>,
    declared_targets: PhantomData<fn() -> Targets>,
}

impl<M: Model, Targets> MorphEager<M, Targets> {
    pub(super) fn for_method<F: 'static>() -> Self {
        let (name, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        Self {
            name,
            descriptor,
            targets: IndexMap::new(),
            declared_targets: PhantomData,
        }
    }

    /// 追加目标模型的子关系。
    pub fn morph_with<N: Model>(mut self, relations: impl IntoEager<N>) -> Self
    where
        Targets: AcceptsMorphTarget<N>,
    {
        self.add(
            TypeId::of::<N>(),
            Arc::new(TargetQuery {
                query: None,
                nested: relations.__with(EagerLoads::default()),
            }),
        );
        self
    }

    /// 为目标模型设置查询约束，并合并回调内声明的子关系。
    pub fn query<N: Model>(
        mut self,
        clauses: impl FnOnce(Builder<'static, N>) -> Builder<'static, N>,
    ) -> Self
    where
        Targets: AcceptsMorphTarget<N>,
    {
        let mut query = clauses(Builder::eager_template());
        let nested = query.take_eager_load();
        self.add(
            TypeId::of::<N>(),
            Arc::new(TargetQuery {
                query: Some(Arc::new(query)),
                nested,
            }),
        );
        self
    }

    fn add(&mut self, model: TypeId, later: Arc<dyn TargetLoad<M>>) {
        let target = self
            .targets
            .get(&model)
            .map_or_else(|| later.clone(), |previous| previous.merge(later.as_ref()));
        self.targets.insert(model, target);
    }

    async fn load_missing(
        &self,
        name: &str,
        models: &mut [M],
        relation: &MorphTo<M>,
        transaction: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        let mut outputs = models
            .iter()
            .map(
                |model| match model.get_relation::<Option<MorphTarget>>(name) {
                    Some(target) => Ok((target.clone(), false)),
                    None if !model.relation_loaded(name) => Ok((None, false)),
                    None => Err(DatabaseError::InvalidQuery("relationship output type")),
                },
            )
            .collect::<DatabaseResult<Vec<_>>>()?;
        for (index, value) in match_eager(models, name, relation, true, transaction).await? {
            outputs[index] = (value, true);
        }
        for target in self.targets.values() {
            target.load_missing(&mut outputs).await?;
        }
        // 所有子关系补载成功后再替换缓存，未变化的结果继续共享原实例。
        for (model, (target, changed)) in models.iter_mut().zip(outputs) {
            if changed {
                model
                    .state_mut()
                    .relations
                    .insert_relation::<MorphTo<M>>(name.to_owned(), target);
            }
        }
        Ok(())
    }
}

impl<M: Model, Targets: 'static> IntoEager<M> for MorphEager<M, Targets> {
    fn __with(self, loads: EagerLoads<M>) -> EagerLoads<M> {
        loads.with_loader(self.name, Arc::new(self))
    }
}

impl<M: Model, Targets: 'static> EagerLoad<M> for MorphEager<M, Targets> {
    fn load<'a>(
        &'a self,
        name: &'a str,
        models: &'a mut [M],
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut relation = relation_from::<MorphTo<M>>(self.descriptor.as_ref());
            for target in self.targets.values() {
                target.configure(&mut relation, only_missing)?;
            }
            if only_missing && !self.targets.is_empty() {
                self.load_missing(name, models, &relation, transaction)
                    .await
            } else {
                load_with_transaction(models, name, &relation, only_missing, transaction).await
            }
        })
    }

    fn merge(&self, later: &dyn EagerLoad<M>) -> Option<Arc<dyn EagerLoad<M>>> {
        let later = (later as &dyn Any).downcast_ref::<Self>()?;
        let mut merged = Self {
            name: self.name,
            descriptor: self.descriptor.clone(),
            targets: self.targets.clone(),
            declared_targets: PhantomData,
        };
        for (model, target) in &later.targets {
            merged.add(*model, target.clone());
        }
        Some(Arc::new(merged))
    }
}

type LoadedTargets = [(Option<MorphTarget>, bool)];

trait TargetLoad<M: Model>: Any + Send + Sync {
    fn configure(&self, morph: &mut MorphTo<M>, only_missing: bool) -> DatabaseResult<()>;
    fn load_missing<'a>(
        &'a self,
        targets: &'a mut LoadedTargets,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>;
    fn merge(&self, later: &dyn TargetLoad<M>) -> Arc<dyn TargetLoad<M>>;
}

struct TargetQuery<N: Model> {
    query: Option<Arc<Builder<'static, N>>>,
    nested: EagerLoads<N>,
}

impl<M: Model, N: Model> TargetLoad<M> for TargetQuery<N> {
    fn configure(&self, morph: &mut MorphTo<M>, only_missing: bool) -> DatabaseResult<()> {
        let nested = (!only_missing && self.nested.has_loads()).then_some(&self.nested);
        morph.configure_eager_target(self.query.as_ref(), nested)
    }

    fn load_missing<'a>(
        &'a self,
        targets: &'a mut LoadedTargets,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if !self.nested.has_loads() {
                return Ok(());
            }
            let models = targets
                .iter()
                .filter_map(|(target, _)| target.as_ref()?.downcast_ref::<N>());
            let replacements = load_missing_models_using(models, &self.nested, |models, nested| {
                Box::pin(load_missing_eager(nested.clone(), models))
            })
            .await?;
            for (target, changed) in targets {
                if let Some(target) = target
                    && let Some(model) = target.downcast_ref::<N>()
                    && let Some(replacement) = replacements.get(&std::ptr::from_ref(model).addr())
                {
                    target.replace_model(replacement.clone());
                    *changed = true;
                }
            }
            Ok(())
        })
    }

    fn merge(&self, later: &dyn TargetLoad<M>) -> Arc<dyn TargetLoad<M>> {
        let later = (later as &dyn Any)
            .downcast_ref::<Self>()
            .expect("预加载声明的类型应与目标模型相同");
        let mut nested = self.nested.clone();
        nested.extend(later.nested.clone());
        Arc::new(Self {
            query: later.query.clone().or_else(|| self.query.clone()),
            nested,
        })
    }
}
