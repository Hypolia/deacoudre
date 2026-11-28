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
        let columns: BTreeSet<Column> = columns.into_iter().collect();
        if columns.is_empty() {
            return Err(DomainError::EmptyPool);
        }
        Ok(Self { columns, y_water })
    }

    pub fn rectangle(min: Column, max: Column, y_water: i32) -> Result<Self, DomainError> {
        let (x0, x1) = (min.x.min(max.x), min.x.max(max.x));
        let (z0, z1) = (min.z.min(max.z), min.z.max(max.z));
        Self::new(
            (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| Column { x, z })),
            y_water,
        )
    }

    pub fn contains(&self, column: Column) -> bool {
        self.columns.contains(&column)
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
        if hundredths < 100 {
            return Err(DomainError::MultiplierBelowOne(hundredths));
        }
        Ok(Self(hundredths))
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
        if tiers.is_empty() {
            return Err(DomainError::NoTier);
        }
        if tiers.len() > Self::MAX {
            return Err(DomainError::TooManyTiers {
                max: Self::MAX,
                got: tiers.len(),
            });
        }
        if tiers
            .windows(2)
            .any(|pair| pair[0].height >= pair[1].height)
        {
            return Err(DomainError::TiersNotIncreasing);
        }
        Ok(Self(tiers))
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
        self.0
            .iter()
            .enumerate()
            .map(|(i, tier)| (TierIndex(u8::try_from(i).unwrap_or(u8::MAX)), *tier))
    }
}

/// Index de palier, 0 = palier 1. Ne fait que monter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TierIndex(u8);

impl TierIndex {
    pub const FIRST: Self = Self(0);

    /// Palier suivant, ou `None` au dernier palier de `tiers`.
    pub fn next(self, tiers: &Tiers) -> Option<Self> {
        let next = self.0.checked_add(1)?;
        (usize::from(next) < tiers.len()).then_some(Self(next))
    }

    /// Palier de numéro `number` (1 pour le premier), s'il existe dans `tiers`.
    pub fn from_number(number: u8, tiers: &Tiers) -> Option<Self> {
        let index = number.checked_sub(1)?;
        (usize::from(index) < tiers.len()).then_some(Self(index))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(height: u32, hundredths: u16) -> Tier {
        Tier {
            height,
            multiplier: Multiplier::from_hundredths(hundredths).unwrap(),
        }
    }

    #[test]
    fn pool_rejects_empty() {
        assert_eq!(Pool::new([], 60), Err(DomainError::EmptyPool));
    }

    #[test]
    fn pool_rectangle_is_inclusive_and_normalized() {
        let pool = Pool::rectangle(Column { x: 2, z: 1 }, Column { x: 0, z: 0 }, 60).unwrap();
        assert_eq!(pool.len(), 6);
        assert!(pool.contains(Column { x: 2, z: 1 }));
        assert!(pool.contains(Column { x: 0, z: 0 }));
        assert!(!pool.contains(Column { x: 3, z: 0 }));
    }

    #[test]
    fn multiplier_rejects_below_one() {
        assert_eq!(
            Multiplier::from_hundredths(99),
            Err(DomainError::MultiplierBelowOne(99))
        );
        assert_eq!(Multiplier::from_hundredths(100), Ok(Multiplier::ONE));
    }

    #[test]
    fn tiers_validation() {
        assert_eq!(Tiers::new(vec![]), Err(DomainError::NoTier));
        assert_eq!(
            Tiers::new(vec![tier(5, 100), tier(5, 150)]),
            Err(DomainError::TiersNotIncreasing)
        );
        let many = (0..=Tiers::MAX as u32).map(|h| tier(h, 100)).collect();
        assert!(matches!(
            Tiers::new(many),
            Err(DomainError::TooManyTiers { .. })
        ));
        let full = (0..Tiers::MAX as u32).map(|h| tier(h, 100)).collect();
        assert!(Tiers::new(full).is_ok());
    }

    #[test]
    fn tier_index_only_climbs_and_iter_lists_all() {
        let tiers = Tiers::new(vec![tier(5, 100), tier(10, 150)]).unwrap();
        let second = TierIndex::FIRST.next(&tiers).unwrap();
        assert_eq!(second.number(), 2);
        assert_eq!(second.next(&tiers), None);
        let listed: Vec<_> = tiers.iter().map(|(i, t)| (i.number(), t.height)).collect();
        assert_eq!(listed, vec![(1, 5), (2, 10)]);
    }
}
