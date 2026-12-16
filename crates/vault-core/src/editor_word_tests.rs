//! SPEC-024a Revision 9: `mod_character_editor(mode)` through real synthetic
//! programs: the wait and the release with 1 (Done) or 0 (Cancel), the
//! sheet the editor opens on in each mode, the sheet written back, every
//! refusal with -1 and one diagnostic, the reader refusing while the editor
//! is open, and the request staying outside the state hash.
use crate::{
    CharacterSheet, GameProfile, WorldHost, WorldState,
    host_editor::EditorMode,
    host_mods::{ModGlobal, ModHook, ModSession, ScriptedMod},
    host_sfall_hooks::HOOK_CALCAPCOST,
    sfall::SfallValue,
    spec024_hook_tests::{script_in, set_up},
    spec024_tests::{
        Op::{self, I, S, W},
        diagnostics, run_as,
    },
    stats::StatContext,
    test_support::TestAssets,
    ui::editor,
};
use std::{collections::BTreeMap, sync::Arc};
use vault_vm::{RunOutcome, VmStatus, WordSet};

const EDITOR: u16 = 0x830b;
const SET_GLOBAL_VAR: u16 = 0x80c6;

/// A premade-like player: SPECIAL 6, three tags, one trait, no points left.
fn premade() -> CharacterSheet {
    let context = StatContext::default();
    let mut sheet = editor::blank_sheet(context);
    sheet.name = b"Courier".to_vec();
    sheet.base[..7].fill(6);
    sheet.tags = [0, 3, 8, -1];
    sheet.traits = [2, -1];
    sheet.remaining_creation = 0;
    sheet.recompute(context);
    sheet.heal(10000, context);
    sheet
}
fn host() -> WorldHost<TestAssets> {
    let world = WorldState::new(premade(), 1).unwrap();
    let assets = TestAssets {
        profile: GameProfile::Fallout2,
        ..TestAssets::all_art()
    };
    let mut host = WorldHost::new(world, assets);
    host.world.gvars = Some(vec![0; 100]);
    host.world.effects.clear();
    host
}
fn words() -> WordSet {
    WordSet::FALLOUT2.with_mods(true)
}
fn run(host: &mut WorldHost<TestAssets>, ops: &[Op], id: u32) -> crate::spec024_tests::Run {
    run_as(host, ops, &words(), id)
}
fn sheet(host: &WorldHost<TestAssets>) -> CharacterSheet {
    host.world.player_sheet().unwrap().clone()
}

#[test]
fn editor_word_opens_waits_and_done_writes_the_sheet_with_1() {
    let mut host = host();
    let hash = host.world.state_hash();
    let waiting = run(&mut host, &[I(0), W(EDITOR)], 40);
    assert_eq!(waiting.result, Ok(RunOutcome::Waiting));
    assert!(waiting.ints().is_empty(), "the result waits for the editor");
    assert_eq!(host.character_editor(), Some(EditorMode::Modify));
    // The open request is UI state: the world hashes as before.
    assert_eq!(host.world.state_hash(), hash);
    // Modify opens on the player's own sheet and points.
    let mut open = host.character_editor_start().unwrap();
    assert_eq!(open.sheet, sheet(&host));
    assert_eq!((open.character_points, open.tag_picks), (0, 0));
    // The program holds while the editor is open.
    let mut vm = waiting.vm;
    assert_eq!(vm.run(&mut host, 1000), Ok(RunOutcome::Waiting));
    host.programs.insert(vm.id, vm);
    // Strength 6 to 5 frees a point; Agility 6 to 7 spends it; a new name.
    assert!(open.decrement(0));
    assert!(open.increment(5));
    open.sheet.name = b"Six".to_vec();
    let done = open.done().unwrap();
    host.close_character_editor(Some(done.clone())).unwrap();
    assert!(host.character_editor().is_none());
    let now = sheet(&host);
    assert_eq!((now.base[0], now.base[5]), (5, 7));
    assert_eq!(now.name, b"Six");
    assert_eq!(now, done);
    let mut vm = host.programs.remove(&40).unwrap();
    assert!(!vm.status.contains(VmStatus::WAITING));
    assert_eq!(vm.run(&mut host, 1000), Ok(RunOutcome::FragmentEnd));
    assert_eq!(vm.value_stack.pop().unwrap().payload, 1);
    assert!(diagnostics(&mut host).is_empty());
    // With no editor open, closing does nothing.
    host.close_character_editor(None).unwrap();
}

#[test]
fn editor_word_cancel_keeps_the_player_and_gives_0() {
    let mut host = host();
    let before = sheet(&host);
    let hash = host.world.state_hash();
    let waiting = run(&mut host, &[I(1), W(EDITOR)], 41);
    assert_eq!(waiting.result, Ok(RunOutcome::Waiting));
    assert_eq!(host.character_editor(), Some(EditorMode::Create));
    // Create opens on the blank sheet: 5 points, 3 tag picks, no traits.
    let open = host.character_editor_start().unwrap();
    assert_eq!(open.sheet.name, b"None");
    assert_eq!((open.character_points, open.tag_picks), (5, 3));
    assert_eq!(open.sheet.traits, [-1, -1]);
    assert!(open.validate().is_err(), "unspent points refuse Done");
    host.programs.insert(41, waiting.vm);
    host.close_character_editor(None).unwrap();
    assert_eq!(sheet(&host), before);
    assert_eq!(host.world.state_hash(), hash);
    let mut vm = host.programs.remove(&41).unwrap();
    assert_eq!(vm.run(&mut host, 1000), Ok(RunOutcome::FragmentEnd));
    assert_eq!(vm.value_stack.pop().unwrap().payload, 0);
}

