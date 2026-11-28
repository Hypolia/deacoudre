# Dé à coudre

Statut : accepté
Date : 2026-11-28
Id : `dac`

## Goal

Ajouter au réseau Hypolia un mini-jeu « Dé à coudre » : les joueurs sautent à tour de rôle d'une tour dans un bassin, chaque réussite bouche une case avec la couleur du joueur, le meilleur score gagne.

## Context

- Même modèle que SheepWars et TowerWars : **une partie par serveur**, pod éphémère lancé par l'orchestrateur, joueurs amenés par la file d'attente du lobby, heartbeat `ServerPhase`, rapport de match `POST /api/v1/matches`, retour au hub par `send-lobby`. Contrat : `sheepwars/docs/PLUGIN_CONTRACT.md`.
- Le cahier des charges d'origine (multi-arènes, `/dac join <arène>`, stats locales, éditeur en jeu) ne connaissait pas ce modèle. Ce qui en change est listé dans « Écarts au cahier des charges ».
- Récompenses : `sdk/crates/hypolia-progression/src/reward.rs`, indépendantes du jeu (Win 150 XP / 30 pièces, Draw 75 / 15, Loss 50 / 10).
- SDK rspigot : tous les événements utilisés sont déclenchés (`EVENTS.md`). Le SDK a un `Scheduler::ticker`, mais SheepWars cadence son jeu avec `tokio::time::interval(50 ms)` : on fait pareil.

## Glossary

| Terme | Définition | Synonyme rejeté |
|---|---|---|
| bassin | `Pool` : ensemble de colonnes `(x, z)` d'eau source à `y_water`. | piscine |
| case | `Column` du bassin, état `Cell::Water` ou `Cell::Plugged(PlayerId)`. | bloc |
| bord | Toute colonne voisine du bassin et hors du bassin. Toujours solide. | mur |
| palier | `Tier` : hauteur de départ et multiplicateur. Palier 1 = le plus bas. | niveau, étage |
| tour | `Round` : chaque joueur encore en jeu saute une fois. | manche |
| saut | `Jump` : de la téléportation au palier 1 jusqu'à la résolution. | essai |
| dé à coudre | Réussite dont les 4 voisines (N, S, E, O) sont solides. | dac, perfect |
| refus | Fin du délai de préparation sans avoir quitté la plateforme. | timeout |

## Écarts au cahier des charges

| Cahier des charges | Ici | Pourquoi |
|---|---|---|
| Plusieurs arènes, `/dac join <arène>` | Une arène par serveur, arrivée par la file du lobby | Modèle réseau |
| Arène créée en jeu (`create`, `setpool`, `addlevel`…) | Arène **générée** par le plugin dans un monde vide, réglée par `arena.json` | Pas de map à construire, pod éphémère |
| `/dac stats` et stats locales | Stats réseau (victoires, parties) via la progression. Détail du match dans le récap de fin | Une seule source de stats |
| 12 joueurs, 5 tours, 15 s de préparation | 8 joueurs, 4 tours, 10 s | Partie d'environ 11 min, décision du 2026-11-28 |
| Moins de 1 joueur → annulée | 1 seul joueur restant → fin avec résultats | Décision du 2026-11-28 |
| Déconnexion pendant son saut → annulé | Raté au palier choisi | Décision du 2026-11-28, sinon on fuit un raté |
| `tokio` pour les timers | Boucle `tokio` 50 ms comme SheepWars, temps du domaine en ticks | Cohérence |
| `GUIDE.md` | N'existe pas : `rspigot-plugin/README.md` + `EVENTS.md` | Constat |

## Invariants

1. Le domaine ne dépend ni de rspigot, ni de tokio, ni de l'orchestrateur. [type : crate `deacoudre-domain` sans ces dépendances]
2. Une case `Plugged` ne redevient jamais `Water` pendant une partie. Seul `reset` remet le bassin en eau. [test proptest]
3. Nombre de cases `Plugged` = nombre de réussites de la partie. [test proptest]
4. Un seul sauteur à la fois. [type : `Phase::Playing` porte un seul `Jump`]
5. Un saut est résolu une seule fois. Les événements qui suivent la résolution sont ignorés. [type : `Jump` consommé à la résolution]
6. Un palier ne redescend jamais pendant un saut. [type : `TierIndex` ne fait que `next()`]
7. Personne ne meurt et personne ne prend de dégâts de chute dans le jeu. [test adaptateur : `EntityDamage` annulé]
8. Le score ne descend jamais sous `score_floor` quand il est défini. [test]
9. Le bassin n'est modifié que par le plugin : pose, casse, seaux et écoulement annulés dans l'arène. [test adaptateur]
10. Multiplicateur et points en entiers (centièmes). Aucun flottant dans le barème. [type : `Multiplier(u16)`]
11. Un tirage (ordre de passage, couleurs) ne dépend que de la graine passée au domaine. [type : fonction pure]

