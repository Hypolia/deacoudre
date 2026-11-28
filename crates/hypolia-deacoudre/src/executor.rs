use std::future::Future;

use deacoudre_domain::Effect;

/// Seul port du plugin : applique un effet du domaine sur le serveur.
pub trait Executor: Send + Sync {
    fn apply(&self, effect: Effect) -> impl Future<Output = ()> + Send;
}
