use std::time::Duration;

use deacoudre_domain::{Effect, Event, Game, PhaseKind, PlayerId, TierIndex};
use tokio::sync::{mpsc, watch};
use tokio::time::MissedTickBehavior;

use crate::executor::Executor;
use crate::snapshot::GameSnapshot;

pub const TICK: Duration = Duration::from_millis(50);

pub trait Engine: Send {
    fn handle(&mut self, event: Event) -> Vec<Effect>;
    fn phase(&self) -> PhaseKind;
    fn jumper(&self) -> Option<(PlayerId, TierIndex)>;
}

impl Engine for Game {
    fn handle(&mut self, event: Event) -> Vec<Effect> {
        Game::handle(self, event)
    }

    fn phase(&self) -> PhaseKind {
        Game::phase(self)
    }

    fn jumper(&self) -> Option<(PlayerId, TierIndex)> {
        Game::jumper(self)
    }
}

#[derive(Debug, Clone)]
pub struct GameHandle {
    events: mpsc::UnboundedSender<Event>,
    snapshot: watch::Receiver<GameSnapshot>,
}

impl GameHandle {
    pub fn send(&self, event: Event) {
        if self.events.send(event).is_err() {
            tracing::warn!("la tâche de jeu est arrêtée, événement perdu");
        }
    }

    pub fn snapshot(&self) -> GameSnapshot {
        *self.snapshot.borrow()
    }

    pub fn subscribe(&self) -> watch::Receiver<GameSnapshot> {
        self.snapshot.clone()
    }
}

pub struct GameTask<G, F, E> {
    game: G,
    rebuild: F,
    executor: E,
    events: mpsc::UnboundedReceiver<Event>,
    snapshot: watch::Sender<GameSnapshot>,
    ephemeral: bool,
    tick: Duration,
}

