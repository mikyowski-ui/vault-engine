//! Scale probes for the replay's `fight` command (owner brief
//! `mod-script-gaps-2b7.md` §5): one map's battle with many critters, the
//! player's allies on team 0, the enemies on the foe's team 1 and neutral
//! bystanders on team 2.
//!
//! The extra critters are copies of the campaign's foe, spawned at run time
//! on the first map's open floor, so no fixture file changes. The fast test
//! checks the behaviour; the `#[ignore]`d ones print measurements (run them
//! in release with `--ignored --nocapture`).
use super::*;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use vault_core::{host_choreography::Playback, routing::rotation};

/// The neutral bystanders' team.
const BYSTANDERS: i32 = 2;
/// The player's team, and the foe's.
const ALLIES: i32 = 0;
const ENEMIES: i32 = 1;

/// The hex at column `x`, row `y`.
const fn hex(x: i32, y: i32) -> i32 {
    y * 200 + x
}
/// Where the player and the foe stand, side by side, clear of the
/// campaign's doors, items and exit grid (rows 100 to 104).
const PLAYER_HEX: i32 = hex(101, 120);
const FOE_HEX: i32 = hex(100, 120);

/// A battle's shape.
#[derive(Debug, Clone, Copy)]
struct Battle {
    /// Critters on the player's team, besides the player (the campaign's
    /// friend among them).
    allies: usize,
    /// Critters on the foe's team, the foe among them.
    enemies: usize,
    /// Critters on a third team.
    neutrals: usize,
    enemy_hp: i32,
    ally_hp: i32,
    player_hp: i32,
    /// Enemies shoulder to shoulder (every hex of their block) rather than
    /// with a free hex between each.
    packed: bool,
    /// Frames in every critter animation, at 10 per second; 1 keeps the
    /// synthetic corpus's one-frame art (see [`long_art`]).
    art_frames: u16,
    /// How attacks and walks play. The `--replay-inputs` command line runs
    /// the desktop's [`Playback::RealTime`] (combat waits for each show);
    /// `start_world`, which the other `fight` tests use, plays them at once.
    playback: Playback,
    /// Every spawned critter placed facing the player (forward perception,
    /// 5 x PE hexes); otherwise facing 0, as `spawn` leaves it, where an
    /// enemy farther than 2 x PE hexes never notices the fight.
    facing_player: bool,
}

impl Battle {
    fn participants(&self) -> usize {
        1 + self.allies + self.enemies + self.neutrals
    }
}

/// The battle's critters, by `raw.id`.
#[derive(Debug, Default)]
struct Sides {
    allies: Vec<u32>,
    enemies: Vec<u32>,
    neutrals: Vec<u32>,
}

/// `count` hexes in a block of `columns` columns starting at (`x`, `y`),
/// stepping `step` hexes, columns going `dx` (+1 east, -1 west).
fn block(count: usize, columns: usize, (x, y): (i32, i32), step: i32, dx: i32) -> Vec<i32> {
    (0..count)
        .map(|index| {
            let (column, row) = ((index % columns) as i32, (index / columns) as i32);
            hex(x + dx * step * column, y + step * row)
        })
        .collect()
}

/// A replay on the campaign's first map with `battle`'s critters placed:
/// enemies to the west of the player, allies to the east, neutrals in rows
/// to the south.
fn battle_replay(fixture: &Fixture, battle: Battle) -> (Replay, Sides) {
    install_combat_ai(fixture);
    if battle.art_frames > 1 {
        long_art(fixture, battle.art_frames);
    }
    let mut replay = fixture.replay(battle.enemy_hp);
    let host = &mut replay.world().unwrap().host;
    let foe = host.world.reference_for_id(campaign::FOE).unwrap();
    assert!(host.packet(foe).is_some(), "the AI packets are loaded");
    host.playback = battle.playback;
    let world = &mut host.world;
    let friend = world.reference_for_id(campaign::FRIEND).unwrap();
    world.move_object(foe, FOE_HEX, 0, false).unwrap();
    world
        .move_object(world.player, PLAYER_HEX, 0, false)
        .unwrap();
    world.move_object(friend, hex(103, 121), 0, false).unwrap();
    world.critter_state_mut(world.player).unwrap().hp = battle.player_hp;
    world.critter_state_mut(friend).unwrap().hp = battle.ally_hp;
    let prototype = world.get(foe).unwrap().prototype.clone().unwrap();
    let mut sides = Sides {
        allies: vec![campaign::FRIEND],
        enemies: vec![campaign::FOE],
        ..Sides::default()
    };
    let enemy_step = if battle.packed { 1 } else { 2 };
    // The foe's block, west of it, ten rows centred on the player's row.
    let enemies = block(
        battle.enemies.saturating_sub(1),
        10,
        (98, 110),
        enemy_step,
        -1,
    );
    let allies = block(battle.allies.saturating_sub(1), 8, (105, 114), 2, 1);
    let neutrals = block(battle.neutrals, 14, (88, 136), 2, 1);
    for (hexes, team, hp, ids) in [
        (enemies, ENEMIES, battle.enemy_hp, &mut sides.enemies),
        (allies, ALLIES, battle.ally_hp, &mut sides.allies),
        (neutrals, BYSTANDERS, 30, &mut sides.neutrals),
    ] {
        for at in hexes {
            assert_ne!(at, PLAYER_HEX);
            assert_ne!(at, FOE_HEX);
            let critter = world.spawn(prototype.clone(), at, 0).unwrap();
            // Placed facing the player, as a map's fighters are.
            if battle.facing_player {
                world.get_mut(critter).unwrap().raw.orientation = rotation(at, PLAYER_HEX).unwrap();
            }
            let state = world.critter_state_mut(critter).unwrap();
            state.team = team;
            state.hp = hp;
            ids.push(world.get(critter).unwrap().raw.id);
        }
    }
    (replay, sides)
}

