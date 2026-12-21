//! SPEC-018 Revision 7 §5.10: a quest's log, from the mod layers'
//! `[[quest_log]]` rows. A row shows while its campaign variable is at or
//! above its `min`; the log is the quest's own line, then each shown row's
//! message in registry order, wrapped and paged like a holodisk (35 lines
//! a page). It is derived from campaign globals each time it is opened:
//! nothing of it is saved or hashed.
use crate::RECORDS_PER_PAGE;
use vault_formats::mod_manifest::QuestLogRow;

/// Whether `row` shows under `gvars`: its variable exists and is at least
/// `min`. A variable past the campaign's never shows (§5.10 safe rule).
pub fn row_shown(row: &QuestLogRow, gvars: &[i32]) -> bool {
    usize::try_from(row.global)
        .ok()
        .and_then(|global| gvars.get(global))
        .is_some_and(|value| *value >= row.min)
}

/// The rows of quest `quest` that show, in registry order (lowest layer
/// first, then table order).
pub fn shown_rows<'a>(
    rows: &'a [QuestLogRow],
    quest: usize,
    gvars: &[i32],
) -> Vec<&'a QuestLogRow> {
    rows.iter()
        .filter(|row| usize::try_from(row.quest).is_ok_and(|row| row == quest))
        .filter(|row| row_shown(row, gvars))
        .collect()
}

/// Whether quest `quest` can be selected: at least one of its rows shows.
/// A quest without a shown row looks and acts as before §5.10.
pub fn selectable(rows: &[QuestLogRow], quest: usize, gvars: &[i32]) -> bool {
    rows.iter().any(|row| {
        usize::try_from(row.quest).is_ok_and(|row| row == quest) && row_shown(row, gvars)
    })
}

/// One screen line of a log page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogLine {
    /// A line of the quest's own text (its number and description), drawn
    /// as the location's quest list draws it.
    Entry(Vec<u8>),
    /// A line of a log row's message.
    Text(Vec<u8>),
    /// The blank line before each row's message.
    Blank,
}

/// A logged, non-fatal quest-log lookup problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestLogDiagnostic {
    /// The row's message is absent (or its file is): the row is skipped.
    MissingLine {
        quest: usize,
        msg: String,
        line: i32,
    },
}
impl std::fmt::Display for QuestLogDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingLine { quest, msg, line } => write!(
                f,
                "quest {quest} log: message {line} of {msg} is missing; the row is skipped"
            ),
        }
    }
}

/// A quest's log, paged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestLog {
    /// The `quests.txt` row.
    pub quest: usize,
    /// The quest's own line is struck through and dimmed.
    pub completed: bool,
    pub records: Vec<LogLine>,
    /// `floor((records - 1) / 35)`, at least 0.
    pub last_page: usize,
    pub diagnostics: Vec<QuestLogDiagnostic>,
}
impl QuestLog {
    /// Lines of `page`; a page past the end is empty.
    pub fn page(&self, page: usize) -> &[LogLine] {
        let start = page
            .saturating_mul(RECORDS_PER_PAGE)
            .min(self.records.len());
        let end = (start + RECORDS_PER_PAGE).min(self.records.len());
        &self.records[start..end]
    }
    /// The page counter's total: last-page index + 1.
    pub fn page_count(&self) -> usize {
        self.last_page + 1
    }
}

/// Quest `quest`'s log: `entry` (its numbered line) wrapped, then for each
/// shown row a blank line and the row's message wrapped. `text` looks a
/// message up (`None` when it or its file is missing: the row is skipped
/// with one diagnostic); `wrap` is the Pip-Boy's word wrapper (`None`, a
/// failure, skips that text as the quest list does).
pub fn quest_log(
    quest: usize,
    completed: bool,
    entry: &[u8],
    rows: &[QuestLogRow],
    gvars: &[i32],
    text: impl Fn(&str, i32) -> Option<Vec<u8>>,
    wrap: impl Fn(&[u8]) -> Option<Vec<Vec<u8>>>,
) -> QuestLog {
    let mut records: Vec<LogLine> = wrap(entry)
        .unwrap_or_default()
        .into_iter()
        .map(LogLine::Entry)
        .collect();
    let mut diagnostics = Vec::new();
    for row in shown_rows(rows, quest, gvars) {
        let Some(message) = text(&row.msg, row.line) else {
            diagnostics.push(QuestLogDiagnostic::MissingLine {
                quest,
                msg: row.msg.clone(),
                line: row.line,
            });
            continue;
        };
        let Some(lines) = wrap(&message) else {
            continue;
        };
        records.push(LogLine::Blank);
        records.extend(lines.into_iter().map(LogLine::Text));
    }
    QuestLog {
        quest,
        completed,
        last_page: records.len().saturating_sub(1) / RECORDS_PER_PAGE,
        records,
        diagnostics,
    }
}

#[cfg(test)]
#[path = "quest_log_tests.rs"]
mod tests;
