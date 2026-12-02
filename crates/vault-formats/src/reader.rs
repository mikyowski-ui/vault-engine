//! Reader definitions of mod layers (`[[readers]]`): documents and terminals
//! (owner brief `docs/terminal-and-note-modal.md` §2.2-2.3, SPEC-024a
//! Revision 7). Engine extension, not part of the original games.
//!
//! A definition file uses the manifest's TOML subset: strings, integers, `#`
//! comments and the `[[entry]]` array table. Every key not listed here is an
//! error, and so is every check of the brief's §4 items 2 to 6 that the file
//! alone can answer. Whether a global lies inside the campaign's variable
//! count is checked when a session starts, where that count is known.
//!
//! ```toml
//! kind = "document"
//! messages = "tc_docs.msg"   # under text/<language>/game/
//! title = 900                # message id
//! first = 1000               # first content id; at most 500 ids are read
//! style = "paper"            # optional: "paper" (default) or "terminal"
//! copy_gvar = -1             # optional: a global set to 1 by "take a copy"
//! ```
//!
//! ```toml
//! kind = "terminal"
//! messages = "tc_term.msg"
//! header = 100               # first header message id
//! header_lines = 2           # optional, default 1: header records 100, 101
//! footer = 102               # optional, default -1 (none)
//!
//! [[entry]]
//! id = "door"
//! text = 201
//! action = "unlock"
//! result = 2
//! ```
use crate::vfs::{VfsPath, strip_comment, toml_string};
use std::fmt;

/// SPEC-013's skill indexes: what `lock_skill` may name besides -1.
pub const SKILL_INDEXES: std::ops::RangeInclusive<i32> = 0..=17;
/// `attempts`'s range.
pub const ATTEMPTS: std::ops::RangeInclusive<i32> = 1..=99;
/// `header_lines`'s range: a menu keeps rows for a blank row, nine entries
/// and the footer below its header.
pub const HEADER_LINES: std::ops::RangeInclusive<i32> = 0..=12;
/// The most entries one menu holds (§3.1 item 5).
pub const MAX_MENU_ENTRIES: usize = 9;
/// The largest definition file read.
pub const MAX_READER_BYTES: usize = 1 << 20;

/// What a reader shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderKind {
    /// Pages of text with a title (§2.2).
    Document,
    /// A header, a menu of entries, and optionally a lock (§2.3).
    Terminal,
}
impl ReaderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Terminal => "terminal",
        }
    }
}

/// How a reader is drawn (§3.2): the grid and its pages never depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderStyle {
    /// The grid in font 101 on a plain panel.
    Paper,
    /// The grid on black, in a one-colour font with fixed cells.
    Terminal,
}
impl ReaderStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Paper => "paper",
            Self::Terminal => "terminal",
        }
    }
}

/// What choosing an entry does (§3.4 item 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryAction {
    /// Shows the text from content id `first`, read as a document's.
    Page { first: i32 },
    /// Opens the sub-menu whose entries name this entry's id in `menu`.
    Menu,
    /// Sets global `gvar` to `value`, and the reader stays.
    SetGvar { gvar: i32, value: i32 },
    /// Unlocks the object the open word was given, then closes with
    /// `result`.
    Unlock { result: i32 },
    /// Closes with `result`.
    Result { result: i32 },
    /// Closes with result 0.
    Close,
}
impl EntryAction {
    /// The action's name in a definition file.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Page { .. } => "page",
            Self::Menu => "menu",
            Self::SetGvar { .. } => "set_gvar",
            Self::Unlock { .. } => "unlock",
            Self::Result { .. } => "result",
            Self::Close => "close",
        }
    }
}

/// One `[[entry]]` of a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderEntry {
    /// `[a-z0-9_-]`, 1 to 32 bytes, unique in the file.
    pub id: String,
    /// `""` for the top menu, otherwise the id of an entry of action `menu`.
    pub menu: String,
    /// The message id of the entry's line.
    pub text: i32,
    /// The entry shows only while this global is at least
    /// [`Self::condition_min`]; -1 always shows it.
    pub condition_gvar: i32,
    pub condition_min: i32,
    pub action: EntryAction,
}