/// The SPEC-021 revision 2 synthetic packet (it always attacks) and its
/// message file: without a packet table every NPC turn is skipped, so the
/// campaign's critters never fight back.
fn install_combat_ai(fixture: &Fixture) {
    let from =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/spec021/rev2");
    let root = fixture.corpus.path();
    for (file, to) in [
        ("ai.txt", "data/ai.txt"),
        ("combatai.msg", "text/english/game/combatai.msg"),
    ] {
        let to = root.join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from.join(file), to).unwrap();
    }
}

/// Every critter animation of the corpus made `frames` frames long at 10
/// frames per second, with no frame shift: a one-shot animation (attack,
/// reaction, death) then lasts `frames` x 100 ms, and a walk takes 100 ms a
/// hex. This is only a cost model for the tick budget: the synthetic art
/// has one frame, so every animation ends at its first step.
fn long_art(fixture: &Fixture, frames: u16) {
    let mut art = Vec::new();
    art.extend(4u32.to_be_bytes());
    art.extend(10u16.to_be_bytes());
    art.extend((frames / 2).to_be_bytes());
    art.extend(frames.to_be_bytes());
    art.extend([0; 12 + 12 + 24]);
    art.extend((u32::from(frames) * 14).to_be_bytes());
    for _ in 0..frames {
        art.extend(2u16.to_be_bytes());
        art.extend(1u16.to_be_bytes());
        art.extend(2u32.to_be_bytes());
        art.extend([0; 4]);
        art.extend([1, 1]);
    }
    let folder = fixture.corpus.path().join("art/critters");
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "frm") {
            std::fs::write(path, &art).unwrap();
        }
    }
}

/// What the probe saw, frame by frame. Every NPC turn of a round runs
/// inside one frame's `advance_combat`; under [`Playback::RealTime`] the
/// shows those turns queued then play one after another before the player
/// can act again, so a round's frames are mostly show playback.
#[derive(Debug, Default, Clone)]
struct Probe {
    /// Frames in each round, by round number.
    round_frames: Vec<u64>,
    /// Frames spent while a show played (combat waiting on animation).
    presenting_frames: u64,
    /// Rounds in which the player spent no AP (the tactician ended a turn
    /// that went nowhere, or had no target).
    idle_rounds: u32,
    /// The most combatants active at once.
    most_active: usize,
    /// The current round, the player's AP when first seen in it, and the
    /// least seen since.
    round_ap: Option<(u32, i32, i32)>,
    /// A stray hit to stage: (tick, neutral id, attacker id).
    stray: Option<(u64, u32, u32)>,
}

thread_local! {
    static PROBE: RefCell<Probe> = RefCell::new(Probe::default());
}

fn probe_hook(world: &mut MapPreview, tick: u64) {
    PROBE.with_borrow_mut(|probe| {
        if let Some((at, neutral, attacker)) = probe.stray
            && tick == at
        {
            stray_hit(world, neutral, attacker);
            probe.stray = None;
        }
        if world.host.presenting() {
            probe.presenting_frames += 1;
        }
        let state = &world.host.world;
        if !state.combat {
            return;
        }
        let combat = &state.combat_state;
        let round = combat.round as usize;
        if probe.round_frames.len() <= round {
            probe.round_frames.resize(round + 1, 0);
        }
        probe.round_frames[round] += 1;
        probe.most_active = probe.most_active.max(combat.active);
        let ap = state
            .critter_state(state.player)
            .map_or(0, |critter| critter.ap);
        match &mut probe.round_ap {
            Some((seen, _, least)) if *seen == combat.round => *least = (*least).min(ap),
            other => {
                if let Some((_, first, least)) = *other
                    && least == first
                {
                    probe.idle_rounds += 1;
                }
                *other = Some((combat.round, ap, ap));
            }
        }
    });
}

