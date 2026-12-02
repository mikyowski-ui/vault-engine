//! Owner brief `docs/manifest-script-dialogue-msg.md` vector D1 on the
//! platform: a mod layer registers script row 4096 with `[[scripts]]`
//! (no `scripts.lst` of its own), ships the row's program and
//! `text/english/dialog/synth_a.msg`, and replaces the synthetic map with
//! one whose critter carries that row. Talking to the critter shows the
//! reply `Line one.` and the option `Line two.`, over a folder layer
//! mounted from a path list and over an in-memory layer (SPEC-023 §3.4).
use super::test_support::synthetic_corpus;
use super::*;
use crate::{config::ModList, preview::PreviewArgs};
use std::path::Path;
use vault_core::ui::cursor::Mode;
use vault_fixtures::manifest_dialogue::{SYNTH_A_MSG, manifest, talk_program};
use vault_formats::{ByteSource, LocalDirProvider, MemoryDir, MemoryMount};

/// The registered row and its message list.
const ROW: i32 = 4096;
const LIST: i32 = 4097;
/// The synthetic map's one script slot: its file index word.
const SLOT_FILE_INDEX: usize = 248 + 120_000 + 20 + 12;

/// Layer `alpha` in `root`: the manifest row, the program, the dialogue
/// file (with `dialog`), and the synthetic map with the critter's script
/// on row 4096.
fn write_layer(root: &Path, dialog: bool) {
    for folder in ["scripts", "maps", "text/english/dialog"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    std::fs::write(
        root.join("vault-mod.toml"),
        manifest("Alpha", &[("synth_a.int", ROW as u32)]),
    )
    .unwrap();
    std::fs::write(
        root.join("scripts/synth_a.int"),
        talk_program(LIST, 100, 101),
    )
    .unwrap();
    if dialog {
        std::fs::write(root.join("text/english/dialog/synth_a.msg"), SYNTH_A_MSG).unwrap();
    }
    let mut map = state_fixture::interactive_map();
    fixture::word(&mut map, SLOT_FILE_INDEX, ROW);
    std::fs::write(root.join("maps/synthetic.map"), map).unwrap();
}

/// Every file under `root`, by its path relative to `root`.
fn tree(root: &Path) -> MemoryDir {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            found.push((
                relative,
                ByteSource::new(std::fs::read(&path).unwrap()).unwrap(),
            ));
        }
    }
    MemoryDir::new(found).unwrap()
}

/// The corpus at `base` with the layer at `layer`, as folders or in memory.
fn mount(base: &Path, layer: &Path, memory: bool) -> Arc<dyn Vfs> {
    if memory {
        Arc::new(
            MemoryMount {
                loose: Some(tree(base)),
                layers: vec![("mods/alpha".into(), tree(layer))],
                ..Default::default()
            }
            .mount()
            .unwrap(),
        )
    } else {
        let vfs: Arc<dyn Vfs> = Arc::new(LocalDirProvider::mount(base).unwrap());
        PreviewArgs::mount_mods(vfs, &ModList::Paths(vec![layer.to_path_buf()])).unwrap()
    }
}

/// The map over `vfs`, with the critter tapped in arrow mode.
fn talk(vfs: Arc<dyn Vfs>) -> MapPreview {
    let mut preview = MapPreview::load(
        vfs,
        "maps/synthetic.map",
        "english",
        Some("premade/synthetic.gcd"),
        1,
    )
    .unwrap();
    preview.image().unwrap();
    preview.hud.mode = Mode::Arrow;
    assert!(preview.tap([336, 170]));
    let dialogue = &preview.host.world.dialogue;
    assert!(dialogue.open && dialogue.waiting, "the dialogue is open");
    preview
}

#[test]
fn d1_a_registered_rows_talk_shows_its_dialogue_on_the_platform() {
    let corpus = synthetic_corpus();
    for memory in [false, true] {
        let layer = tempfile::tempdir().unwrap();
        write_layer(layer.path(), true);
        let mut preview = talk(mount(corpus.path(), layer.path(), memory));
        assert!(
            preview
                .host
                .assets
                .registry()
                .scripts
                .contains_key(&(ROW as u32)),
            "memory {memory}"
        );
        let target = preview.host.world.dialogue.target;
        let sid = preview.host.world.script_for(target).unwrap();
        assert_eq!(preview.host.world.scripts[&sid].file, ROW);
        let dialogue = &preview.host.world.dialogue;
        assert_eq!(dialogue.resolved_reply, b"Line one.", "memory {memory}");
        assert_eq!(
            dialogue.resolved_options,
            [b"\x95 Line two.".to_vec()],
            "memory {memory}"
        );
        assert_eq!(
            dialogue.review[0].reply,
            vault_core::dialogue::DialogueText::Message {
                list: LIST,
                message: 100,
            }
        );
        preview.image().unwrap();
        // The option's callback replies again from the same file.
        preview.host.choose_dialogue(Some(0)).unwrap();
        assert_eq!(
            preview.host.world.dialogue.resolved_reply, b"Line one.",
            "memory {memory}"
        );
        assert!(preview.host.assets.take_diagnostics().is_empty());
    }
}

/// D7 on the platform: without the dialogue file the reply reads `Error`
/// and the conversation still opens and runs.
#[test]
fn d7_a_registered_row_without_its_file_reads_error_on_the_platform() {
    let corpus = synthetic_corpus();
    for memory in [false, true] {
        let layer = tempfile::tempdir().unwrap();
        write_layer(layer.path(), false);
        let mut preview = talk(mount(corpus.path(), layer.path(), memory));
        assert_eq!(
            preview.host.world.dialogue.resolved_reply, b"Error",
            "memory {memory}"
        );
        preview.host.choose_dialogue(Some(0)).unwrap();
        assert!(preview.host.world.dialogue.open, "memory {memory}");
    }
}
