use std::{
    future::Future,
    ops::{Deref, DerefMut},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use tokio::{
    sync::{Mutex, OwnedMutexGuard, watch},
    task::{Id, try_id},
};

use super::{
    Connection, DatabaseError, DatabaseResult, DatabaseTransactionsManager, QueryPhysical,
    cursor::CursorId,
};
use crate::database::connection::TransactionCommand;

pub(super) struct Level {
    pub(super) observers: super::observer::Observers,
    open: AtomicBool,
    scopes: AtomicUsize,
    child: std::sync::Mutex<Option<Weak<Level>>>,
}

impl Level {
    pub(super) fn close(&self) {
        self.open.store(false, Ordering::Release);
    }

    pub(super) fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    fn inline_child(&self) -> Option<Arc<Self>> {
        self.child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(Weak::upgrade)
            .filter(|child| child.is_open() && child.scopes.load(Ordering::Acquire) == 0)
    }
}

struct Entered(Arc<Level>);

impl Entered {
    fn new(level: Arc<Level>) -> Self {
        level.scopes.fetch_add(1, Ordering::AcqRel);
        Self(level)
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        self.0.scopes.fetch_sub(1, Ordering::AcqRel);
    }
}

struct State {
    physical: Option<QueryPhysical>,
    levels: Vec<Arc<Level>>,
    depth: usize,
}

pub(super) struct Session {
    state: Arc<Mutex<State>>,
    interrupted: AtomicBool,
    cursor_active: watch::Sender<bool>,
    abandoned_cursors: std::sync::Mutex<Vec<CursorId>>,
    pub(super) callbacks: DatabaseTransactionsManager,
    pub(super) migration_schema: bool,
}

impl Session {
    pub(super) fn new(physical: Option<QueryPhysical>, migration_schema: bool) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(Mutex::new(State {
                physical,
                levels: Vec::new(),
                depth: 0,
            })),
            interrupted: AtomicBool::new(false),
            cursor_active: watch::Sender::new(false),
            abandoned_cursors: std::sync::Mutex::default(),
            callbacks: DatabaseTransactionsManager::default(),
            migration_schema,
        })
    }

    pub(super) async fn lock(self: &Arc<Self>, levels: &[Arc<Level>]) -> DatabaseResult<Lease> {
        let state = self.acquire().await?;
        if state.levels.len() != levels.len()
            || state
                .levels
                .last()
                .zip(levels.last())
                .is_some_and(|(active, requested)| !Arc::ptr_eq(active, requested))
        {
            return Err(DatabaseError::TransactionSavepointConflict);
        }
        Ok(Lease {
            state,
            holder: None,
        })
    }

    pub(super) async fn lock_cursor(
        self: &Arc<Self>,
        level: &Arc<Level>,
        depth: usize,
    ) -> DatabaseResult<Lease> {
        if !level.is_open() {
            return Err(DatabaseError::TransactionCursorClosed);
        }
        let state = self.acquire().await?;
        if !state
            .levels
            .get(depth - 1)
            .is_some_and(|current| Arc::ptr_eq(current, level))
        {
            return Err(DatabaseError::TransactionCursorClosed);
        }
        Ok(Lease {
            state,
            holder: None,
        })
    }

    async fn acquire(&self) -> DatabaseResult<OwnedMutexGuard<State>> {
        let mut waiting = self.cursor_active.subscribe();
        let lock = self.state.clone().lock_owned();
        tokio::pin!(lock);
        let mut state = loop {
            if *waiting.borrow() {
                return Err(DatabaseError::TransactionCursorActive);
            }
            tokio::select! {
                biased;
                _ = waiting.changed() => {}
                state = &mut lock => break state,
            }
        };
        if self.interrupted.load(Ordering::Acquire)
            || state
                .physical
                .as_ref()
                .is_some_and(|lease| lease.interrupted())
        {
            self.interrupted.store(true, Ordering::Release);
            state.physical.take();
            return Err(DatabaseError::TransactionInterrupted);
        }
        if state.physical.is_none() {
            return Err(DatabaseError::TransactionClosed);
        }
        // 已丢弃的保存点在下一次取用连接时回滚，当前分支才能继续执行。
        while state.depth > state.levels.len() {
            let result = state
                .physical
                .as_mut()
                .expect("已确认当前连接")
                .control("roll back dropped savepoint", TransactionCommand::RollBack)
                .await;
            if let Err(error) = result {
                state.physical.take();
                self.interrupted.store(true, Ordering::Release);
                return Err(error);
            }
            state.depth -= 1;
        }
        Ok(state)
    }

    pub(super) fn abandon_cursor(&self, cursor: CursorId) {
        self.abandoned_cursors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(cursor);
    }

    pub(super) fn take_abandoned_cursors(&self) -> Vec<CursorId> {
        std::mem::take(
            &mut *self
                .abandoned_cursors
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    pub(super) fn abandon(&self, floor: usize) {
        if let Ok(mut state) = self.state.try_lock() {
            state.levels.truncate(floor);
            if floor == 0 {
                state.physical.take();
            }
        } else {
            self.interrupted.store(true, Ordering::Release);
        }
        self.callbacks.discard_after(floor as u32);
    }

    pub(super) fn interrupt(&self) {
        self.interrupted.store(true, Ordering::Release);
        if let Ok(mut state) = self.state.try_lock() {
            state.physical.take();
        }
    }

    pub(super) fn interrupted(&self) -> bool {
        if self.interrupted.load(Ordering::Acquire) {
            return true;
        }
        self.state.try_lock().is_ok_and(|state| {
            state
                .physical
                .as_ref()
                .is_some_and(|lease| lease.interrupted())
        })
    }
}

pub(in crate::database) struct Lease {
    state: OwnedMutexGuard<State>,
    holder: Option<Arc<Session>>,
}

impl Lease {
    pub(super) fn hold_cursor(&mut self, session: &Arc<Session>) {
        session.cursor_active.send_replace(true);
        self.holder = Some(session.clone());
    }

    pub(super) fn push(&mut self, inline: bool) -> Arc<Level> {
        let level = Arc::new(Level {
            observers: Default::default(),
            open: AtomicBool::new(true),
            scopes: AtomicUsize::new(0),
            child: std::sync::Mutex::new(None),
        });
        if inline && let Some(parent) = self.state.levels.last() {
            *parent
                .child
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::downgrade(&level));
        }
        self.state.levels.push(level.clone());
        self.state.depth += 1;
        level
    }

    pub(super) fn pop(&mut self) {
        if let Some(level) = self.state.levels.pop() {
            level.close();
            self.state.depth -= 1;
        }
    }

    pub(super) fn take(&mut self) -> QueryPhysical {
        self.state.physical.take().expect("已确认当前连接")
    }
}