/// An enemy's (or ally's) shot that misses its target and hits `neutral`:
/// what the damage writers leave (SPEC-009 §3.4), a wound and the attacker
/// as the neutral's last attacker.
fn stray_hit(world: &mut MapPreview, neutral: u32, attacker: u32) {
    let host = &mut world.host;
    let victim = host.world.reference_for_id(neutral).unwrap();
    let from = host.world.reference_for_id(attacker).unwrap();
    let state = host.world.critter_state_mut(victim).unwrap();
    state.hp -= 3;
    state.damage += 3;
    host.set_last_attacker(victim, from);
}

/// What a battle came to.
#[derive(Debug)]
struct Outcome {
    row: FightReport,
    probe: Probe,
    wall: Duration,
    allies_dead: usize,
    enemies_left: usize,
    neutrals_hurt: usize,
    neutrals_dead: usize,
}

fn fight_battle(battle: Battle, max_ticks: u64, stray: Option<(u64, usize, bool)>) -> Outcome {
    let fixture = Fixture::new();
    let (mut replay, sides) = battle_replay(&fixture, battle);
    let stray = stray.map(|(tick, neutral, by_ally)| {
        let attacker = if by_ally {
            sides.allies[0]
        } else {
            sides.enemies[1]
        };
        (tick, sides.neutrals[neutral], attacker)
    });
    PROBE.set(Probe {
        stray,
        ..Probe::default()
    });
    replay.fight_hook = Some(probe_hook);
    let records = [punch(), fight(&format!(r#","max_ticks":{max_ticks}"#))];
    let started = Instant::now();
    let (report, (allies_dead, enemies_left, neutrals_hurt, neutrals_dead)) =
        ran(replay, &records, |world| {
            let critter = |id: &u32| world.reference_for_id(*id).unwrap();
            let dead = |ids: &[u32]| ids.iter().filter(|id| world.is_dead(critter(id))).count();
            let hurt = sides
                .neutrals
                .iter()
                .filter(|id| world.hit_points(critter(id)) != Some(30))
                .count();
            (
                dead(&sides.allies),
                sides.enemies.len() - dead(&sides.enemies),
                hurt,
                dead(&sides.neutrals),
            )
        });
    let wall = started.elapsed();
    let row = report.fights[0].clone();
    Outcome {
        row,
        probe: PROBE.take(),
        wall,
        allies_dead,
        enemies_left,
        neutrals_hurt,
        neutrals_dead,
    }
}

fn print(battle: &Battle, outcome: &Outcome) {
    let Outcome { row, probe, .. } = outcome;
    // Round 0 holds the start's wait for input; the last round is cut short.
    let full = &probe.round_frames[1.min(probe.round_frames.len())..];
    let per_round = full.iter().sum::<u64>() / (full.len().max(1) as u64);
    println!(
        "participants={} (allies={} enemies={} neutrals={} packed={} art_frames={} {:?}) \
         result={:?} ticks={} rounds={} wall={:.2?} ticks/round avg={} max={} \
         presenting_ticks={} most_active={} idle_player_rounds={} killed={} allies_dead={} \
         enemies_left={} neutrals_hurt={} neutrals_dead={}",
        battle.participants(),
        battle.allies,
        battle.enemies,
        battle.neutrals,
        battle.packed,
        battle.art_frames,
        battle.playback,
        row.result,
        row.ticks,
        row.rounds,
        outcome.wall,
        per_round,
        full.iter().max().unwrap_or(&0),
        probe.presenting_frames,
        probe.most_active,
        probe.idle_rounds,
        row.killed.len(),
        outcome.allies_dead,
        outcome.enemies_left,
        outcome.neutrals_hurt,
        outcome.neutrals_dead,
    );
}

/// A battle the player and allies win: enemies of 4 HP, sturdy allies, a
/// player who cannot fall.
fn shape(allies: usize, enemies: usize, neutrals: usize) -> Battle {
    Battle {
        allies,
        enemies,
        neutrals,
        enemy_hp: 4,
        ally_hp: 200,
        player_hp: 100_000,
        packed: false,
        art_frames: 1,
        playback: Playback::RealTime,
        facing_player: true,
    }
}

/// The brief's questions 2 and 3 at a size that runs in debug: 20 against
/// 20 among 10 neutrals, with attacks played at once as `start_world` plays
/// them (under the command line's real-time playback the same fight takes
/// about 4,000 ticks; see the measurements). Allies fight on the player's side and live; the
/// tactician never strikes an ally or a neutral; `won` comes with every
/// enemy dead and allies and neutrals standing.
#[test]
fn a_fight_with_allies_and_bystanders_is_won_by_the_players_side() {
    let battle = Battle {
        playback: Playback::Instant,
        ..shape(19, 20, 10)
    };
    let outcome = fight_battle(battle, BotAction::FIGHT_MAX_TICKS, None);
    print(&battle, &outcome);
    let row = &outcome.row;
    assert_eq!(row.result, FightResult::Won, "{outcome:?}");
    assert_eq!(outcome.enemies_left, 0, "{outcome:?}");
    assert_eq!(outcome.allies_dead, 0, "{outcome:?}");
    assert_eq!(
        (outcome.neutrals_hurt, outcome.neutrals_dead),
        (0, 0),
        "{outcome:?}"
    );
    assert_eq!(row.killed.len(), 20, "only the enemies died: {row:?}");
    assert!(
        outcome.probe.most_active > 21,
        "allies joined the fight: {outcome:?}"
    );
}

/// The sizes measured: (allies, enemies, neutrals).
const SIZES: [(usize, usize, usize); 6] = [
    (9, 10, 0),
    (24, 25, 0),
    (49, 50, 0),
    (49, 100, 0),
    (15, 20, 0),
    (0, 25, 40),
];

/// One battle per size, its measurements printed.
fn measure_sizes(playback: Playback, art_frames: u16) {
    for (allies, enemies, neutrals) in SIZES {
        let battle = Battle {
            art_frames,
            playback,
            ..shape(allies, enemies, neutrals)
        };
        let outcome = fight_battle(battle, 1_000_000, None);
        print(&battle, &outcome);
    }
}

/// As `start_world` (and so the other `fight` tests) runs it.
#[test]
#[ignore = "measurement: slow; run in release with --ignored --nocapture"]
fn scale_measure_sizes_instant() {
    measure_sizes(Playback::Instant, 1);
}

/// As the `--replay-inputs` command line runs it, with one-frame art.
#[test]
#[ignore = "measurement: slow; run in release with --ignored --nocapture"]
fn scale_measure_sizes_real_time() {
    measure_sizes(Playback::RealTime, 1);
}

/// As the command line runs it, with ten-frame (one-second) animations.
#[test]
#[ignore = "measurement: slow; run in release with --ignored --nocapture"]
fn scale_measure_sizes_real_time_long_art() {
    measure_sizes(Playback::RealTime, 10);
}

/// The player alone against 46 enemies (the fortified shape, without
/// turrets), and a packed block of 100.
#[test]
#[ignore = "measurement: slow; run in release with --ignored --nocapture"]
fn scale_measure_alone_and_packed() {
    for art_frames in [1, 10] {
        let alone = Battle {
            art_frames,
            ..shape(0, 46, 0)
        };
        let outcome = fight_battle(alone, 1_000_000, None);
        print(&alone, &outcome);
        let packed = Battle {
            packed: true,
            art_frames,
            ..shape(19, 100, 0)
        };
        let outcome = fight_battle(packed, 1_000_000, None);
        print(&packed, &outcome);
    }
}

/// A neutral hit by stray fire: by an enemy, then by an ally.
#[test]
#[ignore = "measurement: slow; run in release with --ignored --nocapture"]
fn scale_measure_stray_fire_on_a_bystander() {
    for by_ally in [false, true] {
        let battle = shape(9, 25, 40);
        let outcome = fight_battle(battle, 1_000_000, Some((3, 0, by_ally)));
        println!("stray by ally: {by_ally}");
        print(&battle, &outcome);
    }
}

/// Enemies left facing away: those beyond 2 x PE hexes never join, and the
/// command reports `won` with them standing (`Tally` only knows critters
/// it saw active and hostile).
#[test]
#[ignore = "measurement: slow; run in release with --ignored --nocapture"]
fn scale_measure_unaware_enemies() {
    for playback in [Playback::Instant, Playback::RealTime] {
        let battle = Battle {
            playback,
            facing_player: false,
            ..shape(19, 20, 10)
        };
        let outcome = fight_battle(battle, 1_000_000, None);
        print(&battle, &outcome);
    }
}
