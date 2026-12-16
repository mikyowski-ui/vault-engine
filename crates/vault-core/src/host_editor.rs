//! SPEC-024a Revision 9 on the host: the word `mod_character_editor`, which
//! opens the creation-mode character editor (SPEC-014 §3.8-3.11) over the
//! world as a modal screen. A program that opens it waits at the next
//! instruction exactly as one that opens a reader does (Revision 7), and
//! gets 1 when the player leaves with Done or 0 with Cancel.
//!
//! The host keeps only the request and the waiting program; the shell runs
//! the editor screen (the one the new game uses) and hands back the
//! finished sheet through [`WorldHost::close_character_editor`]. Nothing
//! here is saved or hashed: the request is UI state, and the sheet the
//! editor writes is the player's ordinary sheet.
use crate::{
    CharacterSheet, WorldHost, assets::WorldAssets, host_sfall::SfallValue,
    host_sfall_rows::BOX_WAIT, stats::StatContext, ui::editor,
};
use vault_vm::{Vm, VmError, VmStatus};

/// The word.
pub const MOD_CHARACTER_EDITOR: u16 = 0x830b;

/// What the editor opens on (the word's `mode` operand).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    /// 0: the player's current sheet, with its own unspent character points
    /// and empty tag slots, as the new game's Modify opens a premade.
    Modify,
    /// 1: the blank sheet with 5 character points, 3 tag picks and no
    /// traits, as the new game's Create opens.
    Create,
}
impl EditorMode {
    /// The mode of operand `value`, or `None` for any other value.
    pub fn from_operand(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Modify),
            1 => Some(Self::Create),
            _ => None,
        }
    }
}

/// An open editor request: what it opens on, and the program that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OpenEditor {
    pub mode: EditorMode,
    pub program: u32,
}

impl<A: WorldAssets> WorldHost<A> {
    /// `mod_character_editor(mode)`: open the editor and hold the program,
    /// or push -1 with one diagnostic.
    pub(crate) fn character_editor_word(
        &mut self,
        vm: &mut Vm,
        args: &[SfallValue],
    ) -> Option<SfallValue> {
        let value = args.first().map_or(-1, SfallValue::int);
        let refuse = |host: &mut Self, why: &str| {
            host.world
                .diagnostic(format!("mod_character_editor: {why}; -1"));
            Some(SfallValue::Int(-1))
        };
        let Some(mode) = EditorMode::from_operand(value) else {
            return refuse(self, &format!("mode {value} is not 0 or 1"));
        };
        if self.sfall_cannot_wait() {
            return refuse(self, "a hook member or session setup cannot wait for it");
        }
        if self.character_editor.is_some()
            || self.open_reader().is_some()
            || self.sfall_open_message_box().is_some()
            || self.world.dialogue.open
        {
            return refuse(self, "another modal screen is open");
        }
        if self.world.combat {
            return refuse(self, "combat is running");
        }
        if self.world.player_sheet().is_none() {
            return refuse(self, "the player has no character sheet");
        }
        self.character_editor = Some(OpenEditor {
            mode,
            program: vm.id,
        });
        vm.wait_predicate = BOX_WAIT;
        vm.status.0 |= VmStatus::WAITING;
        None
    }
    /// The open editor request, if any. While one is open the shell shows
    /// the editor over every screen, the world does not advance, and every
    /// key and press goes to the editor.
    pub fn character_editor(&self) -> Option<EditorMode> {
        self.character_editor.map(|open| open.mode)
    }
    /// The editor the shell opens for the request: on the player's sheet
    /// (`Modify`) or on the blank sheet (`Create`), with the player's stat
    /// context. `None` with no request or no player sheet.
    pub fn character_editor_start(&self) -> Option<editor::Editor> {
        let open = self.character_editor?;
        let context = self.player_context();
        let sheet = self.world.player_sheet()?.clone();
        Some(match open.mode {
            EditorMode::Modify => editor::Editor::open(sheet, false, context),
            EditorMode::Create => editor::Editor::open(editor::blank_sheet(context), true, context),
        })
    }
    /// Close the open editor. With `Some(sheet)` (Done) the sheet becomes
    /// the player's, hit points follow it, a changed sex picks the start
    /// model (SPEC-024c §3.8, under sfall only), and the program gets 1;
    /// with `None` (Cancel) the player is unchanged and it gets 0. With no
    /// editor open this does nothing.
    pub fn close_character_editor(&mut self, sheet: Option<CharacterSheet>) -> Result<(), VmError> {
        let Some(open) = self.character_editor.take() else {
            return Ok(());
        };
        let result = i32::from(sheet.is_some());
        if let Some(sheet) = sheet {
            let context = self.player_context();
            let player = self.world.player;
            let mut sex_changed = false;
            if let Some(current) = self.world.player_sheet_mut() {
                sex_changed = current.stat(34, context) != sheet.stat(34, context);
                *current = sheet;
            }
            self.world.sync_hit_points(player);
            if sex_changed {
                self.apply_start_model();
            }
        }
        let release = |vm: &mut Vm| {
            vm.status.0 &= !VmStatus::WAITING;
            vm.wait_predicate = 0;
            SfallValue::Int(result).push(vm)
        };
        if let Some(vm) = self.programs.get_mut(&open.program) {
            release(vm)
        } else {
            self.sfall_resume_member(open.program, release)
        }
    }
    /// A new game, a load or leaving the map drops an open editor: its
    /// program went with the map, and the request is never saved.
    pub(crate) fn drop_character_editor(&mut self) {
        self.character_editor = None;
    }
    fn player_context(&self) -> StatContext {
        self.world.context(self.world.player)
    }
}