/// A parsed reader definition file. Keys of the other kind keep their
/// defaults: a document has no entries, and a terminal no title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderDefinition {
    pub kind: ReaderKind,
    /// A message file name under `text/<language>/game/`: one path
    /// component ending `.msg`.
    pub messages: String,
    /// Default `paper` for a document and `terminal` for a terminal.
    pub style: ReaderStyle,
    /// Document: the title's message id.
    pub title: i32,
    /// Document: the first content id.
    pub first: i32,
    /// Document: the global "take a copy" sets to 1, or -1.
    pub copy_gvar: i32,
    /// Terminal: the first header message id.
    pub header: i32,
    /// Terminal: how many header records, from `header`.
    pub header_lines: i32,
    /// Terminal: the footer's message id, or -1.
    pub footer: i32,
    /// Terminal: the SPEC-013 skill of the lock, or -1 for none.
    pub lock_skill: i32,
    pub lock_modifier: i32,
    pub attempts: i32,
    /// Terminal: the global failed attempts are counted in, or -1.
    pub attempts_gvar: i32,
    /// Terminal: the global set to 1 once unlocked, or -1.
    pub unlocked_gvar: i32,
    /// Terminal: the password's message id, or -1 for none.
    pub password: i32,
    /// Terminal: the locked screen's message id, or -1 for none.
    pub locked_text: i32,
    /// Terminal: the lockout screen's message id, or -1 for none.
    pub lockout_text: i32,
    /// Terminal: the entries, in file order.
    pub entries: Vec<ReaderEntry>,
}
impl Default for ReaderDefinition {
    fn default() -> Self {
        Self {
            kind: ReaderKind::Document,
            messages: String::new(),
            style: ReaderStyle::Paper,
            title: 0,
            first: 0,
            copy_gvar: -1,
            header: 0,
            header_lines: 1,
            footer: -1,
            lock_skill: -1,
            lock_modifier: 0,
            attempts: 3,
            attempts_gvar: -1,
            unlocked_gvar: -1,
            password: -1,
            locked_text: -1,
            lockout_text: -1,
            entries: Vec::new(),
        }
    }
}

/// A malformed definition file: the line (one-based; 0 for the whole file)
/// and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderError {
    pub line: usize,
    pub message: String,
}
impl fmt::Display for ReaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            formatter.write_str(&self.message)
        } else {
            write!(formatter, "line {}: {}", self.line, self.message)
        }
    }
}
impl std::error::Error for ReaderError {}

/// A reader or entry id: `[a-z0-9_-]`, 1 to 32 bytes.
pub fn is_reader_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

/// A message file name: one path component ending `.msg` (any case), with
/// no control byte.
pub fn is_message_file(name: &str) -> bool {
    !name.contains(['/', '\\'])
        && !name.bytes().any(|byte| byte.is_ascii_control())
        && name.len() > 4
        && name.to_ascii_lowercase().ends_with(".msg")
        && VfsPath::new(name).is_ok_and(|path| path.as_str().eq_ignore_ascii_case(name))
}

/// One value of the subset.
#[derive(Debug, Clone)]
enum Value {
    String(String),
    Integer(i64),
}

/// A key with its value and line.
#[derive(Debug, Clone)]
struct Field {
    key: String,
    value: Value,
    line: usize,
}

fn value(text: &str) -> Result<Value, String> {
    let text = text.trim();
    if text.starts_with(['"', '\'']) {
        let (string, rest) = toml_string(text).map_err(|error| match error {
            crate::VfsError::LoadOrder(message) => message,
            other => other.to_string(),
        })?;
        if !rest.trim().is_empty() {
            return Err(format!("unexpected `{}` after the value", rest.trim()));
        }
        return Ok(Value::String(string));
    }
    let digits = text
        .strip_prefix(['+', '-'])
        .unwrap_or(text)
        .replace('_', "");
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "expected a string or a decimal integer at {text:?}"
        ));
    }
    let magnitude: i64 = digits
        .parse()
        .map_err(|_| format!("{text} is out of range"))?;
    Ok(Value::Integer(if text.starts_with('-') {
        -magnitude
    } else {
        magnitude
    }))
}

