//! Owner brief `docs/terminal-and-note-modal.md` (SPEC-024a Revision 7,
//! SPEC-020 Revision 7): the reader's grid, input, locks and results
//! (vectors A to C and §6's edge cases), the three words through real
//! synthetic programs, the launch checks over in-memory mod layers, and
//! the determinism rules (reader state is never saved or hashed). All data
//! is synthetic (`tests/fixtures/spec024a/reader.rs`).
use crate::{
    CharacterSheet, GameProfile, ObjectRef, WorldHost, WorldState,
    assets::{VfsWorldAssets, WorldAssets},
    host_mods::{ModGlobal, ModHook, ModSession, ScriptedMod},
    host_sfall_hooks::HOOK_CALCAPCOST,
    sfall::SfallValue,
    spec024_hook_tests::{script_in, set_up},
    spec024_tests::{
        Op::{self, I, S, W},
        diagnostics, run_as,
    },
    test_support::{TestAssets, patched},
    ui::reader::{
        self, COLUMNS, ReaderButton, ReaderData, ReaderError, ReaderKey, ReaderKind, ReaderOutcome,
        ReaderPhase, ReaderState, ReaderStyle, RegisteredReader, TextGrid,
    },
};
use std::{collections::BTreeMap, sync::Arc};
use vault_fixtures::reader as fixture;
use vault_formats::{
    ByteSource, MemoryDir, MemoryMount, MsgCatalog, Vfs,
    map::{ObjectDetail, ObjectState},
    pro::LockFlags,
    reader::ReaderDefinition,
};
use vault_vm::{IntProgram, RunOutcome, Vm, VmStatus, WordSet};

const OPEN: u16 = 0x8320;
const LAST: u16 = 0x8321;
const EXISTS: u16 = 0x8322;
const SET_GLOBAL_VAR: u16 = 0x80c6;

/// A nested terminal: `sys` opens a menu holding `sub1` (a menu holding
/// `deep`, which closes) and `leaf` (result 7); `log` shows a page.
const NESTED: &str = r#"kind = "terminal"
messages = "tc_term.msg"
header = 100
footer = 102
[[entry]]
id = "sys"
text = 200
action = "menu"
[[entry]]
id = "log"
text = 201
action = "page"
page = 300
[[entry]]
id = "sub1"
menu = "sys"
text = 200
action = "menu"
[[entry]]
id = "leaf"
menu = "sys"
text = 201
action = "result"
result = 7
[[entry]]
id = "deep"
menu = "sub1"
text = 200
action = "close"
"#;

/// Entries hidden by global 5 (shown at 2 or more); `c` sets it to 2.
const CONDITIONS: &str = r#"kind = "terminal"
messages = "tc_term.msg"
header = 100
header_lines = 2
footer = 102
[[entry]]
id = "a"
text = 200
action = "close"
[[entry]]
id = "b"
text = 201
condition_gvar = 5
condition_min = 2
action = "result"
result = 4
[[entry]]
id = "c"
text = 200
action = "set_gvar"
gvar = 5
value = 2
"#;

fn definition(text: &str) -> Arc<ReaderDefinition> {
    Arc::new(ReaderDefinition::parse(text).unwrap())
}
fn registered(id: &str, text: &str) -> RegisteredReader {
    RegisteredReader {
        id: id.to_owned(),
        owner: "Cell Block".to_owned(),
        file: format!("data/readers/{id}.toml"),
        definition: definition(text),
    }
}
/// Vector A's terminal (`cell_console`) and vector B's document
/// (`duty_log`), with both message files.
fn readers() -> Vec<(&'static str, String)> {
    vec![
        ("cell_console", fixture::TERMINAL_TOML.to_owned()),
        ("duty_log", fixture::DOCUMENT_TOML.to_owned()),
    ]
}
/// A Fallout 2 host with `readers` registered, the two message files and
/// 1000 campaign globals at 0.
fn host_with(readers: &[(&str, String)]) -> WorldHost<TestAssets> {
    let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let mut assets = TestAssets {
        profile: GameProfile::Fallout2,
        ..TestAssets::all_art()
    };
    assets.insert_messages("tc_term.msg", fixture::TC_TERM_MSG);
    assets.insert_messages("tc_docs.msg", fixture::TC_DOCS_MSG);
    for (id, text) in readers {
        assets
            .readers
            .insert((*id).to_owned(), registered(id, text));
    }
    let mut host = WorldHost::new(world, assets);
    host.world.gvars = Some(vec![0; 1000]);
    host.world.effects.clear();
    host
}
fn host() -> WorldHost<TestAssets> {
    host_with(&readers())
}
fn messages(host: &WorldHost<TestAssets>, file: &str) -> Arc<MsgCatalog> {
    host.assets.game_messages(file).unwrap()
}
/// Reader `text` over `file`, opened directly (the pure state machine).
fn open_text(
    host: &WorldHost<TestAssets>,
    text: &str,
    file: &str,
    object: ObjectRef,
) -> Result<ReaderState, ReaderError> {
    let data = ReaderData {
        id: "test".into(),
        definition: definition(text),
        messages: messages(host, file),
        object,
    };
    reader::open(&data, &host.world)
}
fn terminal(host: &WorldHost<TestAssets>, text: &str) -> ReaderState {
    open_text(host, text, "tc_term.msg", 0).unwrap()
}
fn document(host: &WorldHost<TestAssets>, text: &str) -> ReaderState {
    open_text(host, text, "tc_docs.msg", 0).unwrap()
}
fn key(host: &mut WorldHost<TestAssets>, state: &mut ReaderState, key: ReaderKey) -> ReaderOutcome {
    reader::input(state, key, &mut host.world)
}
fn click(column: u8, row: u8) -> ReaderKey {
    ReaderKey::Click {
        column,
        row,
        button: ReaderButton::Left,
    }
}
/// Every row of `grid`, trailing spaces dropped.
fn lines(grid: &TextGrid) -> Vec<String> {
    (0..reader::ROWS)
        .map(|row| String::from_utf8_lossy(grid.line(row)).into_owned())
        .collect()
}
/// 24 rows: `rows` at their indexes, the rest blank.
fn expect(rows: &[(usize, &str)]) -> Vec<String> {
    let mut all = vec![String::new(); reader::ROWS];
    for (row, text) in rows {
        all[*row] = (*text).to_owned();
    }
    all
}
fn gvar(host: &WorldHost<TestAssets>, index: usize) -> i32 {
    host.world.gvars.as_ref().unwrap()[index]
}
fn set_gvar(host: &mut WorldHost<TestAssets>, index: usize, value: i32) {
    host.world.gvars.as_mut().unwrap()[index] = value;
}
/// The player's effective skill `index` set to `value`.
fn set_skill(host: &mut WorldHost<TestAssets>, index: usize, value: i32) {
    let player = host.world.player;
    let context = host.world.context(player);
    let sheet = host
        .world
        .get_mut(player)
        .and_then(|object| object.character.as_mut())
        .expect("the player has a sheet");
    sheet.tags = [-1; 4];
    let now = sheet.skill(index, context);
    sheet.invested[index] += value - now;
    assert_eq!(sheet.skill(index, context), value, "the skill fixture");
}
/// A locked scenery door.
fn locked_door(host: &mut WorldHost<TestAssets>) -> ObjectRef {
    let prototype = patched(2, 0, &[(0, 0x0200_0078), (0x18, 0x800)], &[(0x28, b'A')]);
    let door = host.world.spawn(prototype, 2000, 0).unwrap();
    let object = host.world.get_mut(door).unwrap();
    object.raw.state = ObjectState::Other {
        word: 0,
        detail: ObjectDetail::Door(LockFlags(LockFlags::LOCKED.0)),
    };
    door
}
fn locked(host: &WorldHost<TestAssets>, door: ObjectRef) -> bool {
    host.world
        .get(door)
        .and_then(|object| object.lock())
        .is_some_and(|lock| lock.contains(LockFlags::LOCKED))
}
fn menu_a() -> Vec<String> {
    expect(&[
        (0, "SECURITY CONSOLE 7"),
        (1, "WELCOME, OPERATOR"),
        (3, "[1] Read duty log"),
        (4, "[2] Open cell door"),
        (23, "ESC: LOG OFF"),
    ])
}

