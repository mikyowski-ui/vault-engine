//! SPEC-026 §5: a card's picture plays a copy, and touches nothing.
use super::*;
use std::time::SystemTime;
use vault_core::host_save::SaveInfo;

/// Every file and folder below `root`, with its bytes and time.
fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>, SystemTime)> {
    let mut out = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let time = path.metadata().unwrap().modified().unwrap();
            if path.is_dir() {
                folders.push(path.clone());
            }
            out.push((path.clone(), std::fs::read(&path).ok(), time));
        }
    }
    out.sort();
    out
}

/// The showcase corpus, and a save made in it.
fn saved_scene(root: &Path) -> Scene {
    let corpus = root.join("corpus");
    std::fs::create_dir_all(&corpus).unwrap();
    vault_fixtures::state::write_corpus(&corpus);
    vault_fixtures::gallery::write_hud(&corpus);
    vault_fixtures::gallery::write_showcase(&corpus);
    // The map a game begins on, which it builds before it loads a save.
    let start = corpus.join(vault_core::ui::flow::NEW_GAME_MAP);
    std::fs::copy(corpus.join("maps/showcase.map"), start).unwrap();
    let mut world = crate::map_preview::test_support::load(&corpus, "maps/showcase.map");
    world.save_root = root.join("own");
    let info = SaveInfo {
        description: b"At the door".to_vec(),
        host_date: [0; 3],
        host_time: 0,
        thumbnail: None,
    };
    world.write_game_slot("SLOT04", &info).unwrap();
    Scene {
        args: PreviewArgs {
            game: true,
            corpus_dir: Some(corpus),
            save_dir: Some(root.join("own")),
            ..Default::default()
        },
        slot: root.join("own/SAVEGAME/SLOT04"),
    }
}

#[test]
fn spec026_a_picture_moves_and_leaves_the_save_alone() {
    let folder = tempfile::tempdir().unwrap();
    let scene = saved_scene(folder.path());
    let before = tree(folder.path());
    let control = AtomicU8::new(RUN);
    let mut pictures = Vec::new();
    let mut stage = Stage::load(&scene).unwrap();
    for _ in 0..60 {
        assert!(stage.advance(TICKS).unwrap());
        pictures.push(stage.picture().unwrap());
    }
    let first = &pictures[0];
    assert_eq!(
        [first.image.width(), first.image.height()],
        PICTURE.map(|side| side as u32)
    );
    assert!(first.palette.len() <= COLORS);
    let colors = first.palette.len();
    assert!(
        first
            .image
            .pixels()
            .iter()
            .all(|it| usize::from(*it) < colors)
    );
    let moved = |it: &Picture| it.image.pixels() != first.image.pixels();
    assert!(pictures.iter().any(moved), "nothing moved");
    // The same through the thread's own loop, which stops when told.
    let mut shown = 0;
    play(&scene, &control, |_| {
        shown += 1;
        if shown == 3 {
            control.store(STOP, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert_eq!(shown, 3);
    assert_eq!(tree(folder.path()), before);
    assert!(
        !std::env::temp_dir()
            .join("vault-engine-live-picture")
            .exists()
    );
}

#[test]
fn spec026_a_save_that_does_not_load_has_no_picture() {
    let folder = tempfile::tempdir().unwrap();
    let scene = saved_scene(folder.path());
    std::fs::write(scene.slot.join("SAVE.DAT"), b"broken").unwrap();
    let control = AtomicU8::new(RUN);
    let error = play(&scene, &control, |_| panic!("a picture")).unwrap_err();
    let error = error.to_string();
    assert!(error.starts_with("the save did not load: "), "{error}");
}

#[test]
fn spec026_a_game_palette_keeps_its_colours_in_half_the_entries() {
    let mut full = [[0, 0, 0, 255]; 256];
    for (at, entry) in full.iter_mut().enumerate() {
        let level = at as u8;
        *entry = [level, level / 2 + 20, (level / 3).wrapping_mul(2), 255];
    }
    let reduced = Reduced::new(&full);
    assert_eq!(reduced.palette.len(), COLORS);
    for [r, g, b, _] in full {
        let near = reduced.palette[usize::from(reduced.nearest([r, g, b]))];
        for (want, have) in [r, g, b].into_iter().zip(near) {
            assert!(want.abs_diff(have) <= 10, "{want} {have}");
        }
    }
    // Fewer colours than entries: each one keeps its own.
    let few = Reduced::new(&[[8, 16, 24, 255]; 256]);
    assert_eq!(*few.palette, [[8, 16, 24, 255]]);
}
