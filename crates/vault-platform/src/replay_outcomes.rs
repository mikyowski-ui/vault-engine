//! What a replay says about its `bot` records (SPEC-021 Revision 11 §3.16):
//! one `bot outcome` log line for every record, and one `bot approach ended`
//! line for every accepted walk and talk, when it ends. They are log lines
//! only: the report, the world, its hashes and the checkpoint stream are
//! what they would be without them.
//!
//! An accepted walk or talk plays as a world sequence that holds the player
//! (SPEC-007 §3.10.1). The runner keeps that sequence's identifier and looks,
//! after every record and every frame, whether it still holds the player.
use super::{Replay, interactive_world};
use crate::{AppResult, map_preview::MapPreview};
use vault_core::{
    CommandId,
    autoplay::{BotAction, BotOutcome, BotVerb, TalkEnd},
};

/// What an accepted walk or talk was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aim {
    /// The hex to walk to.
    Walk(i32),
    /// The critter to talk to, by its map object identifier.
    Talk(u32),
}

impl Aim {
    fn of(action: &BotAction) -> Option<Self> {
        match *action {
            BotAction::Walk { hex, .. } => Some(Self::Walk(hex)),
            BotAction::Interact {
                target,
                verb: BotVerb::Talk,
            } => Some(Self::Talk(target)),
            _ => None,
        }
    }
}

/// An accepted walk or talk that has not ended.
#[derive(Debug, Clone)]
pub(super) struct Approach {
    command_id: u64,
    aim: Aim,
    /// The world sequence that plays it.
    motion: u64,
    /// The map and elevation it began on.
    from: (Option<String>, u8),
}

/// One line about a `bot` record, as the tests read it.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BotLine {
    pub command_id: u64,
    /// `done`, `refused` or `error`; or how the approach ended.
    pub result: &'static str,
    pub reason: Option<String>,
    /// The player's hex, on a line about an approach.
    pub hex: Option<i32>,
}

/// The player's hex, and the map and elevation it is on.
fn place(world: &MapPreview) -> (Option<i32>, (Option<String>, u8)) {
    let state = &world.host.world;
    let player = state.get(state.player);
    (
        player.and_then(|player| player.raw.hex),
        (
            state.current_map_name(),
            player.map_or(0, |player| player.raw.elevation),
        ),
    )
}

/// A record's `op`, as the log writes it, and an interaction's verb.
fn named(action: &BotAction) -> (String, Option<String>) {
    let value = serde_json::to_value(action).unwrap_or_default();
    let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
    (text("op").unwrap_or_default(), text("verb"))
}

impl Replay {
    /// Carry out a `bot` record and log what became of it. A refusal is part
    /// of the run: the world stands as it did.
    pub(super) fn bot_record(&mut self, action: &BotAction) -> AppResult<()> {
        let command_id = self.last.map_or(0, CommandId::get);
        if let BotAction::Fight {
            max_ticks,
            wait_for_combat,
        } = action
        {
            // How the fight ended is its own line and report row.
            self.fight(
                max_ticks.unwrap_or(BotAction::FIGHT_MAX_TICKS),
                wait_for_combat.unwrap_or(BotAction::FIGHT_WAIT_FOR_COMBAT),
            )?;
            self.log_outcome(command_id, action, "done", None);
            return Ok(());
        }
        let Some(world) = interactive_world(&mut self.session) else {
            let reason = "the session shows no world".to_owned();
            self.log_outcome(command_id, action, "refused", Some(reason));
            return Ok(());
        };
        let from = place(world).1;
        // An earlier talk's end is its own approach's, logged already.
        world.host.take_talk_end();
        let outcome = world.apply_bot(action);
        let talk = world.host.take_talk_end();
        let motion = world.host.motion_of(world.host.world.player);
        // What this record cut short ends first.
        self.follow_approach();
        match outcome {
            Ok(BotOutcome::Refused(reason)) => {
                self.log_outcome(command_id, action, "refused", Some(reason));
            }
            Err(error) => {
                self.log_outcome(command_id, action, "error", Some(error.to_string()));
            }
            Ok(BotOutcome::Done | BotOutcome::NeedsShell) => {
                self.log_outcome(command_id, action, "done", None);
                if let Some(aim) = Aim::of(action) {
                    let approach = Approach {
                        command_id,
                        aim,
                        motion: motion.unwrap_or(0),
                        from,
                    };
                    // One that needed no approach has ended already.
                    if talk.is_some() || motion.is_none() {
                        self.end_approach(&approach, talk);
                    } else {
                        self.approach = Some(approach);
                    }
                }
            }
        }
        Ok(())
    }

