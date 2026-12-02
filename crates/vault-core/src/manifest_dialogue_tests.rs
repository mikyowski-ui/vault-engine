//! Owner brief `docs/manifest-script-dialogue-msg.md` §4-§5 (vectors
//! D1-D13): a script row a mod layer's `vault-mod.toml` registers with
//! `[[scripts]]` finds its dialogue message file
//! `text/<language>/dialog/<name>.msg` exactly as a `scripts.lst` row of
//! that file name does, through the one resolver
//! [`VfsWorldAssets::script_row`]. Every vector runs over folder layers and
//! over in-memory layers (SPEC-023 §3.4), in both layer orders where the
//! brief asks. All synthetic.
use crate::{
    CharacterSheet, ObjectRef, ScriptEvent, WorldError, WorldHost, WorldState,
    assets::{ScriptRow, VfsWorldAssets, WorldAssets},
    dialogue::{DialogueText, ReviewEntry},
    fixture_vm as vm_fixture,
    host_talk::ReviewText,
    test_support::{npc_prototype, request},
};
use std::{path::Path, sync::Arc};
use vault_fixtures::manifest_dialogue::{SYNTH_A_MSG, manifest, talk_program};
use vault_formats::{
    ByteSource, LayeredVfs, LocalDirProvider, MemoryDir, MemoryMount, ModLayer, Vfs,
};
use vault_vm::{
    ExternalValue, IntProgram, Value, Vm,
    extensions::{self, Argument, HostCall},
};

/// Layer `alpha`'s row and its message list (row + 1).
const ROW_A: i32 = 4096;
const LIST_A: i32 = 4097;
/// Layer `beta`'s row and list.
const ROW_B: i32 = 4097;
const LIST_B: i32 = 4098;
/// The base `scripts.lst`: four rows, row 3 `synth_base.int` with three
/// local variables (D11).
const BASE_LIST: &[u8] =
    b"talker.int # local_vars=1\nother.int\nspare.int\nsynth_base.int # local_vars=3\n";
const SYNTH_B_MSG: &[u8] = b"{100}{}{Other one.}\n{101}{}{Other two.}\n";

/// The two kinds of mod layer SPEC-023 §3.4 makes behave alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Folder,
    Memory,
}
const KINDS: [Kind; 2] = [Kind::Folder, Kind::Memory];

type Files = Vec<(String, Vec<u8>)>;

/// A layer: its name (mounted as `mods/<name>`) and its files.
struct Layer {
    name: &'static str,
    files: Files,
}
impl Layer {
    fn new(name: &'static str, files: &[(&str, &[u8])]) -> Self {
        Self {
            name,
            files: files
                .iter()
                .map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec()))
                .collect(),
        }
    }
}

fn dialog(name: &str) -> String {
    format!("text/english/dialog/{name}.msg")
}

/// The base data: the four-row `scripts.lst`, row 3's program and its
/// dialogue file.
fn base_files() -> Files {
    vec![
        ("scripts/scripts.lst".into(), BASE_LIST.to_vec()),
        ("scripts/synth_base.int".into(), talk_program(4, 100, 101)),
        (
            dialog("synth_base"),
            b"{100}{}{Base one.}\n{101}{}{Base two.}\n".to_vec(),
        ),
    ]
}

/// Layer `alpha` (section 3): row 4096 `synth_a.int`, whose talk replies
/// list 4097 message 100 with option 101, plus `extra` files.
fn alpha(extra: &[(&str, &[u8])]) -> Layer {
    let manifest = manifest("Alpha", &[("synth_a.int", ROW_A as u32)]);
    let program = talk_program(LIST_A, 100, 101);
    let mut files: Vec<(&str, &[u8])> = vec![
        ("vault-mod.toml", manifest.as_bytes()),
        ("scripts/synth_a.int", &program),
    ];
    files.extend_from_slice(extra);
    Layer::new("alpha", &files)
}

/// Layer `beta` (D4): row 4097 `synth_b.int` and `synth_b.msg`, plus
/// `extra` files.
fn beta(extra: &[(&str, &[u8])]) -> Layer {
    let manifest = manifest("Beta", &[("synth_b.int", ROW_B as u32)]);
    let program = talk_program(LIST_B, 100, 101);
    let path = dialog("synth_b");
    let mut files: Vec<(&str, &[u8])> = vec![
        ("vault-mod.toml", manifest.as_bytes()),
        ("scripts/synth_b.int", &program),
        (&path, SYNTH_B_MSG),
    ];
    files.extend_from_slice(extra);
    Layer::new("beta", &files)
}

