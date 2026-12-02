//! Reader definition files and `[[readers]]` manifest rows (owner brief
//! `docs/terminal-and-note-modal.md` §2 and §4, SPEC-024a Revision 7), on
//! the synthetic data of `tests/fixtures/spec024a/reader.rs`.
use crate::{
    ModManifest,
    mod_manifest::{ModRegistry, ReaderRegistration},
    reader::{EntryAction, ReaderDefinition, ReaderKind, ReaderStyle, is_message_file},
};
use vault_fixtures::reader as fixture;

fn refused(text: &str) -> String {
    ReaderDefinition::parse(text)
        .expect_err("a refused definition")
        .to_string()
}

#[test]
fn reader_vector_a_terminal_parses_with_its_entries() {
    let terminal = ReaderDefinition::parse(fixture::TERMINAL_TOML).unwrap();
    assert_eq!(terminal.kind, ReaderKind::Terminal);
    assert_eq!(terminal.messages, "tc_term.msg");
    assert_eq!(
        terminal.style,
        ReaderStyle::Terminal,
        "a terminal's default"
    );
    assert_eq!(
        (terminal.header, terminal.header_lines, terminal.footer),
        (100, 2, 102)
    );
    assert_eq!(
        (terminal.lock_skill, terminal.attempts, terminal.password),
        (-1, 3, -1)
    );
    assert_eq!((terminal.locked_text, terminal.lockout_text), (110, 111));
    assert_eq!(terminal.entries.len(), 2);
    let log = &terminal.entries[0];
    assert_eq!(
        (log.id.as_str(), log.menu.as_str(), log.text),
        ("log", "", 200)
    );
    assert_eq!(log.action, EntryAction::Page { first: 300 });
    assert_eq!((log.condition_gvar, log.condition_min), (-1, 1));
    let door = &terminal.entries[1];
    assert_eq!(door.action, EntryAction::Unlock { result: 2 });
    assert_eq!(
        (door.condition_gvar, door.condition_min),
        (-1, 1),
        "defaults"
    );
    assert!(terminal.globals().is_empty());
    assert_eq!(terminal.menu_entries("").count(), 2);
    assert_eq!(terminal.entry_by_id("door"), Some(door));
}

#[test]
fn reader_vector_b_document_parses_and_takes_its_defaults() {
    let document = ReaderDefinition::parse(fixture::DOCUMENT_TOML).unwrap();
    assert_eq!(document.kind, ReaderKind::Document);
    assert_eq!((document.title, document.first), (900, 1000));
    assert_eq!(
        (document.style, document.copy_gvar),
        (ReaderStyle::Paper, -1)
    );
    let minimal = ReaderDefinition::parse(
        "kind = \"document\"\nmessages = \"a.msg\"\ntitle = 1\nfirst = 2\n",
    )
    .unwrap();
    assert_eq!((minimal.style, minimal.copy_gvar), (ReaderStyle::Paper, -1));
    let copying = ReaderDefinition::parse(&fixture::copying_document(77)).unwrap();
    assert_eq!(copying.globals(), [("copy_gvar", 77)]);
    // A terminal's defaults with only the required keys.
    let minimal = ReaderDefinition::parse(
        "kind = \"terminal\"\nmessages = \"T.MSG\"\nheader = 5 # comment\n",
    )
    .unwrap();
    assert_eq!(
        (
            minimal.header_lines,
            minimal.footer,
            minimal.lock_skill,
            minimal.lock_modifier,
            minimal.attempts,
            minimal.attempts_gvar,
            minimal.unlocked_gvar,
            minimal.password,
            minimal.locked_text,
            minimal.lockout_text,
        ),
        (1, -1, -1, 0, 3, -1, -1, -1, -1, -1)
    );
    assert!(minimal.entries.is_empty());
}

#[test]
fn reader_vector_c_lock_and_the_password_terminal_parse() {
    let locked = ReaderDefinition::parse(&fixture::locked_terminal()).unwrap();
    assert_eq!((locked.lock_skill, locked.attempts_gvar), (12, 640));
    assert_eq!(locked.globals(), [("attempts_gvar", 640)]);
    let password = ReaderDefinition::parse(&fixture::password_terminal()).unwrap();
    assert_eq!((password.password, password.attempts_gvar), (120, 640));
}

#[test]
fn reader_vector_d_refusals() {
    let errors: Vec<String> = fixture::vector_d_terminals()
        .iter()
        .map(|(what, text)| format!("{what}: {}", refused(text)))
        .collect();
    assert!(
        errors[0].contains("names menu \"nowhere\""),
        "{}",
        errors[0]
    );
    assert!(errors[1].contains("needs `attempts_gvar`"), "{}", errors[1]);
    assert!(errors[2].contains("at most 9"), "{}", errors[2]);
    // `id = "Cell Console"` in a manifest.
    let bad = fixture::manifest("Cell", "cell", &[("Cell Console", "data/r.toml")]);
    let error = ModManifest::parse(&bad).unwrap_err().to_string();
    assert!(error.contains("`[[readers]]` `id`"), "{error}");
}

