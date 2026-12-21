//! SPEC-018 Revision 7 §5.10 and vector 8.7.1 on the platform: a mod
//! layer's `[[quest_log]]` rows in the Fallout 2 Pip-Boy, over the
//! synthetic corpus with SPEC-018's fixture quest table. Without rows, or
//! for a quest without a shown row, the pages draw and act as before.
use super::{Page, PipBoy, StatusView};
use crate::{
    config::ModList,
    map_preview::{MapPreview, Screen, state_fixture, test_support::synthetic_corpus},
    preview::PreviewArgs,
};
use std::{path::Path, sync::Arc};
use vault_core::fallout2::{Fallout2Tables, Fallout2World};
use vault_formats::{LocalDirProvider, Vfs};
use vault_guidance::quest_log::LogLine;
use winit::keyboard::KeyCode;

/// The corpus with the preview font and the Pip-Boy, quest and map texts
/// of SPEC-018 vector 8.7 (quest 0 "Kill bugs" and quest 1 "Find Vic" in
/// Arroyo, quest 2 in the Den).
fn corpus() -> tempfile::TempDir {
    let dir = synthetic_corpus();
    std::fs::write(dir.path().join("font1.aaf"), state_fixture::preview_aaf()).unwrap();
    let game = dir.path().join("text/english/game");
    std::fs::write(
        game.join("pipboy.msg"),
        "{201}{}{BACK}\n{202}{}{STATUS}\n{210}{}{Status}\n{211}{}{DATA}\n{212}{}{of}\n\
         {200}{}{MORE}\n{214}{}{DONE}\n",
    )
    .unwrap();
    std::fs::write(
        game.join("quests.msg"),
        "{100}{}{Kill bugs}\n{101}{}{Find Vic}\n{102}{}{Den job}\n",
    )
    .unwrap();
    let mut map = std::fs::read(game.join("map.msg")).unwrap();
    map.extend_from_slice(b"{1500}{}{Arroyo}\n{1501}{}{Den}\n");
    std::fs::write(game.join("map.msg"), map).unwrap();
    dir
}

/// The log's synthetic message file.
const LOG_MSG: &str = "{1200}{}{The elder asked for help.}\n{1201}{}{The bugs are in the cave.}\n\
                       {1202}{}{Short.}\n";

/// A layer with `rows` (`[[quest_log]]` bodies) and `tc_log.msg`.
fn layer(rows: &[&str], long: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut manifest = String::from("name = \"Quest log\"\n");
    for row in rows {
        manifest += &format!("\n[[quest_log]]\n{row}");
    }
    std::fs::write(dir.path().join("vault-mod.toml"), manifest).unwrap();
    let game = dir.path().join("text/english/game");
    std::fs::create_dir_all(&game).unwrap();
    let mut text = LOG_MSG.to_owned();
    if let Some(long) = long {
        text += &format!("{{1203}}{{}}{{{long}}}\n");
    }
    std::fs::write(game.join("tc_log.msg"), text).unwrap();
    dir
}

/// A row of quest `quest` shown from `global` >= `min`, message `line`.
fn row(quest: usize, global: usize, min: i32, line: i32) -> String {
    format!(
        "quest = {quest}\nglobal = {global}\nmin = {min}\nmsg = \"tc_log.msg\"\nline = {line}\n"
    )
}

/// The synthetic map over the corpus, with the layer when given, as a
/// Fallout 2 game: quest 0 active (global 7 = 1), quest 1 completed
/// (global 8 = 2).
fn load(corpus: &Path, layer: Option<&Path>, fallout2: bool) -> MapPreview {
    let mut vfs: Arc<dyn Vfs> = Arc::new(LocalDirProvider::mount(corpus).unwrap());
    if let Some(layer) = layer {
        vfs = PreviewArgs::mount_mods(vfs, &ModList::Paths(vec![layer.to_path_buf()])).unwrap();
    }
    let mut preview = MapPreview::load(
        vfs,
        "maps/synthetic.map",
        "english",
        Some("premade/synthetic.gcd"),
        1,
    )
    .unwrap();
    preview.image().unwrap();
    if fallout2 {
        let mut read = vault_fixtures::fallout2::reader(vault_fixtures::fallout2::tables());
        let tables = Arc::new(Fallout2Tables::load(&mut read).unwrap());
        preview.host.world.fallout2 = Some(Box::new(Fallout2World::new_game(tables, -1)));
        preview.host.world.map.header.map_number = 1;
        let mut gvars = vec![0; 20];
        gvars[7] = 1;
        gvars[8] = 2;
        preview.host.world.gvars = Some(gvars);
    } else {
        preview.host.world.gvars = Some(vec![0; 620]);
    }
    preview
}
fn pipboy(preview: &MapPreview) -> &PipBoy {
    match &preview.screen {
        Screen::PipBoy(pipboy) => pipboy,
        _ => panic!("the Pip-Boy is not open"),
    }
}
fn settle(preview: &mut MapPreview, now: &mut u64) {
    *now += 200;
    preview.tick(*now).unwrap();
}
/// Open the Pip-Boy on location 1's quests (Arroyo, or Fallout 1's first).
fn open_location(preview: &mut MapPreview, now: &mut u64) {
    preview.tick(*now).unwrap();
    assert!(preview.step(KeyCode::KeyP));
    assert!(preview.tap([60, 345]), "Status");
    assert!(preview.tap([300, 70]));
    settle(preview, now);
    assert!(matches!(
        pipboy(preview).page,
        Some(Page::Status(StatusView::Detail(0)))
    ));
}
fn screen(preview: &mut MapPreview) -> Vec<u8> {
    preview.image().unwrap().pixels().to_vec()
}