/// What keeps a folder mount's files alive.
struct Mounted {
    _dir: Option<tempfile::TempDir>,
    vfs: Arc<dyn Vfs>,
}

fn write(root: &Path, files: &Files) {
    for (path, bytes) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

fn tree(files: &Files) -> MemoryDir {
    MemoryDir::new(
        files
            .iter()
            .map(|(path, bytes)| (path.clone(), ByteSource::new(bytes.clone()).unwrap())),
    )
    .unwrap()
}

/// `base` with `layers` (lowest first) as folders or in memory.
fn mount(kind: Kind, base: Files, layers: Vec<Layer>) -> Mounted {
    match kind {
        Kind::Folder => {
            let dir = tempfile::tempdir().unwrap();
            write(&dir.path().join("base"), &base);
            let base: Arc<dyn Vfs> =
                Arc::new(LocalDirProvider::mount(dir.path().join("base")).unwrap());
            let layers = layers
                .iter()
                .map(|layer| {
                    let root = dir.path().join("mods").join(layer.name);
                    write(&root, &layer.files);
                    std::fs::create_dir_all(&root).unwrap();
                    let loose = LocalDirProvider::mount(&root).unwrap();
                    ModLayer::new(format!("mods/{}", layer.name), Some(loose), None, None)
                })
                .collect();
            Mounted {
                vfs: Arc::new(LayeredVfs::new(base, layers)),
                _dir: Some(dir),
            }
        }
        Kind::Memory => {
            let provider = MemoryMount {
                loose: Some(tree(&base)),
                layers: layers
                    .iter()
                    .map(|layer| (format!("mods/{}", layer.name), tree(&layer.files)))
                    .collect(),
                ..Default::default()
            }
            .mount()
            .unwrap();
            Mounted {
                vfs: Arc::new(provider),
                _dir: None,
            }
        }
    }
}

/// The assets over `base` and `layers`, with `language`.
fn try_assets(
    kind: Kind,
    base: Files,
    layers: Vec<Layer>,
    language: &str,
) -> Result<(Mounted, VfsWorldAssets), WorldError> {
    let mounted = mount(kind, base, layers);
    let assets = VfsWorldAssets::new(mounted.vfs.clone(), language)?;
    Ok((mounted, assets))
}

/// A world over the base data and `layers`, in English.
fn host(kind: Kind, layers: Vec<Layer>) -> (Mounted, WorldHost<VfsWorldAssets>) {
    host_in(kind, base_files(), layers, "english")
}
fn host_in(
    kind: Kind,
    base: Files,
    layers: Vec<Layer>,
    language: &str,
) -> (Mounted, WorldHost<VfsWorldAssets>) {
    let (mounted, assets) = try_assets(kind, base, layers, language).unwrap();
    let mut world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    world.gvars = Some(vec![0; 16]);
    (mounted, WorldHost::new(world, assets))
}

/// The `message_str` word (0x8105) with message list `list` and number
/// `id`: the text it pushes.
fn message_str(host: &mut WorldHost<VfsWorldAssets>, list: i32, id: i32) -> Vec<u8> {
    let mut vm = Vm::new(IntProgram::parse(&vm_fixture::program()).unwrap());
    let call = HostCall {
        spec: extensions::opcode(0x8105).unwrap(),
        // The handler's order: the number, then the list.
        args: [id, list]
            .into_iter()
            .map(|value| Argument {
                value: Value::integer(value),
                text: None,
                channel: None,
            })
            .collect(),
    };
    match host.game_call(&mut vm, &call).unwrap() {
        Some(ExternalValue::String(text)) => text,
        other => panic!("message_str pushed {other:?}"),
    }
}

/// A talkable critter carrying script row `row`, made the dialogue target.
fn critter(host: &mut WorldHost<VfsWorldAssets>, row: i32) -> (ObjectRef, u32) {
    let me = host.world.spawn(npc_prototype(), 20100, 0).unwrap();
    let locals = host.assets.local_count(row);
    let sid = host.world.add_script(me, row, 4, locals).unwrap();
    host.world.dialogue.target = me;
    (me, sid)
}

/// Talk to a critter carrying row `row`: `talk_p_proc` runs, and the
/// dialogue it opens waits on its node.
fn talk(host: &mut WorldHost<VfsWorldAssets>, row: i32) -> ObjectRef {
    let (me, sid) = critter(host, row);
    // The first request initializes the program (SPEC-006 §3.5).
    host.dispatch(request(sid, ScriptEvent::Start)).unwrap();
    assert!(host.world.scripts[&sid].initialized, "row {row} loaded");
    host.interactive_dialogue = true;
    host.world.dialogue.talking = true;
    host.dispatch(request(sid, ScriptEvent::Talk)).unwrap();
    assert!(
        host.world.dialogue.open,
        "the dialogue opened for row {row}"
    );
    me
}

/// The reply and option texts on screen.
fn shown(host: &WorldHost<VfsWorldAssets>) -> (Vec<u8>, Vec<Vec<u8>>) {
    (
        host.world.dialogue.resolved_reply.clone(),
        host.world.dialogue.resolved_options.clone(),
    )
}

fn message(list: i32, message: i32) -> DialogueText {
    DialogueText::Message { list, message }
}

/// D1: talking to an object with row 4096 shows `Line one.` (and the
/// option `Line two.`); the review history records (4097, 100) and reads
/// it back; choosing the option records (4097, 101). The same holds for a
/// base row of the same shape.
#[test]
fn d1_a_registered_rows_talk_shows_its_dialogue_file() {
    for kind in KINDS {
        let path = dialog("synth_a");
        let (_mounted, mut host) = host(kind, vec![alpha(&[(&path, SYNTH_A_MSG)])]);
        assert_eq!(
            host.assets.script_row(ROW_A).unwrap(),
            ScriptRow {
                file: Some(b"synth_a.int".to_vec()),
                registered: true,
                local_vars: Some(0),
            },
            "{kind:?}"
        );
        talk(&mut host, ROW_A);
        assert_eq!(
            shown(&host),
            (b"Line one.".to_vec(), vec![b"\x95 Line two.".to_vec()]),
            "{kind:?}"
        );
        assert_eq!(
            host.world.dialogue.review,
            [ReviewEntry {
                reply: message(LIST_A, 100),
                choice: None,
            }],
            "{kind:?}"
        );
        // `next_reply` replies again; the choice is recorded by list and
        // number, and the review texts read the file.
        host.choose_dialogue(Some(0)).unwrap();
        assert_eq!(
            host.world.dialogue.review[0].choice,
            Some(message(LIST_A, 101))
        );
        assert_eq!(
            host.review_texts()[0],
            ReviewText {
                reply: b"Line one.".to_vec(),
                choice: Some(b"Line two.".to_vec()),
            },
            "{kind:?}"
        );
        assert_eq!(shown(&host).0, b"Line one.", "{kind:?}");
        assert!(host.assets.take_diagnostics().is_empty(), "{kind:?}");
        // A base row of that shape gives the same answers from its file.
        let (_mounted, mut base) = self::host(kind, Vec::new());
        talk(&mut base, 3);
        assert_eq!(
            shown(&base),
            (b"Base one.".to_vec(), vec![b"\x95 Base two.".to_vec()]),
            "{kind:?}"
        );
        assert_eq!(base.world.dialogue.review[0].reply, message(4, 100));
    }
}

/// D2 and D3: `message_str(4097, 101)` is `Line two.`; the absent id 102
/// is `Error`, as for a base row; so are lists 0 and -1 (§4.7).
#[test]
fn d2_d3_message_str_reads_a_registered_rows_file() {
    for kind in KINDS {
        let path = dialog("synth_a");
        let (_mounted, mut host) = host(kind, vec![alpha(&[(&path, SYNTH_A_MSG)])]);
        assert_eq!(
            message_str(&mut host, LIST_A, 101),
            b"Line two.",
            "{kind:?}"
        );
        assert_eq!(
            message_str(&mut host, LIST_A, 100),
            b"Line one.",
            "{kind:?}"
        );
        assert_eq!(message_str(&mut host, LIST_A, 102), b"Error", "{kind:?}");
        assert_eq!(message_str(&mut host, 4, 102), b"Error", "{kind:?}");
        assert_eq!(message_str(&mut host, 4, 101), b"Base two.", "{kind:?}");
        // A non-positive number is `Error` without a lookup (SPEC-005 §3.3).
        assert_eq!(message_str(&mut host, LIST_A, 0), b"Error", "{kind:?}");
        for list in [0, -1, i32::MIN] {
            assert_eq!(message_str(&mut host, list, 100), b"Error", "{kind:?}");
        }
        // A list past both sources has no file.
        assert_eq!(message_str(&mut host, LIST_A + 1, 100), b"Error");
        // The other dialogue words read the same text (SPEC-006 §3.9).
        assert_eq!(host.review_text(&message(LIST_A, 101)), b"Line two.");
        assert_eq!(host.review_text(&message(LIST_A, 102)), b"Error");
        assert!(host.assets.take_diagnostics().is_empty(), "{kind:?}");
    }
}

/// D4 and D5: two layers each register a row; both replies read their own
/// layer's file, in either order. D6: a higher layer's file of the same
/// name shadows the lower one's, whichever layer registered the row.
#[test]
fn d4_d5_d6_every_layer_order() {
    let a_path = dialog("synth_a");
    let shadow: &[u8] = b"{100}{}{Shadowed.}\n";
    for kind in KINDS {
        for alpha_first in [true, false] {
            for shadowed in [false, true] {
                let alpha = alpha(&[(&a_path, SYNTH_A_MSG)]);
                let beta = if shadowed {
                    beta(&[(&a_path, shadow)])
                } else {
                    beta(&[])
                };
                let layers = if alpha_first {
                    vec![alpha, beta]
                } else {
                    vec![beta, alpha]
                };
                let (_mounted, mut host) = host(kind, layers);
                let case = format!("{kind:?}, alpha first {alpha_first}, shadowed {shadowed}");
                // Beta higher shadows alpha's file; alpha higher keeps it.
                let a_text: &[u8] = if shadowed && alpha_first {
                    b"Shadowed."
                } else {
                    b"Line one."
                };
                talk(&mut host, ROW_A);
                assert_eq!(shown(&host).0, a_text, "{case}");
                assert!(host.world.dialogue.end());
                talk(&mut host, ROW_B);
                assert_eq!(shown(&host).0, b"Other one.", "{case}");
                assert_eq!(message_str(&mut host, LIST_A, 100), a_text, "{case}");
                assert_eq!(message_str(&mut host, LIST_B, 101), b"Other two.");
                let expected_101: &[u8] = if shadowed && alpha_first {
                    b"Error"
                } else {
                    b"Line two."
                };
                assert_eq!(message_str(&mut host, LIST_A, 101), expected_101, "{case}");
            }
        }
    }
}

/// D7: no `synth_a.msg`: the reply, the option and `message_str` read
/// `Error`, the script runs on (its option still calls `next_reply`), and
/// nothing panics. One diagnostic line names the path, once.
#[test]
fn d7_a_missing_file_reads_error_and_the_script_runs_on() {
    for kind in KINDS {
        let (_mounted, mut host) = host(kind, vec![alpha(&[])]);
        talk(&mut host, ROW_A);
        assert_eq!(
            shown(&host),
            (b"Error".to_vec(), vec![b"\x95 Error".to_vec()]),
            "{kind:?}"
        );
        assert_eq!(message_str(&mut host, LIST_A, 100), b"Error", "{kind:?}");
        host.choose_dialogue(Some(0)).unwrap();
        assert_eq!(host.world.dialogue.review.len(), 2, "{kind:?}");
        assert_eq!(
            host.review_texts()[0],
            ReviewText {
                reply: b"Error".to_vec(),
                choice: Some(b"Error".to_vec()),
            }
        );
        assert_eq!(
            host.assets.take_diagnostics(),
            [
                "text/english/dialog/synth_a.msg: message file of registered script row 4096 \
                 is missing or unreadable"
            ],
            "{kind:?}"
        );
        // Once per path, however often it is asked for.
        assert_eq!(message_str(&mut host, LIST_A, 101), b"Error");
        assert!(host.assets.take_diagnostics().is_empty(), "{kind:?}");
        // A base row's missing file stays silent, as before.
        assert_eq!(message_str(&mut host, 1, 100), b"Error");
        assert_eq!(message_str(&mut host, 2, 100), b"Error");
        assert!(host.assets.take_diagnostics().is_empty(), "{kind:?}");
    }
}

/// D7 (unreadable): a folder layer's dialogue file the host cannot read
/// reads as missing: `Error`, one diagnostic naming the path.
#[cfg(unix)]
#[test]
fn d7_an_unreadable_file_reads_error() {
    use std::os::unix::fs::PermissionsExt;
    let path = dialog("synth_a");
    let (mounted, mut host) = host(Kind::Folder, vec![alpha(&[(&path, SYNTH_A_MSG)])]);
    let file = mounted
        ._dir
        .as_ref()
        .unwrap()
        .path()
        .join("mods/alpha")
        .join(&path);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    // A process that may read anything (root) cannot make this case.
    if std::fs::read(&file).is_err() {
        talk(&mut host, ROW_A);
        assert_eq!(shown(&host).0, b"Error");
        assert_eq!(message_str(&mut host, LIST_A, 101), b"Error");
        assert_eq!(
            host.assets.take_diagnostics(),
            [format!(
                "{path}: message file of registered script row 4096 is missing or unreadable"
            )]
        );
    }
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
}

/// D7 (unparsable): a file whose first record cannot be parsed keeps no
/// record, reads `Error` and reports the stop (SPEC-002 §3.5), in either
/// kind of layer.
#[test]
fn d7_an_unparsable_file_reads_error() {
    let path = dialog("synth_a");
    let mut long = b"{100}{}{".to_vec();
    long.extend(std::iter::repeat_n(b'x', 70_000));
    long.extend(b"}\n");
    for kind in KINDS {
        let (_mounted, mut host) = host(kind, vec![alpha(&[(&path, &long)])]);
        assert_eq!(message_str(&mut host, LIST_A, 100), b"Error", "{kind:?}");
        let diagnostics = host.assets.take_diagnostics();
        assert_eq!(diagnostics.len(), 1, "{kind:?}: {diagnostics:?}");
        assert!(
            diagnostics[0].starts_with(&format!(
                "{path}: message file stopped early (0 records kept)"
            )),
            "{diagnostics:?}"
        );
    }
}

/// D8: a truncated `synth_c.msg` keeps the records before the failure
/// (SPEC-002 §3.5) and reports the stop as the base path does.
#[test]
fn d8_a_truncated_file_keeps_its_leading_records() {
    let path = dialog("synth_c");
    let truncated: &[u8] = b"{100}{}{Kept.}\n{101}{}{Unclosed";
    for kind in KINDS {
        let manifest = manifest("Gamma", &[("synth_c.int", ROW_A as u32)]);
        let program = talk_program(LIST_A, 100, 101);
        let gamma = Layer::new(
            "gamma",
            &[
                ("vault-mod.toml", manifest.as_bytes()),
                ("scripts/synth_c.int", &program),
                (&path, truncated),
            ],
        );
        let (_mounted, mut host) = host(kind, vec![gamma]);
        assert_eq!(message_str(&mut host, LIST_A, 100), b"Kept.", "{kind:?}");
        assert_eq!(message_str(&mut host, LIST_A, 101), b"Error", "{kind:?}");
        let diagnostics = host.assets.take_diagnostics();
        assert_eq!(diagnostics.len(), 1, "{kind:?}: {diagnostics:?}");
        assert!(
            diagnostics[0].starts_with(
                "text/english/dialog/synth_c.msg: message file stopped early (1 records kept)"
            ),
            "{diagnostics:?}"
        );
        talk(&mut host, ROW_A);
        assert_eq!(
            shown(&host),
            (b"Kept.".to_vec(), vec![b"\x95 Error".to_vec()]),
            "{kind:?}"
        );
    }
}

/// D9: two layers registering one index is a setup error naming both
/// (the lower layer first).
#[test]
fn d9_two_layers_registering_one_row_fail_at_setup() {
    for kind in KINDS {
        for alpha_first in [true, false] {
            let delta = Layer::new(
                "delta",
                &[(
                    "vault-mod.toml",
                    manifest("Delta", &[("synth_d.int", ROW_A as u32)]).as_bytes(),
                )],
            );
            let (layers, expected) = if alpha_first {
                (
                    vec![alpha(&[]), delta],
                    "mod registration: script index 4096 is registered by both \"Alpha\" and \
                     \"Delta\"",
                )
            } else {
                (
                    vec![delta, alpha(&[])],
                    "mod registration: script index 4096 is registered by both \"Delta\" and \
                     \"Alpha\"",
                )
            };
            let error = try_assets(kind, base_files(), layers, "english")
                .err()
                .unwrap();
            assert_eq!(error.to_string(), expected, "{kind:?}");
        }
    }
}

/// D10: a registered index that is a `scripts.lst` row fails at setup,
/// unchanged: neither source wins.
#[test]
fn d10_a_registered_base_row_fails_at_setup() {
    for kind in KINDS {
        for index in [0, 3] {
            let layer = Layer::new(
                "alpha",
                &[(
                    "vault-mod.toml",
                    manifest("Alpha", &[("synth_a.int", index)]).as_bytes(),
                )],
            );
            let error = try_assets(kind, base_files(), vec![layer], "english")
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                format!("mod registration: script index {index} is a scripts.lst row"),
                "{kind:?}"
            );
        }
    }
}

