//! SPEC-024a §2.4 `[[art]]` rows of category `heads` reach the talking
//! head resolver (`VfsWorldAssets::head`): the served `heads.lst` first,
//! then a mod layer's registered row. Without fidget keys its head has no
//! fidgets (`[0; 3]`, the SPEC-006 §3.11 safe rule for a count of zero);
//! with Revision 8's `good_fidgets`, `neutral_fidgets` and `bad_fidgets` it
//! has those counts and draws as a listed head with the same counts.
//! Synthetic data only: the state corpus as the base, layers built here,
//! mounted as folders and in memory (SPEC-023 §3.4).
use crate::{
    assets::{VfsWorldAssets, WorldAssets},
    dialogue::{HeadDefinition, HeadIdle, HeadPhase, Mood, TalkingHead},
    fixture_state as fixture,
    rng::{ParkMiller, RandomSource},
};
use std::{path::Path, sync::Arc};
use vault_fixtures::art;
use vault_formats::{
    ByteSource, LayeredVfs, LocalDirProvider, MemoryDir, MemoryMount, ModLayer, Vfs,
};

/// Each layer as (name, files), lowest first.
type Layers<'a> = [(&'a str, Vec<(&'a str, Vec<u8>)>)];

fn tree(files: &[(&str, Vec<u8>)]) -> MemoryDir {
    MemoryDir::new(
        files
            .iter()
            .map(|(path, bytes)| (*path, ByteSource::new(bytes.clone()).unwrap())),
    )
    .unwrap()
}

/// Every file under `root`, by its path relative to `root`.
fn files_under(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_str().unwrap();
                found.push((relative.replace('\\', "/"), std::fs::read(&path).unwrap()));
            }
        }
    }
    found
}

/// The state corpus under the layers: folder layers over a folder base, or
/// a memory mount holding the same trees.
fn mount(base: &Path, layers: &Layers, memory: bool) -> Arc<dyn Vfs> {
    if memory {
        let base: Vec<(String, Vec<u8>)> = files_under(base);
        let base: Vec<(&str, Vec<u8>)> = base
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.clone()))
            .collect();
        return Arc::new(
            MemoryMount {
                loose: Some(tree(&base)),
                layers: layers
                    .iter()
                    .map(|(name, files)| (name.to_string(), tree(files)))
                    .collect(),
                ..Default::default()
            }
            .mount()
            .unwrap(),
        );
    }
    let root = base.parent().unwrap();
    let layers = layers
        .iter()
        .map(|(name, files)| {
            let dir = root.join(name);
            for (path, bytes) in files {
                let file = dir.join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, bytes).unwrap();
            }
            ModLayer::new(
                *name,
                Some(LocalDirProvider::mount(&dir).unwrap()),
                None,
                None,
            )
        })
        .collect();
    Arc::new(LayeredVfs::new(
        Arc::new(LocalDirProvider::mount(base).unwrap()),
        layers,
    ))
}

/// A fresh base corpus (its `heads.lst` is `synth,3,2,1`).
fn corpus() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("base");
    fixture::write_corpus(&base);
    (dir, base)
}

fn assets(vfs: Arc<dyn Vfs>) -> VfsWorldAssets {
    VfsWorldAssets::new(vfs, "english").unwrap()
}

fn registering(name: &str, rows: &[(&str, u32)]) -> Vec<(&'static str, Vec<u8>)> {
    let art: Vec<(&str, &str, u32)> = rows
        .iter()
        .map(|(file, index)| ("heads", *file, *index))
        .collect();
    vec![(
        "vault-mod.toml",
        art::manifest(name, &art, &[], &[]).into_bytes(),
    )]
}

#[test]
fn a_registered_heads_row_past_the_list_names_a_head_without_fidgets() {
    let (_dir, base) = corpus();
    let plain = assets(Arc::new(LocalDirProvider::mount(&base).unwrap()));
    let base_head = plain.head(0).unwrap();
    assert_eq!(base_head.stem, "synth");
    assert!(plain.head(1).is_err(), "no row 1 without a layer");
    for memory in [false, true] {
        let layers = [(
            "mods/voices",
            registering("Voices", &[("modhd", 1), ("gaphd", 3)]),
        )];
        let assets = assets(mount(&base, &layers, memory));
        assert_eq!(
            assets.head(1).unwrap(),
            HeadDefinition {
                index: 1,
                stem: "modhd".into(),
                counts: [0; 3],
            },
            "memory {memory}"
        );
        // The base row resolves exactly as before.
        assert_eq!(assets.head(0).unwrap(), base_head, "memory {memory}");
        // An empty gap row and a row past everything stay missing heads.
        assert!(assets.head(2).is_err(), "memory {memory}");
        assert_eq!(assets.head(3).unwrap().stem, "gaphd");
        assert!(assets.head(4).is_err());
        assert!(assets.head(4096).is_err());
    }
}

