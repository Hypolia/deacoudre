use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use deacoudre_domain::{Column, Effect, MatchResult, PhaseKind, PlayerColor, PlayerId, TierIndex};
use futures_util::future::join_all;
use hypolia_protocol::{MatchReportAck, ServerPhase};
use rspigot_plugin::{
    BlockType, Click, GameMode, InventorySlot, ItemStack, Location, Material, Part, Particle,
    ParticleBurst, Player, Position, RichMessage, Rotation, SlotItem, Sound, SoundCue, Title,
    Vector,
};
use uuid::Uuid;

use crate::arena::{Arena, Layout};
use crate::color::concrete;
use crate::executor::Executor;
use crate::hud::{Audience, Cue, Notice, Sidebar, notices};
use crate::orchestrator::OrchestratorClient;
use crate::report::{
    DeliveryError, ReportTracker, build_report, deliver, not_counted_notice, retry_schedule,
    reward_display,
};
use crate::roster::Roster;

pub const OWNER_KEY: &str = "dac:owner";
pub const TIER_ITEMS: [(Material, u8, &str); 3] = [
    (Material::LimeDye, 1, "§a"),
    (Material::YellowDye, 2, "§e"),
    (Material::RedDye, 3, "§c"),
];
const LIFT_STEP: Duration = Duration::from_millis(50);

fn multiplier_label(hundredths: u16) -> String {
    let whole = hundredths / 100;
    match hundredths % 100 {
        0 => whole.to_string(),
        rest if rest % 10 == 0 => format!("{whole},{}", rest / 10),
        rest => format!("{whole},{rest:02}"),
    }
}

pub fn tier_of_item(material: Material) -> Option<u8> {
    TIER_ITEMS
        .iter()
        .find(|(item, _, _)| *item == material)
        .map(|(_, number, _)| *number)
}
pub const RETURN_REASON: &str = "fin de partie";
pub const REPORT_WAIT: Duration = Duration::from_secs(125);

pub const fn cue_sound(cue: Cue) -> (Sound, f32) {
    match cue {
        Cue::Success => (Sound::EntityPlayerLevelup, 1.0),
        Cue::Thimble => (Sound::UiToastChallengeComplete, 1.0),
        Cue::Miss => (Sound::EntityVillagerNo, 0.8),
        Cue::Refusal => (Sound::EntityVillagerNo, 1.2),
        Cue::Tick => (Sound::BlockNoteBlockPling, 1.0),
        Cue::LastTick => (Sound::BlockNoteBlockPling, 2.0),
        Cue::Start => (Sound::EntityPlayerLevelup, 1.0),
    }
}

pub fn bursts(
    layout: &Layout,
    column: Column,
    color: PlayerColor,
    thimble: bool,
) -> Vec<ParticleBurst> {
    let at = Position {
        x: f64::from(column.x) + 0.5,
        y: f64::from(layout.y_water()) + 1.2,
        z: f64::from(column.z) + 0.5,
    };
    let block = Particle::Block(concrete(color));
    if thimble {
        vec![
            ParticleBurst::new(block, at)
                .count(160)
                .spread(Vector {
                    x: 0.6,
                    y: 0.8,
                    z: 0.6,
                })
                .speed(0.15),
            ParticleBurst::new(Particle::Firework, at)
                .count(40)
                .spread(Vector {
                    x: 0.4,
                    y: 1.0,
                    z: 0.4,
                })
                .speed(0.1),
            ParticleBurst::new(Particle::TotemOfUndying, at)
                .count(60)
                .spread(Vector {
                    x: 0.5,
                    y: 1.0,
                    z: 0.5,
                })
                .speed(0.3),
        ]
    } else {
        vec![
            ParticleBurst::new(block, at)
                .count(24)
                .spread(Vector {
                    x: 0.3,
                    y: 0.3,
                    z: 0.3,
                })
                .speed(0.1),
        ]
    }
}

fn replay_prompt() -> RichMessage {
    RichMessage::new()
        .text("§7Encore une ? ")
        .part(
            Part::new("§a§l[Rejouer]")
                .hover("§eRejoindre la file pour une nouvelle partie de Dé à coudre")
                .click(Click::RunCommand(
                    hypolia_protocol::chat::REPLAY_COMMAND.to_owned(),
                )),
        )
        .text(" §8ou §d/dac hub")
}