/// The resolver as it was for a `scripts.lst` row before manifest rows
/// had dialogue files: the base list's row `list - 1` alone.
fn base_only_path(vfs: &dyn Vfs, list: i32) -> Option<String> {
    if list <= 0 {
        return None;
    }
    let bytes = vfs.read("scripts/scripts.lst").ok()?;
    let table = vault_formats::LstTable::parse(&bytes, vault_formats::LstKind::Script).ok()?;
    let name = table.script_id((list - 1) as u32)?.name.as_deref()?;
    let stem = std::str::from_utf8(name).ok()?.strip_suffix(".int")?;
    Some(format!("text/english/dialog/{stem}.msg"))
}

/// D11: with no manifest rows, a base row resolves exactly as before: the
/// same program, local count, dialogue file and texts, no diagnostics.
/// (Saves and replays are held by the pinned replay and state digests.)
#[test]
fn d11_a_base_row_resolves_as_before() {
    for kind in KINDS {
        for layers in [
            Vec::new(),
            vec![Layer::new("plain", &[("readme.txt", b"x")])],
        ] {
            let (mounted, mut host) = host(kind, layers);
            assert!(host.assets.registry().scripts.is_empty());
            assert_eq!(
                host.assets.script_row(3).unwrap(),
                ScriptRow {
                    file: Some(b"synth_base.int".to_vec()),
                    registered: false,
                    local_vars: Some(3),
                }
            );
            assert_eq!(host.assets.local_count(3), 3);
            assert_eq!(host.assets.local_count(1), 0);
            assert_eq!(host.assets.local_count(4096), 0);
            assert_eq!(host.assets.local_count(-1), 0);
            assert_eq!(host.assets.program(3).unwrap().0, "scripts/synth_base.int");
            assert_eq!(
                host.assets.program(4096).unwrap_err().to_string(),
                "script index 4096 missing"
            );
            assert_eq!(
                host.assets.program(-1).unwrap_err().to_string(),
                "negative script-file index"
            );
            assert_eq!(message_str(&mut host, 4, 100), b"Base one.", "{kind:?}");
            // The old row-to-file rule and the resolver agree on every list.
            for list in [i32::MIN, -1, 0, 1, 2, 3, 4, 5, 4096, 4097] {
                let found = host.assets.message(list, 100).map(|found| found.text);
                let expected = base_only_path(mounted.vfs.as_ref(), list).and_then(|path| {
                    let bytes = mounted.vfs.read(&path).ok()?;
                    vault_formats::MsgCatalog::parse(&bytes)
                        .ok()?
                        .get(100)
                        .map(|found| found.text.clone())
                });
                assert_eq!(found, expected, "{kind:?} list {list}");
            }
            assert!(host.assets.take_diagnostics().is_empty(), "{kind:?}");
        }
    }
}