// ---- Vector A -------------------------------------------------------------

#[test]
fn reader_vector_a_terminal_grid_on_open() {
    let host = host();
    let state = terminal(&host, fixture::TERMINAL_TOML);
    assert_eq!(state.kind, ReaderKind::Terminal);
    assert_eq!(state.style, ReaderStyle::Terminal);
    assert_eq!(state.phase, ReaderPhase::Menu);
    assert_eq!(lines(&state.grid), menu_a());
    // Rows not listed are 64 spaces.
    assert_eq!(state.grid.row(2), &[b' '; COLUMNS]);
    assert_eq!(state.grid.row(22), &[b' '; COLUMNS]);
    assert_eq!((state.selected, state.selected_row()), (0, Some(3)));
    assert_eq!(state.shown_entries(), 2);
}

#[test]
fn reader_vector_a_digit1_page_view_and_escape_back() {
    let mut host = host();
    let mut state = terminal(&host, fixture::TERMINAL_TOML);
    let menu = state.grid.clone();
    let outcome = key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!(outcome, ReaderOutcome::Chose);
    assert!(outcome.sound(), "a choice plays the button sound");
    assert_eq!(state.phase, ReaderPhase::Page);
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "SECURITY CONSOLE 7"),
            (1, "WELCOME, OPERATOR"),
            (3, "Day 1. Quiet."),
            (
                23,
                "                                                             1/1"
            ),
        ])
    );
    assert_eq!(state.last_entry(), Some("log"));
    let back = key(&mut host, &mut state, ReaderKey::Escape);
    assert_eq!(back, ReaderOutcome::Changed);
    assert!(!back.sound());
    assert_eq!(
        (state.phase, state.grid.clone()),
        (ReaderPhase::Menu, menu.clone())
    );
    // Enter goes back as Esc does.
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Enter),
        ReaderOutcome::Changed
    );
    assert_eq!(state.grid, menu);
}

#[test]
fn reader_vector_a_digit2_unlocks_the_object_and_closes_with_2() {
    let mut host = host();
    let door = locked_door(&mut host);
    assert!(locked(&host, door));
    let mut state = open_text(&host, fixture::TERMINAL_TOML, "tc_term.msg", door).unwrap();
    let outcome = key(&mut host, &mut state, ReaderKey::Digit(2));
    assert_eq!(
        outcome,
        ReaderOutcome::Closed {
            result: 2,
            chose: true
        }
    );
    assert!(outcome.sound());
    assert!(!locked(&host, door), "unlocked as obj_unlock does");
    assert_eq!(state.last_entry(), Some("door"));
}

// ---- Vector B -------------------------------------------------------------

#[test]
fn reader_vector_b_two_page_document() {
    let mut host = host();
    let mut state = document(&host, fixture::DOCUMENT_TOML);
    assert_eq!(state.kind, ReaderKind::Document);
    assert_eq!(state.style, ReaderStyle::Paper);
    assert_eq!(
        (state.phase, state.page, state.pages),
        (ReaderPhase::Page, 0, 2)
    );
    let indicator = expect(&[
        (0, "DUTY LOG"),
        (2, "Day 1. Quiet."),
        (
            23,
            "                                                             1/2",
        ),
    ]);
    assert_eq!(lines(&state.grid), indicator);
    assert_eq!(&state.grid.row(23)[61..], b"1/2", "columns 61-63");
    assert_eq!(state.indicator_columns(), Some(61..64));
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::PageDown),
        ReaderOutcome::Changed
    );
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "DUTY LOG"),
            (2, "Day 2. The door jammed."),
            (
                23,
                "                                                             2/2"
            ),
        ])
    );
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::PageDown),
        ReaderOutcome::Ignored,
        "no page past the last"
    );
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape),
        ReaderOutcome::Closed {
            result: 1,
            chose: false
        },
        "closed on its last page"
    );
    let mut state = document(&host, fixture::DOCUMENT_TOML);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape).closed(),
        Some(0),
        "closed earlier"
    );
    // Left, Right, PageUp and Enter turn pages too.
    let mut state = document(&host, fixture::DOCUMENT_TOML);
    key(&mut host, &mut state, ReaderKey::Right);
    assert_eq!(state.page, 1);
    key(&mut host, &mut state, ReaderKey::Left);
    assert_eq!(state.page, 0);
    key(&mut host, &mut state, ReaderKey::Enter);
    assert_eq!(state.page, 1);
    key(&mut host, &mut state, ReaderKey::PageUp);
    assert_eq!(state.page, 0);
}

// ---- Vector C -------------------------------------------------------------

#[test]
fn reader_vector_c_skill_lock_fails_on_41_and_opens_on_40() {
    let mut host = host();
    set_skill(&mut host, 12, 40);
    host.world.clock.ticks = 0;
    let locked_text = fixture::locked_terminal();
    let mut state = terminal(&host, &locked_text);
    assert_eq!(state.phase, ReaderPhase::Locked);
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "SECURITY CONSOLE 7"),
            (1, "WELCOME, OPERATOR"),
            (3, "ACCESS LOCKED"),
            (5, "[1] Use skill"),
            (6, "[2] Leave"),
            (23, "ESC: LOG OFF"),
        ])
    );
    assert_eq!(state.selected_row(), Some(5));
    host.world.rng.script(&[41]);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Digit(1)),
        ReaderOutcome::Chose
    );
    assert_eq!(gvar(&host, 640), 1, "margin -1 fails");
    assert_eq!(state.phase, ReaderPhase::Locked, "the locked screen stays");
    host.world.rng.script(&[40]);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert!(host.world.rng.unused_script().is_empty(), "one draw each");
    assert_eq!(state.phase, ReaderPhase::Menu);
    assert_eq!(lines(&state.grid), menu_a());
    assert_eq!(gvar(&host, 640), 1);
    // With the global at 3 on open, the lockout shows, and any key closes
    // with -2.
    set_gvar(&mut host, 640, 3);
    let mut state = terminal(&host, &locked_text);
    assert_eq!(state.phase, ReaderPhase::LockedOut);
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "SECURITY CONSOLE 7"),
            (1, "WELCOME, OPERATOR"),
            (3, "TERMINAL LOCKED OUT"),
            (23, "ESC: LOG OFF"),
        ])
    );
    let outcome = key(&mut host, &mut state, ReaderKey::Char(b'x'));
    assert_eq!(
        outcome,
        ReaderOutcome::Closed {
            result: -2,
            chose: false
        }
    );
    // Above `attempts` from a save is a lockout too.
    set_gvar(&mut host, 640, 9);
    let mut state = terminal(&host, &locked_text);
    assert_eq!(key(&mut host, &mut state, click(0, 0)).closed(), Some(-2));
}