/// §4 item 2: an unknown key, a missing required key, and a bad `kind`.
#[test]
fn reader_unknown_and_missing_keys_and_kind() {
    let text = format!("{}color = 1\n", fixture::DOCUMENT_TOML);
    assert!(refused(&text).contains("unknown key `color` in a document"));
    // A key of the other kind is unknown too.
    let text = format!("{}header = 1\n", fixture::DOCUMENT_TOML);
    assert!(refused(&text).contains("unknown key `header`"));
    let text = fixture::TERMINAL_TOML.replace("header_lines = 2", "title = 4");
    assert!(refused(&text).contains("unknown key `title` in a terminal"));
    let text = fixture::TERMINAL_TOML.replace("result = 2", "result = 2\nsound = 1");
    assert!(refused(&text).contains("unknown key `sound` in `[[entry]]`"));
    for key in ["kind", "messages", "title", "first"] {
        let text: String = fixture::DOCUMENT_TOML
            .lines()
            .filter(|line| !line.starts_with(key))
            .map(|line| format!("{line}\n"))
            .collect();
        assert!(
            refused(&text).contains(&format!("`{key}` is missing")),
            "{key}"
        );
    }
    let text = fixture::TERMINAL_TOML.replace("header = 100", "");
    assert!(refused(&text).contains("`header` is missing"));
    for key in ["id", "text", "action"] {
        let entry: String = ["id = \"a\"", "text = 1", "action = \"close\""]
            .iter()
            .filter(|line| !line.starts_with(key))
            .map(|line| format!("{line}\n"))
            .collect();
        let text =
            format!("kind = \"terminal\"\nmessages = \"t.msg\"\nheader = 1\n[[entry]]\n{entry}");
        let error = ReaderDefinition::parse(&text).unwrap_err();
        assert!(
            error.message.contains(&format!("needs `{key}`")),
            "{key}: {error}"
        );
        assert_eq!(error.line, 4, "the entry's line");
    }
    let text = fixture::TERMINAL_TOML.replace("page = 300", "");
    assert!(refused(&text).contains("`[[entry]]` needs `page`"));
    let text = fixture::DOCUMENT_TOML.replace("\"document\"", "\"note\"");
    assert!(refused(&text).contains("`kind` is \"document\" or \"terminal\""));
    let text = fixture::DOCUMENT_TOML.replace("\"paper\"", "\"glass\"");
    assert!(refused(&text).contains("`style`"));
    assert!(refused("kind = \"document\"\n[table]\n").contains("unknown table"));
    let text = format!("{}[[entry]]\nid = \"a\"\n", fixture::DOCUMENT_TOML);
    assert!(refused(&text).contains("a document has no `[[entry]]`"));
    let text = format!("{}title = 1\n", fixture::DOCUMENT_TOML);
    assert!(refused(&text).contains("duplicate key `title`"));
    let text = fixture::DOCUMENT_TOML.replace("title = 900", "title = 9.5");
    assert!(refused(&text).contains("decimal integer"));
    let text = fixture::DOCUMENT_TOML.replace("title = 900", "title = \"900\"");
    assert!(refused(&text).contains("`title` is a whole number"));
    // Errors name their line.
    let error =
        ReaderDefinition::parse(&fixture::DOCUMENT_TOML.replace("\"paper\"", "\"x\"")).unwrap_err();
    assert_eq!(error.line, 5);
}

/// §4 item 3: a message file is one path component ending `.msg`.
#[test]
fn reader_message_file_names() {
    for good in ["tc_docs.msg", "TC.MSG", "a.Msg"] {
        assert!(is_message_file(good), "{good}");
    }
    for bad in [
        "",
        ".msg",
        "tc_docs.txt",
        "text/tc.msg",
        "..\\tc.msg",
        "../tc.msg",
        "tc.msg/",
        "tc",
    ] {
        assert!(!is_message_file(bad), "{bad:?}");
        // A literal string keeps a backslash as it is.
        let text = fixture::DOCUMENT_TOML.replace("\"tc_docs.msg\"", &format!("'{bad}'"));
        assert!(refused(&text).contains("`messages`"), "{bad:?}");
    }
}