/// D12: the Ask About lookup of a target whose script is row 4096 reads
/// its keywords and answers from `synth_a.msg`: `ping` answers `pong`.
#[test]
fn d12_ask_about_reads_a_registered_rows_file() {
    let path = dialog("synth_a");
    let messages: &[u8] = b"{100}{}{Line one.}\n{1000}{}{ping}\n{1100}{}{pong}\n";
    for kind in KINDS {
        let (_mounted, mut host) = host(kind, vec![alpha(&[(&path, messages)])]);
        talk(&mut host, ROW_A);
        let rng = host.world.rng.clone();
        assert!(host.ask_about(b"PING").unwrap(), "{kind:?}");
        assert_eq!(host.world.dialogue.resolved_reply, b"pong", "{kind:?}");
        assert_eq!(host.world.rng, rng, "a keyword answer draws nothing");
        assert!(host.ask_about(b"well, ping.").unwrap());
        assert_eq!(host.world.dialogue.resolved_reply, b"pong");
    }
}

/// D13: the file only in `text/french/dialog/` is not found in an English
/// session (no second language is tried), and is in a French one.
#[test]
fn d13_only_the_session_language_is_read() {
    let path = "text/french/dialog/synth_a.msg";
    for kind in KINDS {
        let (_mounted, mut host) = host(kind, vec![alpha(&[(path, SYNTH_A_MSG)])]);
        assert_eq!(message_str(&mut host, LIST_A, 100), b"Error", "{kind:?}");
        let (_mounted, mut french) = host_in(
            kind,
            base_files(),
            vec![alpha(&[(path, SYNTH_A_MSG)])],
            "french",
        );
        assert_eq!(message_str(&mut french, LIST_A, 100), b"Line one.");
    }
}

