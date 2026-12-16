//! SPEC-024a Revision 7 on the host: the reader words `mod_reader_open`,
//! `mod_reader_last` and `mod_reader_exists`, the open reader the shell
//! shows (the modal state lives in [`crate::ui::reader`]), and the
//! session-start checks. A program that opens a reader waits at the next
//! instruction exactly as SPEC-024b §4.11's `message_box` does, and gets the
//! result when the reader closes. Nothing here is saved or hashed.
use crate::{
    WorldError, WorldHost,
    assets::WorldAssets,
    host_sfall::SfallValue,
    host_sfall_rows::BOX_WAIT,
    ui::reader::{self, ReaderData, ReaderKey, ReaderOutcome, ReaderState},
};
use std::{collections::BTreeSet, sync::Arc};
use vault_formats::MsgCatalog;
use vault_vm::{Vm, VmError, VmStatus};

/// The reader words.
pub const MOD_READER_OPEN: u16 = 0x8320;
pub const MOD_READER_LAST: u16 = 0x8321;
pub const MOD_READER_EXISTS: u16 = 0x8322;

/// The host's reader state: the open reader and the program it holds, the
/// last entry acted on, and which diagnostics were written.
#[derive(Debug, Default)]
pub(crate) struct ReaderHost {
    open: Option<OpenReader>,
    /// `mod_reader_last`'s answer: the last entry acted on in the most
    /// recent reader, empty when none.
    last_entry: Vec<u8>,
    /// Readers whose missing message file was diagnosed (§4 item 7).
    noted_messages: BTreeSet<String>,
    /// Whether the session-start lines were written.
    launch_noted: bool,
}
#[derive(Debug)]
struct OpenReader {
    state: ReaderState,
    program: u32,
}

