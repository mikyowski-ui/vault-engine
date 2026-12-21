//! The replay's `fight` command (owner brief `engine-brief-replay-combat.md`):
//! a `bot` record `{"op": "fight"}` hands the player's turns to the autoplay
//! agent's combat tactician until the fight ends, then reports how it ended.
//!
//! The command runs its own frames, one 16 ms game tick each, in the shell's
//! order for a bot step: the agent decides, its action is applied, the frame
//! runs. While combat is not running it only waits (a dialogue, barter screen
//! or reader closing by itself, or combat starting). Once combat runs, every
//! decision is the agent's own, as in an autoplay run: target choice (only
//! critters hostile to the player, addendum 1), healing,
//! reloads, fists and ending turns, and the dialog boxes and screens it
//! closes. Non-player turns run as the frames run them.
//!
//! The agent is a new one for each command, seeded with [`AGENT_SEED`]; it
//! never draws from the world's random stream. The same log, data and seed
//! therefore give the same choices, hashes and result.
//!
//! A timed log's `tick` records name frame times the fight's frames have
//! already passed, so each later one is moved on by the time the fight took
//! ([`Replay::shift`]). Its frames write no checkpoint row: the stream keeps
//! one row per logged `tick`, and the row after the fight covers its end.
use super::{FRAME_MS, Replay, interactive_world};
use crate::AppResult;
use serde::Serialize;
use std::collections::BTreeSet;
use vault_core::{
    CommandId, ObjectRef,
    autoplay::{AutoplayAgent, BotOutcome, BotScreen, hostile_to_player},
    host_choreography::Playback,
    world::WorldState,
};

/// The seed of each fight's agent (its called shots are drawn from it).
pub const AGENT_SEED: i32 = 1;

/// How a `fight` command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FightResult {
    /// Combat ended with no hostile to the player left active on the map.
    Won,
    /// Combat ended otherwise: by a script, or with a hostile still standing.
    Ended,
    /// The player died.
    Died,
    /// `max_ticks` ran out first.
    Timeout,
    /// Combat did not start within `wait_for_combat`, or there was no map.
    NoCombat,
}

/// The row a `fight` command adds to the replay's report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FightReport {
    pub command_id: u64,
    pub result: FightResult,
    /// Game ticks (frames) the command ran.
    pub ticks: u64,
    /// Combat rounds seen while it ran.
    pub rounds: u32,
    /// The player's hit points at the end.
    pub player_hp: i32,
    /// `raw.id`s of the critters alive when the command started and dead at
    /// its end, in increasing order.
    pub killed: Vec<u32>,
}

/// What the command saw of the fight.
#[derive(Default)]
struct Tally {
    started: bool,
    round: Option<u32>,
    rounds: u32,
    /// Every active combatant seen hostile to the player while it ran
    /// (addendum 1: a neutral in the combat list is not one).
    hostiles: BTreeSet<u32>,
    /// The teams of combatants seen going for the player in person: every
    /// living member of one on the map is a foe for `won`, joined or not.
    hostile_teams: BTreeSet<i32>,
}

impl Tally {
    fn note(&mut self, world: &WorldState) {
        self.started = true;
        let combat = &world.combat_state;
        if self.round != Some(combat.round) {
            self.round = Some(combat.round);
            self.rounds += 1;
        }
        let player = world.player;
        for critter in combat.list.iter().take(combat.active).copied() {
            let Some(object) = world.get(critter) else {
                continue;
            };
            if hostile_to_player(world, critter) {
                self.hostiles.insert(object.raw.id);
                if object.opponent == player
                    && let Some(state) = world.critter_state(critter)
                {
                    self.hostile_teams.insert(state.team);
                }
            }
        }
    }

    /// One of the fight's foes still stands on the map: a critter seen
    /// hostile, or any living member of a team seen going for the player,
    /// in the combat or not (SPEC-021 §3.13, Revision 10).
    fn hostile_left(&self, world: &WorldState) -> bool {
        let standing = |critter: ObjectRef| {
            critter != world.player
                && !world.is_dead(critter)
                && world
                    .get(critter)
                    .is_some_and(|object| object.raw.hex.is_some())
        };
        self.hostiles
            .iter()
            .any(|id| world.reference_for_id(*id).is_some_and(standing))
            || world.iter().any(|(critter, _)| {
                world
                    .critter_state(critter)
                    .is_some_and(|state| self.hostile_teams.contains(&state.team))
                    && standing(critter)
            })
    }
}