/// §4 item 4: a lock or password without `attempts_gvar`, the attempts
/// range and the skill range.
#[test]
fn reader_lock_rules() {
    let text = fixture::TERMINAL_TOML.replace("lock_skill = -1", "lock_skill = 12");
    assert!(refused(&text).contains("needs `attempts_gvar`"));
    let text = fixture::TERMINAL_TOML.replace("password = -1", "password = 120");
    assert!(refused(&text).contains("needs `attempts_gvar`"));
    for (attempts, good) in [(0, false), (1, true), (99, true), (100, false)] {
        let text =
            fixture::locked_terminal().replace("attempts = 3", &format!("attempts = {attempts}"));
        assert_eq!(ReaderDefinition::parse(&text).is_ok(), good, "{attempts}");
    }
    for (skill, good) in [(-2, false), (-1, true), (0, true), (17, true), (18, false)] {
        let text =
            fixture::locked_terminal().replace("lock_skill = 12", &format!("lock_skill = {skill}"));
        assert_eq!(ReaderDefinition::parse(&text).is_ok(), good, "{skill}");
    }
    let text = fixture::TERMINAL_TOML.replace("header_lines = 2", "header_lines = 13");
    assert!(refused(&text).contains("`header_lines`"));
}

/// §4 item 5: duplicate entry ids, a menu naming no menu entry, a cycle,
/// an unknown action, and a menu of ten entries (nine is fine).
#[test]
fn reader_entry_rules() {
    let text = fixture::TERMINAL_TOML.replace("id = \"door\"", "id = \"log\"");
    assert!(refused(&text).contains("two entries have id \"log\""));
    // A `menu` naming an entry whose action is not `menu`.
    let text = fixture::TERMINAL_TOML.replace(
        "id = \"door\"\nmenu = \"\"",
        "id = \"door\"\nmenu = \"log\"",
    );
    assert!(refused(&text).contains("names menu \"log\""));
    let cycle = "kind = \"terminal\"\nmessages = \"t.msg\"\nheader = 1\n\
                 [[entry]]\nid = \"a\"\nmenu = \"b\"\ntext = 1\naction = \"menu\"\n\
                 [[entry]]\nid = \"b\"\nmenu = \"a\"\ntext = 2\naction = \"menu\"\n";
    assert!(refused(cycle).contains("inside its own menu"));
    let own = "kind = \"terminal\"\nmessages = \"t.msg\"\nheader = 1\n\
               [[entry]]\nid = \"a\"\nmenu = \"a\"\ntext = 1\naction = \"menu\"\n";
    assert!(refused(own).contains("inside its own menu"));
    let text = fixture::TERMINAL_TOML.replace("action = \"unlock\"", "action = \"explode\"");
    assert!(refused(&text).contains("`action` is one of"));
    let nine: String = (0..9)
        .map(|index| format!("[[entry]]\nid = \"e{index}\"\ntext = 1\naction = \"close\"\n"))
        .collect();
    let base = "kind = \"terminal\"\nmessages = \"t.msg\"\nheader = 1\n";
    assert!(ReaderDefinition::parse(&format!("{base}{nine}")).is_ok());
    // Nine in each of two menus is fine.
    let sub: String = (0..9)
        .map(|index| {
            format!("[[entry]]\nid = \"s{index}\"\nmenu = \"sub\"\ntext = 1\naction = \"close\"\n")
        })
        .collect();
    let menu = "[[entry]]\nid = \"sub\"\nmenu = \"e0\"\ntext = 1\naction = \"menu\"\n";
    let text = format!(
        "{base}{}{menu}{sub}",
        nine.replace(
            "e0\"\ntext = 1\naction = \"close\"",
            "e0\"\ntext = 1\naction = \"menu\""
        )
    );
    assert!(
        ReaderDefinition::parse(&text).is_ok(),
        "{:?}",
        ReaderDefinition::parse(&text)
    );
    let bad_id = fixture::TERMINAL_TOML.replace("id = \"door\"", "id = \"Door\"");
    assert!(refused(&bad_id).contains("entry `id`"));
    let set = format!(
        "{base}[[entry]]\nid = \"s\"\ntext = 1\naction = \"set_gvar\"\ngvar = 5\nvalue = -3\n"
    );
    let parsed = ReaderDefinition::parse(&set).unwrap();
    assert_eq!(
        parsed.entries[0].action,
        EntryAction::SetGvar { gvar: 5, value: -3 }
    );
    assert_eq!(parsed.globals(), [("gvar", 5)]);
    let no_gvar = set.replace("gvar = 5\n", "");
    assert!(refused(&no_gvar).contains("needs `gvar`"));
}

/// §4 item 6: a global below -1 is refused at parse time.
#[test]
fn reader_globals_below_minus_one() {
    let text = fixture::DOCUMENT_TOML.replace("copy_gvar = -1", "copy_gvar = -2");
    assert!(refused(&text).contains("`copy_gvar`"));
    for key in ["attempts_gvar", "unlocked_gvar", "condition_gvar", "gvar"] {
        let text =
            fixture::TERMINAL_TOML.replace(&format!("\n{key} = -1"), &format!("\n{key} = -2"));
        assert!(refused(&text).contains(&format!("`{key}`")), "{key}");
    }
}

