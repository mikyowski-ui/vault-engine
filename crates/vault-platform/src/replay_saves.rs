//! The replay's `save` and `load` records (SPEC-021 §3.14): branch points in
//! a played log. `{"kind":"save","slot":"<name>"}` writes the current world
//! as a normal save slot, and `{"kind":"load","slot":"<name>"}` loads one as
//! the direct quick load (F7) does, validated whole before any state changes.
//!
//! The slots live in the session's slot storage: with `--replay-saves DIR`
//! the folders of the save root `DIR` (`DIR/SAVEGAME/<NAME>`, as `--save-dir`
//! lays them out), otherwise the replay's in-memory store, which a later
//! `load` of the same run reads. A slot name is 1 to 32 characters of
//! `A-Z a-z 0-9 _ -`; its folder is the name in ASCII upper case, so
//! `slot01` is the game's first numbered slot and `quicksav` the Enhanced
//! quick-save slot.
//!
//! A save's description is the name as written, cut to the 30 bytes a save
//! header holds; its thumbnail is the current view, as F6's direct save
//! takes it; its host date and time are zero, as every engine save's are.
//!
//! These records are read before the input records: their `kind`s are not
//! input commands, and a log without them is read exactly as before.
use super::{Replay, interactive_world};
use crate::{AppResult, input::InputCommand, storage::Namespace};
use serde::{Deserialize, Serialize};
use vault_core::{CommandId, host_save::SaveInfo};

/// The longest slot name.
pub const MAX_SLOT_NAME: usize = 32;

/// The two record kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Save,
    Load,
}

impl SlotKind {
    fn name(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::Load => "load",
        }
    }
}

/// The row a `save` or `load` record adds to the replay's report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveReport {
    pub command_id: u64,
    pub kind: SlotKind,
    /// The slot name as the log writes it.
    pub slot: String,
}

/// One record of a log: an input command, or a slot record.
#[derive(Debug, PartialEq)]
pub(super) enum Record {
    Input(InputCommand),
    Slot {
        kind: SlotKind,
        slot: String,
    },
    /// SPEC-021 Revision 8 §3.15: `{"kind":"check","sleeping":<id>}`, with
    /// an optional `"expect"`.
    Check {
        sleeping: u32,
        expect: Option<bool>,
    },
}

/// Only the record's `kind`, to choose how the line is read.
#[derive(Deserialize)]
struct Kind {
    kind: Option<String>,
}

#[derive(Deserialize)]
struct SlotLine {
    command_id: CommandId,
    kind: SlotKind,
    slot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckLine {
    command_id: CommandId,
    #[allow(dead_code)]
    kind: String,
    sleeping: u32,
    #[serde(default)]
    expect: Option<bool>,
}

/// Read one log line. A line whose `kind` is `save` or `load` is a slot
/// record, and one whose `kind` is `check` a check record (SPEC-021
/// Revision 8 §3.15); any other line is read as an input command, with
/// that reader's own errors.
pub(super) fn read_record(line: &str) -> Result<(CommandId, Record), serde_json::Error> {
    let kind = serde_json::from_str::<Kind>(line)
        .ok()
        .and_then(|kind| kind.kind);
    if kind.as_deref() == Some("check") {
        let line: CheckLine = serde_json::from_str(line)?;
        return Ok((
            line.command_id,
            Record::Check {
                sleeping: line.sleeping,
                expect: line.expect,
            },
        ));
    }
    let slot = kind.is_some_and(|kind| kind == "save" || kind == "load");
    if slot {
        let line: SlotLine = serde_json::from_str(line)?;
        return Ok((
            line.command_id,
            Record::Slot {
                kind: line.kind,
                slot: line.slot,
            },
        ));
    }
    let logged: crate::input::LoggedCommand = serde_json::from_str(line)?;
    Ok((logged.command_id, Record::Input(logged.command)))
}

/// The storage folder of slot name `name`: the name in ASCII upper case, or
/// `None` for a name that is not 1 to 32 characters of `A-Z a-z 0-9 _ -`.
pub fn slot_folder(name: &str) -> Option<String> {
    let valid = (1..=MAX_SLOT_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    valid.then(|| name.to_ascii_uppercase())
}

/// The description a replay's save writes: the name, at most 30 bytes.
fn description(name: &str) -> Vec<u8> {
    name.as_bytes()[..name.len().min(30)].to_vec()
}

impl Replay {
    /// Carry out a `save` or `load` record, and add its row to the report.
    /// Any failure fails the replay, naming the command.
    pub(super) fn slot_record(&mut self, kind: SlotKind, slot: String) -> AppResult<()> {
        let command_id = self.last.map_or(0, CommandId::get);
        let fail = |message: String| {
            format!(
                "replay command {command_id}: {} slot {slot:?}: {message}",
                kind.name()
            )
        };
        let folder = slot_folder(&slot).ok_or_else(|| {
            fail(format!(
                "a slot name is 1 to {MAX_SLOT_NAME} characters of A-Z, a-z, 0-9, _ and -"
            ))
        })?;
        let saves_dir = self.saves_dir.clone();
        let world = interactive_world(&mut self.session)
            .ok_or_else(|| fail("the session shows no world".into()))?;
        match kind {
            SlotKind::Save => {
                let info = SaveInfo {
                    description: description(&slot),
                    host_date: [0; 3],
                    host_time: 0,
                    thumbnail: Some(world.capture_thumbnail()),
                };
                world
                    .write_game_slot(&folder, &info)
                    .map_err(|error| fail(error.to_string()))?;
            }
            SlotKind::Load => {
                let keys = world
                    .slot_storage()
                    .list(Namespace::Savegame, Some(&folder))
                    .map_err(|error| fail(error.to_string()))?;
                if keys.is_empty() {
                    return Err(fail(match &saves_dir {
                        Some(dir) => format!("no such slot in {}", dir.display()),
                        None => "no such slot (without --replay-saves only a slot saved \
                                 earlier in this run can be loaded)"
                            .into(),
                    })
                    .into());
                }
                world
                    .read_game_slot(&folder)
                    .map_err(|error| fail(error.to_string()))?;
                // The direct quick load's steps after a successful load.
                world.return_to_map();
                world.settle_panel();
                let text = world.message("misc.msg", 4);
                world.notify(text);
            }
        }
        tracing::info!(command_id, kind = kind.name(), slot, "replay slot record");
        self.saves.push(SaveReport {
            command_id,
            kind,
            slot,
        });
        // The desktop draws the frame after a load; a save shows no change.
        if kind == SlotKind::Load {
            self.present()?;
        }
        Ok(())
    }
}