#[test]
fn reader_lock_failures_count_to_a_lockout_and_a_critical_failure_spends_all() {
    let mut host = host();
    set_skill(&mut host, 12, 40);
    let text = fixture::locked_terminal().replace("unlocked_gvar = -1", "unlocked_gvar = 641");
    let mut state = terminal(&host, &text);
    for attempt in 1..=3 {
        host.world.rng.script(&[100]);
        key(&mut host, &mut state, ReaderKey::Enter);
        assert_eq!(gvar(&host, 640), attempt);
    }
    assert_eq!(state.phase, ReaderPhase::LockedOut, "at the limit");
    // A critical failure sets the count to `attempts`: past 864000 ticks a
    // failed roll draws again, and 1 is at most a tenth of the margin.
    set_gvar(&mut host, 640, 0);
    host.world.clock.ticks = 864_000;
    let mut state = terminal(&host, &text);
    host.world.rng.script(&[99, 1]);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!((gvar(&host, 640), state.phase), (3, ReaderPhase::LockedOut));
    // A success sets `unlocked_gvar`, and the next opening skips the lock.
    set_gvar(&mut host, 640, 0);
    host.world.clock.ticks = 0;
    let mut state = terminal(&host, &text);
    host.world.rng.script(&[1]);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!((gvar(&host, 641), state.phase), (1, ReaderPhase::Menu));
    assert_eq!(terminal(&host, &text).phase, ReaderPhase::Menu);
    // Leave: Digit 2, Down then Enter, a click on its row, or Esc.
    set_gvar(&mut host, 641, 0);
    for keys in [
        vec![ReaderKey::Digit(2)],
        vec![ReaderKey::Down, ReaderKey::Enter],
        vec![click(3, 6)],
    ] {
        let mut state = terminal(&host, &text);
        let outcomes: Vec<_> = keys
            .into_iter()
            .map(|input| key(&mut host, &mut state, input))
            .collect();
        assert_eq!(
            outcomes.last(),
            Some(&ReaderOutcome::Closed {
                result: 0,
                chose: true
            })
        );
    }
    let mut state = terminal(&host, &text);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape),
        ReaderOutcome::Closed {
            result: 0,
            chose: false
        }
    );
    // A click on the skill row uses it.
    let mut state = terminal(&host, &text);
    host.world.rng.script(&[1]);
    key(&mut host, &mut state, click(0, 5));
    assert_eq!(state.phase, ReaderPhase::Menu);
}

// ---- Passwords ------------------------------------------------------------

#[test]
fn reader_password_matches_after_case_folding_and_counts_failures() {
    let mut host = host();
    let text = fixture::password_terminal();
    let mut state = terminal(&host, &text);
    assert_eq!(state.phase, ReaderPhase::Password);
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "SECURITY CONSOLE 7"),
            (1, "WELCOME, OPERATOR"),
            (3, "ACCESS LOCKED"),
            (5, ">"),
            (23, "ESC: LOG OFF"),
        ])
    );
    for byte in b"kEsTrEx" {
        key(&mut host, &mut state, ReaderKey::Char(*byte));
    }
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Backspace),
        ReaderOutcome::Changed
    );
    key(&mut host, &mut state, ReaderKey::Char(b'L'));
    assert_eq!(state.password, b"kEsTrEL");
    assert_eq!(lines(&state.grid)[5], "> *******", "shown as *");
    let outcome = key(&mut host, &mut state, ReaderKey::Enter);
    assert_eq!(outcome, ReaderOutcome::Chose);
    assert_eq!(state.phase, ReaderPhase::Menu);
    assert_eq!(lines(&state.grid), menu_a());
    assert_eq!(gvar(&host, 640), 0);
    // Wrong passwords count; the third locks out.
    let mut state = terminal(&host, &text);
    for attempt in 1..=3 {
        for byte in b"nope" {
            key(&mut host, &mut state, ReaderKey::Char(*byte));
        }
        key(&mut host, &mut state, ReaderKey::Enter);
        assert_eq!(gvar(&host, 640), attempt);
        assert!(state.password.is_empty(), "the typed text clears");
    }
    assert_eq!(state.phase, ReaderPhase::LockedOut);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Enter).closed(),
        Some(-2)
    );
    // At most 16 bytes; a digit key types its digit; bytes outside 0x20 to
    // 0x7E do nothing; Esc leaves with 0.
    set_gvar(&mut host, 640, 0);
    let mut state = terminal(&host, &text);
    for _ in 0..20 {
        key(&mut host, &mut state, ReaderKey::Digit(3));
    }
    assert_eq!(state.password, b"3333333333333333");
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Char(b'a')),
        ReaderOutcome::Ignored
    );
    for _ in 0..16 {
        key(&mut host, &mut state, ReaderKey::Backspace);
    }
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Char(0x7f)),
        ReaderOutcome::Ignored
    );
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape).closed(),
        Some(0)
    );
}

#[test]
fn reader_lock_then_password_sets_unlocked_after_both() {
    let mut host = host();
    set_skill(&mut host, 12, 40);
    let text = fixture::locked_terminal()
        .replace("password = -1", "password = 120")
        .replace("unlocked_gvar = -1", "unlocked_gvar = 641");
    let mut state = terminal(&host, &text);
    host.world.rng.script(&[1]);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!(state.phase, ReaderPhase::Password);
    assert_eq!(gvar(&host, 641), 0, "not yet unlocked");
    for byte in b"KESTREL" {
        key(&mut host, &mut state, ReaderKey::Char(*byte));
    }
    key(&mut host, &mut state, ReaderKey::Enter);
    assert_eq!((state.phase, gvar(&host, 641)), (ReaderPhase::Menu, 1));
    assert_eq!(terminal(&host, &text).phase, ReaderPhase::Menu);
}

// ---- Menus ----------------------------------------------------------------

