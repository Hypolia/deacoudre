use std::collections::BTreeSet;

use uuid::Uuid;

use crate::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Column {
    pub x: i32,
    pub z: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    columns: BTreeSet<Column>,
    y_water: i32,
}

impl Pool {
    pub fn new(
        columns: impl IntoIterator<Item = Column>,
        y_water: i32,
    ) -> Result<Self, DomainError> {
        todo!()
    }

    pub fn rectangle(min: Column, max: Column, y_water: i32) -> Result<Self, DomainError> {
        todo!()
    }

    pub fn contains(&self, column: Column) -> bool {
        todo!()
    }

    pub fn columns(&self) -> impl Iterator<Item = Column> + '_ {
        self.columns.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.columns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    pub const fn y_water(&self) -> i32 {
        self.y_water
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Water,
    Plugged(PlayerId),
}

/// Multiplicateur en centièmes : 150 = ×1,5. Jamais sous 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Multiplier(u16);

impl Multiplier {
    pub const ONE: Self = Self(100);

    pub fn from_hundredths(hundredths: u16) -> Result<Self, DomainError> {
        todo!()
    }

    pub const fn hundredths(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tier {
    /// Hauteur au-dessus de la surface de l'eau, en blocs.
    pub height: u32,
    pub multiplier: Multiplier,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tiers(Vec<Tier>);

impl Tiers {
    pub const MAX: usize = u8::MAX as usize;

    pub fn new(tiers: Vec<Tier>) -> Result<Self, DomainError> {
        todo!()
    }

    pub fn get(&self, index: TierIndex) -> Tier {
        self.0[usize::from(index.0)]
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn iter(&self) -> impl Iterator<Item = (TierIndex, Tier)> + '_ {
        todo!();
        #[allow(unreachable_code)]
        std::iter::empty()
    }
}

/// Index de palier, 0 = palier 1. Ne fait que monter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TierIndex(u8);

impl TierIndex {
    pub const FIRST: Self = Self(0);

    /// Palier suivant, ou `None` au dernier palier de `tiers`.
    pub fn next(self, tiers: &Tiers) -> Option<Self> {
        todo!()
    }

    /// Numéro affiché au joueur : 1 pour le premier palier.
    pub const fn number(self) -> u8 {
        self.0 + 1
    }
}

/// Couleurs de béton disponibles. Sans bleu, bleu clair ni cyan (confondus avec l'eau).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayerColor {
    White,
    Orange,
    Magenta,
    Yellow,
    Lime,
    Pink,
    Gray,
    LightGray,
    Purple,
    Brown,
    Green,
    Red,
    Black,
}

impl PlayerColor {
    pub const ALL: [Self; 13] = [
        Self::White,
        Self::Orange,
        Self::Magenta,
        Self::Yellow,
        Self::Lime,
        Self::Pink,
        Self::Gray,
        Self::LightGray,
        Self::Purple,
        Self::Brown,
        Self::Green,
        Self::Red,
        Self::Black,
    ];
}
