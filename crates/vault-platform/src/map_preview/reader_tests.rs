//! The document and terminal reader on the shell (owner brief
//! `docs/terminal-and-note-modal.md` §3.2-§3.3 and §7; SPEC-020 §2.10.6):
//! real map sessions with a mod layer whose `[[scripts]]` rows open a
//! reader from the door's `use_p_proc` (and the critter's `talk_p_proc`),
//! its `[[readers]]` rows and the brief's message files. The door's
//! prototype in the layer permits use, so a press in arrow mode uses it as
//! a player does. Every byte is synthetic (`vault_fixtures::reader`).
use super::*;
use crate::{
    config::ModList,
    enhanced::{EnhancedSettings, PointerAt, PointerButton, ViewportMode},
    input::InputCommand,
    map_preview::{MapPreview, Screen, test_support::synthetic_corpus},
    preview::{AssetPreview, PreviewArgs},
    replay::{CheckpointOptions, Replay},
    session::{SessionConfig, SessionRuntime},
};
use std::path::Path;
use vault_core::{
    ObjectRef, ScriptEvent,
    rng::{ParkMiller, RandomSource},
    ui::{cursor::Mode, reader::ReaderKind},
    world::ScriptRequest,
};
use vault_fixtures::{reader as fixture, state};
use vault_formats::{
    map::{ObjectDetail, ObjectState},
    pro::{Category, LockFlags},
};

/// The layer's script rows: the door's opener and the critter's.
const DOOR_ROW: u32 = 4096;
const TALK_ROW: u32 = 4097;
/// The campaign globals the readers and scripts name (the synthetic
/// campaign has only a few).
const RESULT_GVAR: i32 = 1;
const ATTEMPTS_GVAR: i32 = 2;
const COPY_GVAR: i32 = 3;
const SET_GVAR: i32 = 4;
const DOC_GVAR: i32 = 5;
/// SPEC-005 `self_obj` and `set_global_var`.
const SELF_OBJ: u16 = 0x80bc;
const SET_GLOBAL_VAR: u16 = 0x80c6;
/// The synthetic map's one script slot: its file index word.
const SLOT_FILE_INDEX: usize = 248 + 120_000 + 20 + 12;
/// The synthetic critter's frame pixel.
const CRITTER_PIXEL: [i32; 2] = [336, 170];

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

/// Entries hidden by global [`SET_GVAR`] (shown at 2 or more); `c` sets it
/// to 2.
fn conditions() -> String {
    format!(
        r#"kind = "terminal"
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
condition_gvar = {SET_GVAR}
condition_min = 2
action = "result"
result = 4
[[entry]]
id = "c"
text = 200
action = "set_gvar"
gvar = {SET_GVAR}
value = 2
"#
    )
}

/// A program (`start` and `procedure`) whose `procedure` stores
/// `mod_reader_open(id, self_obj)` in campaign global `gvar`.
fn opener(id: &str, procedure: &[u8], gvar: i32) -> Vec<u8> {
    let body = [
        state::push(gvar),
        state::literal(6),
        state::instruction(SELF_OBJ),
        state::instruction(fixture::MOD_READER_OPEN),
        state::instruction(SET_GLOBAL_VAR),
    ]
    .concat();
    state::program(
        &[id.as_bytes()],
        &[
            (b"start", state::returning(Vec::new())),
            (procedure, state::returning(body)),
        ],
    )
}

/// A synthetic one-colour font of 3-by-5 glyphs, letter spacing 1: its
/// 4-by-7 cell leaves room for text scale 2 in the 640-by-480 frame.
fn small_font() -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in [256_i32, 5, 1, 0, 0] {
        bytes.extend(word.to_le_bytes());
    }
    for code in 0..256_i32 {
        bytes.extend(3_i32.to_le_bytes());
        bytes.extend((code * 5).to_le_bytes());
    }
    for code in 0..256 {
        let row = if code > 32 { 0b1110_0000 } else { 0 };
        bytes.extend([row, 0b1010_0000 & row, row, 0b1010_0000 & row, row]);
    }
    bytes
}

/// A reader layer: its readers (id, definition text), the door's opener,
/// the critter's, and other files.
struct Layer {
    readers: Vec<(String, String)>,
    door: Vec<u8>,
    talk: Vec<u8>,
    files: Vec<(String, Vec<u8>)>,
}

impl Layer {
    /// Vector A's terminal (`cell_console`, the door's) and vector B's
    /// document (`duty_log`, the critter's).
    fn vectors() -> Self {
        Self::with(vec![
            ("cell_console".into(), fixture::TERMINAL_TOML.into()),
            ("duty_log".into(), fixture::DOCUMENT_TOML.into()),
        ])
    }
    /// `readers`: `cell_console` opened by the door's `use_p_proc` (result
    /// in [`RESULT_GVAR`]) and `duty_log` by the critter's `talk_p_proc`
    /// (result in [`DOC_GVAR`]); vector B's document when none is given.
    fn with(mut readers: Vec<(String, String)>) -> Self {
        if !readers.iter().any(|(id, _)| id == "duty_log") {
            readers.push(("duty_log".into(), fixture::DOCUMENT_TOML.into()));
        }
        // SPEC-003: the door's prototype with the use action flag.
        let mut proto = vault_fixtures::world::prototype(2, 0);
        vault_fixtures::world::word(&mut proto, 0x18, 0x800);
        Self {
            readers,
            door: opener("cell_console", b"use_p_proc", RESULT_GVAR),
            talk: opener("duty_log", b"talk_p_proc", DOC_GVAR),
            files: vec![
                ("proto/scenery/synthetic.pro".into(), proto),
                // Font 101, which `paper` draws in.
                ("font1.aaf".into(), state::preview_aaf()),
            ],
        }
    }
    /// The terminal `text` as `cell_console`.
    fn terminal(text: &str) -> Self {
        Self::with(vec![("cell_console".into(), text.into())])
    }
    fn manifest(&self) -> String {
        let mut text = "name = \"Cell Block\"\nid = \"cell-block\"\napi = 1\n".to_owned();
        for (file, row) in [("tc_open.int", DOOR_ROW), ("tc_talk.int", TALK_ROW)] {
            text += &format!("\n[[scripts]]\nfile = \"{file}\"\nindex = {row}\n");
        }
        for (id, _) in &self.readers {
            text += &format!("\n[[readers]]\nid = \"{id}\"\nfile = \"data/readers/{id}.toml\"\n");
        }
        text
    }
    /// The layer's folder at `root`.
    fn write(&self, root: &Path) {
        let mut files = vec![
            ("vault-mod.toml".to_owned(), self.manifest().into_bytes()),
            ("scripts/tc_open.int".to_owned(), self.door.clone()),
            ("scripts/tc_talk.int".to_owned(), self.talk.clone()),
            (
                "text/english/game/tc_term.msg".to_owned(),
                fixture::TC_TERM_MSG.to_vec(),
            ),
            (
                "text/english/game/tc_docs.msg".to_owned(),
                fixture::TC_DOCS_MSG.to_vec(),
            ),
        ];
        for (id, text) in &self.readers {
            files.push((format!("data/readers/{id}.toml"), text.clone().into_bytes()));
        }
        files.extend(self.files.iter().cloned());
        for (path, bytes) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }
}

