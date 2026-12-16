//! SPEC-024a Revision 9 on the shell: the character editor a script opens
//! with `mod_character_editor` (SPEC-020 §2.10.7).
//!
//! The host keeps the request and the waiting program
//! ([`vault_core::WorldHost::character_editor`]). On the first frame that
//! sees a request, this module opens the new game's editor screen
//! ([`EditorStage`], SPEC-014 §3.8-3.11) on the sheet the host gives, and
//! shows it as a full-screen modal window over every screen, as an open
//! reader is shown: the world does not advance, and every key, press and
//! release goes to it. Done hands the finished sheet to
//! [`vault_core::WorldHost::close_character_editor`]; Cancel and the right
//! button's Esc hand back nothing.
//!
//! The options dialog's SAVE, LOAD and PRINT TO FILE do nothing here, as
//! with no sheet files configured (SPEC-024a Decision D-78): a script's editor never
//! writes a file. The quit confirmation is not offered either.
use super::{MapPreview, Screen};
use crate::{
    AppResult,
    editor_screen::{EditorExit, EditorStage, draw_editor},
};
use vault_render::IndexedImage;
use winit::keyboard::KeyCode;

impl MapPreview {
    /// Whether a script's character editor is on screen.
    pub(crate) fn script_editor_open(&self) -> bool {
        self.script_editor.is_some()
    }
    /// Once per frame after the world step: open the editor the host asks
    /// for, and drop one whose request went away (a load or a map change).
    /// Returns whether the screen changed.
    pub(crate) fn script_editor_sync(&mut self) -> bool {
        match (self.host.character_editor(), self.script_editor.is_some()) {
            (Some(_), false) => {
                let Some(editor) = self.host.character_editor_start() else {
                    return false;
                };
                self.script_editor = Some(Box::new(EditorStage::new(editor)));
                self.held = None;
                self.thaw_view();
                true
            }
            (None, true) => {
                self.script_editor = None;
                self.held = None;
                true
            }
            _ => false,
        }
    }
    /// The held step buttons' repeat, while the editor is open.
    pub(crate) fn script_editor_tick(&mut self, now: u64) -> bool {
        let pointer = self.pointer.at;
        let Some(stage) = self.script_editor.as_mut() else {
            return false;
        };
        let stepped = stage.tick(now, pointer);
        self.script_editor_sounds();
        stepped
    }
    /// Every key goes to the open editor. Returns whether one took it.
    pub(crate) fn script_editor_key(&mut self, key: KeyCode) -> bool {
        let shift = self.hud.modifiers[0];
        let Some(stage) = self.script_editor.as_mut() else {
            return false;
        };
        let exit = stage.key(key, shift);
        self.script_editor_exit(exit);
        true
    }
    /// A press while the editor is open: the left button presses its
    /// buttons; the right button is swallowed, as on the new game's editor
    /// (G-31). Returns whether the editor took it.
    pub(crate) fn script_editor_click(&mut self, point: [i32; 2], right: bool) -> bool {
        if self.script_editor.is_none() {
            return false;
        }
        match &mut self.screen {
            Screen::World(world) => world.swallow_release(),
            Screen::World2(world) => world.swallow_release(),
            _ => {}
        }
        if right {
            return true;
        }
        // The stage is taken out while it presses, as the painter borrows
        // the shell's assets and palette.
        let clock = self.clock;
        let Some(mut stage) = self.script_editor.take() else {
            return false;
        };
        self.held = stage.press(&self.painter(), point, clock);
        self.script_editor = Some(stage);
        self.script_editor_sounds();
        true
    }
    /// A release while the editor is open: a held button acts when the
    /// release is over it. Returns whether the editor took it.
    pub(crate) fn script_editor_release(&mut self, point: Option<[i32; 2]>, right: bool) -> bool {
        if self.script_editor.is_none() {
            return false;
        }
        if right {
            return true;
        }
        let held = self.held.take();
        let over = held.is_some_and(|rect| point.is_some_and(|point| rect.contains(point)));
        let Some(stage) = self.script_editor.as_mut() else {
            return false;
        };
        let exit = stage.release(over, point);
        self.script_editor_exit(exit);
        true
    }
    /// The editor's frame, or `None` with no editor open.
    pub(crate) fn script_editor_image(&self) -> AppResult<Option<IndexedImage>> {
        let Some(stage) = self.script_editor.as_deref() else {
            return Ok(None);
        };
        let mut image = IndexedImage::new(640, 480)?;
        draw_editor(&self.painter(), &mut image, stage, self.held);
        Ok(Some(image))
    }
    /// Play and clear the editor's queued interface sounds.
    fn script_editor_sounds(&mut self) {
        let Some(stage) = self.script_editor.as_mut() else {
            return;
        };
        for sound in std::mem::take(&mut stage.sounds) {
            self.play_effect(sound.as_bytes(), None);
        }
    }
    /// Done or Cancel: the host gets the sheet (or nothing), and the
    /// waiting program its result.
    fn script_editor_exit(&mut self, exit: EditorExit) {
        self.script_editor_sounds();
        let sheet = match exit {
            EditorExit::Stay(_) => return,
            EditorExit::Done(sheet) => Some(*sheet),
            EditorExit::Cancel => None,
        };
        self.script_editor = None;
        self.held = None;
        if let Err(error) = self.host.close_character_editor(sheet) {
            self.status = error.to_string().into_bytes();
        }
        self.thaw_view();
    }
}

#[cfg(test)]
#[path = "script_editor_tests.rs"]
mod tests;
