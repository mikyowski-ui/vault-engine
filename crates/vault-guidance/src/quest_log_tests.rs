//! SPEC-018 Revision 7 vector 8.7.1: per-quest logs, synthetic rows only.
use super::*;

fn row(quest: u32, global: u32, min: i32, line: i32) -> QuestLogRow {
    QuestLogRow {
        quest,
        global,
        min,
        msg: "tc_log.msg".into(),
        line,
    }
}
/// The synthetic message file: ids 1200-1203, `Error` nowhere.
fn text(msg: &str, line: i32) -> Option<Vec<u8>> {
    (msg == "tc_log.msg" && (1200..=1203).contains(&line))
        .then(|| format!("Stage {}", line - 1200).into_bytes())
}
/// One line per text: no wrapping needed.
fn whole(text: &[u8]) -> Option<Vec<Vec<u8>>> {
    Some(vec![text.to_vec()])
}

#[test]
fn rows_show_at_and_above_min_but_not_below() {
    let rows = [row(2, 7, 2, 1200)];
    for (value, shown) in [(1, false), (2, true), (3, true), (-5, false)] {
        let mut gvars = vec![0; 10];
        gvars[7] = value;
        assert_eq!(row_shown(&rows[0], &gvars), shown, "value {value}");
        assert_eq!(selectable(&rows, 2, &gvars), shown, "value {value}");
    }
    // A negative minimum shows at 0; a variable past the campaign's never.
    assert!(row_shown(&row(0, 3, -1, 1200), &[0; 4]));
    assert!(!row_shown(&row(0, 4, -1, 1200), &[0; 4]));
    // Another quest's rows do not make a quest selectable.
    assert!(!selectable(&rows, 1, &[9; 10]));
}

#[test]
fn rows_keep_table_order_and_skip_unreached_rows() {
    let rows = [
        row(2, 7, 3, 1202),
        row(1, 7, 0, 1203),
        row(2, 7, 1, 1200),
        row(2, 8, 1, 1201),
    ];
    let mut gvars = vec![0; 10];
    gvars[7] = 2;
    gvars[8] = 1;
    let log = quest_log(2, false, b"1. Find Vic", &rows, &gvars, text, whole);
    assert_eq!(
        log.records,
        [
            LogLine::Entry(b"1. Find Vic".to_vec()),
            LogLine::Blank,
            LogLine::Text(b"Stage 0".to_vec()),
            LogLine::Blank,
            LogLine::Text(b"Stage 1".to_vec()),
        ]
    );
    assert_eq!((log.last_page, log.page_count()), (0, 1));
    assert!(log.diagnostics.is_empty());
    // At 3 the first row joins, first as the table has it.
    gvars[7] = 3;
    let log = quest_log(2, true, b"1. Find Vic", &rows, &gvars, text, whole);
    assert!(log.completed);
    assert_eq!(log.records[2], LogLine::Text(b"Stage 2".to_vec()));
    assert_eq!(log.records.len(), 7);
}

#[test]
fn a_missing_line_is_skipped_with_one_diagnostic() {
    let rows = [row(0, 0, 0, 1200), row(0, 0, 0, 1299), row(0, 0, 0, 1201)];
    let log = quest_log(0, false, b"1. Q", &rows, &[0], text, whole);
    assert_eq!(
        log.records,
        [
            LogLine::Entry(b"1. Q".to_vec()),
            LogLine::Blank,
            LogLine::Text(b"Stage 0".to_vec()),
            LogLine::Blank,
            LogLine::Text(b"Stage 1".to_vec()),
        ]
    );
    assert_eq!(
        log.diagnostics,
        [QuestLogDiagnostic::MissingLine {
            quest: 0,
            msg: "tc_log.msg".into(),
            line: 1299,
        }]
    );
    assert_eq!(
        log.diagnostics[0].to_string(),
        "quest 0 log: message 1299 of tc_log.msg is missing; the row is skipped"
    );
}

#[test]
fn text_wraps_and_pages_by_35_lines() {
    // A wrapper of 4 bytes a line: "Stage 0" is two lines, "1. Q" one.
    let four = |text: &[u8]| Some(text.chunks(4).map(<[u8]>::to_vec).collect());
    let rows: Vec<QuestLogRow> = (0..12).map(|_| row(0, 0, 0, 1200)).collect();
    let log = quest_log(0, false, b"1. Q", &rows, &[0], text, four);
    // 1 entry line, then 12 times a blank and 2 lines: 37 lines.
    assert_eq!(log.records.len(), 37);
    assert_eq!(log.records[2], LogLine::Text(b"Stag".to_vec()));
    assert_eq!(log.records[3], LogLine::Text(b"e 0".to_vec()));
    assert_eq!((log.last_page, log.page_count()), (1, 2));
    assert_eq!(log.page(0).len(), 35);
    assert_eq!(log.page(1).len(), 2);
    assert!(log.page(usize::MAX).is_empty());
    // Exactly 35 lines stay one page.
    let rows: Vec<QuestLogRow> = (0..17).map(|_| row(0, 0, 0, 1200)).collect();
    let log = quest_log(0, false, b"Q", &rows, &[0], text, whole);
    assert_eq!((log.records.len(), log.last_page), (35, 0));
    // A wrap failure skips that text, as the quest list does.
    let log = quest_log(0, false, b"Q", &rows[..1], &[0], text, |_| None);
    assert!(log.records.is_empty());
    assert_eq!(log.last_page, 0);
}