/// The keys of one table, read once each.
struct Table {
    fields: Vec<Field>,
    /// The line the table began on (0 for the top level).
    line: usize,
    /// The table's name in messages.
    name: &'static str,
}
impl Table {
    fn get(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.key == key)
    }
    fn missing(&self, key: &str) -> ReaderError {
        ReaderError {
            line: self.line,
            message: if self.name.is_empty() {
                format!("`{key}` is missing")
            } else {
                format!("`[[{}]]` needs `{key}`", self.name)
            },
        }
    }
    /// Every key must be in `allowed`.
    fn only(&self, allowed: &[&str], what: &str) -> Result<(), ReaderError> {
        match self
            .fields
            .iter()
            .find(|field| !allowed.contains(&field.key.as_str()))
        {
            Some(field) => Err(ReaderError {
                line: field.line,
                message: format!("unknown key `{}` in {what}", field.key),
            }),
            None => Ok(()),
        }
    }
    fn string(&self, key: &str) -> Result<Option<(String, usize)>, ReaderError> {
        match self.get(key) {
            None => Ok(None),
            Some(Field {
                value: Value::String(text),
                line,
                ..
            }) => Ok(Some((text.clone(), *line))),
            Some(field) => Err(ReaderError {
                line: field.line,
                message: format!("`{key}` expects a string"),
            }),
        }
    }
    /// An integer in `range`, or `default` when absent (`None`: required).
    fn integer(
        &self,
        key: &str,
        range: std::ops::RangeInclusive<i64>,
        default: Option<i32>,
    ) -> Result<i32, ReaderError> {
        let Some(field) = self.get(key) else {
            return default.ok_or_else(|| self.missing(key));
        };
        let expects = format!(
            "`{key}` is a whole number from {} to {}",
            range.start(),
            range.end()
        );
        match field.value {
            Value::Integer(number) if range.contains(&number) => Ok(number as i32),
            Value::Integer(number) => Err(ReaderError {
                line: field.line,
                message: format!("{expects}, not {number}"),
            }),
            Value::String(_) => Err(ReaderError {
                line: field.line,
                message: expects,
            }),
        }
    }
    /// A global index: -1 (none) or more (§4 item 6).
    fn global(&self, key: &str) -> Result<i32, ReaderError> {
        self.integer(key, -1..=i64::from(i32::MAX), Some(-1))
    }
    /// A message id: 0 or more, required.
    fn message(&self, key: &str) -> Result<i32, ReaderError> {
        self.integer(key, 0..=i64::from(i32::MAX), None)
    }
    /// A message id or -1 for none, default -1.
    fn optional_message(&self, key: &str) -> Result<i32, ReaderError> {
        self.integer(key, -1..=i64::from(i32::MAX), Some(-1))
    }
    fn number(&self, key: &str, default: i32) -> Result<i32, ReaderError> {
        self.integer(
            key,
            i64::from(i32::MIN)..=i64::from(i32::MAX),
            Some(default),
        )
    }
}

const DOCUMENT_KEYS: [&str; 6] = ["kind", "messages", "title", "first", "style", "copy_gvar"];
const TERMINAL_KEYS: [&str; 14] = [
    "kind",
    "messages",
    "style",
    "header",
    "header_lines",
    "footer",
    "lock_skill",
    "lock_modifier",
    "attempts",
    "attempts_gvar",
    "unlocked_gvar",
    "password",
    "locked_text",
    "lockout_text",
];
const ENTRY_KEYS: [&str; 10] = [
    "id",
    "menu",
    "text",
    "condition_gvar",
    "condition_min",
    "action",
    "page",
    "gvar",
    "value",
    "result",
];
const ACTIONS: [&str; 6] = ["page", "menu", "set_gvar", "unlock", "result", "close"];