## Out of scope

- Éditeur d'arène en jeu, plusieurs arènes par serveur, map construite à la main.
- Classement dédié (le tableau des meilleurs joueurs du lobby est une autre tâche).
- Cosmétiques propres au jeu.
- Équilibrage final des valeurs : réglé en jeu après intégration.

## Design

### Domaine (`crates/deacoudre-domain`)

- `arena.rs` : `Column`, `Pool`, `Cell`, `Tier`, `Tiers`, `TierIndex`, `Multiplier`.
- `scoring.rs` : `Scoring`, `neighbours(pool, cells, column) -> u8`, `success_points`, `miss_points`, `Standing`, `rank(&[Standing])`.
- `game.rs` : `Game::handle(Event) -> Vec<Effect>`, phases, ordre de passage, rotation, fin de partie.
- `effects.rs` : `Effect`, `Announcement`, `MatchResult`.
- `rng.rs` : mélange déterministe (xorshift) à partir d'une graine `u64`.

Barème (inchangé) :

```
réussite = round_half_up((base + per_neighbour × voisins + thimble_bonus si voisins == 4) × mult)
raté     = −round_half_up(miss_base × mult)
refus    = −round_half_up(miss_base × 1.00)
```

| Situation | Palier | Points |
|---|---|---|
| Aucun voisin | 1 (×1) | +10 |
| 1 voisin | 2 (×1,5) | +23 |
| 2 voisins | 3 (×2) | +40 |
| 3 voisins | 1 | +25 |
| Dé à coudre | 3 | +100 |
| Raté | 1 | −15 |
| Raté | 3 | −30 |
| Refus | — | −15 |

`round_half_up` s'applique à la valeur absolue : 22,5 → 23, −22,5 → −23. Avec `Multiplier` en centièmes : `(raw × m + 50) / 100`.

Cycle :

```
Waiting ─(min atteint)→ Countdown ─(0)→ Playing ─(fin)→ Ended ─(délai)→ fin du pod
   ↑                       │(sous le min)
   └───────────────────────┘

Playing { round, jump } :
  Announce ─→ Prepare ─(quitte la plateforme)→ Falling ─(impact)→ résolution
                 │(délai) → refus                 │(délai, chute, déconnexion) → raté
```

Fin de partie : tous les tours joués, ou plus aucune case d'eau, ou 1 seul joueur restant, ou `/dac stop`.

Classement : score décroissant, puis dés à coudre, puis réussites, puis moins de ratés, sinon ex æquo.

Résultat réseau (`MatchOutcome`) : un seul premier → `Win`, les autres → `Loss`. Plusieurs ex æquo à la première place → `Draw` pour eux, `Loss` pour les autres. Abandon → `completed = false`.

### Application et adaptateurs (`crates/hypolia-deacoudre`)

- **Une tâche tokio possède `Game`.** Elle reçoit `Event` sur un `mpsc` et un tick toutes les 50 ms, puis exécute les `Effect` renvoyés. Les handlers rspigot traduisent l'événement et l'envoient, sans `Mutex` sur l'état du jeu.
- Un seul port : `trait Executor { fn apply(&self, effect: Effect) -> impl Future<Output = ()> + Send; }`, en générique statique, avec deux implémentations : rspigot (prod) et enregistreur (tests). Pas de `dyn`, pas de `async-trait`.
- `arena/` : `arena.json` (taille du bassin, `y_water`, paliers, position de la tour), génération du monde vide `deacoudre`, construction du bassin, du bord étanche, de la barrière de 2 blocs entre la zone d'attente et le bassin, et des plateformes de palier.
- `listeners` : `PlayerMove` (impact et sortie de plateforme, sauteur seulement), `EntityDamage` (annule toute chute, signale une chute du sauteur), `BlockPlace`, `BlockBreak`, `PlayerBucketEmpty`, `PlayerBucketFill`, `BlockFromTo`, `PlayerDropItem`, `FoodLevelChange` (annulés), `PlayerInteract` (item « monter de palier »), `PlayerJoin` (admission, item, permissions), `PlayerLeave`.
- Détection : sortie de plateforme = `y < tier.y − 1,5` ou distance horizontale > `platform_radius` (défaut 3). Impact = première position où les pieds sont sous `y_water + 1` : réussite si `(floor x, floor z)` est une case `Water`, raté sinon.
- `orchestrator.rs` : heartbeat, `send-lobby`, rapport de match avec reprise (même schéma que `sheepwars/src/game/report.rs`).
- `hud/` : sidebar (tour x/N, sauteur, cases restantes, classement), action bar (compte à rebours, « Palier 2 — ×1,5 »), titres, sons, particules, chat (une ligne par saut, podium).
- Commandes : `/dac leave|hub|up|version`, admin `/dac forcestart|stop` (permission `deacoudre.admin`), `/rejouer`.