/// A session's folders: the synthetic corpus and the layer.
struct Folders {
    corpus: tempfile::TempDir,
    layer: tempfile::TempDir,
}

impl Folders {
    fn new(layer: &Layer) -> Self {
        let folders = Self {
            corpus: synthetic_corpus(),
            layer: tempfile::tempdir().unwrap(),
        };
        layer.write(folders.layer.path());
        folders
    }
    fn args(&self) -> PreviewArgs {
        PreviewArgs {
            corpus_dir: Some(self.corpus.path().to_path_buf()),
            preview_map: Some("maps/synthetic.map".into()),
            player_gcd: Some("premade/synthetic.gcd".into()),
            mods: Some(ModList::Paths(vec![self.layer.path().to_path_buf()])),
            seed: Some(1),
            headless: true,
            ..Default::default()
        }
    }
    /// The map session as loaded.
    fn load(&self) -> Session {
        let Some(AssetPreview::Map(world)) = self.args().load().unwrap() else {
            panic!("a map session");
        };
        Session { world: *world }
    }
    /// The map session, ready ([`attach`]) and stepped once.
    fn start(&self) -> Session {
        let mut session = self.load();
        attach(&mut session.world);
        session.world.tick(16).unwrap();
        session.world.image().unwrap();
        session
    }
}

/// The first object of `category` in the world that is not the player.
fn object_of(world: &MapPreview, category: Category) -> ObjectRef {
    let player = world.host.world.player;
    world
        .host
        .world
        .iter()
        .find(|(reference, object)| object.category() == category && *reference != player)
        .map(|(reference, _)| reference)
        .expect("the synthetic map has one")
}
/// A script request for `event` from `source` to `target`.
fn request(script: u32, event: ScriptEvent, source: ObjectRef, target: ObjectRef) -> ScriptRequest {
    ScriptRequest {
        script,
        event,
        source,
        target,
        fixed: 0,
        action: -1,
        only_present: false,
    }
}
/// Ready a world: the campaign globals at 0, the door locked with the
/// opener on it and the critter with its own, each started as a map load
/// starts the map's scripts.
fn attach(world: &mut MapPreview) {
    let gvars = world.host.world.gvars.as_mut().expect("campaign globals");
    assert!(gvars.len() > DOC_GVAR as usize, "{} globals", gvars.len());
    gvars.fill(0);
    for (category, row, kind) in [
        (Category::Scenery, DOOR_ROW, 3),
        (Category::Critter, TALK_ROW, 4),
    ] {
        let owner = object_of(world, category);
        let script = world
            .host
            .world
            .add_script(owner, row as i32, kind, 0)
            .expect("the script attaches");
        world
            .host
            .dispatch(request(script, ScriptEvent::Start, 0, owner))
            .unwrap();
    }
    let door = object_of(world, Category::Scenery);
    world.host.world.get_mut(door).unwrap().raw.state = ObjectState::Other {
        word: 0,
        detail: ObjectDetail::Door(LockFlags(LockFlags::LOCKED.0)),
    };
}

/// The door's frame pixel: a pixel whose pick is the door.
fn door_pixel(world: &MapPreview) -> [i32; 2] {
    let door = object_of(world, Category::Scenery);
    let hex = world.host.world.get(door).unwrap().raw.hex.unwrap();
    let [x, y] = world.view.grid.hex_center(hex).unwrap();
    (-40..10)
        .flat_map(|dy| (-10..10).map(move |dx| [x as i32 + dx, y as i32 + dy]))
        .find(|point| world.object_at(*point) == Some(door))
        .expect("the door is drawn")
}

/// A started session's world.
struct Session {
    world: MapPreview,
}

impl Session {
    fn door(&self) -> ObjectRef {
        object_of(&self.world, Category::Scenery)
    }
    fn locked(&self) -> bool {
        self.world
            .host
            .world
            .get(self.door())
            .and_then(|object| object.lock())
            .is_some_and(|lock| lock.contains(LockFlags::LOCKED))
    }
    fn step(&mut self) {
        let now = self.world.clock + 16;
        self.world.tick(now).unwrap();
    }
    /// Steps until a reader is open, then its first frame.
    fn until_open(&mut self) {
        for _ in 0..200 {
            if self.world.reader_open() {
                self.world.image().unwrap();
                return;
            }
            self.step();
        }
        panic!("no reader opened");
    }
    /// Use the door as a player does: arrow mode, a press and release on
    /// it, and steps until the use runs its script.
    fn use_door(&mut self) {
        let point = door_pixel(&self.world);
        self.press(point);
        self.until_open();
    }
    /// Talk to the critter: its script opens `duty_log`.
    fn talk(&mut self) {
        self.press(CRITTER_PIXEL);
        self.until_open();
    }
    fn press(&mut self, point: [i32; 2]) {
        self.world.hud.mode = Mode::Arrow;
        self.world.hover(point);
        self.world.click(point, false);
        self.world.release(Some(point), false);
    }
    fn gvar(&self, index: i32) -> i32 {
        self.world.host.world.gvars.as_ref().unwrap()[index as usize]
    }
    fn set_gvar(&mut self, index: i32, value: i32) {
        self.world.host.world.gvars.as_mut().unwrap()[index as usize] = value;
    }
    fn reader(&self) -> &ReaderState {
        self.world.host.open_reader().expect("a reader is open")
    }
    fn lines(&self) -> Vec<String> {
        lines(self.reader())
    }
    fn key(&mut self, key: KeyCode) {
        assert!(self.world.step(key), "{key:?} is taken");
        self.world.key_up(key);
    }
    fn keys(&mut self, keys: &[KeyCode]) {
        for key in keys {
            self.key(*key);
        }
    }
    /// The reader closed: one step resumes the program that opened it.
    fn closed(&mut self) {
        assert!(!self.world.reader_open(), "the reader closed");
        self.step();
    }
    /// The open reader's layout.
    fn layout(&self) -> ReaderLayout {
        self.world.reader_layout().expect("a reader is open").1
    }
    /// A left (or right) press and release at the middle of cell
    /// (`column`, `row`).
    fn click_cell(&mut self, column: usize, row: usize, right: bool) {
        let point = middle(self.layout(), column, row);
        self.world.hover(point);
        assert!(self.world.click(point, right), "the reader takes it");
        self.world.release(Some(point), right);
    }
}

