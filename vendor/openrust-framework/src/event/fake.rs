use std::{
    any::{Any, TypeId, type_name},
    collections::HashSet,
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::Event;

#[derive(Default)]
pub(crate) struct Fakes(Mutex<Vec<Arc<Recording>>>);

#[derive(Default)]
pub(super) struct Recording(Mutex<State>);

#[derive(Default)]
struct State {
    only: Option<HashSet<TypeId>>,
    except: HashSet<TypeId>,
    events: Vec<(&'static str, Arc<dyn Any + Send + Sync>)>,
}

impl Recording {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn record<E: Send + Sync + 'static>(&self, event: Arc<E>) {
        self.state().events.push((type_name::<E>(), event));
    }
}

impl Fakes {
    pub(super) fn matching<E: Send + Sync + 'static>(&self) -> Option<Arc<Recording>> {
        let recording = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()?;
        let id = TypeId::of::<E>();
        let matches = {
            let state = recording.state();
            !state.except.contains(&id)
                && state.only.as_ref().is_none_or(|types| types.contains(&id))
        };
        matches.then_some(recording)
    }
}

#[track_caller]
pub fn fake() -> EventFake {
    let stack = crate::support::facades::Event::dispatcher()
        .expect("event::fake 需要应用上下文")
        .typed_fakes
        .clone();
    let recording = Arc::new(Recording::default());
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    EventFake { stack, recording }
}

#[must_use = "持有事件替身直到测试操作结束"]
pub struct EventFake {
    stack: Arc<Fakes>,
    recording: Arc<Recording>,
}

impl Drop for EventFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl EventFake {
    pub fn only<E: Send + Sync + 'static>(self) -> Self {
        self.recording
            .state()
            .only
            .get_or_insert_with(HashSet::new)
            .insert(TypeId::of::<E>());
        self
    }

    pub fn except<E: Send + Sync + 'static>(self) -> Self {
        self.recording.state().except.insert(TypeId::of::<E>());
        self
    }

    pub fn dispatched<E: Send + Sync + 'static>(&self) -> Vec<Event<E>> {
        self.recording
            .state()
            .events
            .iter()
            .filter_map(|(_, event)| event.clone().downcast::<E>().ok())
            .map(Event::__new)
            .collect()
    }

    #[track_caller]
    pub fn assert_dispatched<E: Send + Sync + 'static>(&self) -> &Self {
        assert!(
            !self.dispatched::<E>().is_empty(),
            "事件 {} 未派发，已记录事件：{:?}",
            type_name::<E>(),
            self.recorded_names()
        );
        self
    }

    #[track_caller]
    pub fn assert_dispatched_where<E: Send + Sync + 'static>(
        &self,
        predicate: impl Fn(&E) -> bool,
    ) -> &Self {
        let events = self.dispatched::<E>();
        assert!(
            events.iter().any(|event| predicate(event)),
            "事件 {} 未派发匹配载荷，已记录同类型事件 {} 次",
            type_name::<E>(),
            events.len()
        );
        self
    }

    #[track_caller]
    pub fn assert_dispatched_times<E: Send + Sync + 'static>(&self, expected: usize) -> &Self {
        assert_eq!(
            self.dispatched::<E>().len(),
            expected,
            "事件 {} 派发次数不符",
            type_name::<E>()
        );
        self
    }

    #[track_caller]
    pub fn assert_not_dispatched<E: Send + Sync + 'static>(&self) -> &Self {
        self.assert_dispatched_times::<E>(0)
    }

    #[track_caller]
    pub fn assert_not_dispatched_where<E: Send + Sync + 'static>(
        &self,
        predicate: impl Fn(&E) -> bool,
    ) -> &Self {
        let events = self.dispatched::<E>();
        let matching = events.iter().filter(|event| predicate(event)).count();
        assert_eq!(
            matching,
            0,
            "事件 {} 意外派发匹配载荷，已记录同类型事件 {} 次",
            type_name::<E>(),
            events.len()
        );
        self
    }

    #[track_caller]
    pub fn assert_nothing_dispatched(&self) -> &Self {
        let names = self.recorded_names();
        assert!(names.is_empty(), "意外派发事件：{names:?}");
        self
    }

    fn recorded_names(&self) -> Vec<&'static str> {
        self.recording
            .state()
            .events
            .iter()
            .map(|(name, _)| *name)
            .collect()
    }
}

impl fmt::Debug for EventFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EventFake")
            .field("recorded_events", &self.recorded_names())
            .finish_non_exhaustive()
    }
}