#[test]
fn reader_nested_menus_and_escape_levels() {
    let mut host = host();
    let mut state = terminal(&host, NESTED);
    let top = expect(&[
        (0, "SECURITY CONSOLE 7"),
        (2, "[1] Read duty log"),
        (3, "[2] Open cell door"),
        (23, "ESC: LOG OFF"),
    ]);
    assert_eq!(lines(&state.grid), top);
    assert_eq!(state.selected_row(), Some(2), "header_lines defaults to 1");
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!(state.menu, "sys");
    assert_eq!(lines(&state.grid), top, "sub1 and leaf use the same texts");
    key(&mut host, &mut state, ReaderKey::Down);
    assert_eq!(state.selected, 1);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Down),
        ReaderOutcome::Ignored
    );
    key(&mut host, &mut state, ReaderKey::Up);
    key(&mut host, &mut state, ReaderKey::Enter);
    assert_eq!(state.menu, "sub1");
    assert_eq!(lines(&state.grid)[2], "[1] Read duty log");
    assert_eq!(lines(&state.grid)[3], "");
    // Esc goes back one level at a time, with the left menu's entry
    // selected, and closes from the top menu.
    key(&mut host, &mut state, ReaderKey::Escape);
    assert_eq!((state.menu.as_str(), state.selected), ("sys", 0));
    key(&mut host, &mut state, ReaderKey::Escape);
    assert_eq!((state.menu.as_str(), state.selected), ("", 0));
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape),
        ReaderOutcome::Closed {
            result: 0,
            chose: false
        }
    );
    // `result` closes with its value, `close` with 0.
    let mut state = terminal(&host, NESTED);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Digit(2)),
        ReaderOutcome::Closed {
            result: 7,
            chose: true
        }
    );
    assert_eq!(state.last_entry(), Some("leaf"));
    let mut state = terminal(&host, NESTED);
    for digit in [1, 1, 1] {
        key(&mut host, &mut state, ReaderKey::Digit(digit));
    }
    assert_eq!(state.last_entry(), Some("deep"));
    let mut state = terminal(&host, NESTED);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Digit(1)),
        ReaderOutcome::Closed {
            result: 0,
            chose: true
        }
    );
    // A digit past the shown entries does nothing.
    let mut state = terminal(&host, NESTED);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Digit(3)),
        ReaderOutcome::Ignored
    );
}

#[test]
fn reader_conditions_hide_and_renumber_and_set_gvar_stays() {
    let mut host = host();
    let mut state = terminal(&host, CONDITIONS);
    assert_eq!(lines(&state.grid)[3], "[1] Read duty log");
    assert_eq!(lines(&state.grid)[4], "[2] Read duty log", "c is second");
    assert_eq!(lines(&state.grid)[5], "");
    let outcome = key(&mut host, &mut state, ReaderKey::Digit(2));
    assert_eq!(outcome, ReaderOutcome::Chose, "set_gvar stays");
    assert_eq!(gvar(&host, 5), 2);
    assert_eq!(state.phase, ReaderPhase::Menu);
    assert_eq!(lines(&state.grid)[3], "[1] Read duty log");
    assert_eq!(lines(&state.grid)[4], "[2] Open cell door", "b shows now");
    assert_eq!(lines(&state.grid)[5], "[3] Read duty log");
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Digit(2)).closed(),
        Some(4)
    );
    // Every entry hidden: only the header and the footer; Esc still works.
    let hidden = CONDITIONS
        .replace("id = \"a\"\n", "id = \"a\"\ncondition_gvar = 6\n")
        .replace("id = \"c\"\n", "id = \"c\"\ncondition_gvar = 6\n");
    set_gvar(&mut host, 5, 0);
    let mut state = terminal(&host, &hidden);
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "SECURITY CONSOLE 7"),
            (1, "WELCOME, OPERATOR"),
            (23, "ESC: LOG OFF"),
        ])
    );
    assert_eq!(state.selected_row(), None);
    for input in [
        ReaderKey::Enter,
        ReaderKey::Digit(1),
        ReaderKey::Down,
        click(0, 3),
    ] {
        assert_eq!(key(&mut host, &mut state, input), ReaderOutcome::Ignored);
    }
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape).closed(),
        Some(0)
    );
}

#[test]
fn reader_unlock_with_a_null_object_is_a_diagnostic_and_closes() {
    let mut host = host();
    let mut state = terminal(&host, fixture::TERMINAL_TOML);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Digit(2)),
        ReaderOutcome::Closed {
            result: 2,
            chose: true
        }
    );
    let lines = diagnostics(&mut host);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("unlock has no object"), "{lines:?}");
}

// ---- Documents ------------------------------------------------------------

#[test]
fn reader_take_a_copy_sets_the_global_and_closes_with_2() {
    let mut host = host();
    let text = fixture::copying_document(77);
    let mut state = document(&host, &text);
    assert!(!state.copy_offered());
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Char(b'c')),
        ReaderOutcome::Ignored,
        "only on the last page"
    );
    assert!(!lines(&state.grid)[23].starts_with("[C]"));
    key(&mut host, &mut state, ReaderKey::PageDown);
    assert!(state.copy_offered());
    assert_eq!(
        lines(&state.grid)[23],
        "[C]                                                          2/2"
    );
    let outcome = key(&mut host, &mut state, ReaderKey::Char(b'C'));
    assert_eq!(
        outcome,
        ReaderOutcome::Closed {
            result: 2,
            chose: true
        }
    );
    assert_eq!(gvar(&host, 77), 1);
    // A click on `[C]` takes a copy as well; without `copy_gvar` there is
    // no choice.
    set_gvar(&mut host, 77, 0);
    let mut state = document(&host, &text);
    key(&mut host, &mut state, ReaderKey::PageDown);
    assert_eq!(key(&mut host, &mut state, click(1, 23)).closed(), Some(2));
    assert_eq!(gvar(&host, 77), 1);
    let mut state = document(&host, fixture::DOCUMENT_TOML);
    key(&mut host, &mut state, ReaderKey::PageDown);
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Char(b'c')),
        ReaderOutcome::Ignored
    );
}

/// A document over `records` (ids from 1000) titled `T`.
fn records_document(host: &mut WorldHost<TestAssets>, records: &[&[u8]]) -> ReaderState {
    let mut text = b"{900}{}{T}\n".to_vec();
    for (offset, record) in records.iter().enumerate() {
        text.extend(format!("{{{}}}{{}}{{", 1000 + offset).into_bytes());
        text.extend(*record);
        text.extend(b"}\n");
    }
    host.assets.insert_messages("records.msg", &text);
    open_text(
        host,
        &fixture::DOCUMENT_TOML.replace("tc_docs.msg", "records.msg"),
        "records.msg",
        0,
    )
    .unwrap()
}

#[test]
fn reader_wrapping_words_of_64_and_65_bytes_and_paragraphs() {
    let mut host = host();
    let a64 = vec![b'A'; 64];
    let b65 = vec![b'B'; 65];
    let mut words = b"one two ".repeat(8);
    words.extend(b"three");
    let state = records_document(
        &mut host,
        &[&a64, &b65, b"**END-PAR**", &words, b"**END-DISK**"],
    );
    let grid = lines(&state.grid);
    assert_eq!(grid[2], "A".repeat(64), "a 64-byte word fills one row");
    assert_eq!(grid[3], "B".repeat(64), "a 65-byte word is cut at 64");
    assert_eq!(grid[4], "B");
    assert_eq!(grid[5], "", "**END-PAR** is one blank row");
    // 69 bytes wrap at the last space within 64 columns.
    assert_eq!(grid[6], "one two ".repeat(8).trim_end());
    assert_eq!(grid[7], "three");
    assert_eq!(reader::wrap(b""), [Vec::<u8>::new()]);
    assert_eq!(reader::wrap(&a64).len(), 1);
    assert_eq!(reader::wrap(&[b' '; 70]).len(), 2);
}

