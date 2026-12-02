//! A data-driven document and terminal reader (owner brief
//! `docs/terminal-and-note-modal.md`; SPEC-024a Revision 7; SPEC-020
//! Revision 7 §2.1). A mod layer's `[[readers]]` row names a definition
//! file ([`vault_formats::reader`]); a script opens it with
//! `mod_reader_open`, and the reader is a modal screen under the single UI
//! state authority: this module owns its state, its text grid, its input
//! rules and its results, and a presentation layer only draws
//! [`ReaderState::grid`] and maps pixels to grid cells.
//!
//! Everything is laid out on a [`TextGrid`] of 64 columns by 24 rows of
//! bytes, so pagination is a function of the data alone (§3.1, §5.4). The
//! reader is UI state: nothing here is saved or hashed (§5.3). Its only
//! world effects are the globals its data names, the object unlock, the
//! lock's skill check draws in the shared generator, and the result the
//! open word pushes (§5.2).
use crate::{ObjectRef, WorldState, rng};
use std::sync::Arc;
pub use vault_formats::reader::{ReaderKind, ReaderStyle};
use vault_formats::{
    MsgCatalog,
    pro::LockFlags,
    reader::{EntryAction, ReaderDefinition},
};

/// The grid's columns.
pub const COLUMNS: usize = 64;
/// The grid's rows.
pub const ROWS: usize = 24;
/// The footer's and the page indicator's row.
pub const FOOTER_ROW: usize = 23;
/// A document page's body rows (§3.1 item 4).
pub const BODY_ROWS: std::ops::RangeInclusive<usize> = 2..=21;
/// The last row any body text uses.
const LAST_BODY_ROW: usize = 21;
/// The content ids read from `first` (§3.1 item 3, as SPEC-008 §3.8).
pub const CONTENT_IDS: i32 = 500;
/// The most bytes a typed password holds (§3.3 item 4).
pub const PASSWORD_BYTES: usize = 16;
/// The most rows a terminal's header takes: a blank row, nine entries and
/// the footer stay below it.
pub const MAX_HEADER_ROWS: usize = 12;
/// SPEC-014's button sound, played on each choice (the brief's question 8).
pub const READER_SOUND: &str = "ib1p1xx1";
/// SPEC-002 §3.5's placeholder for an absent message id.
pub const PLACEHOLDER: &[u8] = b"Error";
/// One blank row.
pub const END_PARAGRAPH: &[u8] = b"**END-PAR**";
/// The end of the text.
pub const END_DISK: &[u8] = b"**END-DISK**";
/// The start of a new page.
pub const END_PAGE: &[u8] = b"**END-PAGE**";
/// The lock screen's choices, engine text (SPEC-024a Decision D-58).
pub const USE_SKILL_TEXT: &[u8] = b"Use skill";
pub const LEAVE_TEXT: &[u8] = b"Leave";
/// The "take a copy" choice on a document's last page, at row 23 from
/// column 0 (SPEC-024a Decision D-59).
pub const COPY_TEXT: &[u8] = b"[C]";
/// The password row's prompt, before the typed text shown as `*`.
pub const PASSWORD_PROMPT: &[u8] = b"> ";
/// The result of a lockout.
pub const LOCKOUT_RESULT: i32 = -2;
/// SPEC-006 §3.4's critical-chance stat, for the lock's check.
const CRITICAL_CHANCE: usize = 15;

