use std::{
    any::{Any, TypeId},
    collections::HashMap,
    hash::{BuildHasher, Hash, RandomState},
    panic::{AssertUnwindSafe, Location},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use futures_util::{
    FutureExt,
    future::{BoxFuture, Shared, WeakShared},
};

use crate::{errors::panic::message, support::facades::current_memos};

/// 在当前执行作用域中计算一次，后续调用共享结果，包括错误。
///
/// ```compile_fail
/// async fn find(id: u64) -> u64 {
///     openrust::once(move || async move { id }).await
/// }
/// #[tokio::main]
/// async fn main() { let _ = find(1).await; }
/// ```
#[track_caller]
pub fn once<F, Fut, T>(compute: F) -> impl Future<Output = T>
where
    F: FnOnce() -> Fut + 'static,
    Fut: Future<Output = T> + Send + 'static,
    T: Clone + Send + Sync + 'static,
{
    const { assert_captures_nothing::<F>() };
    let caller = Location::caller();
    async move {
        let memos = require_memos("once", caller);
        let key = (TypeId::of::<F>(), hash(&()));
        let lookup = memos.lookup(key, || erased(compute()));
        value(&memos.settled(key, lookup).await)
    }
}

/// 在当前执行作用域中按键计算一次，闭包的所有外部输入须通过键传入。
#[track_caller]
pub fn once_for<K, F, Fut, T>(key: K, compute: F) -> impl Future<Output = T>
where
    K: Hash,
    F: FnOnce(K) -> Fut + 'static,
    Fut: Future<Output = T> + Send + 'static,
    T: Clone + Send + Sync + 'static,
{
    const { assert_captures_nothing::<F>() };
    let caller = Location::caller();
    async move {
        let memos = require_memos("once_for", caller);
        let memo = (TypeId::of::<F>(), hash(&key));
        let lookup = memos.lookup(memo, || erased(compute(key)));
        value(&memos.settled(memo, lookup).await)
    }
}

const fn assert_captures_nothing<F>() {
    assert!(
        size_of::<F>() == 0,
        "once 或 once_for 的闭包不能捕获外部变量，请通过 once_for 的键传入"
    );
}

fn require_memos(operation: &str, caller: &Location<'_>) -> Arc<Memos> {
    current_memos()
        .unwrap_or_else(|| panic!("{operation}() 只能在应用上下文中调用（调用位置 {caller}）"))
}

type Value = Arc<dyn Any + Send + Sync>;
type MemoKey = (TypeId, u128);
type ComputationFuture = BoxFuture<'static, Result<Value, Arc<str>>>;
type Computation = Shared<ComputationFuture>;

fn erased<Fut>(future: Fut) -> BoxFuture<'static, Value>
where
    Fut: Future<Output: Send + Sync + 'static> + Send + 'static,
{
    future.map(|value| Arc::new(value) as Value).boxed()
}

fn value<T: Clone + 'static>(value: &Value) -> T {
    value
        .downcast_ref::<T>()
        .expect("同一闭包返回类型一致")
        .clone()
}

// 计算仅由实际等待者持有，最后一个等待者取消时释放计算。
enum Memo {
    Computing(WeakShared<ComputationFuture>),
    Done(Value),
}

enum Lookup {
    Computing(Computation),
    Done(Value),
}

#[derive(Default)]
pub(crate) struct Memos(Mutex<HashMap<MemoKey, Memo>>);

impl Memos {
    fn lock(&self) -> MutexGuard<'_, HashMap<MemoKey, Memo>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lookup(&self, key: MemoKey, compute: impl FnOnce() -> BoxFuture<'static, Value>) -> Lookup {
        if let Some(found) = self.lock().get(&key).and_then(current) {
            return found;
        }

        // 在锁之外调用应用闭包，允许其读取其他上下文数据。
        let started = AssertUnwindSafe(compute())
            .catch_unwind()
            .map(|computed| {
                computed.map_err(|panic| Arc::from(message(&*panic).unwrap_or("计算发生 panic")))
            })
            .boxed()
            .shared();
        let memo = Memo::Computing(started.downgrade().expect("计算尚未开始"));
        let (found, unused) = {
            let mut memos = self.lock();
            match memos.get(&key).and_then(current) {
                Some(found) => (found, Some(started)),
                None => {
                    memos.insert(key, memo);
                    (Lookup::Computing(started), None)
                }
            }
        };
        drop(unused);
        found
    }

    async fn settled(&self, key: MemoKey, lookup: Lookup) -> Value {
        let computation = match lookup {
            Lookup::Done(value) => return value,
            Lookup::Computing(computation) => computation,
        };
        let computed = computation.clone().await;
        self.settle(key, &computation, computed.as_ref().ok().cloned());
        computed.unwrap_or_else(|message| std::panic::resume_unwind(Box::new(message.to_string())))
    }

    fn settle(&self, key: MemoKey, computation: &Computation, mut value: Option<Value>) {
        let replaced = {
            let mut memos = self.lock();
            let is_current = matches!(memos.get(&key).and_then(current), Some(Lookup::Computing(found)) if found.ptr_eq(computation));
            match value.take() {
                Some(value) if is_current => memos.insert(key, Memo::Done(value)),
                None if is_current => memos.remove(&key),
                unused => {
                    value = unused;
                    None
                }
            }
        };
        // 值的析构可能执行应用代码，必须在锁外进行。
        drop((replaced, value));
    }
}

fn current(memo: &Memo) -> Option<Lookup> {
    match memo {
        Memo::Done(value) => Some(Lookup::Done(value.clone())),
        Memo::Computing(computation) => computation.upgrade().map(Lookup::Computing),
    }
}

fn hash(key: &impl Hash) -> u128 {
    static SEEDS: LazyLock<(RandomState, RandomState)> =
        LazyLock::new(|| (RandomState::new(), RandomState::new()));
    (u128::from(SEEDS.0.hash_one(key)) << 64) | u128::from(SEEDS.1.hash_one(key))
}