#[test]
fn reader_body_pages_fill_20_rows_and_absent_ids_show_the_placeholder() {
    let mut host = host();
    let lines_25: Vec<Vec<u8>> = (0..25).map(|n| format!("line {n}").into_bytes()).collect();
    let mut records: Vec<&[u8]> = lines_25.iter().map(Vec::as_slice).collect();
    records.push(b"**END-DISK**");
    let mut state = records_document(&mut host, &records);
    assert_eq!(state.pages, 2, "rows 2-21 hold 20 rows");
    assert_eq!(lines(&state.grid)[21], "line 19");
    key(&mut host, &mut state, ReaderKey::PageDown);
    assert_eq!(lines(&state.grid)[2], "line 20");
    assert_eq!(lines(&state.grid)[6], "line 24");
    // An absent id inside the window shows `Error` and does not stop.
    host.assets.insert_messages(
        "gap.msg",
        b"{900}{}{T}\n{1000}{}{one}\n{1002}{}{three}\n{1003}{}{**END-DISK**}\n",
    );
    let state = open_text(
        &host,
        &fixture::DOCUMENT_TOML.replace("tc_docs.msg", "gap.msg"),
        "gap.msg",
        0,
    )
    .unwrap();
    assert_eq!(&lines(&state.grid)[2..5], ["one", "Error", "three"]);
    // Without `**END-DISK**` the window stops after 500 ids.
    host.assets.insert_messages("open.msg", b"{900}{}{T}\n");
    let state = open_text(
        &host,
        &fixture::DOCUMENT_TOML.replace("tc_docs.msg", "open.msg"),
        "open.msg",
        0,
    )
    .unwrap();
    assert_eq!(state.pages, 25, "500 placeholder rows, 20 a page");
}

#[test]
fn reader_empty_document_is_one_page_with_the_title() {
    let mut host = host();
    let mut state = records_document(&mut host, &[b"**END-DISK**"]);
    assert_eq!((state.page, state.pages), (0, 1));
    assert_eq!(
        lines(&state.grid),
        expect(&[
            (0, "T"),
            (
                23,
                "                                                             1/1"
            )
        ])
    );
    assert_eq!(
        key(&mut host, &mut state, ReaderKey::Escape).closed(),
        Some(1)
    );
    // `**END-PAGE**` at the start of a page makes no empty page.
    let state = records_document(
        &mut host,
        &[
            b"**END-PAGE**",
            b"x",
            b"**END-PAGE**",
            b"**END-PAGE**",
            b"y",
            b"**END-DISK**",
        ],
    );
    assert_eq!(state.pages, 2);
}

// ---- Pointer ----------------------------------------------------------------

#[test]
fn reader_mouse_cells_choose_turn_pages_and_right_click_is_escape() {
    let mut host = host();
    let mut state = terminal(&host, fixture::TERMINAL_TOML);
    assert_eq!(
        key(&mut host, &mut state, click(10, 2)),
        ReaderOutcome::Ignored
    );
    assert_eq!(
        key(&mut host, &mut state, click(10, 3)),
        ReaderOutcome::Chose
    );
    assert_eq!(state.phase, ReaderPhase::Page);
    let right = ReaderKey::Click {
        column: 0,
        row: 0,
        button: ReaderButton::Right,
    };
    assert_eq!(key(&mut host, &mut state, right), ReaderOutcome::Changed);
    assert_eq!(state.phase, ReaderPhase::Menu);
    assert_eq!(key(&mut host, &mut state, click(63, 4)).closed(), Some(2));
    let mut state = terminal(&host, fixture::TERMINAL_TOML);
    assert_eq!(key(&mut host, &mut state, right).closed(), Some(0));
    // The page indicator's halves.
    let mut state = document(&host, fixture::DOCUMENT_TOML);
    assert_eq!(
        key(&mut host, &mut state, click(60, 23)),
        ReaderOutcome::Ignored
    );
    assert_eq!(
        key(&mut host, &mut state, click(63, 23)),
        ReaderOutcome::Changed
    );
    assert_eq!(state.page, 1);
    assert_eq!(
        key(&mut host, &mut state, click(62, 23)),
        ReaderOutcome::Ignored
    );
    assert_eq!(
        key(&mut host, &mut state, click(61, 23)),
        ReaderOutcome::Changed
    );
    assert_eq!(state.page, 0);
    assert_eq!(key(&mut host, &mut state, right).closed(), Some(0));
}

#[test]
fn reader_globals_outside_the_campaign_refuse_the_open() {
    let mut host = host();
    host.world.gvars = Some(vec![0; 100]);
    let error = open_text(&host, &fixture::copying_document(200), "tc_docs.msg", 0).unwrap_err();
    assert_eq!(
        error,
        ReaderError::Global {
            key: "copy_gvar",
            global: 200,
            count: 100
        }
    );
    assert!(open_text(&host, &fixture::copying_document(99), "tc_docs.msg", 0).is_ok());
}

// ---- The words, through programs -----------------------------------------

fn words() -> WordSet {
    WordSet::FALLOUT2.with_mods(true)
}
fn run(host: &mut WorldHost<TestAssets>, ops: &[Op], id: u32) -> crate::spec024_tests::Run {
    run_as(host, ops, &words(), id)
}

#[test]
fn reader_words_open_wait_resume_and_report_the_last_entry() {
    let mut host = host();
    let door = locked_door(&mut host);
    let open_ops = [S(b"cell_console"), I(door as i32), W(OPEN)];
    let waiting = run(&mut host, &open_ops, 50);
    assert_eq!(waiting.result, Ok(RunOutcome::Waiting));
    assert!(waiting.ints().is_empty(), "the result waits for the reader");
    let shown = host.open_reader().expect("the reader is open");
    assert_eq!(lines(&shown.grid), menu_a());
    assert_eq!(shown.object(), door);
    // The program holds while the reader is open.
    let mut vm = waiting.vm;
    assert_eq!(vm.run(&mut host, 1000), Ok(RunOutcome::Waiting));
    host.programs.insert(vm.id, vm);
    assert_eq!(
        host.reader_input(ReaderKey::Digit(1)).unwrap(),
        ReaderOutcome::Chose
    );
    host.reader_input(ReaderKey::Escape).unwrap();
    let closed = host.reader_input(ReaderKey::Digit(2)).unwrap();
    assert_eq!(closed.closed(), Some(2));
    assert!(host.open_reader().is_none());
    assert!(!locked(&host, door));
    let mut vm = host.programs.remove(&50).unwrap();
    assert!(!vm.status.contains(VmStatus::WAITING));
    assert_eq!(vm.run(&mut host, 1000), Ok(RunOutcome::FragmentEnd));
    assert_eq!(vm.value_stack.pop().unwrap().payload, 2);
    // `mod_reader_last` gives `door`; with no reader open, input does
    // nothing.
    let last = run(&mut host, &[W(LAST)], 51);
    assert_eq!(last.text(), b"door");
    assert_eq!(host.last_reader_entry(), b"door");
    assert_eq!(
        host.reader_input(ReaderKey::Enter).unwrap(),
        ReaderOutcome::Ignored
    );
    // `mod_reader_exists`.
    assert_eq!(
        run(&mut host, &[S(b"cell_console"), W(EXISTS)], 52).ints(),
        [1]
    );
    assert_eq!(run(&mut host, &[S(b"duty_log"), W(EXISTS)], 52).ints(), [1]);
    assert_eq!(
        run(&mut host, &[S(b"Cell_Console"), W(EXISTS)], 52).ints(),
        [0]
    );
    assert_eq!(
        run(&mut host, &[I(3), W(EXISTS)], 52).ints(),
        [0],
        "failed operand"
    );
    // A document gives no entry: `mod_reader_last` is "" after it.
    let waiting = run(&mut host, &[S(b"duty_log"), I(0), W(OPEN)], 53);
    host.programs.insert(53, waiting.vm);
    assert_eq!(
        host.reader_input(ReaderKey::Escape).unwrap().closed(),
        Some(0)
    );
    assert_eq!(run(&mut host, &[W(LAST)], 54).text(), b"");
}