/// 64 columns by 24 rows of bytes, spaces where nothing is written. Bytes
/// are drawn as stored, and a byte the font has no glyph for draws as its
/// space (§3.1 item 7).
#[derive(Clone, PartialEq, Eq)]
pub struct TextGrid {
    cells: [[u8; COLUMNS]; ROWS],
}
impl Default for TextGrid {
    fn default() -> Self {
        Self {
            cells: [[b' '; COLUMNS]; ROWS],
        }
    }
}
impl std::fmt::Debug for TextGrid {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut list = formatter.debug_list();
        for row in 0..ROWS {
            list.entry(&String::from_utf8_lossy(self.line(row)));
        }
        list.finish()
    }
}
impl TextGrid {
    /// Row `row`'s 64 bytes. A row past the grid is blank.
    pub fn row(&self, row: usize) -> &[u8; COLUMNS] {
        const BLANK: [u8; COLUMNS] = [b' '; COLUMNS];
        self.cells.get(row).unwrap_or(&BLANK)
    }
    /// Row `row` without its trailing spaces.
    pub fn line(&self, row: usize) -> &[u8] {
        let bytes = self.row(row);
        let end = bytes
            .iter()
            .rposition(|byte| *byte != b' ')
            .map_or(0, |last| last + 1);
        &bytes[..end]
    }
    /// The byte at (`column`, `row`), a space outside the grid.
    pub fn cell(&self, column: usize, row: usize) -> u8 {
        self.row(row).get(column).copied().unwrap_or(b' ')
    }
    fn clear(&mut self) {
        *self = Self::default();
    }
    /// `text` from `column` of `row`, cut at the grid's edge.
    fn put(&mut self, row: usize, column: usize, text: &[u8]) {
        let Some(cells) = self.cells.get_mut(row) else {
            return;
        };
        for (cell, byte) in cells.iter_mut().skip(column).zip(text) {
            *cell = *byte;
        }
    }
    /// `text` ending at column 63 of `row`.
    fn put_right(&mut self, row: usize, text: &[u8]) {
        let text = &text[text.len().saturating_sub(COLUMNS)..];
        self.put(row, COLUMNS - text.len(), text);
    }
}

/// §3.1 item 2: a paragraph wraps at 64 columns at its last space, and a run
/// with no space is cut at column 64, the rest going on in the next row. A
/// paragraph always takes at least one row.
pub fn wrap(text: &[u8]) -> Vec<Vec<u8>> {
    let mut rows = Vec::new();
    let mut rest = text;
    while rest.len() > COLUMNS {
        let space = rest[..=COLUMNS]
            .iter()
            .rposition(|byte| *byte == b' ')
            .filter(|at| *at > 0);
        match space {
            Some(at) => {
                rows.push(rest[..at].to_vec());
                rest = &rest[at + 1..];
            }
            None => {
                rows.push(rest[..COLUMNS].to_vec());
                rest = &rest[COLUMNS..];
            }
        }
    }
    rows.push(rest.to_vec());
    rows
}

/// A message's text, or SPEC-002 §3.5's placeholder when the id is absent.
fn text(messages: &MsgCatalog, id: i32) -> Vec<u8> {
    messages
        .get(id)
        .map_or_else(|| PLACEHOLDER.to_vec(), |message| message.text.clone())
}

/// One laid-out row of body text, or a page break.
enum Line {
    Row(Vec<u8>),
    Break,
}

/// §3.1 items 2 and 3: the content ids from `first` in ascending order,
/// over at most 500 ids, until `**END-DISK**`.
fn body(messages: &MsgCatalog, first: i32) -> Vec<Line> {
    let mut lines = Vec::new();
    for id in first..first.saturating_add(CONTENT_IDS) {
        let record = text(messages, id);
        if record == END_DISK {
            break;
        }
        if record == END_PARAGRAPH {
            lines.push(Line::Row(Vec::new()));
        } else if record == END_PAGE {
            lines.push(Line::Break);
        } else {
            lines.extend(wrap(&record).into_iter().map(Line::Row));
        }
    }
    lines
}

/// The pages of `lines`, `capacity` rows each. A full page goes on to the
/// next; `**END-PAGE**` ends a page that has rows. There is always one
/// page, which may be empty.
fn paginate(lines: Vec<Line>, capacity: usize) -> Vec<Vec<Vec<u8>>> {
    let capacity = capacity.max(1);
    let mut pages = Vec::new();
    let mut page: Vec<Vec<u8>> = Vec::new();
    for line in lines {
        match line {
            Line::Break => {
                if !page.is_empty() {
                    pages.push(std::mem::take(&mut page));
                }
            }
            Line::Row(row) => {
                if page.len() == capacity {
                    pages.push(std::mem::take(&mut page));
                }
                page.push(row);
            }
        }
    }
    if !page.is_empty() || pages.is_empty() {
        pages.push(page);
    }
    pages
}