### Réseau

- `sdk` : `GameKind::DeACoudre` et `ServerKind::DeACoudre`, slug `deacoudre`.
- `platform` : `GameSpec` `DEACOUDRE` (préfixe d'env `DEACOUDRE_`, image `ghcr.io/hypolia/deacoudre`, max 8), un bras dans chaque `match` exhaustif, migration qui élargit le `CHECK` de `0003_queue_game.sql`, template Helm, CRD, bloc `values.yaml`.
- `lobby` : piédestal, entrée de menu, compteurs de file, couleur dans `leaderboard.rs`.
- `infra` : bloc `values.yaml` désactivé par défaut et tags d'image.

### Erreurs

- Domaine : `DomainError` (`thiserror`) pour les constructeurs (`Pool` vide, paliers non croissants, `Multiplier < 100`).
- Adaptateur : un échec rspigot (`Timeout`, `Disconnected`, refus) est journalisé (`tracing::warn!`) et ne fait jamais paniquer la tâche du jeu.

## Acceptance

Chaque ligne devient un test, dans le module indiqué.

- `@spec-dac-1` Les 8 cas du tableau du barème donnent +10, +23, +40, +25, +100, −15, −30, −15. `scoring`
- `@spec-dac-2` Avec `score_floor = 0`, un joueur à 10 qui rate au palier 3 finit à 0. Sans plancher, il finit à −20. `scoring`
- `@spec-dac-3` Voisins : centre 0, contre le bord 1, coin 2, entourée 4, mélange bord et blocs, diagonales ignorées, bassin en L (masque). `scoring`
- `@spec-dac-4` Partie à 3 joueurs et 2 tours : 6 sauts dans l'ordre tiré, rotation d'un cran au tour 2, puis `MatchFinished`. `game`
- `@spec-dac-5` Refus : sans sortie de plateforme pendant la préparation, −15 et passage au suivant. `game`
- `@spec-dac-6` Chute sans impact pendant `fall_max` → raté au palier choisi. `game`
- `@spec-dac-7` Déconnexion pendant son saut → raté au palier choisi, puis joueur retiré de l'ordre. `game`
- `@spec-dac-8` Déconnexion d'un joueur qui attend : retiré de l'ordre, score gardé, marqué abandon. `game`
- `@spec-dac-9` Dernière case bouchée → fin immédiate de la partie. `game`
- `@spec-dac-10` Un seul joueur restant pendant la partie → fin avec résultats. `game`
- `@spec-dac-11` Passage sous `min_players` pendant le compte à rebours → retour en attente. `game`
- `@spec-dac-12` `TierUp` monte d'un palier pendant la préparation, refusé au dernier palier, ignoré hors préparation et pour un autre joueur. `game`
- `@spec-dac-13` Départage : chaque critère seul, puis ex æquo complet. `scoring`
- `@spec-dac-14` `MatchOutcome` : un premier → Win ; deux premiers ex æquo → Draw, Draw, Loss. `game`
- `@spec-dac-15` Proptest : pour toute suite d'événements, nombre de `Plugged` = nombre de réussites, et le nombre de cases `Water` ne remonte jamais. `game`
- `@spec-dac-16` Même graine → même ordre et mêmes couleurs ; 12 joueurs → 12 couleurs distinctes, sans bleu, bleu clair ni cyan. `game`
- `@spec-dac-17` Un `EntityDamage` de chute sur un joueur de l'arène est annulé. Pose, casse, seau et écoulement dans l'arène sont annulés. `hypolia-deacoudre` (test d'intégration avec un serveur rspigot de test, comme `sheepwars/tests`)
- `@spec-dac-18` Une position de pieds sous `y_water + 1` dans une case d'eau produit `Event::Impact` réussite ; sur le bord, un raté. `hypolia-deacoudre::listeners`
- `@spec-dac-19` Fin de partie → un `MatchReport` avec `game = deacoudre` est envoyé, `send-lobby` pour chaque joueur, phase `ending`. `hypolia-deacoudre` (orchestrateur simulé avec `axum`, comme SheepWars)
- `@spec-dac-20` L'orchestrateur sait lancer un pod `deacoudre` et le lobby affiche son piédestal. `platform` et `lobby`, tests existants étendus

## Simulation

Pas de simulation déterministe dédiée. Le domaine est synchrone et piloté par `Tick` : le proptest `@spec-dac-15` couvre les entrelacements d'événements.

## Workstreams

| Id | Mission | Dépend de | Fichiers possédés | Modèle |
|---|---|---|---|---|
| A | `GameKind::DeACoudre` dans le sdk | — | `sdk/crates/hypolia-protocol/src/lib.rs` | orchestrateur |
| B0 | Squelette du domaine (types et signatures ci-dessous, corps `todo!()`) | — | `deacoudre/crates/deacoudre-domain/src/*` (squelette) | orchestrateur |
| B | Domaine : règles, barème, cycle, tests `@spec-dac-1` à `16` | B0 | `deacoudre/crates/deacoudre-domain/**` | sonnet |
| C | Plugin : tâche de jeu, arène générée, listeners, HUD, orchestrateur, tests `17` à `19` | B0, A | `deacoudre/crates/hypolia-deacoudre/**` | sonnet |
| D | Emballage : `Dockerfile`, `docker-bake.hcl`, CI, `server/`, `README.md`, `docs/PLUGIN_CONTRACT.md` | — | ces fichiers | haiku |
| E | Orchestrateur, migration, Helm | A | `platform/**` | sonnet |
| F | Lobby : piédestal, menu, file | A | `lobby/**` | sonnet |
| G | Infra : values et images | images publiées | `infra/apps/hypolia/**` | orchestrateur, PR seulement |

Ordre : A et B0 d'abord (moi). Ensuite B, C, D, E et F en parallèle. G en dernier, après publication des images.

Points de convergence (moi seul) : `deacoudre/Cargo.toml` (workspace), `Cargo.lock` (régénéré par `cargo generate-lockfile`), `sdk.ref` de chaque dépôt, `rspigot.ref`.

Builds parallèles : `CARGO_TARGET_DIR=/tmp/hypolia-target-<id>` par workstream.

Branches : `feat/deacoudre` dans sdk, platform, lobby et infra. `main` pour le nouveau dépôt `deacoudre`.

## Frozen contracts

```rust
// deacoudre-domain
pub struct PlayerId(pub Uuid);
pub struct Column { pub x: i32, pub z: i32 }
pub struct Pool { /* colonnes non vides */ }
impl Pool {
    pub fn new(columns: impl IntoIterator<Item = Column>, y_water: i32) -> Result<Self, DomainError>;
    pub fn rectangle(min: Column, max: Column, y_water: i32) -> Result<Self, DomainError>;
    pub fn contains(&self, column: Column) -> bool;
    pub fn columns(&self) -> impl Iterator<Item = Column> + '_;
    pub fn y_water(&self) -> i32;
}
pub enum Cell { Water, Plugged(PlayerId) }
pub struct Multiplier(u16);                    // centièmes, >= 100
pub struct Tier { pub height: u32, pub multiplier: Multiplier } // hauteur au-dessus de l'eau
pub struct Tiers(Vec<Tier>);                   // non vide, hauteurs strictement croissantes
pub struct TierIndex(u8);                      // 0 = palier 1
pub enum PlayerColor { White, Orange, Magenta, Yellow, Lime, Pink, Gray, LightGray, Purple, Brown, Green, Red, Black }

pub struct Scoring { pub base: u32, pub per_neighbour: u32, pub thimble_bonus: u32,
                     pub miss_base: u32, pub count_diagonals: bool, pub score_floor: Option<i32> }
pub struct Timings { pub countdown: u32, pub announce: u32, pub prepare: u32,
                     pub fall_max: u32, pub results: u32 }  // en ticks (20/s)
pub struct Rules { pub min_players: usize, pub max_players: usize, pub rounds: u32,
                   pub scoring: Scoring, pub timings: Timings, pub tiers: Tiers }

pub enum Event {
    Join { player: PlayerId, name: String },
    Leave(PlayerId),
    Tick,
    ForceStart,
    Stop,
    TierUp(PlayerId),
    LeftPlatform(PlayerId),
    Impact { player: PlayerId, column: Option<Column> }, // None = hors bassin
    FallDamage(PlayerId),
}

pub enum Effect {
    PhaseChanged(PhaseKind),                  // Waiting | Countdown | Playing | Ended
    SendToWaitingArea(PlayerId),
    PlaceOnTier { player: PlayerId, tier: TierIndex },
    GiveJumpItems(PlayerId),
    ClearItems(PlayerId),
    PlugCell { column: Column, owner: PlayerId, color: PlayerColor },
    ResetPool,
    Announce(Announcement),
    Scoreboard(ScoreboardView),
    MatchFinished(MatchResult),
    ReturnAllToLobby,
}

pub enum Announcement {
    CountdownTick { seconds: u32 },
    CountdownCancelled,
    GameStarted { order: Vec<PlayerId> },
    RoundStarted { round: u32, of: u32 },
    YourTurn { player: PlayerId },
    PrepareTick { player: PlayerId, seconds: u32, tier: TierIndex, multiplier: Multiplier },
    Success { player: PlayerId, points: i32, neighbours: u8, thimble: bool, tier: TierIndex, column: Column, color: PlayerColor },
    Miss { player: PlayerId, points: i32, tier: TierIndex },
    Refusal { player: PlayerId, points: i32 },
    Podium(Vec<Standing>),
}

pub struct Standing { pub player: PlayerId, pub name: String, pub score: i32, pub thimbles: u32,
                      pub successes: u32, pub misses: u32, pub refusals: u32, pub abandoned: bool,
                      pub best_jump: i32, pub tier_sum: u32, pub jumps: u32, pub color: PlayerColor }
pub struct ScoreboardView { pub round: u32, pub of: u32, pub jumper: Option<PlayerId>,
                            pub water_left: usize, pub standings: Vec<Standing> }
pub struct MatchResult { pub standings: Vec<Standing>, pub outcomes: Vec<(PlayerId, MatchOutcome)>,
                         pub duration_ticks: u32, pub forced_start: bool }
pub enum MatchOutcome { Win, Loss, Draw }    // traduit vers hypolia_protocol par l'adaptateur

pub struct Game { /* privé */ }
impl Game {
    pub fn new(rules: Rules, pool: Pool, seed: u64) -> Self;
    pub fn handle(&mut self, event: Event) -> Vec<Effect>;
    pub fn phase(&self) -> PhaseKind;
    pub fn jumper(&self) -> Option<(PlayerId, TierIndex)>;
    pub fn cell(&self, column: Column) -> Option<Cell>;
    pub fn player_count(&self) -> usize;
}
```

```rust
// hypolia-deacoudre : seul port
pub trait Executor: Send + Sync {
    fn apply(&self, effect: Effect) -> impl Future<Output = ()> + Send;
}
```

## Risks / open questions

| Risque | Responsable |
|---|---|
| À grande vitesse (≈ 3,9 blocs/tick), le paquet de mouvement peut passer sous l'eau sans position intermédiaire. On prend la première position sous `y_water + 1`, et l'eau fait 2 blocs de profondeur. | C, à vérifier en jeu |

## Verify (exit)

```bash
cd /opt/hypolia/deacoudre && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd /opt/hypolia/sdk && cargo test -p hypolia-protocol
cd /opt/hypolia/platform && cargo clippy --all-targets -- -D warnings && cargo test && helm lint deploy/charts/hypolia
cd /opt/hypolia/lobby && cargo clippy --all-targets -- -D warnings && cargo test
cd /opt/hypolia/deacoudre && docker buildx bake --print
```

Amended: 2026-11-28 décisions utilisateur : arène générée, 8 joueurs / 4 tours / 10 s, Win/Draw/Loss comme proposé, dépôt public `hypolia/deacoudre`. Travail dans des clones sous `/opt/hypolia-dac/` car `/opt/hypolia` porte du travail en cours.
Amended: 2026-11-28 workstreams A à G intégrés localement (sdk 4eea56e, deacoudre 8a31902, platform 4dff22c, lobby 0bfc58d+, infra 6410cc3). Reste : PR et merges, dans l'ordre sdk → refs → platform, lobby, deacoudre → infra.