/// §4.3: registering a row needs no `scripts.lst` in the layer, and a
/// layer's own `scripts.lst` (replacing the base one) still leaves the
/// registered row past it resolving through the registry. Q1: without any
/// readable `scripts.lst` the program fails and there is no file (as
/// before), while the registered local count is still given.
#[test]
fn registered_rows_with_and_without_a_scripts_list() {
    let path = dialog("synth_a");
    for kind in KINDS {
        // The layer replaces the base list with a one-row list.
        let (_mounted, mut host) = host(
            kind,
            vec![alpha(&[
                (&path, SYNTH_A_MSG),
                ("scripts/scripts.lst", b"synth_base.int\n"),
            ])],
        );
        assert_eq!(message_str(&mut host, 1, 100), b"Base one.", "{kind:?}");
        assert_eq!(
            message_str(&mut host, LIST_A, 100),
            b"Line one.",
            "{kind:?}"
        );
        // No list anywhere.
        let base: Files = base_files()
            .into_iter()
            .filter(|(path, _)| path != "scripts/scripts.lst")
            .collect();
        let manifest = manifest("Alpha", &[("synth_a.int", ROW_A as u32)]);
        let alpha = Layer::new(
            "alpha",
            &[
                (
                    "vault-mod.toml",
                    manifest
                        .replace("4096\n", "4096\nlocal_vars = 2\n")
                        .as_bytes(),
                ),
                ("scripts/synth_a.int", &talk_program(LIST_A, 100, 101)),
                (&path, SYNTH_A_MSG),
            ],
        );
        let (_mounted, mut host) = host_in(kind, base, vec![alpha], "english");
        assert!(host.assets.script_row(ROW_A).is_err());
        assert!(host.assets.program(ROW_A).is_err());
        assert_eq!(host.assets.local_count(ROW_A), 2);
        assert_eq!(message_str(&mut host, LIST_A, 100), b"Error", "{kind:?}");
    }
}

/// Q2: the manifest's file name is stored lowercase, so `SYNTH_A.INT`
/// finds `synth_a.msg`; the dialogue file's own spelling does not matter
/// to the case-insensitive VFS.
#[test]
fn an_uppercase_manifest_name_finds_the_lowercase_file() {
    for kind in KINDS {
        let manifest = manifest("Alpha", &[("SYNTH_A.INT", ROW_A as u32)]);
        let program = talk_program(LIST_A, 100, 101);
        let layer = Layer::new(
            "alpha",
            &[
                ("vault-mod.toml", manifest.as_bytes()),
                ("scripts/synth_a.int", &program),
                ("text/english/dialog/SYNTH_A.MSG", SYNTH_A_MSG),
            ],
        );
        let (_mounted, mut host) = host(kind, vec![layer]);
        assert_eq!(
            host.assets.script_row(ROW_A).unwrap().file.as_deref(),
            Some(&b"synth_a.int"[..])
        );
        assert_eq!(
            message_str(&mut host, LIST_A, 100),
            b"Line one.",
            "{kind:?}"
        );
    }
}