/// A registered reader as the world's assets hold it: its id, the name of
/// the mod that registered it (for messages), its file, and its checked
/// definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredReader {
    pub id: String,
    pub owner: String,
    pub file: String,
    pub definition: Arc<ReaderDefinition>,
}

/// What [`open`] reads: the reader, its message catalog (an empty one when
/// the file is missing, so every id shows the placeholder, §4 item 7), and
/// the object the open word was given (0 for none).
#[derive(Debug, Clone)]
pub struct ReaderData {
    pub id: String,
    pub definition: Arc<ReaderDefinition>,
    pub messages: Arc<MsgCatalog>,
    pub object: ObjectRef,
}

/// Why a reader does not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReaderError {
    /// §4 item 6 at run time: a global outside the campaign's count.
    Global {
        key: &'static str,
        global: i32,
        count: usize,
    },
}
impl std::fmt::Display for ReaderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Global { key, global, count } => write!(
                formatter,
                "`{key}` names global {global}, outside the campaign's {count} variables"
            ),
        }
    }
}
impl std::error::Error for ReaderError {}

/// The screen a reader shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderPhase {
    /// A terminal's skill lock: use the skill, or leave.
    Locked,
    /// A terminal asks for its password.
    Password,
    /// A terminal's menu.
    Menu,
    /// A document page, or a terminal entry's page.
    Page,
    /// A terminal that has run out of attempts: any key closes it with -2.
    LockedOut,
}

/// A mouse button, for a click on a grid cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderButton {
    Left,
    Right,
}

/// One input to a reader (§3.3). The platform maps keys, and maps a pointer
/// press to the grid cell under it; touch taps arrive as the pointer
/// records they become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderKey {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Backspace,
    /// A digit key 1-9 (other values do nothing). In the password screen it
    /// types its digit.
    Digit(u8),
    /// A typed printable byte: password text, and `C` on a document's last
    /// page.
    Char(u8),
    /// A press on grid cell (`column`, `row`); a right press is Esc.
    Click {
        column: u8,
        row: u8,
        button: ReaderButton,
    },
}

/// What an input did. The reader's own state has already changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderOutcome {
    /// Not accepted; swallowed while the reader is modal.
    Ignored,
    /// The view changed (selection, page, typed text, a level back).
    Changed,
    /// A choice was made and the reader stays open.
    Chose,
    /// The reader closed with `result`; `chose` when a choice closed it.
    Closed { result: i32, chose: bool },
}
impl ReaderOutcome {
    /// Whether the button sound [`READER_SOUND`] plays: on each choice.
    pub fn sound(&self) -> bool {
        matches!(self, Self::Chose | Self::Closed { chose: true, .. })
    }
    /// The result, when the reader closed.
    pub fn closed(&self) -> Option<i32> {
        match self {
            Self::Closed { result, .. } => Some(*result),
            _ => None,
        }
    }
}

/// An open reader. The public fields are what the brief's §2.5 names; the
/// grid is always the current screen.
#[derive(Debug, Clone)]
pub struct ReaderState {
    pub id: String,
    pub kind: ReaderKind,
    pub style: ReaderStyle,
    /// The screen, 64 columns by 24 rows.
    pub grid: TextGrid,
    /// The page shown, from 0, of a document or a terminal entry's page.
    pub page: usize,
    pub pages: usize,
    /// The terminal menu shown: `""` the top menu, else a menu entry's id.
    pub menu: String,
    /// The selected row among the shown entries (or the lock's two
    /// choices).
    pub selected: usize,
    /// The password typed so far, at most 16 bytes.
    pub password: Vec<u8>,
    pub phase: ReaderPhase,
    definition: Arc<ReaderDefinition>,
    messages: Arc<MsgCatalog>,
    object: ObjectRef,
    /// The header rows, wrapped (terminal).
    header: Vec<Vec<u8>>,
    /// The pages of the text shown.
    text: Vec<Vec<Vec<u8>>>,
    /// The entries of the current menu whose condition holds, as indexes
    /// into the definition's entries.
    shown: Vec<usize>,
    /// The last entry acted on.
    last_entry: Option<String>,
}

