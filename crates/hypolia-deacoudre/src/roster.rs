use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

use rspigot_plugin::Player;
use tokio::sync::Notify;
use uuid::Uuid;

#[derive(Debug, Default)]
struct Inner {
    players: HashMap<Uuid, Player>,
    names: HashMap<Uuid, String>,
}

#[derive(Debug, Default)]
pub struct Roster {
    inner: RwLock<Inner>,
    changed: Notify,
}

impl Roster {
    pub fn insert(&self, player: Player) {
        {
            let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
            inner.names.insert(player.uuid, player.name.clone());
            inner.players.insert(player.uuid, player);
        }
        self.changed.notify_one();
    }

    pub fn remember(&self, uuid: Uuid, name: &str) {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .names
            .insert(uuid, name.to_owned());
    }

    pub fn remove(&self, uuid: Uuid) {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .players
            .remove(&uuid);
        self.changed.notify_one();
    }

    pub fn get(&self, uuid: Uuid) -> Option<Player> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .players
            .get(&uuid)
            .cloned()
    }

    pub fn all(&self) -> Vec<Player> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .players
            .values()
            .cloned()
            .collect()
    }

    pub fn uuids(&self) -> Vec<Uuid> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .players
            .keys()
            .copied()
            .collect()
    }

    pub fn len(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .players
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn name_of(&self, uuid: Uuid) -> String {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .names
            .get(&uuid)
            .cloned()
            .unwrap_or_else(|| uuid.to_string())
    }

    pub async fn changed(&self) {
        self.changed.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remembered_name_survives_without_the_player() {
        let roster = Roster::default();
        let id = Uuid::from_u128(1);
        roster.remember(id, "Alex");
        assert_eq!(roster.name_of(id), "Alex");
        assert!(roster.get(id).is_none());
        assert!(roster.is_empty());
    }

    #[test]
    fn an_unknown_name_falls_back_to_the_uuid() {
        let roster = Roster::default();
        let id = Uuid::from_u128(7);
        assert_eq!(roster.name_of(id), id.to_string());
    }

    #[tokio::test]
    async fn a_removal_wakes_the_heartbeat() {
        let roster = Roster::default();
        roster.remove(Uuid::from_u128(1));
        tokio::time::timeout(std::time::Duration::from_millis(200), roster.changed())
            .await
            .expect("woken");
    }
}