#[test]
fn reader_open_gives_minus_one_when_it_cannot_open() {
    let mut host = host();
    let ints = |host: &mut WorldHost<TestAssets>, ops: &[Op]| run(host, ops, 60).ints();
    // Not registered.
    assert_eq!(ints(&mut host, &[S(b"nowhere"), I(0), W(OPEN)]), [-1]);
    let lines = diagnostics(&mut host);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("no enabled layer registers"), "{lines:?}");
    // A failed operand: no effect, a diagnostic, and -1.
    assert_eq!(ints(&mut host, &[I(4), I(0), W(OPEN)]), [-1]);
    assert_eq!(diagnostics(&mut host).len(), 1);
    assert!(host.open_reader().is_none());
    // Another modal screen: a dialogue, or a reader already open.
    host.world.dialogue.open = true;
    assert_eq!(ints(&mut host, &[S(b"cell_console"), I(0), W(OPEN)]), [-1]);
    assert!(diagnostics(&mut host)[0].contains("another modal screen"));
    host.world.dialogue.open = false;
    let first = run(&mut host, &[S(b"cell_console"), I(0), W(OPEN)], 61);
    assert_eq!(first.result, Ok(RunOutcome::Waiting));
    assert_eq!(ints(&mut host, &[S(b"duty_log"), I(0), W(OPEN)]), [-1]);
    assert!(diagnostics(&mut host)[0].contains("another modal screen"));
    assert_eq!(host.open_reader().unwrap().id, "cell_console");
    // A global outside the campaign's count.
    let mut host = host_with(&[("copy", fixture::copying_document(5000))]);
    assert_eq!(ints(&mut host, &[S(b"copy"), I(0), W(OPEN)]), [-1]);
    assert!(diagnostics(&mut host)[0].contains("outside the campaign's 1000 variables"));
}

#[test]
fn reader_open_in_session_setup_or_a_hook_member_gives_minus_one() {
    let mut host = host();
    // A global script's `start` runs in setup; a hook member on
    // `HOOK_CALCAPCOST` runs in a chain. Each stores the pushed value.
    let start = [I(10), S(b"cell_console"), I(0), W(OPEN), W(SET_GLOBAL_VAR)];
    let member = [I(11), S(b"cell_console"), I(0), W(OPEN), W(SET_GLOBAL_VAR)];
    let program = script_in(
        &words(),
        &[b"cell_console"],
        &start,
        &[("member", &member[..])],
    );
    host.assets.programs.push(("rd.int".to_owned(), program));
    let scripted = ScriptedMod {
        id: "cell-block".into(),
        version: String::new(),
        manifest: 0,
        globals: vec![ModGlobal {
            file: "rd.int".into(),
            repeat: 0,
            kind: 0,
        }],
        hooks: vec![ModHook {
            hook: HOOK_CALCAPCOST,
            file: "rd.int".into(),
            procedure: "member".into(),
        }],
        defaults: BTreeMap::new(),
    };
    set_gvar(&mut host, 10, 99);
    set_gvar(&mut host, 11, 99);
    host.enable_mod_scripts(Arc::new(ModSession::new(vec![scripted], true)));
    set_up(&mut host);
    assert_eq!(gvar(&host, 10), -1, "session setup cannot wait");
    let args: Vec<SfallValue> = [101, 0, 0, 5, 0].map(SfallValue::Int).to_vec();
    host.run_hook(HOOK_CALCAPCOST, args);
    assert_eq!(gvar(&host, 11), -1, "a hook member cannot wait");
    assert!(host.open_reader().is_none());
    let lines = diagnostics(&mut host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("cannot wait for a reader"))
            .count(),
        2,
        "{lines:?}"
    );
}

#[test]
fn reader_opening_fixture_program_stores_the_result() {
    let mut host = host();
    let program = IntProgram::parse_in(
        &fixture::opening_program(b"cell_console", 7),
        &words(),
        false,
    )
    .unwrap();
    let mut vm = Vm::new(program);
    vm.id = 70;
    vm.intern(b"").unwrap();
    assert_eq!(host.run_vm(&mut vm), Ok(RunOutcome::Ended));
    let procedure = vm.program.find_procedure(b"use_p_proc", true).unwrap();
    vm.prepare_host_call(procedure, true).unwrap();
    assert_eq!(host.run_vm(&mut vm), Ok(RunOutcome::Waiting));
    host.programs.insert(70, vm);
    assert!(host.open_reader().is_some());
    assert_eq!(
        host.reader_input(ReaderKey::Digit(2)).unwrap().closed(),
        Some(2)
    );
    let mut vm = host.programs.remove(&70).unwrap();
    host.run_vm(&mut vm).unwrap();
    assert_eq!(gvar(&host, 7), 2, "set_global_var(7, mod_reader_open(..))");
}

#[test]
fn reader_words_are_refused_at_load_without_manifest_scripting() {
    let load = |word: u16, set: &WordSet| {
        let mut bytes =
            crate::fixture_state::program(&[], &[(b"body", word.to_be_bytes().to_vec())]);
        bytes.extend(0x8000u16.to_be_bytes());
        IntProgram::parse_in(&bytes, set, false).is_ok()
    };
    for set in [
        WordSet::FALLOUT1,
        WordSet::FALLOUT2,
        WordSet::FALLOUT2_SFALL,
    ] {
        for word in [OPEN, LAST, EXISTS] {
            assert!(!load(word, &set), "{word:#06x}: not scripted");
            assert!(load(word, &set.clone().with_mods(true)), "{word:#06x}");
        }
        for word in [0x8315, 0x831f, 0x8323, 0x83ff] {
            assert!(!load(word, &set.clone().with_mods(true)), "{word:#06x}");
        }
    }
    assert!(
        IntProgram::parse_in(
            &fixture::opening_program(b"cell_console", 7),
            &WordSet::FALLOUT2,
            false
        )
        .is_err(),
        "the opening script needs a scripted session"
    );
}

// ---- Missing files, setup lines, launch checks ----------------------------