impl Deref for Lease {
    type Target = QueryPhysical;

    fn deref(&self) -> &Self::Target {
        self.state.physical.as_ref().expect("已确认当前连接")
    }
}

impl DerefMut for Lease {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.state.physical.as_mut().expect("已确认当前连接")
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(session) = &self.holder {
            session.cursor_active.send_replace(false);
        }
    }
}

#[derive(Clone)]
pub(crate) struct Scope {
    connection: Connection,
    application: Option<Weak<crate::container::Container>>,
    session: Weak<Session>,
    levels: Vec<Arc<Level>>,
    task: Option<Id>,
}

impl Scope {
    fn active_levels(&self) -> Vec<Arc<Level>> {
        let count = self
            .levels
            .iter()
            .take_while(|level| level.is_open())
            .count();
        let mut levels = self.levels[..count].to_vec();
        while let Some(child) = levels.last().and_then(|level| level.inline_child()) {
            levels.push(child);
        }
        levels
    }
}

tokio::task_local! {
    static SCOPES: Vec<Scope>;
}

pub(crate) fn capture() -> Vec<Scope> {
    SCOPES
        .try_with(|scopes| {
            scopes
                .iter()
                .map(|scope| Scope {
                    levels: scope.active_levels(),
                    ..scope.clone()
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn restore<T>(scopes: &[Scope], callback: impl FnOnce() -> T) -> T {
    SCOPES.sync_scope(scopes.to_vec(), callback)
}

pub(super) async fn enter<F: Future>(
    connection: Connection,
    session: &Arc<Session>,
    levels: Vec<Arc<Level>>,
    future: F,
) -> F::Output {
    let _entered = levels.last().map(|level| Entered::new(level.clone()));
    let mut scopes = SCOPES.try_with(Clone::clone).unwrap_or_default();
    scopes.push(Scope {
        connection,
        application: crate::support::facades::current_container()
            .as_ref()
            .map(Arc::downgrade),
        session: Arc::downgrade(session),
        levels,
        task: try_id(),
    });
    SCOPES.scope(scopes, future).await
}

pub(super) struct Joined {
    pub(super) session: Arc<Session>,
    pub(super) levels: Vec<Arc<Level>>,
    pub(super) connection: Connection,
}

pub(super) fn observe() -> Option<super::TransactionObserver> {
    let application = crate::support::facades::current_container();
    SCOPES
        .try_with(|scopes| {
            scopes
                .iter()
                .rev()
                .filter(|scope| {
                    scope.application.as_ref().map(Weak::as_ptr)
                        == application.as_ref().map(Arc::as_ptr)
                })
                .find_map(|scope| {
                    scope
                        .active_levels()
                        .last()
                        .map(|level| level.observers.observe())
                })
        })
        .ok()
        .flatten()
}

pub(super) fn joined(connection: Option<&Connection>) -> DatabaseResult<Option<Joined>> {
    let application = crate::support::facades::current_container();
    SCOPES
        .try_with(|scopes| {
            for scope in scopes.iter().rev() {
                let belongs = match connection {
                    Some(connection) => Arc::ptr_eq(
                        &scope.connection.transaction_identity,
                        &connection.transaction_identity,
                    ),
                    None => {
                        scope.application.as_ref().map(Weak::as_ptr)
                            == application.as_ref().map(Arc::as_ptr)
                    }
                };
                if !belongs {
                    continue;
                }
                let levels = scope.active_levels();
                if levels.is_empty() {
                    continue;
                }
                if let Some(session) = scope.session.upgrade() {
                    if scope.task != try_id() {
                        return Err(DatabaseError::TransactionOtherTask);
                    }
                    return Ok(Some(Joined {
                        session,
                        levels,
                        connection: scope.connection.clone(),
                    }));
                }
            }
            Ok(None)
        })
        .unwrap_or(Ok(None))
}