pub fn announce_ack(roster: &Roster, ack: &MatchReportAck, offer_replay: bool) {
    if !ack.counted {
        for player in roster.all() {
            player.message.send(not_counted_notice());
        }
    }
    for reward in &ack.rewards {
        let Some(player) = roster.get(reward.uuid) else {
            continue;
        };
        let display = reward_display(reward);
        for line in &display.lines {
            player.message.send(line.as_str());
        }
        if let Some(title) = &display.title {
            player.title.send(Title::new(title.as_str()));
        }
    }
    if offer_replay {
        for player in roster.all() {
            player.message.send_rich(replay_prompt());
        }
    }
}

pub struct RspigotExecutor {
    arena: Arena,
    roster: Arc<Roster>,
    sidebar: Mutex<Sidebar>,
    orchestrator: Option<Arc<OrchestratorClient>>,
    server_id: String,
    reports: Arc<ReportTracker>,
    ephemeral: bool,
    started: AtomicBool,
    platform: Mutex<Option<(Uuid, i32)>>,
    lifting: Arc<AtomicBool>,
}

impl RspigotExecutor {
    pub fn new(
        arena: Arena,
        roster: Arc<Roster>,
        sidebar: Sidebar,
        orchestrator: Option<Arc<OrchestratorClient>>,
        server_id: String,
        reports: Arc<ReportTracker>,
        ephemeral: bool,
    ) -> Self {
        Self {
            arena,
            roster,
            sidebar: Mutex::new(sidebar),
            orchestrator,
            server_id,
            reports,
            ephemeral,
            started: AtomicBool::new(false),
            platform: Mutex::new(None),
            lifting: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn lifting(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.lifting)
    }

    fn set_platform(&self, y: i32, present: bool) {
        for block in self.arena.layout.platform_blocks(y) {
            let target = self.arena.world.block(block.pos);
            if !present {
                target.set(BlockType::Air);
            } else if block.properties.is_empty() {
                target.set(block.kind);
            } else {
                target.set_with(block.kind, &block.properties);
            }
        }
    }

    async fn place_on_tier(&self, player: &Player, tier: TierIndex) {
        let target = self.arena.layout.platform_y(tier);
        let (spot, rotation) = self.arena.layout.tier_spot(tier);
        let previous = self
            .platform
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace((player.uuid, target));
        match previous {
            Some((owner, from)) if owner == player.uuid => {
                self.lift(player, from, target, spot, rotation).await;
            }
            other => {
                if let Some((_, from)) = other.filter(|(_, from)| *from != target) {
                    self.set_platform(from, false);
                }
                self.set_platform(target, true);
                self.teleport(player, spot, rotation).await;
            }
        }
    }

    async fn lift(&self, player: &Player, from: i32, to: i32, spot: Position, rotation: Rotation) {
        self.lifting.store(true, Ordering::Relaxed);
        let started = std::time::Instant::now();
        let step = (to - from).signum();
        let mut y = from;
        while y != to {
            let next = y + step;
            self.set_platform(next, true);
            let position = Position {
                y: f64::from(next + 1),
                ..spot
            };
            self.teleport(player, position, rotation).await;
            self.set_platform(y, false);
            self.set_platform(next, true);
            y = next;
            tokio::time::sleep(LIFT_STEP).await;
        }
        self.teleport(player, spot, rotation).await;
        self.lifting.store(false, Ordering::Relaxed);
        tracing::info!(
            player = %player.name,
            from,
            to,
            elapsed_ms = started.elapsed().as_millis(),
            "plateforme déplacée"
        );
    }

    fn resting_spot(&self) -> (Position, Rotation) {
        if self.started.load(Ordering::Relaxed) {
            self.arena.layout.stands()
        } else {
            self.arena.layout.waiting_room()
        }
    }

    async fn send_everyone_to_the_stands(&self) {
        let (position, rotation) = self.arena.layout.stands();
        let players = self.roster.all();
        join_all(
            players
                .iter()
                .map(|player| self.teleport(player, position, rotation)),
        )
        .await;
    }

    fn location(&self, position: Position, rotation: Rotation) -> Location {
        Location {
            world: self.arena.world.id().to_owned(),
            position,
            rotation,
        }
    }

    async fn teleport(&self, player: &Player, position: Position, rotation: Rotation) {
        let location = self.location(position, rotation);
        if let Err(error) = player.location.teleport_to(&location).await {
            tracing::warn!(player = %player.name, "téléportation impossible : {error}");
        }
    }

    fn audience(&self, to: Audience) -> Vec<Player> {
        match to {
            Audience::Everyone => self.roster.all(),
            Audience::Player(id) => self.roster.get(id.0).into_iter().collect(),
        }
    }

    fn perform(&self, notice: Notice) {
        match notice {
            Notice::Chat { to, text } => {
                for player in self.audience(to) {
                    player.message.send(text.as_str());
                }
            }
            Notice::ActionBar { to, text } => {
                for player in self.audience(to) {
                    player.action_bar.send(text.as_str());
                }
            }
            Notice::Title {
                to,
                title,
                subtitle,
            } => {
                for player in self.audience(to) {
                    player.title.send(
                        Title::new(title.as_str())
                            .subtitle(subtitle.as_str())
                            .times(5, 40, 10),
                    );
                }
            }
            Notice::Sound { to, cue } => {
                let (sound, pitch) = cue_sound(cue);
                for player in self.audience(to) {
                    player.sound.play(SoundCue::new(sound).pitch(pitch));
                }
            }
            Notice::Burst {
                column,
                color,
                thimble,
            } => {
                for burst in bursts(&self.arena.layout, column, color, thimble) {
                    self.arena.world.particle.spawn(burst);
                }
            }
        }
    }

    fn give_jump_items(&self, player: &Player) {
        player.inventory.clear();
        let tiers = &self.arena.layout.settings().tiers;
        for (slot, (item, number, color)) in (3u8..).zip(TIER_ITEMS) {
            let Some(tier) = tiers.get(usize::from(number - 1)) else {
                continue;
            };
            let name = format!(
                "{color}Niveau {number} §7· {} blocs · ×{}",
                tier.height,
                multiplier_label(tier.multiplier)
            );
            player.inventory.set(SlotItem::new(
                InventorySlot::Hotbar(slot),
                Some(ItemStack::new(item, 1).name(&name)),
            ));
        }
    }

    fn submit_report(&self, result: &MatchResult) {
        let Some(orchestrator) = self.orchestrator.clone() else {
            return;
        };
        let report = build_report(Uuid::new_v4(), result, &self.server_id);
        let roster = Arc::clone(&self.roster);
        let reports = Arc::clone(&self.reports);
        reports.started();
        tokio::spawn(async move {
            let delivered = deliver(&retry_schedule(), || {
                orchestrator.post_match_report(&report)
            })
            .await;
            match &delivered {
                Ok(ack) => {
                    tracing::info!(
                        match_id = %report.match_id,
                        counted = ack.counted,
                        duplicate = ack.duplicate,
                        "rapport de partie accepté"
                    );
                    announce_ack(&roster, ack, true);
                }
                Err(DeliveryError::Rejected(error)) => tracing::warn!(
                    match_id = %report.match_id,
                    "rapport de partie refusé définitivement : {error}"
                ),
                Err(DeliveryError::Exhausted(error)) => tracing::error!(
                    match_id = %report.match_id,
                    "rapport de partie non envoyé, budget de renvoi épuisé : {error}"
                ),
            }
            reports.settled();
        });
    }

    async fn return_everyone(&self) {
        if !self.reports.wait_idle(REPORT_WAIT).await {
            tracing::warn!("rapport de partie encore en cours, retour au Hub quand même");
        }
        let players = self.roster.all();
        for player in &players {
            player
                .message
                .send("§eFin de partie — retour au Hub Hypolia...");
        }
        let Some(orchestrator) = &self.orchestrator else {
            return;
        };
        let sends = players.iter().map(|player| {
            orchestrator.send_player_to_lobby(player.uuid, Some(RETURN_REASON.to_owned()))
        });
        for result in join_all(sends).await {
            if let Err(error) = result {
                tracing::warn!("retour au Hub refusé : {error}");
            }
        }
        if self.ephemeral
            && let Err(error) = orchestrator
                .update_phase(&self.server_id, ServerPhase::Ending)
                .await
        {
            tracing::warn!(server_id = %self.server_id, "passage en phase ending refusé : {error}");
        }
    }
}

impl Executor for RspigotExecutor {
    async fn apply(&self, effect: Effect) {
        match effect {
            Effect::PhaseChanged(phase) => {
                let started = matches!(phase, PhaseKind::Playing | PhaseKind::Ended);
                let was_started = self.started.swap(started, Ordering::Relaxed);
                if started && !was_started {
                    self.send_everyone_to_the_stands().await;
                }
            }
            Effect::SendToWaitingArea(PlayerId(uuid)) => {
                if let Some(player) = self.roster.get(uuid) {
                    player.game_mode.set(GameMode::Adventure);
                    player.health.set(20.0);
                    player.food.set_level(20);
                    let (position, rotation) = self.resting_spot();
                    self.teleport(&player, position, rotation).await;
                }
            }
            Effect::PlaceOnTier { player, tier } => {
                if let Some(player) = self.roster.get(player.0) {
                    self.place_on_tier(&player, tier).await;
                }
            }
            Effect::GiveJumpItems(PlayerId(uuid)) => {
                if let Some(player) = self.roster.get(uuid) {
                    self.give_jump_items(&player);
                }
            }
            Effect::ClearItems(PlayerId(uuid)) => {
                if let Some(player) = self.roster.get(uuid) {
                    player.inventory.clear();
                }
            }
            Effect::PlugCell {
                column,
                owner,
                color,
            } => {
                let block = self
                    .arena
                    .world
                    .block(self.arena.layout.surface_block(column.x, column.z));
                block.set(concrete(color));
                block.meta.set(OWNER_KEY, owner.0.to_string());
            }
            Effect::ResetPool => {
                for (x, z) in self.arena.layout.pool_columns() {
                    let block = self
                        .arena
                        .world
                        .block(self.arena.layout.surface_block(x, z));
                    block.set(rspigot_plugin::BlockType::Water);
                    block.meta.remove(OWNER_KEY);
                }
            }
            Effect::Announce(announcement) => {
                for notice in notices(&announcement, |id| self.roster.name_of(id.0)) {
                    self.perform(notice);
                }
            }
            Effect::Scoreboard(view) => {
                self.sidebar
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .render(&view, &self.roster.all());
            }
            Effect::MatchFinished(result) => self.submit_report(&result),
            Effect::ReturnAllToLobby => self.return_everyone().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::new(crate::arena::ArenaSettings::default())
    }

    #[test]
    fn the_thimble_has_its_own_sound() {
        assert_ne!(cue_sound(Cue::Thimble).0, cue_sound(Cue::Success).0);
        assert_ne!(cue_sound(Cue::Miss).0, cue_sound(Cue::Success).0);
        assert_ne!(cue_sound(Cue::Tick).0, cue_sound(Cue::Miss).0);
    }

    #[test]
    fn a_success_bursts_the_block_particle_of_the_players_color() {
        let bursts = bursts(&layout(), Column { x: 2, z: -3 }, PlayerColor::Lime, false);
        assert_eq!(bursts.len(), 1);
        assert_eq!(
            bursts[0].particle,
            Particle::Block(concrete(PlayerColor::Lime))
        );
        assert_eq!(
            (
                bursts[0].position.x,
                bursts[0].position.y,
                bursts[0].position.z
            ),
            (2.5, 65.2, -2.5)
        );
    }

    #[test]
    fn a_thimble_bursts_bigger() {
        let layout = layout();
        let column = Column { x: 0, z: 0 };
        let plain: i32 = bursts(&layout, column, PlayerColor::Red, false)
            .iter()
            .map(|b| b.count)
            .sum();
        let thimble: i32 = bursts(&layout, column, PlayerColor::Red, true)
            .iter()
            .map(|b| b.count)
            .sum();
        assert!(thimble > plain * 4);
    }
}