#[test]
fn reader_missing_message_file_shows_the_placeholder_with_one_diagnostic() {
    let mut host = host_with(&[(
        "lost",
        fixture::TERMINAL_TOML.replace("tc_term.msg", "lost.msg"),
    )]);
    for id in [80, 81] {
        let waiting = run(&mut host, &[S(b"lost"), I(0), W(OPEN)], id);
        assert_eq!(waiting.result, Ok(RunOutcome::Waiting));
        let shown = host.open_reader().unwrap();
        assert_eq!(
            lines(&shown.grid),
            expect(&[
                (0, "Error"),
                (1, "Error"),
                (3, "[1] Error"),
                (4, "[2] Error"),
                (23, "Error"),
            ])
        );
        host.programs.insert(id, waiting.vm);
        host.reader_input(ReaderKey::Escape).unwrap();
    }
    let lines = diagnostics(&mut host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("lost.msg"))
            .count(),
        1,
        "once per reader: {lines:?}"
    );
}

fn empty_session(host: &mut WorldHost<TestAssets>) {
    host.enable_mod_scripts(Arc::new(ModSession::new(Vec::new(), true)));
    set_up(host);
}

#[test]
fn reader_setup_checks_globals_and_notes_fallout1_copies_once() {
    // Under fallout1 a copying document gets one line at setup.
    let mut host = host_with(&[
        ("copy", fixture::copying_document(77)),
        ("plain", fixture::DOCUMENT_TOML.to_owned()),
    ]);
    host.assets.profile = GameProfile::Fallout1;
    empty_session(&mut host);
    let lines = diagnostics(&mut host);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("readers copy: under fallout1"),
        "{lines:?}"
    );
    host.sfall_setup_owed();
    set_up(&mut host);
    assert!(diagnostics(&mut host).is_empty(), "once per session");
    // A global outside the count: `check_readers` stops the launch, and
    // setup writes the same message.
    let mut host = host_with(&[("copy", fixture::copying_document(77))]);
    host.world.gvars = Some(vec![0; 50]);
    let error = host.check_readers().unwrap_err().to_string();
    assert!(
        error.contains(
            "mod registration: \"Cell Block\": [[readers]] copy: data/readers/copy.toml: \
             `copy_gvar` names global 77, outside the campaign's 50 variables"
        ),
        "{error}"
    );
    empty_session(&mut host);
    assert_eq!(diagnostics(&mut host), [error]);
    host.world.gvars = Some(vec![0; 78]);
    assert!(host.check_readers().is_ok());
}

#[test]
fn reader_session_without_readers_is_unchanged() {
    // No reader rows: no setup line, no open reader, and the same hashes.
    let mut plain = host_with(&[]);
    let mut with = host();
    let before = plain.world.state_hash();
    assert_eq!(with.world.state_hash(), before);
    empty_session(&mut plain);
    empty_session(&mut with);
    assert!(diagnostics(&mut plain).is_empty());
    assert!(diagnostics(&mut with).is_empty());
    assert!(plain.check_readers().is_ok());
    assert!(plain.open_reader().is_none() && plain.last_reader_entry().is_empty());
    assert_eq!(plain.world.state_hash(), with.world.state_hash());
}

#[test]
fn reader_state_is_outside_the_hashes_and_only_named_globals_change_them() {
    let mut host = host();
    host.world.rng = crate::ParkMiller::seeded(5).unwrap();
    let (state0, combat0, snapshot0) = (
        host.world.state_hash(),
        host.world.combat_hash(),
        host.world.state_snapshot(),
    );
    // Opening, moving, paging and leaving change nothing covered.
    let waiting = run(&mut host, &[S(b"cell_console"), I(0), W(OPEN)], 90);
    host.programs.insert(90, waiting.vm);
    for input in [
        ReaderKey::Down,
        ReaderKey::Up,
        ReaderKey::Digit(1),
        ReaderKey::Escape,
    ] {
        host.reader_input(input).unwrap();
        assert_eq!(host.world.state_hash(), state0, "{input:?}");
    }
    host.reader_input(ReaderKey::Escape).unwrap();
    host.programs.remove(&90);
    assert_eq!(
        (host.world.state_hash(), host.world.combat_hash()),
        (state0, combat0)
    );
    // A set_gvar entry changes exactly that global.
    let mut state = terminal(&host, CONDITIONS);
    key(&mut host, &mut state, ReaderKey::Digit(2));
    let mut snapshot = host.world.state_snapshot();
    assert_ne!(snapshot, snapshot0);
    snapshot.gvars.as_mut().unwrap()[5] = 0;
    assert_eq!(snapshot, snapshot0, "only global 5 differs");
    // The lock's check draws from the shared generator.
    set_skill(&mut host, 12, 40);
    host.world.rng = crate::ParkMiller::seeded(5).unwrap();
    let mut state = terminal(&host, &fixture::locked_terminal());
    let rng0 = host.world.rng.state().clone();
    key(&mut host, &mut state, ReaderKey::Down);
    assert_eq!(host.world.rng.state(), &rng0, "moving draws nothing");
    key(&mut host, &mut state, ReaderKey::Up);
    key(&mut host, &mut state, ReaderKey::Digit(1));
    assert_ne!(host.world.rng.state(), &rng0, "the check drew");
}

/// A save made before and after a reader differs only through the globals
/// the reader's data names.
#[test]
fn reader_slot_images_differ_only_through_named_globals() {
    use vault_fixtures::campaign::{self, Edition};
    let dir = tempfile::tempdir().unwrap();
    vault_fixtures::state::write_corpus(dir.path());
    campaign::write_campaign(dir.path(), Edition::Fallout1);
    let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let mut live = WorldHost::new(world, crate::test_support::dir_assets(dir.path()));
    live.load_campaign().unwrap();
    live.load_map(&campaign::start(Edition::Fallout1)).unwrap();
    let count = live.world.gvars.as_ref().unwrap().len();
    assert!(count > 5, "the synthetic campaign has globals");
    let image = |host: &mut WorldHost<VfsWorldAssets>| {
        host.slot_image(&crate::host_save::SaveInfo::default())
            .unwrap()
            .files()
            .to_vec()
    };
    let before = image(&mut live);
    assert_eq!(image(&mut live), before, "a slot image is reproducible");
    let messages = Arc::new(MsgCatalog::parse(fixture::TC_TERM_MSG).unwrap());
    let open = |text: &str| ReaderData {
        id: "test".into(),
        definition: definition(text),
        messages: messages.clone(),
        object: 0,
    };
    let mut state = reader::open(&open(fixture::TERMINAL_TOML), &live.world).unwrap();
    for input in [
        ReaderKey::Digit(1),
        ReaderKey::PageDown,
        ReaderKey::Escape,
        ReaderKey::Down,
    ] {
        reader::input(&mut state, input, &mut live.world);
    }
    assert_eq!(image(&mut live), before, "using a reader saves nothing");
    let old = live.world.gvars.as_ref().unwrap()[5];
    let mut state = reader::open(&open(CONDITIONS), &live.world).unwrap();
    reader::input(&mut state, ReaderKey::Digit(2), &mut live.world);
    assert_eq!(live.world.gvars.as_ref().unwrap()[5], 2);
    if old != 2 {
        assert_ne!(image(&mut live), before, "the global is saved");
    }
    live.world.gvars.as_mut().unwrap()[5] = old;
    assert_eq!(image(&mut live), before, "and nothing else");
}

