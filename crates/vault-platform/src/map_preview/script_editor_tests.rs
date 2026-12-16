//! SPEC-024a Revision 9 on the shell (SPEC-020 §2.10.7): a real map session
//! whose program calls `mod_character_editor`. The editor opens on the next
//! frame, holds the world, takes every key and press, writes the sheet back
//! on Done, leaves it on Cancel, and closes when its request goes away. All
//! data is synthetic (`vault_fixtures::state`).
use super::super::MapPreview;
use super::super::test_support::{interactive, synthetic_corpus};
use crate::editor_screen::EDITOR_DONE;
use vault_core::{
    CharacterSheet,
    autoplay::{BotAction, BotScreen},
    host_editor::EditorMode,
};
use vault_vm::{IntProgram, RunOutcome, Vm, VmStatus, WordSet};
use winit::keyboard::KeyCode;

const EDITOR: u16 = 0x830b;
const PROGRAM: u32 = 900;

/// Run `mod_character_editor(mode)` as program [`PROGRAM`] and leave it
/// waiting in the host.
fn call_editor(world: &mut MapPreview, mode: i32) {
    let words = WordSet::FALLOUT1.with_mods(true);
    let program =
        IntProgram::parse_in(&vault_fixtures::state::program(&[], &[]), &words, false).unwrap();
    let mut bytes = vec![0xc0, 0x01];
    bytes.extend(mode.to_be_bytes());
    bytes.extend(EDITOR.to_be_bytes());
    let mut vm = Vm::fragment(program, &bytes).unwrap();
    vm.id = PROGRAM;
    assert_eq!(vm.run(&mut world.host, 1000), Ok(RunOutcome::Waiting));
    world.host.programs.insert(PROGRAM, vm);
}
/// The program's result once the editor closed.
fn result(world: &mut MapPreview) -> u32 {
    let mut vm = world.host.programs.remove(&PROGRAM).unwrap();
    assert!(!vm.status.contains(VmStatus::WAITING));
    vm.run(&mut world.host, 1000).unwrap();
    vm.value_stack.pop().unwrap().payload
}
/// A player whose sheet passes Done as it stands: no points left and
/// three tags.
fn ready(world: &mut MapPreview) -> CharacterSheet {
    let sheet = world.host.world.player_sheet_mut().unwrap();
    sheet.tags = [0, 1, 2, -1];
    sheet.remaining_creation = 0;
    sheet.clone()
}
fn frame(world: &mut MapPreview, now: u64) {
    world.frame(now).unwrap();
}

#[test]
fn a_script_editor_opens_holds_the_world_and_done_writes_the_name() {
    let dir = synthetic_corpus();
    let mut world = interactive(dir.path());
    let before = ready(&mut world);
    frame(&mut world, 100);
    call_editor(&mut world, 0);
    assert_eq!(world.host.character_editor(), Some(EditorMode::Modify));
    assert!(!world.script_editor_open(), "it opens on the next frame");
    frame(&mut world, 200);
    assert!(world.script_editor_open());
    // The world waits: no game time passes while it is open.
    let ticks = world.host.world.clock.ticks;
    frame(&mut world, 5_000);
    frame(&mut world, 9_000);
    assert_eq!(world.host.world.clock.ticks, ticks);
    // The frame is the editor's, over the map.
    let image = world.screen_image().unwrap();
    let mut expected = vault_render::IndexedImage::new(640, 480).unwrap();
    crate::editor_screen::draw_editor(
        &world.painter(),
        &mut expected,
        world.script_editor.as_deref().unwrap(),
        None,
    );
    assert_eq!(image.pixels(), expected.pixels());
    // Keys go to it, not to the game: N opens the name field, the typed
    // name replaces the old one, and Enter twice accepts and is Done.
    world.step(KeyCode::KeyN);
    for _ in 0..12 {
        world.step(KeyCode::Backspace);
    }
    for key in [KeyCode::KeyM, KeyCode::KeyA, KeyCode::KeyX] {
        world.step(key);
    }
    world.step(KeyCode::Enter);
    assert!(world.script_editor_open(), "the name field closed");
    world.step(KeyCode::Enter);
    assert!(!world.script_editor_open());
    assert!(world.host.character_editor().is_none());
    let after = world.host.world.player_sheet().unwrap();
    assert_eq!(after.name, b"max");
    assert_eq!(after.base, before.base);
    assert_eq!(result(&mut world), 1);
}

#[test]
fn a_script_editor_escape_cancels_and_keeps_the_player() {
    let dir = synthetic_corpus();
    let mut world = interactive(dir.path());
    let before = ready(&mut world);
    let hash = world.host.world.state_hash();
    call_editor(&mut world, 1);
    frame(&mut world, 100);
    let stage = world.script_editor.as_deref().unwrap();
    assert_eq!(stage.editor.sheet.name, b"None", "Create opens blank");
    assert_eq!(stage.editor.character_points, 5);
    // Enter refuses (unspent points) and stays open; Esc closes the
    // refusal, and Esc again cancels.
    world.step(KeyCode::Enter);
    assert!(world.script_editor.as_deref().unwrap().refusal.is_some());
    world.step(KeyCode::Escape);
    assert!(world.script_editor.as_deref().unwrap().refusal.is_none());
    world.step(KeyCode::Escape);
    assert!(!world.script_editor_open());
    assert_eq!(world.host.world.player_sheet().unwrap(), &before);
    assert_eq!(world.host.world.state_hash(), hash);
    assert_eq!(result(&mut world), 0);
}

#[test]
fn a_script_editor_takes_presses_and_done_acts_on_release() {
    let dir = synthetic_corpus();
    let mut world = interactive(dir.path());
    ready(&mut world);
    call_editor(&mut world, 0);
    frame(&mut world, 100);
    let done = [EDITOR_DONE.x + 2, EDITOR_DONE.y + 2];
    // A right press is swallowed.
    assert!(world.click(done, true));
    assert!(world.release(Some(done), true));
    assert!(world.script_editor_open());
    // A left press and its release over Done.
    assert!(world.click(done, false));
    assert!(world.script_editor_open(), "Done acts on release");
    assert!(world.release(Some(done), false));
    assert!(!world.script_editor_open());
    assert_eq!(result(&mut world), 1);
}

#[test]
fn a_script_editor_closes_when_its_request_goes_and_the_bot_cancels_it() {
    let dir = synthetic_corpus();
    let mut world = interactive(dir.path());
    ready(&mut world);
    call_editor(&mut world, 0);
    frame(&mut world, 100);
    assert!(world.script_editor_open());
    // The bot sees a screen to close; Esc cancels it.
    let view = world.bot_view();
    assert_eq!(view.screen, BotScreen::Other);
    assert!(view.input_open);
    world.apply_bot(&BotAction::CloseScreen).unwrap();
    assert!(!world.script_editor_open());
    assert_eq!(result(&mut world), 0);
    // A request closed without the shell (as a load drops it) closes the
    // screen on the next frame.
    call_editor(&mut world, 0);
    frame(&mut world, 200);
    assert!(world.script_editor_open());
    world.host.close_character_editor(None).unwrap();
    frame(&mut world, 300);
    assert!(!world.script_editor_open());
}