/// The served list comes first whichever layer serves it; the registered
/// row of another layer extends it, in either layer order.
#[test]
fn a_layers_heads_list_comes_first_in_either_layer_order() {
    let (_dir, base) = corpus();
    let list = (
        "mods/list",
        vec![(
            "art/heads/heads.lst",
            b"synth,3,2,1\nlisted,2,2,2\n".to_vec(),
        )],
    );
    let registered = ("mods/reg", registering("Reg", &[("modhd", 2)]));
    for memory in [false, true] {
        for layers in [
            [list.clone(), registered.clone()],
            [registered.clone(), list.clone()],
        ] {
            let order = format!("{} over {}, memory {memory}", layers[1].0, layers[0].0);
            let assets = assets(mount(&base, &layers, memory));
            let listed = assets.head(1).unwrap();
            assert_eq!(listed.stem, "listed", "{order}");
            // Its fidget files do not exist: the first column stays.
            assert_eq!(listed.counts, [2; 3], "{order}");
            assert_eq!(
                (assets.head(2).unwrap().stem, assets.head(2).unwrap().counts),
                ("modhd".to_owned(), [0; 3]),
                "{order}"
            );
            assert_eq!(assets.head(0).unwrap().stem, "synth", "{order}");
        }
    }
}

/// SPEC-006 §3.11 for a head with no fidget: the session-start draw is
/// taken (the row supplies a count, 0), no fidget is chosen, and each idle
/// wait makes its threshold draw and its fidget draw, then keeps the frame,
/// exactly as for any head whose count is 0. Nothing divides by the count.
#[test]
fn a_head_without_fidgets_draws_as_section_3_11_says() {
    let (_dir, base) = corpus();
    let layers = [("mods/voices", registering("Voices", &[("modhd", 1)]))];
    let definition = assets(mount(&base, &layers, false)).head(1).unwrap();
    let mut rng = ParkMiller::seeded(7).unwrap();
    let mut expected = rng.clone();
    let mut head =
        TalkingHead::new(definition, Mood::Neutral, HeadIdle::default(), &mut rng).unwrap();
    expected.range(1, 100).unwrap();
    assert_eq!(rng, expected, "one session-start draw");
    assert_eq!(head.phase, HeadPhase::Waiting);
    assert!(
        head.diagnostic.take().is_some(),
        "the safe rule's diagnostic"
    );
    // Before the 10-second threshold nothing is drawn.
    assert!(!head.tick(9_999, 1, 0, &mut rng).unwrap());
    assert_eq!(rng, expected);
    // At it: the threshold draw, then the fidget draw, and no fidget.
    assert!(!head.tick(10_000, 1, 0, &mut rng).unwrap());
    expected.range(0, 3).unwrap();
    expected.range(1, 100).unwrap();
    assert_eq!(rng, expected);
    assert_eq!(head.phase, HeadPhase::Waiting);
    assert_eq!(head.idle_seconds, 10);
    assert!(head.diagnostic.is_some());
    // A speech still ends normally on speech frame 0.
    head.speech_end();
    assert_eq!(
        head.shown.map(|shown| (shown.animation, shown.frame)),
        Some((10, 0))
    );
}

/// A layer registering heads `(stem, index, [good, neutral, bad])`.
fn registering_counts(name: &str, rows: &[(&str, u32, [u32; 3])]) -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        "vault-mod.toml",
        art::head_manifest(name, rows).into_bytes(),
    )]
}

/// Revision 8: a registered row's counts reach `HeadDefinition::counts` in
/// (good, neutral, bad) order, for folder and in-memory layers and in either
/// layer order, next to another layer's registered row and its own
/// `heads.lst`; the base row and a row without keys resolve as before.
#[test]
fn registered_heads_rows_carry_their_fidget_counts_in_either_layer_order() {
    let (_dir, base) = corpus();
    let base_head = assets(Arc::new(LocalDirProvider::mount(&base).unwrap()))
        .head(0)
        .unwrap();
    let counted = (
        "mods/counted",
        registering_counts(
            "Counted",
            &[("modhd", 2, [2, 1, 0]), ("bosshd", 4, [0, 0, 15])],
        ),
    );
    let mut other_files = registering_counts("Other", &[("plainhd", 3, [0; 3])]);
    other_files.push((
        "art/heads/heads.lst",
        b"synth,3,2,1\nlisted,2,2,2\n".to_vec(),
    ));
    let other = ("mods/other", other_files);
    for memory in [false, true] {
        for layers in [
            [counted.clone(), other.clone()],
            [other.clone(), counted.clone()],
        ] {
            let order = format!("{} over {}, memory {memory}", layers[1].0, layers[0].0);
            let assets = assets(mount(&base, &layers, memory));
            assert_eq!(
                assets.head(2).unwrap(),
                HeadDefinition {
                    index: 2,
                    stem: "modhd".into(),
                    counts: [2, 1, 0],
                },
                "{order}"
            );
            assert_eq!(assets.head(4).unwrap().counts, [0, 0, 15], "{order}");
            assert_eq!(assets.head(3).unwrap().counts, [0; 3], "{order}");
            // The listed row keeps its first column (no fidget files).
            assert_eq!(assets.head(1).unwrap().counts, [2; 3], "{order}");
            assert_eq!(assets.head(0).unwrap(), base_head, "{order}");
        }
    }
}

