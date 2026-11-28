use deacoudre_domain::{PhaseKind, PlayerId, TierIndex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSnapshot {
    pub phase: PhaseKind,
    pub jumper: Option<(PlayerId, TierIndex)>,
    pub ending: bool,
}

impl Default for GameSnapshot {
    fn default() -> Self {
        Self {
            phase: PhaseKind::Waiting,
            jumper: None,
            ending: false,
        }
    }
}