/// Vector 8.7.1: quest 0's rows at, below and above their minimum, in
/// table order; a missing line is skipped; choosing the quest's line
/// opens its log under the quest's own line, and BACK returns.
#[test]
fn spec018_choosing_a_quest_opens_its_log() {
    let dir = corpus();
    let rows = [
        row(0, 7, 2, 1201),
        row(0, 7, 1, 1200),
        row(0, 7, 0, 1299),
        row(0, 9, 1, 1202),
        row(1, 8, 9, 1202),
    ];
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mods = layer(&rows, None);
    let mut preview = load(dir.path(), Some(mods.path()), true);
    assert_eq!(preview.host.assets.registry().quest_log.len(), 5);
    let mut now = 1000;
    open_location(&mut preview, &mut now);
    // Quests 0 and 1 are one line each; quest 0 has rows to show, so both
    // lines get zones (from line 3).
    assert_eq!(preview.quest_lines(0), [0, 1]);
    assert_eq!(preview.zone_layout(), (3, 2, true));
    let before = screen(&mut preview);
    // Quest 1's line (row not reached) does nothing.
    assert!(preview.tap([300, 97]));
    assert!(pipboy(&preview).flash.is_none());
    assert_eq!(screen(&mut preview), before);
    // Quest 0's line flashes yellow, then shows its log.
    assert!(preview.tap([300, 77]));
    assert!(pipboy(&preview).flash.is_some());
    assert_ne!(screen(&mut preview), before, "the line shows yellow");
    settle(&mut preview, &mut now);
    assert!(matches!(
        pipboy(&preview).page,
        Some(Page::Status(StatusView::Log {
            key: 0,
            quest: 0,
            page: 0,
            last_page: 0
        }))
    ));
    let (log, page) = pipboy(&preview).quest_log().unwrap();
    assert_eq!(page, 0);
    // Global 7 = 1: the min-1 row and the min-0 row show, the min-2 row
    // does not; the min-0 row's line is missing, so it is skipped.
    assert_eq!(
        log.records,
        [
            LogLine::Entry(b"1. Kill bugs".to_vec()),
            LogLine::Blank,
            LogLine::Text(b"The elder asked for help.".to_vec()),
        ]
    );
    assert_eq!(log.diagnostics.len(), 1);
    let shown = screen(&mut preview);
    assert_ne!(shown, before);
    // BACK returns to the location's quests, drawn as before.
    assert!(preview.tap([300, 450]));
    settle(&mut preview, &mut now);
    assert!(matches!(
        pipboy(&preview).page,
        Some(Page::Status(StatusView::Detail(0)))
    ));
    assert_eq!(screen(&mut preview), before);
    // At global 7 = 2 the min-2 row joins, first as the table has it.
    preview.host.world.gvars.as_mut().unwrap()[7] = 2;
    assert!(preview.tap([300, 77]));
    settle(&mut preview, &mut now);
    let (log, _) = pipboy(&preview).quest_log().unwrap();
    assert_eq!(
        log.records[2..],
        [
            LogLine::Text(b"The bugs are in the cave.".to_vec()),
            LogLine::Blank,
            LogLine::Text(b"The elder asked for help.".to_vec()),
        ]
    );
    // A page key on a one-page log does nothing; Esc closes.
    assert!(preview.step(KeyCode::PageDown));
    assert!(pipboy(&preview).flash.is_none());
    assert!(preview.step(KeyCode::Escape));
    assert!(matches!(preview.screen, Screen::Map));
}