/// The frame pixel at the middle of cell (`column`, `row`).
fn middle(layout: ReaderLayout, column: usize, row: usize) -> [i32; 2] {
    let [x, y] = layout.cell_origin(column, row);
    let [width, height] = layout.step();
    [x + width / 2, y + height / 2]
}
/// Every grid row, trailing spaces dropped.
fn lines(state: &ReaderState) -> Vec<String> {
    (0..ROWS)
        .map(|row| String::from_utf8_lossy(state.grid.line(row)).into_owned())
        .collect()
}
/// 24 rows: `rows` at their indexes, the rest blank.
fn expect(rows: &[(usize, &str)]) -> Vec<String> {
    let mut all = vec![String::new(); ROWS];
    for (row, text) in rows {
        all[*row] = (*text).to_owned();
    }
    all
}
fn indicator(text: &str) -> String {
    format!("{}{text}", " ".repeat(COLUMNS - text.len()))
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
fn log_page() -> Vec<String> {
    let mut page = expect(&[
        (0, "SECURITY CONSOLE 7"),
        (1, "WELCOME, OPERATOR"),
        (3, "Day 1. Quiet."),
    ]);
    page[23] = indicator("1/1");
    page
}
fn page_one() -> Vec<String> {
    let mut page = expect(&[(0, "DUTY LOG"), (2, "Day 1. Quiet.")]);
    page[23] = indicator("1/2");
    page
}
fn page_two() -> Vec<String> {
    let mut page = expect(&[(0, "DUTY LOG"), (2, "Day 2. The door jammed.")]);
    page[23] = indicator("2/2");
    page
}

/// The colours of `image`.
fn colours(image: &IndexedImage) -> std::collections::BTreeSet<u8> {
    image.pixels().iter().copied().collect()
}

// ---- Vector A -------------------------------------------------------------

/// Brief vector A end to end: using the door opens the terminal, its rows
/// are drawn, `Digit1` shows the page, `Escape` the menu, and `Digit2`
/// unlocks the door, closes, and gives the script 2; `mod_reader_last` is
/// then `door`.
#[test]
fn reader_vector_a_opens_from_use_and_unlocks_the_door() {
    let folders = Folders::new(&Layer::vectors());
    let mut session = folders.start();
    let map = session.world.screen_image().unwrap();
    assert!(session.locked());
    session.use_door();
    assert_eq!(session.reader().kind, ReaderKind::Terminal);
    assert_eq!(session.reader().style, ReaderStyle::Terminal);
    assert_eq!(session.lines(), menu_a());
    // The frame is the reader's, drawn from the grid.
    let menu = session.world.screen_image().unwrap();
    assert_ne!(menu.pixels(), map.pixels());
    assert_eq!(
        session.world.reader_image().unwrap().unwrap().pixels(),
        menu.pixels()
    );
    assert!(colours(&menu).len() >= 3, "panel, text and the selection");
    session.key(KeyCode::Digit1);
    assert_eq!(session.lines(), log_page());
    assert_ne!(
        session.world.screen_image().unwrap().pixels(),
        menu.pixels()
    );
    session.key(KeyCode::Escape);
    assert_eq!(session.lines(), menu_a());
    assert_eq!(
        session.world.screen_image().unwrap().pixels(),
        menu.pixels()
    );
    assert_eq!(session.gvar(RESULT_GVAR), 0, "no result while open");
    session.key(KeyCode::Digit2);
    session.closed();
    assert!(!session.locked(), "unlocked as obj_unlock does");
    assert_eq!(session.gvar(RESULT_GVAR), 2, "the script got 2");
    assert_eq!(session.world.host.last_reader_entry(), b"door");
    // The map is back in front.
    assert!(matches!(session.world.screen, Screen::Map));
    assert!(session.world.world_pointer());
}

// ---- Vector B -------------------------------------------------------------

/// Vector B in the `paper` style: `PageDown` turns to page 2, `Escape`
/// there gives 1 and on page 1 gives 0; "take a copy" gives 2 and sets its
/// global.
#[test]
fn reader_vector_b_document_pages_and_take_a_copy() {
    let folders = Folders::new(&Layer::vectors());
    let mut session = folders.start();
    session.talk();
    assert_eq!(session.reader().kind, ReaderKind::Document);
    assert_eq!(session.reader().style, ReaderStyle::Paper);
    assert_eq!(session.lines(), page_one());
    session.key(KeyCode::PageDown);
    assert_eq!(session.lines(), page_two());
    session.key(KeyCode::PageUp);
    assert_eq!(session.lines(), page_one());
    session.key(KeyCode::ArrowRight);
    assert_eq!(session.lines(), page_two());
    session.key(KeyCode::Escape);
    session.closed();
    assert_eq!(session.gvar(DOC_GVAR), 1, "closed on its last page");
    assert_eq!(session.world.host.last_reader_entry(), b"", "a document");
    session.talk();
    session.key(KeyCode::Escape);
    session.closed();
    assert_eq!(session.gvar(DOC_GVAR), 0, "closed early");
    // Take a copy: `C` on the last page.
    let copying = Layer::with(vec![
        ("cell_console".into(), fixture::TERMINAL_TOML.into()),
        ("duty_log".into(), fixture::copying_document(COPY_GVAR)),
    ]);
    let folders = Folders::new(&copying);
    let mut session = folders.start();
    session.talk();
    session.key(KeyCode::KeyC);
    assert!(session.world.reader_open(), "not offered on page 1");
    session.key(KeyCode::PageDown);
    assert_eq!(&session.lines()[23][..3], "[C]");
    session.key(KeyCode::KeyC);
    session.closed();
    assert_eq!(
        (session.gvar(DOC_GVAR), session.gvar(COPY_GVAR)),
        (2, 1),
        "result 2, and the global is set"
    );
}

// ---- Vector C -------------------------------------------------------------

/// The player's effective skill `index` set to `value`.
fn set_skill(world: &mut MapPreview, index: usize, value: i32) {
    let player = world.host.world.player;
    let context = world.host.world.context(player);
    let sheet = world
        .host
        .world
        .get_mut(player)
        .and_then(|object| object.character.as_mut())
        .expect("the player has a sheet");
    sheet.tags = [-1; 4];
    let now = sheet.skill(index, context);
    sheet.invested[index] += value - now;
    assert_eq!(sheet.skill(index, context), value, "the skill fixture");
}
/// A generator whose next 1-100 draw is `draw`: seed 1's, advanced.
fn drawing(draw: i32) -> ParkMiller {
    let mut rng = ParkMiller::seeded(1).unwrap();
    for _ in 0..100_000 {
        if rng.clone().range(1, 100).unwrap() == draw {
            return rng;
        }
        rng.range(1, 100).unwrap();
    }
    panic!("no state draws {draw}");
}
/// `text` counting its failed attempts in [`ATTEMPTS_GVAR`].
fn counted(text: &str) -> String {
    text.replace(
        &format!("attempts_gvar = {}", fixture::ATTEMPTS_GVAR),
        &format!("attempts_gvar = {ATTEMPTS_GVAR}"),
    )
}

/// Vector C: with Science 40 a draw of 41 fails (one attempt counted, the
/// lock stays), 40 opens vector A's menu, and spent attempts lock the
/// terminal out, where any key gives -2.
#[test]
fn reader_vector_c_skill_lock_success_failure_and_lockout() {
    let folders = Folders::new(&Layer::terminal(&counted(&fixture::locked_terminal())));
    let mut session = folders.start();
    set_skill(&mut session.world, 12, 40);
    session.use_door();
    assert_eq!(session.reader().phase, ReaderPhase::Locked);
    let locked = session.lines();
    assert_eq!(locked[3], "ACCESS LOCKED");
    assert_eq!(locked[5], "[1] Use skill");
    assert_eq!(locked[6], "[2] Leave");
    assert_eq!(session.reader().selected_row(), Some(5));
    session.world.host.world.rng = drawing(41);
    session.key(KeyCode::Digit1);
    assert_eq!(session.gvar(ATTEMPTS_GVAR), 1);
    assert_eq!(session.reader().phase, ReaderPhase::Locked);
    session.world.host.world.rng = drawing(40);
    session.key(KeyCode::Enter);
    assert_eq!(session.lines(), menu_a());
    assert_eq!(session.gvar(ATTEMPTS_GVAR), 1);
    session.key(KeyCode::Escape);
    session.closed();
    assert_eq!(session.gvar(RESULT_GVAR), 0);
    // Spent attempts: the lockout text, and any key gives -2.
    session.set_gvar(ATTEMPTS_GVAR, 3);
    session.use_door();
    assert_eq!(session.reader().phase, ReaderPhase::LockedOut);
    assert_eq!(session.lines()[3], "TERMINAL LOCKED OUT");
    session.key(KeyCode::KeyQ);
    session.closed();
    assert_eq!(
        session.gvar(RESULT_GVAR),
        vault_core::ui::reader::LOCKOUT_RESULT
    );
}

// ---- Password, menus, set_gvar, result ------------------------------------

/// Brief §3.3 item 4 through key presses: the typed text shows as `*`,
/// Backspace removes one, a wrong password counts a failed attempt, and
/// the right one opens the menu.
#[test]
fn reader_password_typed_through_keys_matches_and_fails() {
    let folders = Folders::new(&Layer::terminal(&counted(&fixture::password_terminal())));
    let mut session = folders.start();
    session.use_door();
    assert_eq!(session.reader().phase, ReaderPhase::Password);
    let prompt = session
        .lines()
        .iter()
        .position(|line| line.starts_with('>'))
        .expect("the prompt row");
    session.keys(&[KeyCode::KeyN, KeyCode::KeyO, KeyCode::Digit1]);
    assert_eq!(session.lines()[prompt], "> ***");
    session.key(KeyCode::Backspace);
    assert_eq!(session.lines()[prompt], "> **");
    session.key(KeyCode::Enter);
    assert_eq!(session.gvar(ATTEMPTS_GVAR), 1, "a failed attempt");
    assert_eq!(session.reader().phase, ReaderPhase::Password);
    assert_eq!(session.lines()[prompt], ">");
    // `Kestrel`, the K with Shift held.
    session.world.set_modifiers([true, false, false]);
    session.key(KeyCode::KeyK);
    session.world.set_modifiers([false, false, false]);
    session.keys(&[
        KeyCode::KeyE,
        KeyCode::KeyS,
        KeyCode::KeyT,
        KeyCode::KeyR,
        KeyCode::KeyE,
        KeyCode::KeyL,
    ]);
    assert_eq!(session.lines()[prompt], "> *******");
    assert_eq!(session.reader().password, b"Kestrel");
    session.key(KeyCode::Enter);
    assert_eq!(session.lines(), menu_a());
    assert_eq!(session.gvar(ATTEMPTS_GVAR), 1);
}

/// Nested menus: each Esc goes back one level, with the left entry
/// selected, and from the top menu closes with 0; `result` closes with
/// its value.
#[test]
fn reader_nested_menus_escape_one_level_at_a_time() {
    let folders = Folders::new(&Layer::terminal(NESTED));
    let mut session = folders.start();
    session.use_door();
    assert_eq!(session.reader().menu, "");
    session.key(KeyCode::Digit1);
    assert_eq!(session.reader().menu, "sys");
    session.key(KeyCode::Digit1);
    assert_eq!(session.reader().menu, "sub1");
    session.key(KeyCode::Escape);
    assert_eq!(
        (session.reader().menu.as_str(), session.reader().selected),
        ("sys", 0)
    );
    session.key(KeyCode::ArrowDown);
    assert_eq!(session.reader().selected, 1);
    session.key(KeyCode::Escape);
    assert_eq!(session.reader().menu, "");
    session.key(KeyCode::Escape);
    session.closed();
    assert_eq!(session.gvar(RESULT_GVAR), 0);
    // `leaf`: a result entry.
    session.use_door();
    session.keys(&[KeyCode::Digit1, KeyCode::ArrowDown, KeyCode::Enter]);
    session.closed();
    assert_eq!(session.gvar(RESULT_GVAR), 7);
    assert_eq!(session.world.host.last_reader_entry(), b"leaf");
}

/// `set_gvar` sets the global and the reader stays, its entries shown
/// again; the entry it revealed is a `result` entry.
#[test]
fn reader_set_gvar_stays_open_and_result_closes() {
    let folders = Folders::new(&Layer::terminal(&conditions()));
    let mut session = folders.start();
    session.use_door();
    assert_eq!(session.lines()[4], "[2] Read duty log");
    session.key(KeyCode::Digit2);
    assert!(session.world.reader_open(), "set_gvar stays");
    assert_eq!(session.gvar(SET_GVAR), 2);
    assert_eq!(session.lines()[4], "[2] Open cell door");
    assert_eq!(session.lines()[5], "[3] Read duty log");
    session.key(KeyCode::Digit2);
    session.closed();
    assert_eq!(session.gvar(RESULT_GVAR), 4);
}

// ---- Mouse ----------------------------------------------------------------

/// Brief §3.3 item 2 at 640 by 480: a left press on an entry row chooses
/// it, the page indicator's left and right halves turn pages, and a right
/// press is Esc. Presses outside the grid are swallowed.
#[test]
fn reader_mouse_presses_map_to_the_grid_cells() {
    let folders = Folders::new(&Layer::vectors());
    let mut session = folders.start();
    session.use_door();
    // Outside the grid (the frame's corner): swallowed, nothing changes.
    let layout = session.layout();
    assert!(layout.origin[0] > 0 && layout.origin[1] > 0);
    assert!(session.world.click([0, 0], false));
    assert_eq!(session.lines(), menu_a());
    // Row 3 is `[1] Read duty log`.
    session.click_cell(10, 3, false);
    assert_eq!(session.reader().phase, ReaderPhase::Page);
    // A right press is Esc: back to the menu.
    session.click_cell(0, 0, true);
    assert_eq!(session.lines(), menu_a());
    // Row 4 is `[2] Open cell door`.
    session.click_cell(0, 4, false);
    session.closed();
    assert_eq!(session.gvar(RESULT_GVAR), 2);
    // The document's indicator `1/2` takes columns 61-63: the left half
    // (61) turns back, the right half (62-63) on.
    session.talk();
    session.click_cell(62, 23, false);
    assert_eq!(session.lines(), page_two());
    session.click_cell(61, 23, false);
    assert_eq!(session.lines(), page_one());
    session.click_cell(63, 23, false);
    assert_eq!(session.lines(), page_two());
    session.click_cell(20, 10, true);
    session.closed();
    assert_eq!(session.gvar(DOC_GVAR), 1, "Esc on the last page");
}

/// The unlocked view's pointer at frame pixel `pixel`, through the layout
/// for `surface` as the desktop maps it.
fn widescreen_at(preview: &mut AssetPreview, surface: [u32; 2], pixel: [i32; 2]) -> PointerAt {
    let layout = crate::replay::enhanced_layout(preview, surface).expect("the unlocked view");
    let [x, y, width, height] = layout.ui_rect;
    let point = [
        f64::from(x) + (f64::from(pixel[0]) + 0.5) * f64::from(width) / 640.0,
        f64::from(y) + (f64::from(pixel[1]) + 0.5) * f64::from(height) / 480.0,
    ];
    let at = crate::replay::pointer_at(&layout, Some(point));
    assert_eq!(at.ui, Some(pixel), "the surface point maps back");
    at
}
fn world_of(preview: &mut AssetPreview) -> &mut MapPreview {
    crate::replay::interactive_world(preview).unwrap()
}
/// A left or right press and release through the unlocked view.
fn wide_press(
    preview: &mut AssetPreview,
    surface: [u32; 2],
    pixel: [i32; 2],
    button: PointerButton,
) {
    let at = widescreen_at(preview, surface, pixel);
    preview.enhanced_pointer(at);
    assert!(preview.enhanced_button(at, button, true));
    preview.enhanced_button(at, button, false);
}

/// The same presses in the enhanced unlocked view at 1920 by 1080 (the
/// frame inside the bezel, drawn larger) and at text scale 2 hit the same
/// cells: the drawing's layout maps pixels to cells in each case.
#[test]
fn reader_mouse_hits_the_same_cells_widescreen_and_at_text_scale_2() {
    let mut layer = Layer::vectors();
    layer.files.push(("font0.fon".into(), small_font()));
    let folders = Folders::new(&layer);
    let mut session = folders.start();
    session.use_door();
    let mut preview = AssetPreview::Map(Box::new(session.world));
    preview.set_enhanced(Some(EnhancedSettings {
        viewport: ViewportMode::Unlocked,
        ..Default::default()
    }));
    let surface = [1920, 1080];
    assert!(world_of(&mut preview).reader_open());
    for scale in [1, 2] {
        world_of(&mut preview).set_reader_text_scale(scale);
        let layout = world_of(&mut preview).reader_layout().unwrap().1;
        // The small font's 4-by-7 cell has room for scale 2.
        assert_eq!((layout.cell, layout.scale), ([4, 7], i32::from(scale)));
        // The same 64 by 24 cells: each cell's middle maps back to it.
        for (column, row) in [(0, 0), (63, 23), (10, 3), (61, 23), (62, 23)] {
            assert_eq!(
                layout.cell_at(middle(layout, column, row)),
                Some((column as u8, row as u8)),
                "scale {scale}"
            );
        }
        // The enhanced frame is the reader's frame, with the bezel.
        let wide = crate::replay::enhanced_layout(&mut preview, surface).unwrap();
        let frame = preview.enhanced_frame(&wide).unwrap().unwrap();
        assert!(frame.bezel, "framed as the Pip-Boy is");
        assert_eq!(frame.ui_transparent, None);
        let drawn = world_of(&mut preview).reader_image().unwrap().unwrap();
        assert_eq!(frame.ui.pixels(), drawn.pixels());
    }
    // At scale 2 the presses go through the unlocked view's pointer.
    let layout = world_of(&mut preview).reader_layout().unwrap().1;
    wide_press(
        &mut preview,
        surface,
        middle(layout, 10, 3),
        PointerButton::Left,
    );
    let phase = world_of(&mut preview).host.open_reader().unwrap().phase;
    assert_eq!(phase, ReaderPhase::Page);
    wide_press(
        &mut preview,
        surface,
        middle(layout, 5, 5),
        PointerButton::Right,
    );
    assert_eq!(
        lines(world_of(&mut preview).host.open_reader().unwrap()),
        menu_a()
    );
    wide_press(
        &mut preview,
        surface,
        middle(layout, 3, 4),
        PointerButton::Left,
    );
    let world = world_of(&mut preview);
    assert!(!world.reader_open());
    world.tick(world.clock + 16).unwrap();
    assert_eq!(
        world.host.world.gvars.as_ref().unwrap()[RESULT_GVAR as usize],
        2
    );
}

// ---- Styles, layouts, scales ----------------------------------------------

/// Both styles draw, and differently; the text scale changes only the
/// pixels, never the grid or the pagination, and falls back to 1 where
/// the frame has no room.
#[test]
fn reader_styles_draw_differently_and_pagination_ignores_the_scale() {
    let mut layer = Layer::vectors();
    layer.files.push(("font0.fon".into(), small_font()));
    let folders = Folders::new(&layer);
    let mut session = folders.start();
    session.use_door();
    let grid = session.reader().grid.clone();
    let terminal = session.world.screen_image().unwrap();
    session.world.set_reader_text_scale(2);
    assert_eq!(session.layout().scale, 2);
    let doubled = session.world.screen_image().unwrap();
    assert_ne!(doubled.pixels(), terminal.pixels(), "drawn larger");
    assert_eq!(session.reader().grid, grid, "the same grid");
    assert_eq!(colours(&doubled), colours(&terminal));
    session.key(KeyCode::Escape);
    session.closed();
    // `paper` draws font 101, whose 6-by-9 cell has no room for scale 2.
    session.talk();
    assert_eq!((session.layout().cell, session.layout().scale), ([6, 9], 1));
    let paper = session.world.screen_image().unwrap();
    session.world.set_reader_text_scale(1);
    assert_eq!(
        session.world.screen_image().unwrap().pixels(),
        paper.pixels()
    );
    assert_ne!(colours(&paper), colours(&terminal), "the styles differ");
    assert!(colours(&paper).len() >= 2 && colours(&terminal).len() >= 3);
    // Pagination is the same at both scales.
    for scale in [1, 2] {
        session.world.set_reader_text_scale(scale);
        assert_eq!(session.reader().pages, 2);
        assert_eq!(session.lines(), page_one());
    }
    // A scale outside 1 and 2 is 1.
    session.world.set_reader_text_scale(7);
    assert_eq!(session.world.reader_text_scale(), 1);
}

/// The cell rule and the centring: a font's widest printable advance plus
/// its spacing, by its height plus 2, cut to the frame's share, and the
/// grid centred in the frame.
#[test]
fn reader_layout_cells_and_centring() {
    let fon = vault_formats::Font::parse_fon(&state::preview_font()).unwrap();
    let layout = ReaderLayout::new(Some(&fon), 1);
    let widest = (0x20..=0x7e_u8)
        .filter_map(|code| fon.character_width(code))
        .max()
        .unwrap();
    assert_eq!(
        layout.cell,
        [(widest + fon.spacing()) as i32, fon.height() as i32 + 2]
    );
    let size = [layout.cell[0] * 64, layout.cell[1] * 24];
    assert_eq!(layout.origin, [(640 - size[0]) / 2, (480 - size[1]) / 2]);
    // No font: the fallback cell.
    assert_eq!(ReaderLayout::new(None, 2).cell, [8, 12]);
    let small = vault_formats::Font::parse_fon(&small_font()).unwrap();
    let doubled = ReaderLayout::new(Some(&small), 2);
    assert_eq!((doubled.cell, doubled.scale), ([4, 7], 2));
    assert_eq!(doubled.origin, [64, 72]);
    assert_eq!(doubled.cell_at([63, 72]), None);
    assert_eq!(doubled.cell_at([64, 72]), Some((0, 0)));
    assert_eq!(
        doubled.cell_at([64 + 8 * 64 - 1, 72 + 14 * 24 - 1]),
        Some((63, 23))
    );
    assert_eq!(doubled.cell_at([64 + 8 * 64, 72]), None);
}

/// The key map: arrows, pages, Enter, Esc, Backspace, digits 1-9 (number
/// row and keypad) and bytes; the password screen types every printable
/// byte; a lockout closes on any key.
#[test]
fn reader_keys_map_to_reader_keys() {
    use ReaderPhase::{LockedOut, Menu, Page, Password};
    for (key, wanted) in [
        (KeyCode::ArrowUp, ReaderKey::Up),
        (KeyCode::ArrowDown, ReaderKey::Down),
        (KeyCode::ArrowLeft, ReaderKey::Left),
        (KeyCode::ArrowRight, ReaderKey::Right),
        (KeyCode::PageUp, ReaderKey::PageUp),
        (KeyCode::PageDown, ReaderKey::PageDown),
        (KeyCode::Enter, ReaderKey::Enter),
        (KeyCode::NumpadEnter, ReaderKey::Enter),
        (KeyCode::Escape, ReaderKey::Escape),
        (KeyCode::Backspace, ReaderKey::Backspace),
        (KeyCode::Digit1, ReaderKey::Digit(1)),
        (KeyCode::Digit9, ReaderKey::Digit(9)),
        (KeyCode::Numpad3, ReaderKey::Digit(3)),
        (KeyCode::Digit0, ReaderKey::Char(b'0')),
        (KeyCode::KeyC, ReaderKey::Char(b'c')),
    ] {
        assert_eq!(key_of(key, false, Menu), Some(wanted), "{key:?}");
    }
    assert_eq!(
        key_of(KeyCode::KeyC, true, Page),
        Some(ReaderKey::Char(b'C'))
    );
    assert_eq!(
        key_of(KeyCode::Digit1, true, Password),
        Some(ReaderKey::Char(b'!'))
    );
    assert_eq!(
        key_of(KeyCode::Digit1, false, Password),
        Some(ReaderKey::Char(b'1'))
    );
    assert_eq!(
        key_of(KeyCode::Space, false, Password),
        Some(ReaderKey::Char(b' '))
    );
    assert_eq!(key_of(KeyCode::Tab, false, Menu), None);
    assert_eq!(
        key_of(KeyCode::F5, false, LockedOut),
        Some(ReaderKey::Escape)
    );
}

// ---- Modality -------------------------------------------------------------

/// While a reader is open the game's own hotkeys do nothing, nothing is
/// saved, and the world does not step: no game time, no script, no
/// combat turn, no state change.
#[test]
fn reader_holds_the_world_and_the_hotkeys() {
    let folders = Folders::new(&Layer::vectors());
    let mut session = folders.start();
    let saves = tempfile::tempdir().unwrap();
    session.world.save_root = saves.path().to_path_buf();
    session.use_door();
    let ticks = session.world.host.world.clock.ticks;
    let hash = session.world.host.world.state_hash();
    let turns = session.world.host.combat_lock.turns;
    let grid = session.reader().grid.clone();
    for key in [
        KeyCode::KeyI,
        KeyCode::KeyP,
        KeyCode::KeyS,
        KeyCode::KeyA,
        KeyCode::KeyZ,
        KeyCode::KeyK,
        KeyCode::KeyW,
        KeyCode::F1,
        KeyCode::F2,
        KeyCode::F6,
        KeyCode::F7,
        KeyCode::F10,
        KeyCode::Tab,
        KeyCode::Space,
    ] {
        session.key(key);
        assert!(matches!(session.world.screen, Screen::Map), "{key:?}");
        assert!(session.world.dialog.is_none(), "{key:?}");
        assert!(session.world.reader_open(), "{key:?}");
    }
    assert_eq!(session.reader().grid, grid);
    for _ in 0..30 {
        session.step();
    }
    assert_eq!(session.world.host.world.clock.ticks, ticks, "no game time");
    assert_eq!(
        session.world.host.world.state_hash(),
        hash,
        "the world waits"
    );
    assert_eq!(session.world.host.combat_lock.turns, turns);
    assert_eq!(
        std::fs::read_dir(saves.path()).unwrap().count(),
        0,
        "nothing saved"
    );
    // The pointer is not the world's: no hover, no map press.
    assert!(!session.world.world_pointer());
    let door = door_pixel(&session.world);
    assert_eq!(session.world.hover(door), None);
    session.key(KeyCode::Escape);
    session.closed();
    for _ in 0..30 {
        session.step();
    }
    assert_ne!(
        session.world.host.world.clock.ticks, ticks,
        "time runs again"
    );
}

/// SPEC-014 §3.29's engine repeat reaches the reader as it reaches any
/// text entry: a held key types again at the repeat rate.
#[test]
fn reader_key_repeat_types_again_while_held() {
    let folders = Folders::new(&Layer::terminal(&counted(&fixture::password_terminal())));
    let mut session = folders.start();
    session.use_door();
    let mut repeat = crate::input::KeyRepeat::default();
    repeat.press(KeyCode::KeyX, session.world.keyboard());
    assert!(session.world.step(KeyCode::KeyX));
    let mut now = session.world.clock;
    for _ in 0..120 {
        now += 16;
        session.world.tick(now).unwrap();
        for key in repeat.poll(now, session.world.keyboard()) {
            session.world.step(key);
        }
    }
    let typed = &session.reader().password;
    assert!(typed.len() > 2, "the held key repeated: {typed:?}");
    assert!(typed.iter().all(|byte| *byte == b'x'));
}

/// A reader a script asks for during a map load (`map_enter_p_proc`)
/// shows once the load completes: the first frame is the reader's, and
/// the world waits until it closes.
#[test]
fn reader_asked_for_during_a_map_load_shows_after_the_load() {
    let mut layer = Layer::vectors();
    // The map's critter runs the opener from `map_enter_p_proc`.
    let mut map = state::interactive_map();
    vault_fixtures::world::word(&mut map, SLOT_FILE_INDEX, TALK_ROW as i32);
    layer.files.push(("maps/synthetic.map".into(), map));
    layer.talk = opener("cell_console", b"map_enter_p_proc", DOC_GVAR);
    let folders = Folders::new(&layer);
    let mut session = folders.load();
    assert!(session.world.reader_open(), "opened during the load");
    assert_eq!(session.lines(), menu_a());
    let first = session.world.screen_image().unwrap();
    assert_eq!(
        first.pixels(),
        session.world.reader_image().unwrap().unwrap().pixels()
    );
    let ticks = session.world.host.world.clock.ticks;
    session.step();
    session.step();
    assert_eq!(session.world.host.world.clock.ticks, ticks);
    session.set_gvar(DOC_GVAR, 9);
    session.key(KeyCode::Escape);
    session.closed();
    assert_eq!(session.gvar(DOC_GVAR), 0, "the load's script got 0");
}

/// A session with no `[[readers]]` row: no reader, no reader frame, and
/// the map's input, pointer and backdrop as before.
#[test]
fn reader_session_without_readers_is_unchanged() {
    let corpus = synthetic_corpus();
    let mut world = super::super::test_support::interactive(corpus.path());
    world.tick(16).unwrap();
    assert!(!world.reader_open());
    assert!(world.reader_image().unwrap().is_none());
    assert!(world.reader_layout().is_none());
    assert!(!world.reader_key(KeyCode::Escape));
    assert!(!world.reader_click([10, 10], false));
    assert_eq!(world.backdrop(), super::super::enhanced::Backdrop::Map);
    assert!(world.world_pointer());
}

// ---- Replay ---------------------------------------------------------------

/// A replay log built record by record while a session applies each one,
/// as the desktop logs a record and applies it.
struct Recorder {
    replay: Replay,
    ids: vault_core::SequenceIds,
    text: String,
    now: u64,
}

impl Recorder {
    fn new(replay: Replay) -> Self {
        Self {
            replay,
            ids: vault_core::SequenceIds::default(),
            text: String::new(),
            now: 0,
        }
    }
    fn line(&mut self, command: &InputCommand) -> String {
        let mut line = Vec::new();
        crate::input::write_command(&mut line, &mut self.ids, command).unwrap();
        String::from_utf8(line).unwrap()
    }
    fn push(&mut self, command: &InputCommand) {
        let line = self.line(command);
        self.replay.run(std::io::Cursor::new(line.clone())).unwrap();
        self.text += &line;
    }
    /// The leading records, applied together: the surface, the scaling and
    /// the mod stack (each run compares the layers once it ends).
    fn begin(&mut self, reader_text_scale: Option<u8>) {
        let session = self.world().host.mod_session.clone().unwrap();
        let lines = [
            InputCommand::Surface {
                width: 640,
                height: 480,
            },
            InputCommand::Scaling {
                aspect_fit: false,
                reader_text_scale,
                seamless_preload: None,
            },
            crate::input::mod_stack_record(&session),
        ]
        .iter()
        .map(|command| self.line(command))
        .collect::<String>();
        self.replay
            .run(std::io::Cursor::new(lines.clone()))
            .unwrap();
        self.text += &lines;
        self.tick();
    }
    fn tick(&mut self) {
        self.now += 16;
        self.push(&InputCommand::Tick { now_ms: self.now });
    }
    fn key(&mut self, key: &str) {
        for pressed in [true, false] {
            self.push(&InputCommand::Key {
                physical_key: key.into(),
                pressed,
                repeat: false,
            });
            self.tick();
        }
    }
    fn press(&mut self, point: [i32; 2], button: &str) {
        self.push(&InputCommand::PointerMoved {
            x: f64::from(point[0]) + 0.5,
            y: f64::from(point[1]) + 0.5,
        });
        for pressed in [true, false] {
            self.push(&InputCommand::PointerButton {
                button: button.into(),
                pressed,
            });
            self.tick();
        }
    }
    fn world(&mut self) -> &mut MapPreview {
        self.replay.world().unwrap()
    }
    fn screen(&mut self) -> Vec<String> {
        lines(self.world().host.open_reader().expect("a reader is open"))
    }
    /// Steps until a reader is open.
    fn until_open(&mut self) {
        for _ in 0..200 {
            if self.world().reader_open() {
                return;
            }
            self.tick();
        }
        panic!("no reader opened");
    }
}

/// A replay of `folders`' session, readied as the recorded one was.
fn replay_of(folders: &Folders) -> Replay {
    let session = SessionRuntime::start(SessionConfig::replay(folders.args()))
        .unwrap()
        .unwrap();
    let mut replay = Replay::with_checkpoints(session, CheckpointOptions::default()).unwrap();
    attach(replay.world().unwrap());
    replay
}

/// SPEC-020 §2.10.5: a session that uses a terminal and a document is
/// logged as key and pointer records only, and its playback gives the
/// same screens, results, global writes and digest.
#[test]
fn reader_replay_of_a_terminal_and_a_document_matches() {
    let folders = Folders::new(&Layer::vectors());
    let mut recorder = Recorder::new(replay_of(&folders));
    recorder.begin(None);
    // Arrow mode (a right press in the map), then use the door.
    recorder.press([320, 100], "Right");
    assert_eq!(recorder.world().hud.mode, Mode::Arrow);
    let door = door_pixel(recorder.world());
    recorder.press(door, "Left");
    recorder.until_open();
    let mut screens = vec![recorder.screen()];
    recorder.key("Digit1");
    screens.push(recorder.screen());
    recorder.key("Escape");
    recorder.key("Digit2");
    assert!(!recorder.world().reader_open());
    recorder.tick();
    // Talk to the critter: the document, its page turned by a press on the
    // indicator's right half, closed by a right press.
    recorder.press(CRITTER_PIXEL, "Left");
    recorder.until_open();
    screens.push(recorder.screen());
    let layout = recorder.world().reader_layout().unwrap().1;
    recorder.press(middle(layout, 63, 23), "Left");
    screens.push(recorder.screen());
    recorder.press([20, 20], "Right");
    recorder.tick();
    recorder.tick();
    assert_eq!(screens, [menu_a(), log_page(), page_one(), page_two()]);
    let globals = recorder.world().host.world.gvars.clone();
    let results = |gvars: &Option<Vec<i32>>| {
        let gvars = gvars.as_ref().unwrap();
        (gvars[RESULT_GVAR as usize], gvars[DOC_GVAR as usize])
    };
    assert_eq!(results(&globals), (2, 1), "the door's 2 and the log's 1");
    let log = recorder.text.clone();
    let kinds: std::collections::BTreeSet<String> = log
        .lines()
        .map(|line| {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            value["kind"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "key",
            "mod_stack",
            "pointer_button",
            "pointer_moved",
            "scaling",
            "surface",
            "tick"
        ]
        .map(String::from)
        .into(),
        "no new record kind"
    );
    let recorded = recorder.replay.finish(None).unwrap();
    // Playback of the whole log on a fresh session.
    let mut playback = replay_of(&folders);
    playback.run(std::io::Cursor::new(log)).unwrap();
    let world = playback.world().unwrap();
    assert!(!world.reader_open());
    assert_eq!(world.host.world.gvars, globals, "the same global writes");
    let played = playback.finish(None).unwrap();
    assert_eq!(played, recorded, "the same digest");
}

/// A `scaling` record names a text scale other than 1 (and only then), and
/// a replay applies it.
#[test]
fn reader_text_scale_is_logged_with_the_scaling_record() {
    let record = |scale: Option<u8>| {
        let mut line = Vec::new();
        let mut ids = vault_core::SequenceIds::default();
        let command = InputCommand::Scaling {
            aspect_fit: true,
            reader_text_scale: scale,
            seamless_preload: None,
        };
        crate::input::write_command(&mut line, &mut ids, &command).unwrap();
        String::from_utf8(line).unwrap()
    };
    assert_eq!(
        record(None).trim_end(),
        r#"{"command_id":1,"kind":"scaling","aspect_fit":true}"#
    );
    assert_eq!(
        record(Some(2)).trim_end(),
        r#"{"command_id":1,"kind":"scaling","aspect_fit":true,"reader_text_scale":2}"#
    );
    let folders = Folders::new(&Layer::vectors());
    let mut recorder = Recorder::new(replay_of(&folders));
    recorder.begin(Some(2));
    assert_eq!(recorder.world().reader_text_scale(), 2);
}

// ---- Launch refusals ------------------------------------------------------

/// SPEC-024a §2.6.3 items 2, 3 and 5 at the shell's launch: a reader file
/// not in its layer and one id in two layers stop it with `mod_list:`, and
/// a global past the campaign's variables with `mod registration:`.
#[test]
fn reader_launch_refusals() {
    // A reader file missing from its own layer.
    let folders = Folders::new(&Layer::vectors());
    std::fs::remove_file(folders.layer.path().join("data/readers/duty_log.toml")).unwrap();
    let error = folders.args().load().err().unwrap().to_string();
    assert_eq!(
        error,
        format!(
            "mod_list: {}: data/readers/duty_log.toml is not in this layer",
            folders.layer.path().display()
        )
    );
    // One reader id in two enabled layers.
    let folders = Folders::new(&Layer::vectors());
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(other.path().join("data")).unwrap();
    std::fs::write(
        other.path().join("vault-mod.toml"),
        fixture::manifest("Other", "other", &[("cell_console", "data/o.toml")]),
    )
    .unwrap();
    std::fs::write(other.path().join("data/o.toml"), fixture::DOCUMENT_TOML).unwrap();
    let mut args = folders.args();
    args.mods = Some(ModList::Paths(vec![
        folders.layer.path().to_path_buf(),
        other.path().to_path_buf(),
    ]));
    let error = args.load().err().unwrap().to_string();
    assert_eq!(
        error,
        format!(
            "mod_list: {} and {} both register reader \"cell_console\"",
            folders.layer.path().display(),
            other.path().display()
        )
    );
    // A global past the campaign's variables: `check_readers` stops it.
    let far = Layer::with(vec![
        ("cell_console".into(), fixture::TERMINAL_TOML.into()),
        ("duty_log".into(), fixture::copying_document(640)),
    ]);
    let folders = Folders::new(&far);
    let error = folders.args().load().err().unwrap().to_string();
    assert!(
        error.starts_with(
            "mod registration: \"Cell Block\": [[readers]] duty_log: \
             data/readers/duty_log.toml: `copy_gvar` names global 640, outside the campaign's"
        ),
        "{error}"
    );
}