/// `[[readers]]` rows: parsed, written back, scripted, and refused when
/// malformed or repeated in one manifest.
#[test]
fn reader_manifest_rows() {
    let text = fixture::manifest(
        "Cell Block",
        "cell-block",
        &[("cell_console", "data/readers/cell_console.toml")],
    );
    let manifest = ModManifest::parse(&text).unwrap();
    assert_eq!(
        manifest.readers,
        [ReaderRegistration {
            id: "cell_console".into(),
            file: "data/readers/cell_console.toml".into(),
        }]
    );
    assert!(manifest.scripted(), "a reader row makes the layer scripted");
    let written = manifest.to_toml().unwrap();
    assert_eq!(ModManifest::parse(&written).unwrap(), manifest);
    assert!(manifest.readme(&[]).contains("reader cell_console"));
    // Without `id` and `api` a reader row is refused, as a script row is.
    let error =
        ModManifest::parse("name = \"x\"\n[[readers]]\nid = \"a\"\nfile = \"data/a.toml\"\n")
            .unwrap_err();
    assert!(error.message.contains("`[[readers]]`"), "{error}");
    for (row, wanted) in [
        ("id = \"a\"\n", "`[[readers]]` needs `file`"),
        ("file = \"data/a.toml\"\n", "`[[readers]]` needs `id`"),
        (
            "id = \"a\"\nfile = \"../a.toml\"\n",
            "`file` is a layer-relative path",
        ),
        (
            "id = \"a\"\nfile = \"a.toml\"\nmode = 1\n",
            "unknown key `mode` in `[[readers]]`",
        ),
        ("id = \"\"\nfile = \"a.toml\"\n", "`[[readers]]` `id`"),
        (
            "id = \"abcdefghijklmnopqrstuvwxyz0123456\"\nfile = \"a.toml\"\n",
            "`[[readers]]` `id`",
        ),
    ] {
        let text = format!("name = \"x\"\nid = \"x\"\napi = 1\n[[readers]]\n{row}");
        let error = ModManifest::parse(&text).unwrap_err().to_string();
        assert!(error.contains(wanted), "{row}: {error}");
    }
    let twice = fixture::manifest("x", "x", &[("a", "a.toml"), ("a", "b.toml")]);
    let error = ModManifest::parse(&twice).unwrap_err();
    assert!(
        error.message.contains("two `[[readers]]` have id \"a\""),
        "{error}"
    );
    assert_eq!(error.line, 9);
    // A manifest with no reader row is unchanged: not scripted.
    assert!(!ModManifest::parse("name = \"x\"").unwrap().scripted());
}

/// §4 item 1: two enabled layers registering one reader id.
#[test]
fn reader_registry_refuses_one_id_in_two_layers() {
    let alpha =
        ModManifest::parse(&fixture::manifest("Alpha", "alpha", &[("door", "a.toml")])).unwrap();
    let beta =
        ModManifest::parse(&fixture::manifest("Beta", "beta", &[("door", "b.toml")])).unwrap();
    let gamma =
        ModManifest::parse(&fixture::manifest("Gamma", "gamma", &[("log", "c.toml")])).unwrap();
    assert_eq!(
        ModRegistry::build([&alpha, &beta]).unwrap_err(),
        "reader \"door\" is registered by both \"Alpha\" and \"Beta\""
    );
    assert_eq!(
        ModRegistry::build([&beta, &alpha]).unwrap_err(),
        "reader \"door\" is registered by both \"Beta\" and \"Alpha\""
    );
    let registry = ModRegistry::build([&alpha, &gamma]).unwrap();
    assert!(!registry.is_empty());
    assert_eq!(
        registry.reader("door").map(|row| row.file.as_str()),
        Some("a.toml")
    );
    assert_eq!(
        registry.reader("log").map(|row| row.file.as_str()),
        Some("c.toml")
    );
    assert!(registry.reader("Door").is_none(), "exact bytes");
    assert!(
        ModRegistry::build([] as [&ModManifest; 0])
            .unwrap()
            .is_empty()
    );
}

/// The fixture's layer files parse: the manifest and both definitions.
#[test]
fn reader_fixture_layer_parses() {
    let files = fixture::layer_files("english");
    let manifest = ModManifest::parse(std::str::from_utf8(&files[0].1).unwrap()).unwrap();
    assert_eq!(manifest.readers.len(), 2);
    for (path, bytes) in &files[1..3] {
        ReaderDefinition::parse(std::str::from_utf8(bytes).unwrap())
            .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    crate::MsgCatalog::parse(fixture::TC_TERM_MSG).unwrap();
    crate::MsgCatalog::parse(fixture::TC_DOCS_MSG).unwrap();
}
