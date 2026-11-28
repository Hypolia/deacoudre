#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DomainError {
    #[error("le bassin ne contient aucune case")]
    EmptyPool,
    #[error("il faut au moins un palier")]
    NoTier,
    #[error("les hauteurs des paliers doivent être strictement croissantes")]
    TiersNotIncreasing,
    #[error("le multiplicateur {0} est sous 1,00 (100 centièmes)")]
    MultiplierBelowOne(u16),
    #[error("au plus {max} paliers, {got} reçus")]
    TooManyTiers { max: usize, got: usize },
}