    /// Log the accepted walk or talk's end, if it has ended.
    pub(super) fn follow_approach(&mut self) {
        let Some(approach) = self.approach.take() else {
            return;
        };
        let (talk, playing) = interactive_world(&mut self.session).map_or((None, false), |world| {
            let motion = world.host.motion_of(world.host.world.player);
            (
                world.host.take_talk_end(),
                motion == Some(approach.motion) && place(world).1.0 == approach.from.0,
            )
        });
        // A talk the player began otherwise is not a walk's end.
        let talk = talk.filter(|_| matches!(approach.aim, Aim::Talk(_)));
        if talk.is_none() && playing {
            self.approach = Some(approach);
        } else {
            self.end_approach(&approach, talk);
        }
    }

    /// The log ends with a walk or talk still under way.
    pub(super) fn abandon_approach(&mut self) {
        self.follow_approach();
        if let Some(approach) = self.approach.take() {
            self.log_approach(&approach, "unfinished", None);
        }
    }

    fn end_approach(&mut self, approach: &Approach, talk: Option<TalkEnd>) {
        let (hex, from, motion) =
            interactive_world(&mut self.session).map_or((None, (None, 0), None), |world| {
                let (hex, from) = place(world);
                (hex, from, world.host.motion_of(world.host.world.player))
            });
        let left = from.0 != approach.from.0;
        let (result, reason) = match (approach.aim, talk) {
            (_, Some(TalkEnd::Dialogue)) => ("dialogue", None),
            (_, Some(TalkEnd::NoDialogue)) => ("no_dialogue", None),
            (_, Some(TalkEnd::Woke)) => ("woke", None),
            (_, Some(TalkEnd::CannotGetThere)) => ("cannot_get_there", None),
            (_, Some(TalkEnd::Failed(reason))) => ("failed", Some(reason)),
            (_, None) if left => ("left_map", None),
            (Aim::Walk(goal), None) if hex == Some(goal) && from == approach.from => {
                ("arrived", None)
            }
            // Something else moves the player now.
            (Aim::Walk(_), None) if motion.is_none() => ("stopped", None),
            (_, None) => ("interrupted", None),
        };
        self.log_approach(approach, result, reason);
    }

    fn log_outcome(
        &mut self,
        command_id: u64,
        action: &BotAction,
        outcome: &'static str,
        reason: Option<String>,
    ) {
        let (op, verb) = named(action);
        tracing::info!(command_id, op, verb, outcome, reason, "bot outcome");
        #[cfg(test)]
        self.bot_lines.push(BotLine {
            command_id,
            result: outcome,
            reason,
            hex: None,
        });
    }

    fn log_approach(&mut self, approach: &Approach, result: &'static str, reason: Option<String>) {
        let command_id = approach.command_id;
        let (hex, (map, elevation)) =
            interactive_world(&mut self.session).map_or((None, (None, 0)), |world| place(world));
        let (op, goal, target) = match approach.aim {
            Aim::Walk(goal) => ("walk", Some(goal), None),
            Aim::Talk(target) => ("talk", None, Some(target)),
        };
        tracing::info!(
            command_id,
            op,
            goal,
            target,
            result,
            reason,
            hex,
            elevation,
            map,
            "bot approach ended"
        );
        #[cfg(test)]
        self.bot_lines.push(BotLine {
            command_id,
            result,
            reason,
            hex,
        });
    }
}