/// A global's value: 0 outside the campaign's array.
fn global(world: &WorldState, index: i32) -> i32 {
    usize::try_from(index)
        .ok()
        .and_then(|index| world.gvars.as_ref()?.get(index).copied())
        .unwrap_or(0)
}
/// Set a global the data names; nothing outside the campaign's array.
fn set_global(world: &mut WorldState, index: i32, value: i32) {
    if let Some(slot) = usize::try_from(index)
        .ok()
        .and_then(|index| world.gvars.as_mut()?.get_mut(index))
    {
        *slot = value;
    }
}

/// Open `data`'s reader on its first screen (§3.4 items 3 to 5). A global
/// outside the campaign's variable count refuses it (§4 item 6).
pub fn open(data: &ReaderData, world: &WorldState) -> Result<ReaderState, ReaderError> {
    let definition = data.definition.clone();
    let count = world.gvars.as_ref().map_or(0, Vec::len);
    if let Some((key, global)) = definition
        .globals()
        .into_iter()
        .find(|(_, global)| usize::try_from(*global).map_or(true, |global| global >= count))
    {
        return Err(ReaderError::Global { key, global, count });
    }
    let messages = data.messages.clone();
    let header: Vec<Vec<u8>> = match definition.kind {
        ReaderKind::Document => Vec::new(),
        ReaderKind::Terminal => (0..definition.header_lines)
            .flat_map(|line| wrap(&text(&messages, definition.header.saturating_add(line))))
            .take(MAX_HEADER_ROWS)
            .collect(),
    };
    let mut state = ReaderState {
        id: data.id.clone(),
        kind: definition.kind,
        style: definition.style,
        grid: TextGrid::default(),
        page: 0,
        pages: 1,
        menu: String::new(),
        selected: 0,
        password: Vec::new(),
        phase: ReaderPhase::Menu,
        object: data.object,
        header,
        text: Vec::new(),
        shown: Vec::new(),
        last_entry: None,
        definition,
        messages,
    };
    let terminal = state.definition.clone();
    match state.kind {
        ReaderKind::Document => {
            let pages = paginate(
                body(&state.messages, terminal.first),
                BODY_ROWS.end() - BODY_ROWS.start() + 1,
            );
            state.show_text(pages);
        }
        ReaderKind::Terminal => {
            let locked_out = terminal.attempts_gvar >= 0
                && global(world, terminal.attempts_gvar) >= terminal.attempts;
            let unlocked =
                terminal.unlocked_gvar >= 0 && global(world, terminal.unlocked_gvar) == 1;
            state.phase = if locked_out {
                ReaderPhase::LockedOut
            } else if unlocked {
                ReaderPhase::Menu
            } else if terminal.lock_skill >= 0 {
                ReaderPhase::Locked
            } else if terminal.password >= 0 {
                ReaderPhase::Password
            } else {
                ReaderPhase::Menu
            };
        }
    }
    state.redraw(world);
    Ok(state)
}

/// Feed one input to an open reader (§3.3, §3.4 items 3 to 8). The world
/// takes the globals the data names, the object unlock and the lock's draws.
pub fn input(state: &mut ReaderState, key: ReaderKey, world: &mut WorldState) -> ReaderOutcome {
    if let ReaderKey::Click {
        button: ReaderButton::Right,
        ..
    } = key
    {
        if state.phase == ReaderPhase::LockedOut {
            return state.close(LOCKOUT_RESULT, false);
        }
        return input(state, ReaderKey::Escape, world);
    }
    let outcome = match state.phase {
        ReaderPhase::LockedOut => state.close(LOCKOUT_RESULT, false),
        ReaderPhase::Locked => state.locked_input(key, world),
        ReaderPhase::Password => state.password_input(key, world),
        ReaderPhase::Menu => state.menu_input(key, world),
        ReaderPhase::Page => state.page_input(key, world),
    };
    if !matches!(
        outcome,
        ReaderOutcome::Ignored | ReaderOutcome::Closed { .. }
    ) {
        state.redraw(world);
    }
    outcome
}