/// The head's whole observable run from session start: every head updater
/// tick over a minute at 100 ms (two-frame art at 10 fps), with a speech
/// ending at 2.5 s and a reaction at 30 s, recording what is drawn, the
/// fidget state, the diagnostics, and the generator after each step.
fn run(definition: HeadDefinition, mood: Mood, seed: i32) -> Vec<String> {
    let mut rng = ParkMiller::seeded(seed).unwrap();
    let mut head = TalkingHead::new(definition, mood, HeadIdle::default(), &mut rng).unwrap();
    let mut trace = Vec::new();
    let mut note = |head: &mut TalkingHead, rng: &ParkMiller, at: u64| {
        trace.push(format!(
            "{at}: {:?} {:?} a{} v{} f{} idle{} wait{} {:?} {rng:?}",
            head.shown,
            head.phase,
            head.animation,
            head.variant,
            head.frame,
            head.idle_seconds,
            head.wait_ms,
            head.diagnostic.take()
        ));
    };
    note(&mut head, &rng, 0);
    for step in 1..=600u64 {
        let now = step * 100;
        if now == 2_500 {
            head.speech_end();
        }
        if now == 30_000 {
            head.react(49);
        }
        head.tick(now, 2, 10, &mut rng).unwrap();
        note(&mut head, &rng, now);
    }
    trace
}

/// Revision 8 with SPEC-006 §3.11 unchanged: a registered head with fidget
/// counts makes the same draws and shows the same frames as a listed head
/// with those counts (a layer's `heads.lst` row with its fidget files), and
/// as the base corpus's head, in every mood. A mood with a positive count
/// selects its fidget with no diagnostic at session start.
#[test]
fn a_registered_head_with_fidgets_draws_as_a_listed_head_with_the_same_counts() {
    let (_dir, base) = corpus();
    let fidget_files: Vec<String> = ["gf1", "nf1", "nf2", "bf1", "bf2", "bf3"]
        .iter()
        .map(|suffix| format!("art/heads/listed{suffix}.frm"))
        .collect();
    let mut list_files = vec![(
        "art/heads/heads.lst",
        b"synth,3,2,1\nlisted,1,2,3\n".to_vec(),
    )];
    for path in &fidget_files {
        list_files.push((path.as_str(), fixture::animated_frame(96, 160, &[1, 2])));
    }
    let layers = [
        ("mods/list", list_files),
        (
            "mods/reg",
            registering_counts("Reg", &[("modhd", 2, [1, 2, 3]), ("basehd", 3, [3, 2, 1])]),
        ),
    ];
    let assets = assets(mount(&base, &layers, false));
    let listed = assets.head(1).unwrap();
    let registered = assets.head(2).unwrap();
    assert_eq!(listed.counts, [1, 2, 3], "every listed fidget file exists");
    assert_eq!(registered.counts, listed.counts);
    let base_head = assets.head(0).unwrap();
    let like_base = assets.head(3).unwrap();
    assert_eq!(base_head.counts, [3, 2, 1]);
    assert_eq!(like_base.counts, base_head.counts);
    for mood in [Mood::Good, Mood::Neutral, Mood::Bad] {
        for seed in [1, 7, 12345] {
            let at = format!("{mood:?} seed {seed}");
            let trace = run(registered.clone(), mood, seed);
            assert_eq!(trace, run(listed.clone(), mood, seed), "{at}");
            assert_eq!(
                run(like_base.clone(), mood, seed),
                run(base_head.clone(), mood, seed),
                "{at}"
            );
            // One session-start draw, a fidget chosen, no diagnostic.
            let mut rng = ParkMiller::seeded(seed).unwrap();
            let head =
                TalkingHead::new(registered.clone(), mood, HeadIdle::default(), &mut rng).unwrap();
            let mut expected = ParkMiller::seeded(seed).unwrap();
            expected.range(1, 100).unwrap();
            assert_eq!(rng, expected, "{at}");
            assert_eq!(
                (head.phase, head.animation, head.diagnostic),
                (HeadPhase::Fidget, mood.fidget(), None),
                "{at}"
            );
            assert!(
                trace.iter().all(|line| !line.contains("Some(\"")),
                "{at}: no diagnostic"
            );
            // The session-start fidget is shown on the first tick.
            assert!(
                trace[1].starts_with(&format!(
                    "100: Some(HeadFrame {{ animation: {}, ",
                    mood.fidget()
                )),
                "{at}: {}",
                trace[1]
            );
        }
    }
}
