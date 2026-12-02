//! Synthetic reader fixtures (documents and terminals), for the owner brief
//! `docs/terminal-and-note-modal.md` and SPEC-024a Revision 7: the brief's
//! vector message files, terminal and document definitions, a manifest
//! builder and a small opening script. Every byte is synthetic.
use crate::state::{instruction, literal, program, push, returning};

/// Vector A's message file (`text/<language>/game/tc_term.msg`).
pub const TC_TERM_MSG: &[u8] = b"{100}{}{SECURITY CONSOLE 7}\n\
{101}{}{WELCOME, OPERATOR}\n\
{102}{}{ESC: LOG OFF}\n\
{110}{}{ACCESS LOCKED}\n\
{111}{}{TERMINAL LOCKED OUT}\n\
{120}{}{Kestrel}\n\
{200}{}{Read duty log}\n\
{201}{}{Open cell door}\n\
{300}{}{Day 1. Quiet.}\n\
{301}{}{**END-DISK**}\n";

/// Vector B's message file (`text/<language>/game/tc_docs.msg`).
pub const TC_DOCS_MSG: &[u8] = b"{900}{}{DUTY LOG}\n\
{1000}{}{Day 1. Quiet.}\n\
{1001}{}{**END-PAGE**}\n\
{1002}{}{Day 2. The door jammed.}\n\
{1003}{}{**END-DISK**}\n";

/// Vector A's terminal: no lock and no password; entry `log` shows the page
/// from 300, entry `door` unlocks the object and closes with result 2.
pub const TERMINAL_TOML: &str = r#"kind = "terminal"
messages = "tc_term.msg"
header = 100               # first header message id
header_lines = 2           # header records: 100 and 101
footer = 102
lock_skill = -1
lock_modifier = 0
attempts = 3
attempts_gvar = -1
unlocked_gvar = -1
password = -1
locked_text = 110
lockout_text = 111

[[entry]]
id = "log"
menu = ""
text = 200
condition_gvar = -1
condition_min = 1
action = "page"
page = 300
gvar = -1
value = 0
result = 0

[[entry]]
id = "door"
menu = ""
text = 201
action = "unlock"
result = 2
"#;

/// Vector B's document: title 900, content from 1000, take a copy off.
pub const DOCUMENT_TOML: &str = r#"kind = "document"
messages = "tc_docs.msg"
title = 900
first = 1000
style = "paper"
copy_gvar = -1
"#;

/// Vector C's global: failed attempts are counted here.
pub const ATTEMPTS_GVAR: i32 = 640;

/// Vector C's terminal: vector A's with a Science lock (skill 12, modifier
/// 0, 3 attempts counted in global 640).
pub fn locked_terminal() -> String {
    TERMINAL_TOML
        .replace("lock_skill = -1", "lock_skill = 12")
        .replace(
            "attempts_gvar = -1",
            &format!("attempts_gvar = {ATTEMPTS_GVAR}"),
        )
}

/// Vector A's terminal with password message 120 (`Kestrel`), its failed
/// attempts counted in global 640.
pub fn password_terminal() -> String {
    TERMINAL_TOML
        .replace("password = -1", "password = 120")
        .replace(
            "attempts_gvar = -1",
            &format!("attempts_gvar = {ATTEMPTS_GVAR}"),
        )
}

/// Vector B's document with "take a copy" setting global `gvar`.
pub fn copying_document(gvar: i32) -> String {
    DOCUMENT_TOML.replace("copy_gvar = -1", &format!("copy_gvar = {gvar}"))
}

/// The files of vector D that stop the launch: (what, definition text).
pub fn vector_d_terminals() -> Vec<(&'static str, String)> {
    let mut ten = String::from("kind = \"terminal\"\nmessages = \"tc_term.msg\"\nheader = 100\n");
    for index in 0..10 {
        ten += &format!("\n[[entry]]\nid = \"e{index}\"\ntext = 200\naction = \"close\"\n");
    }
    vec![
        (
            "menu nowhere",
            TERMINAL_TOML.replace(
                "id = \"door\"\nmenu = \"\"",
                "id = \"door\"\nmenu = \"nowhere\"",
            ),
        ),
        (
            "password without attempts_gvar",
            TERMINAL_TOML.replace("password = -1", "password = 120"),
        ),
        ("ten entries in one menu", ten),
    ]
}

/// A `vault-mod.toml` named `name` with id `id`, API 1, and one
/// `[[readers]]` row per `(id, file)` of `readers`.
pub fn manifest(name: &str, id: &str, readers: &[(&str, &str)]) -> String {
    let mut text = format!("name = \"{name}\"\nid = \"{id}\"\napi = 1\n");
    for (reader, file) in readers {
        text += &format!("\n[[readers]]\nid = \"{reader}\"\nfile = \"{file}\"\n");
    }
    text
}

/// The layer files of a mod with vector A's terminal (`cell_console`) and
/// vector B's document (`duty_log`) in `language`: (path, bytes), its
/// manifest first.
pub fn layer_files(language: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "vault-mod.toml".into(),
            manifest(
                "Cell Block",
                "cell-block",
                &[
                    ("cell_console", "data/readers/cell_console.toml"),
                    ("duty_log", "data/readers/duty_log.toml"),
                ],
            )
            .into_bytes(),
        ),
        (
            "data/readers/cell_console.toml".into(),
            TERMINAL_TOML.as_bytes().to_vec(),
        ),
        (
            "data/readers/duty_log.toml".into(),
            DOCUMENT_TOML.as_bytes().to_vec(),
        ),
        (
            format!("text/{language}/game/tc_term.msg"),
            TC_TERM_MSG.to_vec(),
        ),
        (
            format!("text/{language}/game/tc_docs.msg"),
            TC_DOCS_MSG.to_vec(),
        ),
    ]
}

/// SPEC-024a Revision 7's words.
pub const MOD_READER_OPEN: u16 = 0x8320;
pub const MOD_READER_LAST: u16 = 0x8321;
pub const MOD_READER_EXISTS: u16 = 0x8322;
/// SPEC-005 `self_obj` and `set_global_var`.
const SELF_OBJ: u16 = 0x80bc;
const SET_GLOBAL_VAR: u16 = 0x80c6;

/// An object script (procedures `start` and `use_p_proc`) whose
/// `use_p_proc` opens reader `id` on its own object and stores the pushed
/// result in campaign global `result_gvar`:
/// `set_global_var(result_gvar, mod_reader_open(id, self_obj))`.
pub fn opening_program(id: &[u8], result_gvar: i32) -> Vec<u8> {
    let use_body = [
        push(result_gvar),
        literal(6),
        instruction(SELF_OBJ),
        instruction(MOD_READER_OPEN),
        instruction(SET_GLOBAL_VAR),
    ]
    .concat();
    program(
        &[id],
        &[
            (b"start", returning(Vec::new())),
            (b"use_p_proc", returning(use_body)),
        ],
    )
}
