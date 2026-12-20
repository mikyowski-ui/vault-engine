//! The replay's `check` record (SPEC-021 Revision 8 §3.15): a scenario's
//! assertion about a critter's state at a point of a played log.
//! `{"kind":"check","sleeping":<object id>}` reads whether the critter of
//! the loaded map with that map object identifier (`raw.id`, as a fight
//! row's `killed` lists them) is sleeping (SPEC-024a Revision 11 §7.8), and
//! adds a row to the report. With `"expect": true` or `false`, a different
//! value fails the replay, naming the command. A check changes nothing in
//! the world: it is not an input, draws nothing and writes no checkpoint
//! of its own beyond the one every record writes.
use super::{Replay, interactive_world};
use crate::AppResult;
use serde::Serialize;
use vault_core::CommandId;

/// The row a `check` record adds to the replay's report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckReport {
    pub command_id: u64,
    /// The critter's map object identifier.
    pub object: u32,
    /// Whether it was sleeping.
    pub sleeping: bool,
}

impl Replay {
    /// Carry out a `check` record. A missing critter, or a value other than
    /// the expected one, fails the replay.
    pub(super) fn check_record(&mut self, object: u32, expect: Option<bool>) -> AppResult<()> {
        let command_id = self.last.map_or(0, CommandId::get);
        let fail = |message: String| format!("replay command {command_id}: check: {message}");
        let world = interactive_world(&mut self.session)
            .ok_or_else(|| fail("the session shows no world".into()))?;
        let state = &world.host.world;
        let critter = state
            .reference_for_id(object)
            .filter(|critter| state.critter_state(*critter).is_some())
            .ok_or_else(|| fail(format!("no critter with object id {object} on this map")))?;
        let sleeping = state.is_sleeping(critter);
        if let Some(expected) = expect
            && expected != sleeping
        {
            return Err(fail(format!(
                "critter {object} is {}sleeping",
                if sleeping { "" } else { "not " }
            ))
            .into());
        }
        tracing::info!(command_id, object, sleeping, "replay check record");
        self.checks.push(CheckReport {
            command_id,
            object,
            sleeping,
        });
        Ok(())
    }
}
