use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{contracts::container::Container as _, support::facades::current_container};

/// 从指定数量的机会中抽取一次结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lottery {
    pub wins: u32,
    pub out_of: u32,
}

impl Lottery {
    #[must_use]
    pub const fn odds(wins: u32, out_of: u32) -> Self {
        Self { wins, out_of }
    }

    #[must_use]
    pub fn draw(self) -> bool {
        decided().unwrap_or_else(|| self.out_of != 0 && fastrand::u32(0..self.out_of) < self.wins)
    }

    pub fn always_win() {
        Self::set(Results::Always(true));
    }

    pub fn always_lose() {
        Self::set(Results::Always(false));
    }

    pub fn fix(results: impl IntoIterator<Item = bool>) {
        Self::set(Results::Fixed(results.into_iter().collect()));
    }

    pub fn determine_results_normally() {
        Self::set(Results::Random);
    }

    fn set(results: Results) {
        let draws = draws().expect("Lottery 测试控制需要应用作用域");
        *draws.0.lock().unwrap_or_else(PoisonError::into_inner) = results;
    }
}

#[derive(Default)]
pub(crate) struct Draws(Mutex<Results>);

#[derive(Default)]
enum Results {
    #[default]
    Random,
    Always(bool),
    Fixed(VecDeque<bool>),
}

fn draws() -> Option<Arc<Draws>> {
    current_container().and_then(|container| container.make::<Draws>().ok())
}

pub(crate) fn decided() -> Option<bool> {
    let draws = draws()?;
    match &mut *draws.0.lock().unwrap_or_else(PoisonError::into_inner) {
        Results::Random => None,
        Results::Always(wins) => Some(*wins),
        Results::Fixed(results) => results.pop_front(),
    }
}