// ---- Launch checks over in-memory layers -----------------------------------

/// A layer's files: (path, bytes).
type Files = Vec<(String, Vec<u8>)>;

fn tree(files: &[(String, Vec<u8>)]) -> MemoryDir {
    MemoryDir::new(
        files
            .iter()
            .map(|(path, bytes)| (path.clone(), ByteSource::new(bytes.clone()).unwrap())),
    )
    .unwrap()
}
/// A launch over an empty base and `layers` (name, files), lowest first.
fn launch(layers: &[(&str, Files)]) -> Result<VfsWorldAssets, String> {
    let vfs: Arc<dyn Vfs> = Arc::new(
        MemoryMount {
            loose: Some(tree(&[("readme.txt".to_owned(), b"base".to_vec())])),
            layers: layers
                .iter()
                .map(|(name, files)| (format!("mods/{name}"), tree(files)))
                .collect(),
            ..Default::default()
        }
        .mount()
        .unwrap(),
    );
    VfsWorldAssets::new(vfs, "english").map_err(|error| error.to_string())
}

#[test]
fn reader_launch_loads_registered_readers_from_the_layers() {
    let assets = launch(&[("cell", fixture::layer_files("english"))]).unwrap();
    assert_eq!(assets.reader_ids(), ["cell_console", "duty_log"]);
    let console = assets.reader("cell_console").unwrap();
    assert_eq!(console.owner, "Cell Block");
    assert_eq!(console.file, "data/readers/cell_console.toml");
    assert_eq!(console.definition.entries.len(), 2);
    assert!(assets.reader("Cell_Console").is_none());
    let catalog = assets.game_messages(&console.definition.messages).unwrap();
    assert_eq!(catalog.get(100).unwrap().text, b"SECURITY CONSOLE 7");
    // Through a host and a real program: the reader opens from the layer.
    let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let mut host = WorldHost::new(world, assets);
    host.world.gvars = Some(vec![0; 10]);
    let waiting = run_as(&mut host, &[S(b"duty_log"), I(0), W(OPEN)], &words(), 95);
    assert_eq!(waiting.result, Ok(RunOutcome::Waiting));
    assert_eq!(host.open_reader().unwrap().grid.line(0), b"DUTY LOG");
    assert!(host.check_readers().is_ok());
    // No reader rows: nothing registered.
    assert!(launch(&[]).unwrap().reader_ids().is_empty());
}

#[test]
fn reader_launch_refusals() {
    let with = |replace: &dyn Fn(&mut Files)| {
        let mut files = fixture::layer_files("english");
        replace(&mut files);
        launch(&[("cell", files)]).err().unwrap_or_default()
    };
    // A file the layer does not hold.
    let error = with(&|files| files.retain(|(path, _)| !path.ends_with("cell_console.toml")));
    assert!(
        error.contains(
            "mod registration: \"Cell Block\": [[readers]] cell_console: \
             data/readers/cell_console.toml is not served"
        ),
        "{error}"
    );
    // Each of vector D's terminals.
    for (what, text) in fixture::vector_d_terminals() {
        let error = with(&|files| files[1].1 = text.clone().into_bytes());
        assert!(
            error.contains("mod registration: \"Cell Block\": [[readers]] cell_console: "),
            "{what}: {error}"
        );
    }
    // Not UTF-8.
    let error = with(&|files| files[2].1 = vec![0xff, 0xfe]);
    assert!(
        error.contains("duty_log") && error.contains("UTF-8"),
        "{error}"
    );
    // One id in two enabled layers, either order.
    let other = vec![
        (
            "vault-mod.toml".to_owned(),
            fixture::manifest("Other", "other", &[("cell_console", "o.toml")]).into_bytes(),
        ),
        (
            "o.toml".to_owned(),
            fixture::DOCUMENT_TOML.as_bytes().to_vec(),
        ),
    ];
    let error = launch(&[
        ("cell", fixture::layer_files("english")),
        ("other", other.clone()),
    ])
    .err()
    .unwrap();
    assert!(
        error.contains(
            "mod registration: reader \"cell_console\" is registered by both \"Cell Block\" and \
             \"Other\""
        ),
        "{error}"
    );
    let error = launch(&[("other", other), ("cell", fixture::layer_files("english"))])
        .err()
        .unwrap();
    assert!(
        error.contains("both \"Other\" and \"Cell Block\""),
        "{error}"
    );
}

#[test]
fn a_layers_money_item_reaches_the_world_rules() {
    let money = |layers: &[(&str, Files)]| {
        let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
        WorldHost::new(world, launch(layers).unwrap())
            .world
            .rules
            .money_pid()
    };
    let layer = vec![(
        "vault-mod.toml".to_owned(),
        b"name = \"Desert\"\nmoney_item = 5120\n".to_vec(),
    )];
    assert_eq!(money(&[]), 41);
    assert_eq!(money(&[("desert", layer)]), 5120);
}

#[test]
fn a_bot_walk_is_refused_while_a_reader_is_open() {
    let mut host = host();
    let walk = crate::autoplay::BotAction::Walk {
        hex: 20105,
        run: false,
    };
    let opened = run(&mut host, &[S(b"cell_console"), I(0), W(OPEN)], 61);
    assert_eq!(opened.result, Ok(RunOutcome::Waiting));
    assert_eq!(
        host.execute_bot(&walk),
        Ok(crate::autoplay::BotOutcome::Refused(
            "a reader is open".into()
        ))
    );
}

/// SPEC-013 §3.9.1: a `pickup_p_proc` that opened a reader has not decided
/// yet, so the loot window stays closed; one that only returns lets it open.
#[test]
fn the_loot_window_waits_for_a_halted_pickup_script() {
    use crate::{fixture_state as state, world::LootRequest};
    // `set_global_var(5, mod_reader_open("cell_console", self_obj))`.
    let opens = [
        state::push(5),
        state::instruction(0x9001),
        6_u32.to_be_bytes().to_vec(),
        state::instruction(0x80bc),
        state::instruction(OPEN),
        state::instruction(SET_GLOBAL_VAR),
    ]
    .concat();
    for (body, opened) in [(opens, false), (Vec::new(), true)] {
        let mut host = host();
        let bytes = state::program(
            &[b"cell_console"],
            &[
                (b"start", state::returning(Vec::new())),
                (b"pickup_p_proc", state::returning(body)),
            ],
        );
        let program = IntProgram::parse_in(&bytes, &words(), false).unwrap();
        let file = host.assets.programs.len() as i32;
        host.assets.programs.push(("chest.int".into(), program));
        let target = host.world.spawn(patched(0, 1, &[], &[]), 20101, 0).unwrap();
        let script = host.world.add_script(target, file, 3, 0).unwrap();
        // The first request only loads the program (SPEC-006 §3.5).
        host.dispatch(crate::test_support::request(
            script,
            crate::ScriptEvent::Start,
        ))
        .unwrap();
        let looter = host.world.player;
        let session = host
            .open_loot(LootRequest {
                looter,
                target,
                steal: false,
            })
            .unwrap();
        assert_eq!(session.is_some(), opened);
        assert_eq!(host.open_reader().is_some(), !opened);
    }
}