impl ReaderState {
    /// The definition this reader shows.
    pub fn definition(&self) -> &ReaderDefinition {
        &self.definition
    }
    /// The object the open word was given (0 for none).
    pub fn object(&self) -> ObjectRef {
        self.object
    }
    /// The id of the last entry acted on, if any.
    pub fn last_entry(&self) -> Option<&str> {
        self.last_entry.as_deref()
    }
    /// The grid row of the selection a platform highlights: the selected
    /// entry of a menu, or the selected choice of the lock screen.
    pub fn selected_row(&self) -> Option<usize> {
        match self.phase {
            ReaderPhase::Menu if !self.shown.is_empty() => Some(self.entry_row() + self.selected),
            ReaderPhase::Locked => Some(self.lock_choice_row() + self.selected),
            _ => None,
        }
    }
    /// The number of entries the current menu shows.
    pub fn shown_entries(&self) -> usize {
        self.shown.len()
    }
    /// The columns of the page indicator on row 23, when it shows.
    pub fn indicator_columns(&self) -> Option<std::ops::Range<usize>> {
        (self.phase == ReaderPhase::Page).then(|| {
            let width = self.indicator().len().min(COLUMNS);
            COLUMNS - width..COLUMNS
        })
    }
    /// Whether the "take a copy" choice shows: a document's last page with
    /// `copy_gvar` set.
    pub fn copy_offered(&self) -> bool {
        self.kind == ReaderKind::Document
            && self.definition.copy_gvar >= 0
            && self.page + 1 == self.pages
    }
    fn indicator(&self) -> Vec<u8> {
        format!("{}/{}", self.page + 1, self.pages).into_bytes()
    }
    /// The first row after the header and its blank row.
    fn entry_row(&self) -> usize {
        self.header.len() + 1
    }
    /// The row of the lock screen's first choice.
    fn lock_choice_row(&self) -> usize {
        self.entry_row() + self.locked_lines().len() + 1
    }
    /// The locked text's rows, cut so the two choices fit above row 23.
    fn locked_lines(&self) -> Vec<Vec<u8>> {
        let mut lines = self.paragraph(self.definition.locked_text);
        let room = FOOTER_ROW.saturating_sub(self.entry_row() + 3);
        lines.truncate(room);
        lines
    }
    /// Message `id` wrapped, or nothing for -1.
    fn paragraph(&self, id: i32) -> Vec<Vec<u8>> {
        if id < 0 {
            return Vec::new();
        }
        wrap(&text(&self.messages, id))
    }
    /// The body rows of a page: a document's from row 2, a terminal's below
    /// its header.
    fn body_first_row(&self) -> usize {
        match self.kind {
            ReaderKind::Document => *BODY_ROWS.start(),
            ReaderKind::Terminal => self.entry_row(),
        }
    }
    fn show_text(&mut self, pages: Vec<Vec<Vec<u8>>>) {
        self.pages = pages.len().max(1);
        self.text = pages;
        self.page = 0;
        self.phase = ReaderPhase::Page;
    }
    fn close(&mut self, result: i32, chose: bool) -> ReaderOutcome {
        ReaderOutcome::Closed { result, chose }
    }
    /// The entries of the current menu whose condition holds.
    fn shown_in(&self, world: &WorldState) -> Vec<usize> {
        self.definition
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                entry.menu == self.menu
                    && (entry.condition_gvar < 0
                        || global(world, entry.condition_gvar) >= entry.condition_min)
            })
            .map(|(index, _)| index)
            .collect()
    }
    /// Lay the current screen out on the grid.
    fn redraw(&mut self, world: &WorldState) {
        self.grid.clear();
        for (row, line) in self.header.iter().enumerate() {
            self.grid.put(row, 0, line);
        }
        let first = self.entry_row();
        let footer = self.definition.footer;
        let mut footer_shown = self.kind == ReaderKind::Terminal;
        match self.phase {
            ReaderPhase::Menu => {
                self.shown = self.shown_in(world);
                self.selected = self.selected.min(self.shown.len().saturating_sub(1));
                for (number, index) in self.shown.clone().into_iter().enumerate() {
                    let entry = &self.definition.entries[index];
                    let mut line = format!("[{}] ", number + 1).into_bytes();
                    line.extend(text(&self.messages, entry.text));
                    self.grid.put(first + number, 0, &line);
                }
            }
            ReaderPhase::Locked => {
                let lines = self.locked_lines();
                for (offset, line) in lines.iter().enumerate() {
                    self.grid.put(first + offset, 0, line);
                }
                let choices = self.lock_choice_row();
                self.grid
                    .put(choices, 0, &[b"[1] ", USE_SKILL_TEXT].concat());
                self.grid
                    .put(choices + 1, 0, &[b"[2] ", LEAVE_TEXT].concat());
            }
            ReaderPhase::Password => {
                let lines = self.locked_lines();
                for (offset, line) in lines.iter().enumerate() {
                    self.grid.put(first + offset, 0, line);
                }
                let mut typed = PASSWORD_PROMPT.to_vec();
                typed.extend(std::iter::repeat_n(b'*', self.password.len()));
                self.grid.put(first + lines.len() + 1, 0, &typed);
            }
            ReaderPhase::LockedOut => {
                let lines = self.paragraph(self.definition.lockout_text);
                for (offset, line) in lines.iter().take(FOOTER_ROW - first).enumerate() {
                    self.grid.put(first + offset, 0, line);
                }
            }
            ReaderPhase::Page => {
                footer_shown = false;
                if self.kind == ReaderKind::Document {
                    let title = wrap(&text(&self.messages, self.definition.title));
                    self.grid.put(0, 0, &title[0]);
                }
                let start = self.body_first_row();
                if let Some(rows) = self.text.get(self.page) {
                    for (offset, row) in rows.iter().enumerate() {
                        if start + offset <= LAST_BODY_ROW {
                            self.grid.put(start + offset, 0, row);
                        }
                    }
                }
                self.grid.put_right(FOOTER_ROW, &self.indicator());
                if self.copy_offered() {
                    self.grid.put(FOOTER_ROW, 0, COPY_TEXT);
                }
            }
        }
        if footer_shown && footer >= 0 {
            let line = text(&self.messages, footer);
            self.grid.put(FOOTER_ROW, 0, &line);
        }
    }
    fn menu_input(&mut self, key: ReaderKey, world: &mut WorldState) -> ReaderOutcome {
        match key {
            ReaderKey::Up if self.selected > 0 => {
                self.selected -= 1;
                ReaderOutcome::Changed
            }
            ReaderKey::Down if self.selected + 1 < self.shown.len() => {
                self.selected += 1;
                ReaderOutcome::Changed
            }
            ReaderKey::Enter if !self.shown.is_empty() => self.choose(self.selected, world),
            ReaderKey::Digit(digit @ 1..=9) if usize::from(digit) <= self.shown.len() => {
                self.choose(usize::from(digit) - 1, world)
            }
            ReaderKey::Click { column: _, row, .. } => {
                let row = usize::from(row);
                let first = self.entry_row();
                match row.checked_sub(first) {
                    Some(index) if index < self.shown.len() => self.choose(index, world),
                    _ => ReaderOutcome::Ignored,
                }
            }
            ReaderKey::Escape if self.menu.is_empty() => self.close(0, false),
            ReaderKey::Escape => {
                let left = std::mem::take(&mut self.menu);
                self.menu = self
                    .definition
                    .entry_by_id(&left)
                    .map(|entry| entry.menu.clone())
                    .unwrap_or_default();
                let shown = self.shown_in(world);
                self.selected = shown
                    .iter()
                    .position(|index| self.definition.entries[*index].id == left)
                    .unwrap_or(0);
                ReaderOutcome::Changed
            }
            _ => ReaderOutcome::Ignored,
        }
    }
    /// Act on the `index`th shown entry (§3.4 item 6).
    fn choose(&mut self, index: usize, world: &mut WorldState) -> ReaderOutcome {
        let Some(entry) = self
            .shown
            .get(index)
            .and_then(|at| self.definition.entries.get(*at))
            .cloned()
        else {
            return ReaderOutcome::Ignored;
        };
        self.selected = index;
        self.last_entry = Some(entry.id.clone());
        match entry.action {
            EntryAction::Page { first } => {
                let capacity = LAST_BODY_ROW + 1 - self.entry_row();
                self.show_text(paginate(body(&self.messages, first), capacity));
                ReaderOutcome::Chose
            }
            EntryAction::Menu => {
                self.menu = entry.id.clone();
                self.selected = 0;
                ReaderOutcome::Chose
            }
            EntryAction::SetGvar { gvar, value } => {
                set_global(world, gvar, value);
                ReaderOutcome::Chose
            }
            EntryAction::Unlock { result } => {
                self.unlock(world);
                self.close(result, true)
            }
            EntryAction::Result { result } => self.close(result, true),
            EntryAction::Close => self.close(0, true),
        }
    }
    /// `obj_unlock` on the object the open word was given (SPEC-005 §2.5);
    /// a null object is a diagnostic.
    fn unlock(&self, world: &mut WorldState) {
        if self.object == 0 {
            world.diagnostic(format!(
                "reader {}: unlock has no object; nothing is unlocked",
                self.id
            ));
            return;
        }
        if let Some(object) = world.get_mut(self.object)
            && let Some(mut lock) = object.lock()
        {
            lock.0 &= !LockFlags::LOCKED.0;
            object.set_lock(lock);
        }
    }
    fn page_input(&mut self, key: ReaderKey, world: &mut WorldState) -> ReaderOutcome {
        let document = self.kind == ReaderKind::Document;
        let previous = |state: &mut Self| {
            if state.page == 0 {
                return ReaderOutcome::Ignored;
            }
            state.page -= 1;
            ReaderOutcome::Changed
        };
        let next = |state: &mut Self| {
            if state.page + 1 >= state.pages {
                return ReaderOutcome::Ignored;
            }
            state.page += 1;
            ReaderOutcome::Changed
        };
        match key {
            ReaderKey::PageUp | ReaderKey::Left => previous(self),
            ReaderKey::PageDown | ReaderKey::Right => next(self),
            ReaderKey::Enter if document => next(self),
            ReaderKey::Escape if document => {
                let result = i32::from(self.page + 1 == self.pages);
                self.close(result, false)
            }
            ReaderKey::Enter | ReaderKey::Escape => {
                self.phase = ReaderPhase::Menu;
                self.text.clear();
                self.page = 0;
                self.pages = 1;
                ReaderOutcome::Changed
            }
            ReaderKey::Char(b'c' | b'C') if self.copy_offered() => self.take_copy(world),
            ReaderKey::Click { column, row, .. } if usize::from(row) == FOOTER_ROW => {
                let column = usize::from(column);
                if self.copy_offered() && column < COPY_TEXT.len() {
                    return self.take_copy(world);
                }
                let Some(span) = self.indicator_columns() else {
                    return ReaderOutcome::Ignored;
                };
                if !span.contains(&column) {
                    return ReaderOutcome::Ignored;
                }
                // The left half turns back, the right half on; the middle
                // column of an odd width is the right half's.
                if column < span.start + span.len() / 2 {
                    previous(self)
                } else {
                    next(self)
                }
            }
            _ => ReaderOutcome::Ignored,
        }
    }
    /// §3.4 item 8: the copy global becomes 1 and the document closes with 2.
    fn take_copy(&mut self, world: &mut WorldState) -> ReaderOutcome {
        set_global(world, self.definition.copy_gvar, 1);
        self.close(2, true)
    }
    fn locked_input(&mut self, key: ReaderKey, world: &mut WorldState) -> ReaderOutcome {
        match key {
            ReaderKey::Up if self.selected > 0 => {
                self.selected = 0;
                ReaderOutcome::Changed
            }
            ReaderKey::Down if self.selected == 0 => {
                self.selected = 1;
                ReaderOutcome::Changed
            }
            ReaderKey::Digit(1) => self.use_skill(world),
            ReaderKey::Enter if self.selected == 0 => self.use_skill(world),
            ReaderKey::Digit(2) | ReaderKey::Enter => self.close(0, true),
            ReaderKey::Escape => self.close(0, false),
            ReaderKey::Click { row, .. } => {
                match usize::from(row).checked_sub(self.lock_choice_row()) {
                    Some(0) => {
                        self.selected = 0;
                        self.use_skill(world)
                    }
                    Some(1) => self.close(0, true),
                    _ => ReaderOutcome::Ignored,
                }
            }
            _ => ReaderOutcome::Ignored,
        }
    }
    /// §3.4 item 3: one SPEC-006 §3.4 skill check on the player's effective
    /// skill plus `lock_modifier`, in the shared generator.
    fn use_skill(&mut self, world: &mut WorldState) -> ReaderOutcome {
        let player = world.player;
        let index = usize::try_from(self.definition.lock_skill).unwrap_or(0);
        let skill = world
            .get(player)
            .and_then(|object| object.character.as_ref())
            .map_or(0, |sheet| sheet.skill(index, world.context(player)));
        let critical = world.effective(player, CRITICAL_CHANCE);
        let ticks = world.clock.ticks;
        let check = rng::skill_check(
            skill,
            self.definition.lock_modifier,
            critical,
            ticks,
            &mut world.rng,
        );
        match check {
            Ok(check) if check.code >= 2 => self.pass_gate(true, world),
            Ok(check) => self.fail_attempt(world, check.code == 0),
            Err(error) => {
                world.diagnostic(format!("reader {}: skill check: {error}", self.id));
                self.fail_attempt(world, false)
            }
        }
    }
    /// A gate passed: the password follows the lock when both are set;
    /// past the last gate, `unlocked_gvar` becomes 1 and the menu shows.
    fn pass_gate(&mut self, from_lock: bool, world: &mut WorldState) -> ReaderOutcome {
        self.selected = 0;
        if from_lock && self.definition.password >= 0 {
            self.phase = ReaderPhase::Password;
            self.password.clear();
            return ReaderOutcome::Chose;
        }
        set_global(world, self.definition.unlocked_gvar, 1);
        self.phase = ReaderPhase::Menu;
        self.menu.clear();
        ReaderOutcome::Chose
    }
    /// A failed attempt: `attempts_gvar` goes up by one, or to `attempts`
    /// on a critical failure; at the limit the terminal locks out.
    fn fail_attempt(&mut self, world: &mut WorldState, critical: bool) -> ReaderOutcome {
        let gvar = self.definition.attempts_gvar;
        let attempts = self.definition.attempts;
        let count = if critical {
            attempts
        } else {
            global(world, gvar).saturating_add(1)
        };
        set_global(world, gvar, count);
        if gvar >= 0 && global(world, gvar) >= attempts {
            self.phase = ReaderPhase::LockedOut;
        }
        ReaderOutcome::Chose
    }
    fn password_input(&mut self, key: ReaderKey, world: &mut WorldState) -> ReaderOutcome {
        let typed = match key {
            ReaderKey::Char(byte @ 0x20..=0x7e) => Some(byte),
            ReaderKey::Digit(digit @ 1..=9) => Some(b'0' + digit),
            _ => None,
        };
        if let Some(byte) = typed {
            if self.password.len() >= PASSWORD_BYTES {
                return ReaderOutcome::Ignored;
            }
            self.password.push(byte);
            return ReaderOutcome::Changed;
        }
        match key {
            ReaderKey::Backspace if !self.password.is_empty() => {
                self.password.pop();
                ReaderOutcome::Changed
            }
            ReaderKey::Enter => {
                let wanted = self.messages.get(self.definition.password);
                if wanted.is_none() {
                    world.diagnostic(format!(
                        "reader {}: password message {} is missing; no password matches",
                        self.id, self.definition.password
                    ));
                }
                let matches =
                    wanted.is_some_and(|message| message.text.eq_ignore_ascii_case(&self.password));
                self.password.clear();
                if matches {
                    self.pass_gate(false, world)
                } else {
                    self.fail_attempt(world, false)
                }
            }
            ReaderKey::Escape => self.close(0, false),
            _ => ReaderOutcome::Ignored,
        }
    }
}
