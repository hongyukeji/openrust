use std::{
    any::{TypeId, type_name},
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::Broadcast;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Broadcasted {
    pub name: String,
    pub channels: Vec<String>,
    pub payload: serde_json::Value,
    pub socket: Option<String>,
    pub connection: String,
    pub queued: bool,
}

#[derive(Default)]
pub(crate) struct Fakes(Mutex<Vec<Arc<Recording>>>);

#[derive(Default)]
pub(crate) struct Recording(Mutex<Vec<(Option<TypeId>, Broadcasted)>>);

impl Fakes {
    pub(crate) fn active(&self) -> Option<Arc<Recording>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
    }
}

impl Recording {
    fn records(&self) -> MutexGuard<'_, Vec<(Option<TypeId>, Broadcasted)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn record(&self, event: Option<TypeId>, delivery: Broadcasted) {
        self.records().push((event, delivery));
    }
}

#[track_caller]
pub fn fake() -> BroadcastFake {
    let stack = crate::support::facades::Event::dispatcher()
        .expect("broadcast::fake 需要应用上下文")
        .broadcast_fakes
        .clone();
    let recording = Arc::new(Recording::default());
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    BroadcastFake { stack, recording }
}

#[must_use = "持有广播替身直到测试操作结束"]
pub struct BroadcastFake {
    stack: Arc<Fakes>,
    recording: Arc<Recording>,
}

impl Drop for BroadcastFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl BroadcastFake {
    pub fn broadcasted<E: Broadcast>(&self) -> Vec<Broadcasted> {
        self.recording
            .records()
            .iter()
            .filter(|(id, _)| *id == Some(TypeId::of::<E>()))
            .map(|(_, record)| record.clone())
            .collect()
    }

    pub fn broadcast_named(&self, name: &str) -> Vec<Broadcasted> {
        self.recording
            .records()
            .iter()
            .filter(|(_, record)| record.name == name)
            .map(|(_, record)| record.clone())
            .collect()
    }

    #[track_caller]
    pub fn assert_broadcasted<E: Broadcast>(&self) -> &Self {
        assert!(
            !self.broadcasted::<E>().is_empty(),
            "事件 {} 未广播，已记录：{:?}",
            type_name::<E>(),
            self.recorded()
        );
        self
    }

    #[track_caller]
    pub fn assert_broadcasted_where<E: Broadcast>(
        &self,
        predicate: impl Fn(&Broadcasted) -> bool,
    ) -> &Self {
        let broadcasts = self.broadcasted::<E>();
        assert!(
            broadcasts.iter().any(predicate),
            "事件 {} 未广播匹配载荷，已记录：{:?}",
            type_name::<E>(),
            broadcasts
        );
        self
    }

    #[track_caller]
    pub fn assert_broadcasted_times<E: Broadcast>(&self, expected: usize) -> &Self {
        assert_eq!(
            self.broadcasted::<E>().len(),
            expected,
            "事件 {} 广播次数不符，已记录：{:?}",
            type_name::<E>(),
            self.recorded()
        );
        self
    }

    #[track_caller]
    pub fn assert_not_broadcasted<E: Broadcast>(&self) -> &Self {
        self.assert_broadcasted_times::<E>(0)
    }

    #[track_caller]
    pub fn assert_nothing_broadcasted(&self) -> &Self {
        let recorded = self.recorded();
        assert!(recorded.is_empty(), "意外记录广播：{recorded:?}");
        self
    }

    fn recorded(&self) -> Vec<String> {
        self.recording
            .records()
            .iter()
            .map(|(_, record)| format!("{} @ {}", record.name, record.channels.join(", ")))
            .collect()
    }
}

impl fmt::Debug for BroadcastFake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BroadcastFake")
            .field("recorded_broadcasts", &self.recorded())
            .finish_non_exhaustive()
    }
}