/// Vector 8.7.1: a long message wraps at the Pip-Boy's width, and a log
/// past 35 lines pages with MORE, the page counter and the page keys.
#[test]
fn spec018_a_quest_log_wraps_and_pages() {
    let dir = corpus();
    let long = "abcd ".repeat(80);
    let mut rows = vec![row(0, 7, 1, 1203)];
    rows.extend((0..20).map(|_| row(0, 7, 1, 1202)));
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mods = layer(&rows, Some(long.trim_end()));
    let mut preview = load(dir.path(), Some(mods.path()), true);
    let mut now = 1000;
    open_location(&mut preview, &mut now);
    assert!(preview.tap([300, 77]));
    settle(&mut preview, &mut now);
    let (log, _) = pipboy(&preview).quest_log().unwrap();
    let wrapped = log
        .records
        .iter()
        .take_while(|line| **line != LogLine::Text(b"Short.".to_vec()))
        .filter(|line| matches!(line, LogLine::Text(_)))
        .count();
    assert!(wrapped >= 2, "the long message wraps: {wrapped} lines");
    // 1 entry line, the long row's blank and lines, 20 times 2 more.
    assert_eq!(log.records.len(), 1 + 1 + wrapped + 40);
    let last_page = log.last_page;
    assert_eq!(last_page, (log.records.len() - 1) / 35);
    assert!(last_page >= 1);
    let first = screen(&mut preview);
    // MORE (right of x = 460) goes on; PageUp goes back.
    assert!(preview.tap([500, 450]));
    settle(&mut preview, &mut now);
    assert_eq!(pipboy(&preview).quest_log().unwrap().1, 1);
    assert_ne!(screen(&mut preview), first);
    assert!(preview.step(KeyCode::PageUp));
    settle(&mut preview, &mut now);
    assert_eq!(pipboy(&preview).quest_log().unwrap().1, 0);
    assert_eq!(screen(&mut preview), first);
    // PageDown to the last page, where DONE returns to the location.
    for _ in 0..last_page {
        assert!(preview.step(KeyCode::PageDown));
        settle(&mut preview, &mut now);
    }
    assert_eq!(pipboy(&preview).quest_log().unwrap().1, last_page);
    assert!(preview.tap([500, 450]));
    settle(&mut preview, &mut now);
    assert!(matches!(
        pipboy(&preview).page,
        Some(Page::Status(StatusView::Detail(0)))
    ));
}

/// §5.10: without `[[quest_log]]`, with rows of other quests, or with
/// rows not yet reached, the location page draws the same pixels and has
/// only its Back zone; Fallout 1's fixed quest table never shows rows.
#[test]
fn spec018_pages_without_shown_rows_are_unchanged() {
    let dir = corpus();
    let mut now = 1000;
    let mut plain = load(dir.path(), None, true);
    open_location(&mut plain, &mut now);
    assert_eq!(plain.zone_layout(), (0, 0, true));
    let expected = screen(&mut plain);
    let list = {
        let mut list = load(dir.path(), None, true);
        let mut at = 1000;
        list.tick(at).unwrap();
        assert!(list.step(KeyCode::KeyP));
        assert!(list.tap([60, 345]));
        at += 1;
        list.tick(at).unwrap();
        screen(&mut list)
    };
    for rows in [
        vec![row(2, 9, 0, 1200)],
        vec![row(0, 7, 5, 1200), row(1, 8, 3, 1201)],
        vec![row(0, 19, 1, 1200)],
        vec![row(0, 20, -1, 1200)],
    ] {
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        let mods = layer(&rows, None);
        let mut preview = load(dir.path(), Some(mods.path()), true);
        let mut at = 1000;
        preview.tick(at).unwrap();
        assert!(preview.step(KeyCode::KeyP));
        assert!(preview.tap([60, 345]));
        at += 1;
        preview.tick(at).unwrap();
        assert_eq!(screen(&mut preview), list, "{rows:?}");
        assert!(preview.tap([300, 70]));
        settle(&mut preview, &mut at);
        assert_eq!(preview.quest_lines(0), Vec::<usize>::new(), "{rows:?}");
        assert_eq!(preview.zone_layout(), (0, 0, true), "{rows:?}");
        assert_eq!(screen(&mut preview), expected, "{rows:?}");
        assert!(preview.tap([300, 77]));
        assert!(pipboy(&preview).flash.is_none(), "{rows:?}");
    }
    // Fallout 1: rows naming any quest never show; the page is as before.
    gvar_water_chip(&dir, &mut now, &[row(0, 101, 0, 1200)]);
}

/// Fallout 1's Vault 13 page (the water-chip quest) with and without a
/// layer whose rows would show if Fallout 1 had a quest table.
fn gvar_water_chip(dir: &tempfile::TempDir, now: &mut u64, rows: &[String]) {
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mods = layer(&rows, None);
    let mut screens = Vec::new();
    for layer in [None, Some(mods.path())] {
        let mut preview = load(dir.path(), layer, false);
        open_location(&mut preview, now);
        assert!(preview.quest_lines(0).is_empty());
        assert_eq!(preview.zone_layout(), (0, 0, true));
        screens.push(screen(&mut preview));
    }
    assert_eq!(screens[0], screens[1]);
}
