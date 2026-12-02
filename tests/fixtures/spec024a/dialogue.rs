//! Owner brief `docs/manifest-script-dialogue-msg.md`: a synthetic talk
//! program whose reply and option are messages of one message list, for a
//! script row a mod layer's `vault-mod.toml` registers with `[[scripts]]`.
use crate::state::{instruction, program, push, returning};

/// The brief's section 3 dialogue file: messages 100 and 101.
pub const SYNTH_A_MSG: &[u8] = b"{100}{}{Line one.}\n{101}{}{Line two.}\n";

/// A `vault-mod.toml` named `name` with one `[[scripts]]` row per
/// `(file, index)` of `rows` (no `local_vars`, so 0).
pub fn manifest(name: &str, rows: &[(&str, u32)]) -> String {
    let mut text = format!("name = \"{name}\"\n");
    for (file, index) in rows {
        text += &format!("\n[[scripts]]\nfile = \"{file}\"\nindex = {index}\n");
    }
    text
}

/// A program (procedures `start`, `talk_p_proc`, `next_reply`) whose
/// `talk_p_proc` calls `start_gdialog` with message file `list`, the
/// script's own object, mood 0, head -1 and background 0; `gsay_start`;
/// `gsay_reply(list, reply)`; `gsay_option(list, option, next_reply, 50)`;
/// `gsay_end`; and `end_dialogue`. `next_reply` replies `(list, reply)`
/// again with the option `(list, option)`, which ends the dialogue.
pub fn talk_program(list: i32, reply: i32, option: i32) -> Vec<u8> {
    let node = |procedure: i32| {
        [
            push(list),
            push(reply),
            instruction(0x811e),
            push(list),
            push(option),
            push(procedure),
            push(50),
            instruction(0x811f),
        ]
        .concat()
    };
    let talk = [
        push(list),
        instruction(0x80bc),
        push(0),
        push(-1),
        push(0),
        instruction(0x80de),
        instruction(0x811c),
        node(3),
        instruction(0x811d),
        instruction(0x80df),
    ]
    .concat();
    program(
        &[],
        &[
            (b"start", returning(Vec::new())),
            (b"talk_p_proc", returning(talk)),
            (b"next_reply", returning(node(0))),
        ],
    )
}