/// The critters other than the player standing alive on the map.
fn living(world: &WorldState) -> BTreeSet<u32> {
    world
        .iter()
        .filter(|(critter, object)| {
            *critter != world.player
                && object.raw.hex.is_some()
                && world.critter_state(*critter).is_some()
                && !world.is_dead(*critter)
        })
        .map(|(_, object)| object.raw.id)
        .collect()
}

impl Replay {
    /// Put back the playback mode a fight replaced.
    fn restore_playback(&mut self, playback: Option<Playback>) {
        if let Some(playback) = playback
            && let Some(world) = interactive_world(&mut self.session)
        {
            world.host.playback = playback;
        }
    }

    /// Carry out a `fight` command, and add its row to the report.
    pub(super) fn fight(&mut self, max_ticks: u64, wait_for_combat: u64) -> AppResult<()> {
        let command_id = self.last.map_or(0, CommandId::get);
        let timed = self.timed == Some(true);
        let mut agent = AutoplayAgent::new(AGENT_SEED, false)?;
        let alive = interactive_world(&mut self.session)
            .map(|world| living(&world.host.world))
            .unwrap_or_default();
        // SPEC-021 §3.13, Revision 10: shows and sequences play to their end
        // as they are registered while the command runs, so a large battle's
        // rounds are not spent waiting for animations.
        let playback = interactive_world(&mut self.session)
            .map(|world| std::mem::replace(&mut world.host.playback, Playback::Instant));
        let mut tally = Tally::default();
        let mut ticks = 0;
        let result = loop {
            let Some(world) = interactive_world(&mut self.session) else {
                break FightResult::NoCombat;
            };
            let view = world.bot_view();
            let state = &world.host.world;
            // The brief's safe rule: on the world map, or with no map, at once.
            if ticks == 0
                && (state.unloaded
                    || state.current_map_name().is_none()
                    || matches!(view.screen, BotScreen::WorldMap | BotScreen::TownMap))
            {
                break FightResult::NoCombat;
            }
            if state.is_dead(state.player) {
                break FightResult::Died;
            }
            if state.combat {
                tally.note(state);
            } else if tally.started {
                break if tally.hostile_left(state) {
                    FightResult::Ended
                } else {
                    FightResult::Won
                };
            } else if ticks >= wait_for_combat {
                break FightResult::NoCombat;
            }
            if ticks >= max_ticks {
                break FightResult::Timeout;
            }
            if self.stopped {
                break if tally.started {
                    FightResult::Ended
                } else {
                    FightResult::NoCombat
                };
            }
            if state.combat
                && let Some(action) = agent.decide(&world.host, &view)
            {
                // A refusal is part of the run: the world stands as it did.
                let outcome = world
                    .apply_bot(&action)
                    .unwrap_or_else(|error| BotOutcome::Refused(error.to_string()));
                agent.note_outcome(&outcome);
            }
            ticks += 1;
            self.in_fight = true;
            let stepped = self.frame(self.now + FRAME_MS, timed);
            self.in_fight = false;
            if let Err(error) = stepped {
                self.restore_playback(playback);
                return Err(error);
            }
            #[cfg(test)]
            if let Some(hook) = self.fight_hook
                && let Some(world) = interactive_world(&mut self.session)
            {
                hook(world, ticks);
            }
        };
        self.restore_playback(playback);
        if timed {
            self.shift += ticks * FRAME_MS;
        }
        let (player_hp, killed) = interactive_world(&mut self.session).map_or_else(
            || (0, Vec::new()),
            |world| {
                let state = &world.host.world;
                let killed = alive
                    .iter()
                    .copied()
                    .filter(|id| {
                        state
                            .reference_for_id(*id)
                            .is_some_and(|critter| state.is_dead(critter))
                    })
                    .collect();
                (state.hit_points(state.player).unwrap_or(0), killed)
            },
        );
        let report = FightReport {
            command_id,
            result,
            ticks,
            rounds: tally.rounds,
            player_hp,
            killed,
        };
        tracing::info!(
            command_id,
            result = ?report.result,
            ticks,
            rounds = report.rounds,
            player_hp,
            "fight finished"
        );
        self.fights.push(report);
        Ok(())
    }
}