impl ReaderDefinition {
    /// Parse and check a definition file; the first problem is an error
    /// naming its line.
    pub fn parse(text: &str) -> Result<Self, ReaderError> {
        let mut top = Table {
            fields: Vec::new(),
            line: 0,
            name: "",
        };
        let mut entries: Vec<Table> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let error = |message: String| ReaderError { line, message };
            let raw = if index == 0 {
                raw.strip_prefix('\u{feff}').unwrap_or(raw)
            } else {
                raw
            };
            let trimmed = strip_comment(raw).trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('[') {
                let name = trimmed
                    .strip_prefix("[[")
                    .and_then(|rest| rest.strip_suffix("]]"))
                    .map(str::trim);
                if name != Some("entry") {
                    return Err(error(format!(
                        "unknown table `{trimmed}` (only `[[entry]]`)"
                    )));
                }
                entries.push(Table {
                    fields: Vec::new(),
                    line,
                    name: "entry",
                });
                continue;
            }
            let (key, rest) = trimmed
                .split_once('=')
                .ok_or_else(|| error("expected `key = value`".into()))?;
            let key = key.trim();
            let value = value(rest).map_err(error)?;
            let table = entries.last_mut().unwrap_or(&mut top);
            if table.get(key).is_some() {
                return Err(error(format!("duplicate key `{key}`")));
            }
            table.fields.push(Field {
                key: key.to_owned(),
                value,
                line,
            });
        }
        let kind = match top.string("kind")? {
            None => return Err(top.missing("kind")),
            Some((kind, _)) if kind == "document" => ReaderKind::Document,
            Some((kind, _)) if kind == "terminal" => ReaderKind::Terminal,
            Some((kind, line)) => {
                return Err(ReaderError {
                    line,
                    message: format!("`kind` is \"document\" or \"terminal\", not \"{kind}\""),
                });
            }
        };
        let mut definition = Self {
            kind,
            ..Self::default()
        };
        let (messages, line) = top
            .string("messages")?
            .ok_or_else(|| top.missing("messages"))?;
        if !is_message_file(&messages) {
            return Err(ReaderError {
                line,
                message: format!(
                    "`messages` is one file name ending .msg, with no folder, not \"{messages}\""
                ),
            });
        }
        definition.messages = messages;
        definition.style = match top.string("style")? {
            None if kind == ReaderKind::Document => ReaderStyle::Paper,
            None => ReaderStyle::Terminal,
            Some((style, _)) if style == "paper" => ReaderStyle::Paper,
            Some((style, _)) if style == "terminal" => ReaderStyle::Terminal,
            Some((style, line)) => {
                return Err(ReaderError {
                    line,
                    message: format!("`style` is \"paper\" or \"terminal\", not \"{style}\""),
                });
            }
        };
        match kind {
            ReaderKind::Document => {
                top.only(&DOCUMENT_KEYS, "a document")?;
                if let Some(entry) = entries.first() {
                    return Err(ReaderError {
                        line: entry.line,
                        message: "a document has no `[[entry]]`".into(),
                    });
                }
                definition.title = top.message("title")?;
                definition.first = top.message("first")?;
                definition.copy_gvar = top.global("copy_gvar")?;
            }
            ReaderKind::Terminal => {
                top.only(&TERMINAL_KEYS, "a terminal")?;
                definition.terminal(&top)?;
                for entry in &entries {
                    definition.entries.push(Self::entry(entry)?);
                }
                definition.check_entries(&entries)?;
            }
        }
        Ok(definition)
    }
    /// A terminal's top-level keys (§2.3, §4 item 4).
    fn terminal(&mut self, top: &Table) -> Result<(), ReaderError> {
        self.header = top.message("header")?;
        self.header_lines = top.integer(
            "header_lines",
            i64::from(*HEADER_LINES.start())..=i64::from(*HEADER_LINES.end()),
            Some(1),
        )?;
        self.footer = top.optional_message("footer")?;
        self.lock_skill = top.number("lock_skill", -1)?;
        if self.lock_skill != -1 && !SKILL_INDEXES.contains(&self.lock_skill) {
            return Err(ReaderError {
                line: top.get("lock_skill").map_or(0, |field| field.line),
                message: format!(
                    "`lock_skill` is -1 or a skill index from 0 to 17, not {}",
                    self.lock_skill
                ),
            });
        }
        self.lock_modifier = top.number("lock_modifier", 0)?;
        self.attempts = top.integer(
            "attempts",
            i64::from(*ATTEMPTS.start())..=i64::from(*ATTEMPTS.end()),
            Some(3),
        )?;
        self.attempts_gvar = top.global("attempts_gvar")?;
        self.unlocked_gvar = top.global("unlocked_gvar")?;
        self.password = top.optional_message("password")?;
        self.locked_text = top.optional_message("locked_text")?;
        self.lockout_text = top.optional_message("lockout_text")?;
        if (self.lock_skill != -1 || self.password != -1) && self.attempts_gvar == -1 {
            return Err(ReaderError {
                line: 0,
                message: "a terminal with a lock or a password needs `attempts_gvar`".into(),
            });
        }
        Ok(())
    }
    fn entry(table: &Table) -> Result<ReaderEntry, ReaderError> {
        table.only(&ENTRY_KEYS, "`[[entry]]`")?;
        let (id, line) = table.string("id")?.ok_or_else(|| table.missing("id"))?;
        if !is_reader_id(&id) {
            return Err(ReaderError {
                line,
                message: format!("entry `id` is up to 32 of a-z, 0-9, `_` and `-`, not \"{id}\""),
            });
        }
        let menu = table
            .string("menu")?
            .map(|(menu, _)| menu)
            .unwrap_or_default();
        let text = table.message("text")?;
        let condition_gvar = table.global("condition_gvar")?;
        let condition_min = table.number("condition_min", 1)?;
        let (action, line) = table
            .string("action")?
            .ok_or_else(|| table.missing("action"))?;
        let action = match action.as_str() {
            "page" => EntryAction::Page {
                first: table.message("page")?,
            },
            "menu" => EntryAction::Menu,
            "set_gvar" => {
                let gvar = table.integer("gvar", 0..=i64::from(i32::MAX), None)?;
                EntryAction::SetGvar {
                    gvar,
                    value: table.number("value", 0)?,
                }
            }
            "unlock" => EntryAction::Unlock {
                result: table.number("result", 0)?,
            },
            "result" => EntryAction::Result {
                result: table.number("result", 0)?,
            },
            "close" => EntryAction::Close,
            other => {
                return Err(ReaderError {
                    line,
                    message: format!(
                        "`action` is one of {}, not \"{other}\"",
                        ACTIONS
                            .iter()
                            .map(|name| format!("\"{name}\""))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                });
            }
        };
        // The keys an action does not read still take their own rules, so
        // `gvar = -1` on a page entry is fine but `gvar = -2` is not.
        table.global("gvar")?;
        table.number("value", 0)?;
        table.number("result", 0)?;
        table.optional_message("page")?;
        Ok(ReaderEntry {
            id,
            menu,
            text,
            condition_gvar,
            condition_min,
            action,
        })
    }
    /// §4 item 5: duplicate ids, a `menu` naming no menu entry, a menu
    /// cycle, and more than nine entries in one menu.
    fn check_entries(&self, tables: &[Table]) -> Result<(), ReaderError> {
        for (index, entry) in self.entries.iter().enumerate() {
            let line = tables[index].line;
            let at = |message: String| Err(ReaderError { line, message });
            if self.entries[..index]
                .iter()
                .any(|other| other.id == entry.id)
            {
                return at(format!("two entries have id \"{}\"", entry.id));
            }
            if !entry.menu.is_empty()
                && !self
                    .entries
                    .iter()
                    .any(|other| other.id == entry.menu && other.action == EntryAction::Menu)
            {
                return at(format!(
                    "entry \"{}\" names menu \"{}\", which is no entry of action \"menu\"",
                    entry.id, entry.menu
                ));
            }
        }
        for (index, entry) in self.entries.iter().enumerate() {
            // Walk up the menus: reaching the entry again is a cycle, and
            // a walk longer than the entry count must have looped.
            let mut parent = entry.menu.as_str();
            for _ in 0..=self.entries.len() {
                if parent.is_empty() {
                    break;
                }
                if parent == entry.id {
                    return Err(ReaderError {
                        line: tables[index].line,
                        message: format!("entry \"{}\" is inside its own menu", entry.id),
                    });
                }
                parent = self
                    .entries
                    .iter()
                    .find(|other| other.id == parent)
                    .map_or("", |other| other.menu.as_str());
            }
        }
        let mut menus: Vec<&str> = self
            .entries
            .iter()
            .map(|entry| entry.menu.as_str())
            .collect();
        menus.sort_unstable();
        menus.dedup();
        for menu in menus {
            let count = self
                .entries
                .iter()
                .filter(|entry| entry.menu == menu)
                .count();
            if count > MAX_MENU_ENTRIES {
                let shown = if menu.is_empty() {
                    "the top menu"
                } else {
                    menu
                };
                return Err(ReaderError {
                    line: 0,
                    message: format!(
                        "{shown} has {count} entries, and a menu holds at most {MAX_MENU_ENTRIES}"
                    ),
                });
            }
        }
        Ok(())
    }
    /// Every global the definition names (not -1), in file order, with the
    /// key that names it, for the session-start check (§4 item 6).
    pub fn globals(&self) -> Vec<(&'static str, i32)> {
        let mut globals = vec![
            ("copy_gvar", self.copy_gvar),
            ("attempts_gvar", self.attempts_gvar),
            ("unlocked_gvar", self.unlocked_gvar),
        ];
        for entry in &self.entries {
            globals.push(("condition_gvar", entry.condition_gvar));
            if let EntryAction::SetGvar { gvar, .. } = entry.action {
                globals.push(("gvar", gvar));
            }
        }
        globals.retain(|(_, global)| *global >= 0);
        globals
    }
    /// The entries of menu `menu` (`""` the top menu), in file order.
    pub fn menu_entries<'a>(&'a self, menu: &'a str) -> impl Iterator<Item = &'a ReaderEntry> {
        self.entries.iter().filter(move |entry| entry.menu == menu)
    }
    /// The entry with id `id`.
    pub fn entry_by_id(&self, id: &str) -> Option<&ReaderEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }
}
