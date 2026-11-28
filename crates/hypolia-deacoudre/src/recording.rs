use std::sync::{Mutex, PoisonError};

use deacoudre_domain::Effect;

use crate::executor::Executor;

#[derive(Debug, Default)]
pub struct RecordingExecutor {
    effects: Mutex<Vec<Effect>>,
}

impl RecordingExecutor {
    pub fn effects(&self) -> Vec<Effect> {
        self.effects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn take(&self) -> Vec<Effect> {
        std::mem::take(&mut *self.effects.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Executor for RecordingExecutor {
    async fn apply(&self, effect: Effect) {
        self.effects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(effect);
    }
}
