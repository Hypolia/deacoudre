/// Générateur déterministe (xorshift64*). Même graine, même suite.
#[derive(Debug, Clone)]
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        todo!()
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        todo!()
    }

    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        todo!()
    }
}