#[test]
fn editor_word_gives_minus_one_when_it_cannot_open() {
    let mut host = host();
    let ints = |host: &mut WorldHost<TestAssets>, ops: &[Op]| run(host, ops, 50).ints();
    let refused = |host: &mut WorldHost<TestAssets>, why: &str| {
        let lines = diagnostics(host);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("mod_character_editor: "), "{lines:?}");
        assert!(lines[0].contains(why), "{lines:?}");
    };
    // A mode other than 0 or 1.
    assert_eq!(ints(&mut host, &[I(2), W(EDITOR)]), [-1]);
    refused(&mut host, "mode 2 is not 0 or 1");
    // A failed operand: -1 and one diagnostic.
    assert_eq!(ints(&mut host, &[S(b"x"), W(EDITOR)]), [-1]);
    assert_eq!(diagnostics(&mut host).len(), 1);
    // A dialogue is open.
    host.world.dialogue.open = true;
    assert_eq!(ints(&mut host, &[I(0), W(EDITOR)]), [-1]);
    refused(&mut host, "another modal screen");
    host.world.dialogue.open = false;
    // Combat is running.
    host.world.combat = true;
    assert_eq!(ints(&mut host, &[I(0), W(EDITOR)]), [-1]);
    refused(&mut host, "combat is running");
    host.world.combat = false;
    assert!(host.character_editor().is_none());
    // An editor is already open: the second call is refused, and a reader
    // cannot open over it either.
    let first = run(&mut host, &[I(0), W(EDITOR)], 51);
    assert_eq!(first.result, Ok(RunOutcome::Waiting));
    assert_eq!(ints(&mut host, &[I(1), W(EDITOR)]), [-1]);
    refused(&mut host, "another modal screen");
    assert_eq!(host.character_editor(), Some(EditorMode::Modify));
    let reader = run(&mut host, &[S(b"cell_console"), I(0), W(0x8320)], 52);
    assert_eq!(reader.ints(), [-1]);
    assert!(host.open_reader().is_none());
    diagnostics(&mut host);
    // Leaving the map drops the request with its program.
    host.drop_character_editor();
    assert!(host.character_editor().is_none());
    assert!(host.character_editor_start().is_none());
}

#[test]
fn editor_word_in_session_setup_or_a_hook_member_gives_minus_one() {
    let mut host = host();
    let start = [I(10), I(0), W(EDITOR), W(SET_GLOBAL_VAR)];
    let member = [I(11), I(0), W(EDITOR), W(SET_GLOBAL_VAR)];
    let program = script_in(&words(), &[], &start, &[("member", &member[..])]);
    host.assets.programs.push(("ed.int".to_owned(), program));
    let scripted = ScriptedMod {
        id: "opening".into(),
        version: String::new(),
        manifest: 0,
        globals: vec![ModGlobal {
            file: "ed.int".into(),
            repeat: 0,
            kind: 0,
        }],
        hooks: vec![ModHook {
            hook: HOOK_CALCAPCOST,
            file: "ed.int".into(),
            procedure: "member".into(),
        }],
        defaults: BTreeMap::new(),
    };
    if let Some(gvars) = host.world.gvars.as_mut() {
        gvars[10] = 99;
        gvars[11] = 99;
    }
    host.enable_mod_scripts(Arc::new(ModSession::new(vec![scripted], true)));
    set_up(&mut host);
    let gvar =
        |host: &WorldHost<TestAssets>, index: usize| host.world.gvars.as_ref().unwrap()[index];
    assert_eq!(gvar(&host, 10), -1, "session setup cannot wait");
    let args: Vec<SfallValue> = [101, 0, 0, 5, 0].map(SfallValue::Int).to_vec();
    host.run_hook(HOOK_CALCAPCOST, args);
    assert_eq!(gvar(&host, 11), -1, "a hook member cannot wait");
    assert!(host.character_editor().is_none());
    let lines = diagnostics(&mut host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("cannot wait for it"))
            .count(),
        2,
        "{lines:?}"
    );
}

#[test]
fn editor_word_is_refused_at_load_without_manifest_scripting() {
    use vault_vm::IntProgram;
    let load = |set: &WordSet| {
        let mut bytes =
            vault_fixtures::state::program(&[], &[(b"body", EDITOR.to_be_bytes().to_vec())]);
        bytes.extend(0x8000u16.to_be_bytes());
        IntProgram::parse_in(&bytes, set, false).is_ok()
    };
    for set in [
        WordSet::FALLOUT1,
        WordSet::FALLOUT2,
        WordSet::FALLOUT2_SFALL,
    ] {
        assert!(!load(&set), "not scripted");
        assert!(load(&set.clone().with_mods(true)), "scripted");
    }
}