impl<G, F, E> GameTask<G, F, E>
where
    G: Engine,
    F: FnMut() -> G + Send,
    E: Executor,
{
    pub fn new(game: G, rebuild: F, executor: E, ephemeral: bool) -> (Self, GameHandle) {
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let initial = GameSnapshot {
            phase: game.phase(),
            jumper: game.jumper(),
            ending: false,
        };
        let (snapshot_tx, snapshot_rx) = watch::channel(initial);
        let task = Self {
            game,
            rebuild,
            executor,
            events: events_rx,
            snapshot: snapshot_tx,
            ephemeral,
            tick: TICK,
        };
        let handle = GameHandle {
            events: events_tx,
            snapshot: snapshot_rx,
        };
        (task, handle)
    }

    #[must_use]
    pub const fn with_tick(mut self, tick: Duration) -> Self {
        self.tick = tick;
        self
    }

    pub async fn run(mut self) {
        let mut interval = tokio::time::interval(self.tick);
        interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = interval.tick() => self.step(Event::Tick).await,
                received = self.events.recv() => match received {
                    Some(event) => self.step(event).await,
                    None => break,
                },
            }
        }
    }

    async fn step(&mut self, event: Event) {
        let before = self.game.phase();
        let effects = self.game.handle(event);
        let mut ending = self.snapshot.borrow().ending;
        for effect in effects {
            if let Effect::PhaseChanged(phase) = &effect {
                tracing::info!(phase = ?phase, previous = ?before, "changement de phase");
            }
            let returns = matches!(effect, Effect::ReturnAllToLobby);
            self.executor.apply(effect).await;
            if returns {
                if self.ephemeral {
                    ending = true;
                } else {
                    self.game = (self.rebuild)();
                    self.executor.apply(Effect::ResetPool).await;
                    ending = false;
                }
            }
        }
        self.publish(ending);
    }

    fn publish(&self, ending: bool) {
        let next = GameSnapshot {
            phase: self.game.phase(),
            jumper: self.game.jumper(),
            ending,
        };
        self.snapshot.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use deacoudre_domain::{Announcement, PlayerColor};
    use uuid::Uuid;

    use super::*;
    use crate::recording::RecordingExecutor;

    type Reply = (Vec<Effect>, PhaseKind, Option<(PlayerId, TierIndex)>);

    struct Scripted {
        phase: PhaseKind,
        jumper: Option<(PlayerId, TierIndex)>,
        replies: VecDeque<Reply>,
        seen: Arc<std::sync::Mutex<Vec<Event>>>,
    }

    impl Scripted {
        fn new(replies: Vec<Reply>, seen: Arc<std::sync::Mutex<Vec<Event>>>) -> Self {
            Self {
                phase: PhaseKind::Waiting,
                jumper: None,
                replies: replies.into(),
                seen,
            }
        }
    }

    impl Engine for Scripted {
        fn handle(&mut self, event: Event) -> Vec<Effect> {
            self.seen.lock().unwrap().push(event);
            match self.replies.pop_front() {
                Some((effects, phase, jumper)) => {
                    self.phase = phase;
                    self.jumper = jumper;
                    effects
                }
                None => Vec::new(),
            }
        }

        fn phase(&self) -> PhaseKind {
            self.phase
        }

        fn jumper(&self) -> Option<(PlayerId, TierIndex)> {
            self.jumper
        }
    }

    fn id(n: u128) -> PlayerId {
        PlayerId(Uuid::from_u128(n))
    }

    fn no_events() -> Arc<std::sync::Mutex<Vec<Event>>> {
        Arc::default()
    }

    struct Shared(Arc<RecordingExecutor>);

    impl Executor for Shared {
        async fn apply(&self, effect: Effect) {
            self.0.apply(effect).await;
        }
    }

    async fn settle() {
        tokio::time::sleep(Duration::from_millis(60)).await;
    }

    #[tokio::test]
    async fn every_returned_effect_is_applied_in_order() {
        let recorder = Arc::new(RecordingExecutor::default());
        let effects = vec![
            Effect::PhaseChanged(PhaseKind::Countdown),
            Effect::SendToWaitingArea(id(1)),
            Effect::Announce(Announcement::CountdownCancelled),
        ];
        let seen = no_events();
        let game = Scripted::new(vec![(effects.clone(), PhaseKind::Countdown, None)], seen);
        let (task, handle) =
            GameTask::new(game, || unreachable!(), Shared(Arc::clone(&recorder)), true);
        let task = task.with_tick(Duration::from_secs(3600));
        let join = tokio::spawn(task.run());
        handle.send(Event::ForceStart);
        settle().await;
        assert_eq!(recorder.effects(), effects);
        join.abort();
    }

    #[tokio::test]
    async fn events_reach_the_game_in_order_and_ticks_are_added() {
        let seen = no_events();
        let game = Scripted::new(Vec::new(), Arc::clone(&seen));
        let (task, handle) = GameTask::new(
            game,
            || unreachable!(),
            Shared(Arc::new(RecordingExecutor::default())),
            true,
        );
        let join = tokio::spawn(task.with_tick(Duration::from_millis(10)).run());
        handle.send(Event::Join {
            player: id(1),
            name: "Alex".to_owned(),
        });
        handle.send(Event::Leave(id(1)));
        tokio::time::sleep(Duration::from_millis(80)).await;
        let events = seen.lock().unwrap().clone();
        let non_tick: Vec<&Event> = events.iter().filter(|e| **e != Event::Tick).collect();
        assert_eq!(
            non_tick,
            vec![
                &Event::Join {
                    player: id(1),
                    name: "Alex".to_owned()
                },
                &Event::Leave(id(1))
            ]
        );
        assert!(events.iter().filter(|e| **e == Event::Tick).count() >= 3);
        join.abort();
    }

    #[tokio::test]
    async fn the_snapshot_follows_the_game_after_the_effects_are_applied() {
        let tier = TierIndex::FIRST;
        let seen = no_events();
        let game = Scripted::new(
            vec![(
                vec![Effect::PlaceOnTier {
                    player: id(1),
                    tier,
                }],
                PhaseKind::Playing,
                Some((id(1), tier)),
            )],
            seen,
        );
        let (task, handle) = GameTask::new(
            game,
            || unreachable!(),
            Shared(Arc::new(RecordingExecutor::default())),
            true,
        );
        assert_eq!(handle.snapshot().phase, PhaseKind::Waiting);
        let join = tokio::spawn(task.with_tick(Duration::from_secs(3600)).run());
        handle.send(Event::ForceStart);
        settle().await;
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.phase, PhaseKind::Playing);
        assert_eq!(snapshot.jumper, Some((id(1), tier)));
        assert!(!snapshot.ending);
        join.abort();
    }

    #[tokio::test]
    async fn an_ephemeral_pod_is_ending_once_everyone_is_sent_back() {
        let seen = no_events();
        let game = Scripted::new(
            vec![(vec![Effect::ReturnAllToLobby], PhaseKind::Ended, None)],
            seen,
        );
        let (task, handle) = GameTask::new(
            game,
            || unreachable!(),
            Shared(Arc::new(RecordingExecutor::default())),
            true,
        );
        let join = tokio::spawn(task.with_tick(Duration::from_secs(3600)).run());
        handle.send(Event::Stop);
        settle().await;
        assert!(handle.snapshot().ending);
        join.abort();
    }

    #[tokio::test]
    async fn a_reusable_pod_rebuilds_the_game_and_refills_the_pool() {
        let rebuilt = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&rebuilt);
        let recorder = Arc::new(RecordingExecutor::default());
        let seen = no_events();
        let game = Scripted::new(
            vec![(vec![Effect::ReturnAllToLobby], PhaseKind::Ended, None)],
            Arc::clone(&seen),
        );
        let rebuild = move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Scripted::new(Vec::new(), Arc::clone(&seen))
        };
        let (task, handle) = GameTask::new(game, rebuild, Shared(Arc::clone(&recorder)), false);
        let join = tokio::spawn(task.with_tick(Duration::from_secs(3600)).run());
        handle.send(Event::Stop);
        settle().await;
        assert_eq!(rebuilt.load(Ordering::SeqCst), 1);
        assert_eq!(
            recorder.effects(),
            vec![Effect::ReturnAllToLobby, Effect::ResetPool]
        );
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.phase, PhaseKind::Waiting);
        assert!(!snapshot.ending);
        join.abort();
    }

    #[tokio::test]
    async fn the_task_stops_when_every_handle_is_dropped() {
        let seen = no_events();
        let game = Scripted::new(Vec::new(), seen);
        let (task, handle) = GameTask::new(
            game,
            || unreachable!(),
            Shared(Arc::new(RecordingExecutor::default())),
            true,
        );
        let join = tokio::spawn(task.with_tick(Duration::from_secs(3600)).run());
        drop(handle);
        tokio::time::timeout(Duration::from_millis(500), join)
            .await
            .expect("stopped")
            .expect("no panic");
    }

    #[test]
    fn the_recorder_keeps_effects_until_they_are_taken() {
        let effect = Effect::PlugCell {
            column: deacoudre_domain::Column { x: 1, z: 2 },
            owner: id(1),
            color: PlayerColor::Red,
        };
        let recorder = RecordingExecutor::default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(recorder.apply(effect.clone()));
        assert_eq!(recorder.take(), vec![effect]);
        assert!(recorder.effects().is_empty());
    }
}