impl<A: WorldAssets> WorldHost<A> {
    /// A reader word, with its operands checked (SPEC-024a §7.2).
    /// `mod_reader_open` pushes nothing while the reader is open.
    pub(crate) fn reader_word(
        &mut self,
        vm: &mut Vm,
        word: u16,
        args: &[SfallValue],
    ) -> Option<SfallValue> {
        let id = match args.first() {
            Some(SfallValue::Text(id)) => String::from_utf8_lossy(id).into_owned(),
            _ => String::new(),
        };
        match word {
            MOD_READER_OPEN => {
                let object = args.get(1).map_or(0, |value| value.int() as u32);
                self.open_reader_word(vm, &id, object)
            }
            MOD_READER_LAST => Some(SfallValue::Text(self.reader.last_entry.clone())),
            MOD_READER_EXISTS => Some(SfallValue::Int(i32::from(
                self.assets.reader(&id).is_some(),
            ))),
            _ => None,
        }
    }
    /// §3.4 items 1 and 2: open the reader and hold the program, or push -1
    /// with one diagnostic.
    fn open_reader_word(&mut self, vm: &mut Vm, id: &str, object: u32) -> Option<SfallValue> {
        let refuse = |host: &mut Self, why: String| {
            host.world
                .diagnostic(format!("mod_reader_open: \"{id}\": {why}; -1"));
            Some(SfallValue::Int(-1))
        };
        let Some(registered) = self.assets.reader(id) else {
            return refuse(self, "no enabled layer registers this reader".into());
        };
        if self.sfall_cannot_wait() {
            return refuse(
                self,
                "a hook member or session setup cannot wait for a reader".into(),
            );
        }
        if self.reader.open.is_some()
            || self.character_editor.is_some()
            || self.sfall_open_message_box().is_some()
            || self.world.dialogue.open
        {
            return refuse(self, "another modal screen is open".into());
        }
        let definition = registered.definition.clone();
        let messages = match self.assets.game_messages(&definition.messages) {
            Ok(catalog) => catalog,
            Err(error) => {
                if self.reader.noted_messages.insert(id.to_owned()) {
                    self.world.diagnostic(format!(
                        "reader {id}: message file {} is missing or unreadable ({error}); \
                         every text shows Error",
                        definition.messages
                    ));
                }
                Arc::new(MsgCatalog::default())
            }
        };
        let data = ReaderData {
            id: id.to_owned(),
            definition,
            messages,
            object,
        };
        let state = match reader::open(&data, &self.world) {
            Ok(state) => state,
            Err(error) => return refuse(self, error.to_string()),
        };
        self.reader.last_entry.clear();
        self.reader.open = Some(OpenReader {
            state,
            program: vm.id,
        });
        vm.wait_predicate = BOX_WAIT;
        vm.status.0 |= VmStatus::WAITING;
        None
    }
    /// The open reader the shell draws, if any. While it is open the world
    /// does not advance and the game's own hotkeys do nothing: the shell
    /// routes every key and pointer press to [`Self::reader_input`].
    pub fn open_reader(&self) -> Option<&ReaderState> {
        self.reader.open.as_ref().map(|open| &open.state)
    }
    /// Feed one input to the open reader. When it closes, the program that
    /// opened it gets the result and goes on, as a closed message box's
    /// does. `outcome.sound()` says when to play [`reader::READER_SOUND`].
    /// With no reader open the input is ignored.
    pub fn reader_input(&mut self, key: ReaderKey) -> Result<ReaderOutcome, VmError> {
        let Some(open) = self.reader.open.as_mut() else {
            return Ok(ReaderOutcome::Ignored);
        };
        let outcome = reader::input(&mut open.state, key, &mut self.world);
        let Some(result) = outcome.closed() else {
            return Ok(outcome);
        };
        let Some(open) = self.reader.open.take() else {
            return Ok(outcome);
        };
        self.reader.last_entry = open
            .state
            .last_entry()
            .unwrap_or_default()
            .as_bytes()
            .to_vec();
        let release = |vm: &mut Vm| {
            vm.status.0 &= !VmStatus::WAITING;
            vm.wait_predicate = 0;
            SfallValue::Int(result).push(vm)
        };
        if let Some(vm) = self.programs.get_mut(&open.program) {
            release(vm)?;
        } else {
            self.sfall_resume_member(open.program, release)?;
        }
        Ok(outcome)
    }
    /// `mod_reader_last`'s answer: the last entry acted on in the most
    /// recent reader, empty when none.
    pub fn last_reader_entry(&self) -> &[u8] {
        &self.reader.last_entry
    }
    /// §4 item 6 at session start: every global a registered reader names
    /// lies inside the campaign's variable count. The shell calls this once
    /// the campaign's globals are loaded, and an error stops the launch
    /// with the same `mod registration:` message the launch-time checks use.
    pub fn check_readers(&self) -> Result<(), WorldError> {
        let count = self.world.gvars.as_ref().map_or(0, Vec::len);
        for id in self.assets.reader_ids() {
            let Some(registered) = self.assets.reader(&id) else {
                continue;
            };
            for (key, global) in registered.definition.globals() {
                if usize::try_from(global).map_or(true, |global| global >= count) {
                    return Err(WorldError::Invalid(format!(
                        "mod registration: \"{}\": [[readers]] {id}: {}: `{key}` names global \
                         {global}, outside the campaign's {count} variables",
                        registered.owner, registered.file
                    )));
                }
            }
        }
        Ok(())
    }
    /// Session setup (SPEC-024a §4.4), once per host: the §4 item 6 check
    /// as a diagnostic when the campaign's globals are loaded, and under
    /// `fallout1` one line naming the readers whose "take a copy" sets its
    /// global only (the brief's question 5).
    pub(crate) fn reader_setup(&mut self) {
        if self.reader.launch_noted {
            return;
        }
        let ids = self.assets.reader_ids();
        if ids.is_empty() {
            return;
        }
        self.reader.launch_noted = true;
        if self.world.gvars.is_some()
            && let Err(error) = self.check_readers()
        {
            self.world.diagnostic(error.to_string());
        }
        if self.assets.game_profile() == crate::GameProfile::Fallout1 {
            let copying: Vec<String> = ids
                .into_iter()
                .filter(|id| {
                    self.assets
                        .reader(id)
                        .is_some_and(|registered| registered.definition.copy_gvar >= 0)
                })
                .collect();
            if !copying.is_empty() {
                self.world.diagnostic(format!(
                    "readers {}: under fallout1 \"take a copy\" sets its global only; no \
                     holodisk lists the copy",
                    copying.join(", ")
                ));
            }
        }
    }
    /// A new game or a load drops an open reader: its program went with the
    /// map, and the reader is UI state, never saved.
    pub(crate) fn drop_reader(&mut self) {
        self.reader.open = None;
    }
}
