//! Pre-rendered map backdrops in the shell (owner brief
//! `docs/prerendered-backdrop-cutaway.md`), over the synthetic corpus with
//! `.bkd`/`.bkc` files built by `vault_fixtures::backdrop`: where the
//! pixels land in the Vanilla view and the `enhanced` canvas at several
//! zooms, on both render paths; the player fade; suppression; the refused
//! files; the chunk cache; picking; and that no world value changes.
use super::*;
use crate::map_preview::{
    MapPreview, SharedRenderer,
    test_support::{cpu_renderer, gpu_lock, gpu_renderer, load, npc, synthetic_corpus},
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use vault_core::{ObjectRef, ui::cursor::Mode};
use vault_fixtures::{
    backdrop::{Backdrop as Files, Elevation, build, build_with_under},
    world as fixture,
};
use vault_formats::pro::{BasicFlags, Category};
use vault_render::{EnhancedLayout, IndexedImage, map::object_sprite};
use winit::keyboard::KeyCode;

/// An unlit index (229-255 never go through the intensity table, brief
/// §3.7), so the expected canvas bytes need no light.
const FLOOR: u8 = 240;
const GROUP: u8 = 241;

/// The synthetic corpus with its map also as `maps/synth.map`, whose name
/// fits a save slot; the backdrop files are named after that stem.
fn corpus() -> tempfile::TempDir {
    let corpus = synthetic_corpus();
    std::fs::copy(
        corpus.path().join("maps/synthetic.map"),
        corpus.path().join("maps/synth.map"),
    )
    .unwrap();
    corpus
}

fn open(root: &Path) -> MapPreview {
    load(root, "maps/synth.map")
}

/// The SPEC-021 §2.1 hash of the corpus's raw `color.pal`.
fn palette_hash(root: &Path) -> u64 {
    vault_core::state_hash::fnv1a64(&std::fs::read(root.join("color.pal")).unwrap())
}

/// Write `files` as `maps/synth.bkd` and its chunk files.
fn write(root: &Path, files: &Files) {
    std::fs::write(root.join("maps/synth.bkd"), &files.index).unwrap();
    for (elevation, column, row, bytes) in &files.chunks {
        let dir = root.join(format!("maps/synth/e{elevation}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{column}_{row}.bkc")), bytes).unwrap();
    }
}

/// One elevation of `size` pixels of `colour`, placed with image pixel
/// `origin_px` at hex `origin_hex`'s reference corner; every pixel has
/// depth `depth` (none: no depth plane) and, with `fade`, its fade bit.
fn uniform(
    size: [u32; 2],
    origin_hex: i32,
    origin_px: [i32; 2],
    colour: u8,
    depth: Option<u16>,
    fade: bool,
) -> Elevation {
    let pixels = (size[0] * size[1]) as usize;
    Elevation {
        elevation: 0,
        width: size[0],
        height: size[1],
        origin_px,
        origin_hex: origin_hex as u32,
        colour: vec![colour; pixels],
        depth: depth.map(|depth| vec![depth; pixels]),
        fade: fade.then(|| vec![true; pixels]),
        suppression: 0,
        pids: Vec::new(),
    }
}

/// The player and its hex.
fn player(preview: &MapPreview) -> (ObjectRef, i32) {
    let world = &preview.host.world;
    let hex = world.get(world.player).unwrap().raw.hex.unwrap();
    (world.player, hex)
}

/// The first object of `category`.
fn first(preview: &MapPreview, category: Category) -> ObjectRef {
    preview
        .host
        .world
        .iter()
        .find(|(_, object)| object.category() == category)
        .unwrap()
        .0
}

/// `object`'s sprite in `view`: its corner and size.
fn sprite(preview: &MapPreview, view: MapView, object: ObjectRef) -> ([i64; 2], [i64; 2]) {
    let raw = &preview.host.world.get(object).unwrap().raw;
    let (frame, origin) = object_sprite(view, &preview.art, raw).unwrap();
    (origin, [frame.width, frame.height].map(i64::from))
}

/// The canvas position of image pixel (0, 0) in `view`.
fn offset(view: &MapView, origin_hex: i32, origin_px: [i32; 2]) -> [i64; 2] {
    let reference = view.grid.hex_reference(origin_hex).unwrap();
    [
        reference[0] - i64::from(origin_px[0]),
        reference[1] - i64::from(origin_px[1]),
    ]
}

/// The canvas pixel at `[x, y]`.
fn at(image: &IndexedImage, [x, y]: [i64; 2]) -> u8 {
    image.pixels()[y as usize * image.width() as usize + x as usize]
}

/// A floor-pass backdrop (depth 0) of `colour` drew at `corner` with
/// `size`: outside that rectangle `image` is `baseline`; inside, each pixel
/// is `colour` or what `baseline` drew there (an object over the floor),
/// and most are `colour`, which `baseline` never shows.
fn assert_floor_at(
    image: &IndexedImage,
    baseline: &IndexedImage,
    corner: [i64; 2],
    size: [u32; 2],
) {
    assert_eq!(
        (image.width(), image.height()),
        (baseline.width(), baseline.height())
    );
    let (width, height) = (i64::from(image.width()), i64::from(image.height()));
    let (mut inside, mut shown) = (0, 0);
    for y in 0..height {
        for x in 0..width {
            let (pixel, base) = (at(image, [x, y]), at(baseline, [x, y]));
            let within = (corner[0]..corner[0] + i64::from(size[0])).contains(&x)
                && (corner[1]..corner[1] + i64::from(size[1])).contains(&y);
            if within {
                inside += 1;
                assert_ne!(base, FLOOR, "the baseline shows the backdrop colour");
                assert!(pixel == FLOOR || pixel == base, "({x}, {y}): {pixel}");
                shown += usize::from(pixel == FLOOR);
            } else {
                assert_eq!(pixel, base, "({x}, {y}) outside the backdrop");
            }
        }
    }
    assert!(inside > 0, "the backdrop is off the canvas");
    assert!(shown * 10 >= inside * 8, "{shown} of {inside}");
}

/// A capturing subscriber's output while `run` runs: the warnings about
/// backdrops, one per line.
fn backdrop_warnings<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Logs {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .finish();
    let value = tracing::subscriber::with_default(subscriber, run);
    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    let lines = text
        .lines()
        .filter(|line| line.contains("map backdrop"))
        .map(str::to_owned)
        .collect();
    (value, lines)
}

/// A backdrop of 300 by 200 floor pixels around the player, in chunks of
/// 64 (5 by 4 chunks, zlib).
fn floor_backdrop(root: &Path) -> (i32, [i32; 2], [u32; 2]) {
    let hex = player(&open(root)).1;
    let (origin_px, size) = ([150, 100], [300, 200]);
    let files = build(
        64,
        true,
        palette_hash(root),
        &[uniform(size, hex, origin_px, FLOOR, None, false)],
    );
    write(root, &files);
    (hex, origin_px, size)
}

/// Scroll the Vanilla view right and down a few steps through the arrow
/// keys' gate.
fn scroll(preview: &mut MapPreview, now: &mut u64) {
    for key in [KeyCode::ArrowRight, KeyCode::ArrowDown] {
        for _ in 0..3 {
            *now += 40;
            preview.tick(*now).unwrap();
            preview.step(key);
        }
    }
}

/// The Vanilla view's frames at the start and after a scroll, with the
/// view each was drawn in.
fn vanilla_frames(root: &Path, renderer: Option<SharedRenderer>) -> Vec<(MapView, IndexedImage)> {
    let mut preview = open(root);
    if let Some(renderer) = renderer {
        preview.set_scene_renderer(renderer);
    }
    let mut now = 16;
    preview.tick(now).unwrap();
    let first = (preview.view, preview.map_view_image().unwrap());
    scroll(&mut preview, &mut now);
    let second = (preview.view, preview.map_view_image().unwrap());
    assert_ne!(
        first.0.grid.origin, second.0.grid.origin,
        "the arrow keys scrolled the view"
    );
    vec![first, second]
}

/// Brief §3.5 item 1 in the Vanilla view: the floor pixels show where the
/// index places them, in the classic view and after a scroll, the same on
/// the reference path and the instanced path's CPU executor (and the GPU
/// when there is one).
#[test]
fn the_backdrop_shows_in_place_in_the_vanilla_view_on_both_paths() {
    let plain = corpus();
    let baseline = vanilla_frames(plain.path(), None);
    let dir = corpus();
    let (hex, origin_px, size) = floor_backdrop(dir.path());
    let reference = vanilla_frames(dir.path(), None);
    for ((view, image), (base_view, base)) in reference.iter().zip(&baseline) {
        assert_eq!(view.grid.origin, base_view.grid.origin);
        assert_floor_at(image, base, offset(view, hex, origin_px), size);
    }
    let renderer = cpu_renderer();
    let instanced = vanilla_frames(dir.path(), Some(renderer.clone()));
    for (index, ((_, expected), (_, image))) in reference.iter().zip(&instanced).enumerate() {
        assert!(
            expected.pixels() == image.pixels(),
            "frame {index} differs between the paths"
        );
    }
    let totals = renderer.session_totals();
    assert_eq!(
        totals.refused,
        0,
        "{totals:?} {:?}",
        renderer.logged_causes()
    );
    assert!(totals.instanced >= 2, "{totals:?}");
    let _gpu = gpu_lock();
    if let Some(gpu) = gpu_renderer() {
        let renderer = SharedRenderer::from_renderer(gpu);
        let frames = vanilla_frames(dir.path(), Some(renderer.clone()));
        for (index, ((_, expected), (_, image))) in reference.iter().zip(&frames).enumerate() {
            assert!(
                expected.pixels() == image.pixels(),
                "GPU frame {index} differs from the reference"
            );
        }
        println!("GPU backdrop frames: {:?}", renderer.session_totals());
        drop(frames);
        drop(renderer);
    }
}

/// The unlocked `enhanced` canvas (1920 by 1080 surface) at `zoom`, and
/// the view it was drawn in.
fn enhanced_canvas(
    root: &Path,
    zoom: f64,
    renderer: Option<SharedRenderer>,
) -> (MapView, IndexedImage) {
    let mut preview = open(root);
    if let Some(renderer) = renderer {
        preview.set_scene_renderer(renderer);
    }
    preview.set_enhanced(Some(crate::enhanced::EnhancedSettings {
        smooth_camera: false,
        ..Default::default()
    }));
    preview.tick(16).unwrap();
    preview.enhanced.as_mut().unwrap().camera.zoom = zoom;
    let layout =
        vault_render::EnhancedLayout::compute([1920, 1080], None, preview.enhanced_zoom()).unwrap();
    let frame = preview.enhanced_frame(&layout).unwrap().unwrap();
    let view = preview.enhanced_view().unwrap();
    assert_eq!(
        [view.width, view.height],
        [frame.world.width(), frame.world.height()]
    );
    (view, frame.world)
}

/// Every tile of the unlocked canvas draws the backdrop, at zoom 1, 0.5
/// and 2: the zoom changes the canvas and its tiles, not the backdrop. The
/// instanced path's canvases are the reference path's.
#[test]
fn the_backdrop_shows_in_place_on_the_enhanced_canvas_at_every_zoom() {
    let plain = corpus();
    let dir = corpus();
    let (hex, origin_px, size) = floor_backdrop(dir.path());
    let mut sizes = Vec::new();
    for zoom in [1.0, 0.5, 2.0] {
        let (base_view, base) = enhanced_canvas(plain.path(), zoom, None);
        let (view, image) = enhanced_canvas(dir.path(), zoom, None);
        assert_eq!(view.grid.origin, base_view.grid.origin, "zoom {zoom}");
        assert_floor_at(&image, &base, offset(&view, hex, origin_px), size);
        let (_, instanced) = enhanced_canvas(dir.path(), zoom, Some(cpu_renderer()));
        assert!(
            instanced.pixels() == image.pixels(),
            "zoom {zoom}: the paths differ"
        );
        sizes.push([view.width, view.height]);
    }
    assert!(
        sizes[1][0] > sizes[0][0] && sizes[2][0] < sizes[0][0],
        "{sizes:?}"
    );
}

/// The corpus with the see-through cutout's mask: `egg.frm`, interface
/// art row 2, 129 by 98 at weight 61 throughout.
fn with_egg(root: &Path) {
    with_egg_weight(root, EGG_WEIGHT);
}

/// The egg fixture's weight.
const EGG_WEIGHT: u8 = 61;

/// [`with_egg`] at `weight` throughout (0: the mask leaves every pixel
/// opaque).
fn with_egg_weight(root: &Path, weight: u8) {
    let dir = root.join("art/intrface");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("intrface.lst"), b"none0.frm\nnone1.frm\negg.frm\n").unwrap();
    std::fs::write(dir.join("egg.frm"), fixture::frm(129, 98, weight)).unwrap();
}

/// The Vanilla view of a group of hex `group` over the player (400 by 300
/// pixels around them), with or without fade bits; and the player's
/// sprite centre.
fn group_over_player(group: i32, fade: bool) -> (IndexedImage, IndexedImage, [i64; 2]) {
    let plain = corpus();
    with_egg(plain.path());
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let base = baseline.map_view_image().unwrap();
    let (who, hex) = player(&baseline);
    let (corner, size) = sprite(&baseline, baseline.view, who);
    let centre = [corner[0] + size[0] / 2, corner[1] + size[1] / 2];
    let dir = corpus();
    with_egg(dir.path());
    let files = build(
        128,
        false,
        palette_hash(dir.path()),
        &[uniform(
            [400, 300],
            hex,
            [200, 150],
            GROUP,
            Some(group as u16 + 1),
            fade,
        )],
    );
    write(dir.path(), &files);
    let mut preview = open(dir.path());
    preview.tick(16).unwrap();
    (preview.map_view_image().unwrap(), base, centre)
}

/// Brief §3.6: a foreground group (fade bits, group hex past the
/// player's) over the player's sprite draws through the player's mask, so
/// neither its colour nor the player's alone shows there; without fade
/// bits it covers the player; a group behind the player never fades and
/// the player draws over it.
#[test]
fn a_foreground_group_fades_through_the_player_mask_and_one_behind_does_not() {
    let hex = {
        let dir = corpus();
        player(&open(dir.path())).1
    };
    let (front, base, centre) = group_over_player(hex + 1000, true);
    let (pixel, player_pixel) = (at(&front, centre), at(&base, centre));
    assert_ne!(player_pixel, GROUP);
    assert!(
        pixel != GROUP && pixel != player_pixel,
        "the fade blends: {pixel} (player {player_pixel})"
    );
    // Far from the player (outside the mask) the group is opaque.
    assert_eq!(at(&front, [centre[0] - 180, centre[1] - 130]), GROUP);
    let (opaque, _, _) = group_over_player(hex + 1000, false);
    assert_eq!(at(&opaque, centre), GROUP, "without fade bits it covers");
    let (behind, base, centre) = group_over_player(hex - 1000, true);
    assert_eq!(
        at(&behind, centre),
        at(&base, centre),
        "the player draws over it"
    );
    assert_eq!(at(&behind, [centre[0] - 180, centre[1] - 130]), GROUP);
}

/// Brief §3.8: suppression `1` stops drawing the wall, which keeps every
/// world role (it still blocks, and no world value changes), and is no
/// pick hit; elsewhere the canvas is unchanged.
#[test]
fn suppression_hides_a_wall_that_still_blocks() {
    let plain = corpus();
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let base = baseline.map_view_image().unwrap();
    let wall = first(&baseline, Category::Wall);
    let (corner, size) = sprite(&baseline, baseline.view, wall);
    let dir = corpus();
    let mut transparent = uniform([4, 4], 20100, [0, 0], 0, None, false);
    transparent.suppression = 1;
    write(
        dir.path(),
        &build(64, false, palette_hash(dir.path()), &[transparent]),
    );
    let mut preview = open(dir.path());
    preview.tick(16).unwrap();
    let image = preview.map_view_image().unwrap();
    let mut changed = 0;
    for y in 0..i64::from(image.height()) {
        for x in 0..i64::from(image.width()) {
            let within = (corner[0]..corner[0] + size[0]).contains(&x)
                && (corner[1]..corner[1] + size[1]).contains(&y);
            if at(&image, [x, y]) != at(&base, [x, y]) {
                assert!(within, "({x}, {y}) changed outside the wall");
                changed += 1;
            }
        }
    }
    assert!(changed > 0, "the wall is not drawn");
    let hex = preview.host.world.get(wall).unwrap().raw.hex.unwrap();
    let mover = player(&preview).0;
    assert_eq!(
        preview.host.world.sight_blocker(hex, 0),
        Some(wall),
        "it still stops sight"
    );
    assert_eq!(
        preview.host.world.movement_blocker(hex, 0, mover),
        baseline.host.world.movement_blocker(hex, 0, mover),
        "it blocks movement as before"
    );
    assert_eq!(
        preview.host.world.state_hash(),
        baseline.host.world.state_hash()
    );
    let point = [corner[0] + size[0] / 2, corner[1] + size[1] / 2].map(|v| v as i32);
    assert_eq!(baseline.object_at(point), Some(wall));
    assert_ne!(preview.object_at(point), Some(wall), "never a pick hit");
}

/// Brief §3.8.5: a sprite pixel a later group covers in the final canvas
/// is no pick hit for that sprite.
#[test]
fn a_covered_sprite_pixel_is_no_pick_hit() {
    let plain = corpus();
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let wall = first(&baseline, Category::Wall);
    let (corner, size) = sprite(&baseline, baseline.view, wall);
    let point = [corner[0] + size[0] / 2, corner[1] + size[1] / 2].map(|v| v as i32);
    assert_eq!(baseline.object_at(point), Some(wall));
    let hex = baseline.host.world.get(wall).unwrap().raw.hex.unwrap();
    let dir = corpus();
    let files = build(
        64,
        false,
        palette_hash(dir.path()),
        &[uniform(
            [200, 200],
            hex,
            [100, 100],
            GROUP,
            Some(40000),
            false,
        )],
    );
    write(dir.path(), &files);
    let mut preview = open(dir.path());
    preview.tick(16).unwrap();
    let image = preview.map_view_image().unwrap();
    assert_eq!(
        at(&image, point.map(i64::from)),
        GROUP,
        "the group covers it"
    );
    assert_ne!(preview.object_at(point), Some(wall));
}

/// Brief §4.8: a palette hash that differs and a malformed index each
/// draw the map as without a backdrop, with one warning however many
/// refreshes follow.
#[test]
fn a_refused_index_draws_without_the_backdrop_and_warns_once() {
    let plain = corpus();
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let base = baseline.map_view_image().unwrap();
    let hex = player(&baseline).1;
    let mismatch = corpus();
    let mut walls = uniform([300, 200], hex, [150, 100], FLOOR, None, false);
    walls.suppression = 1;
    write(
        mismatch.path(),
        &build(64, false, palette_hash(mismatch.path()) ^ 1, &[walls]),
    );
    let malformed = corpus();
    std::fs::write(
        malformed.path().join("maps/synth.bkd"),
        b"VBKE not an index",
    )
    .unwrap();
    for dir in [mismatch, malformed] {
        let (images, warnings) = backdrop_warnings(|| {
            let mut preview = open(dir.path());
            preview.tick(16).unwrap();
            let images: Vec<_> = (0..3)
                .map(|_| {
                    preview.thaw_view();
                    preview.map_view_image().unwrap()
                })
                .collect();
            assert!(!preview.backdrops.borrow().loaded());
            images
        });
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        for image in images {
            assert!(image.pixels() == base.pixels(), "drawn as without it");
        }
    }
}

/// Brief §4.9: a chunk the index lists but the layer lacks, or one that
/// does not decode, disables the elevation's backdrop for the session with
/// one warning, so it draws without the backdrop and without suppression.
#[test]
fn a_missing_or_malformed_chunk_disables_the_elevation_and_warns_once() {
    let plain = corpus();
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let base = baseline.map_view_image().unwrap();
    let hex = player(&baseline).1;
    for broken in ["missing", "malformed"] {
        let dir = corpus();
        let mut walls = uniform([300, 200], hex, [150, 100], FLOOR, None, false);
        walls.suppression = 1;
        write(
            dir.path(),
            &build(64, false, palette_hash(dir.path()), &[walls]),
        );
        let chunk = dir.path().join("maps/synth/e0/2_1.bkc");
        if broken == "missing" {
            std::fs::remove_file(&chunk).unwrap();
        } else {
            let mut bytes = std::fs::read(&chunk).unwrap();
            bytes.pop();
            std::fs::write(&chunk, bytes).unwrap();
        }
        let (images, warnings) = backdrop_warnings(|| {
            let mut preview = open(dir.path());
            preview.tick(16).unwrap();
            (0..3)
                .map(|_| {
                    preview.thaw_view();
                    preview.map_view_image().unwrap()
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(warnings.len(), 1, "{broken}: {warnings:?}");
        for image in images {
            assert!(
                image.pixels() == base.pixels(),
                "{broken}: drawn as without it"
            );
        }
    }
}

/// Brief question 6: a listed PID whose prototype is a door (the
/// corpus's scenery prototype is one) is dropped from the suppression
/// list, with one warning, so the door still draws; the other listed PIDs
/// stay, sorted, and are suppressed.
#[test]
fn a_door_pid_is_never_suppressed() {
    let plain = corpus();
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let base = baseline.map_view_image().unwrap();
    let door = first(&baseline, Category::Scenery);
    let wall = first(&baseline, Category::Wall);
    let centre = |object| {
        let (corner, size) = sprite(&baseline, baseline.view, object);
        [corner[0] + size[0] / 2, corner[1] + size[1] / 2]
    };
    let (door_at, wall_at) = (centre(door), centre(wall));
    let dir = corpus();
    let mut listed = uniform([4, 4], 20100, [0, 0], 0, None, false);
    listed.suppression = 2;
    listed.pids = vec![0x0300_0001, 0x0200_0001, 0x0300_0001];
    write(
        dir.path(),
        &build(64, false, palette_hash(dir.path()), &[listed]),
    );
    let ((pids, image), warnings) = backdrop_warnings(|| {
        let mut preview = open(dir.path());
        preview.tick(16).unwrap();
        let image = preview.map_view_image().unwrap();
        preview.thaw_view();
        preview.map_view_image().unwrap();
        let view = preview.view;
        let backdrops = preview.backdrops.get_mut();
        let prepared = backdrops.prepare(&*preview.host.assets.vfs, &view).unwrap();
        let tiles = prepared.tiles();
        (prepared.view(&tiles).suppress_pids.to_vec(), image)
    });
    assert_eq!(pids, [0x0300_0001]);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("0x02000001"), "{warnings:?}");
    assert_eq!(at(&image, door_at), at(&base, door_at), "the door draws");
    assert_ne!(at(&image, wall_at), at(&base, wall_at), "the wall does not");
}

/// Brief §5.1: `state_hash` and a slot's every file are the same with and
/// without the backdrop files (the slot written with a fixed thumbnail:
/// the thumbnail is a picture of the canvas, which a backdrop changes).
#[test]
fn a_backdrop_changes_no_world_value_or_save_byte() {
    use crate::storage::{MemoryStorage, Namespace, StorageBackend};
    let slot = |root: &Path| {
        let storage: Arc<dyn StorageBackend> = Arc::new(MemoryStorage::new());
        let mut preview = open(root);
        preview.storage = Some(storage.clone());
        let mut now = 16;
        preview.tick(now).unwrap();
        preview.map_view_image().unwrap();
        scroll(&mut preview, &mut now);
        preview.map_view_image().unwrap();
        let info = vault_core::host_save::SaveInfo {
            description: b"Backdrop".to_vec(),
            host_date: [0; 3],
            host_time: 0,
            thumbnail: Some(vec![0; 224 * 133]),
        };
        preview.write_game_slot("SLOT01", &info).unwrap();
        let mut files = Vec::new();
        for key in storage.list(Namespace::Savegame, None).unwrap() {
            let bytes = storage.read(Namespace::Savegame, &key).unwrap().unwrap();
            files.push((key, bytes));
        }
        (
            preview.host.world.state_hash(),
            format!("{:?}", preview.host.world.rng.state()),
            files,
        )
    };
    let plain = corpus();
    let dir = corpus();
    floor_backdrop(dir.path());
    let (without, with) = (slot(plain.path()), slot(dir.path()));
    assert!(!with.2.is_empty());
    assert!(without == with, "a world value or a save byte differs");
}

/// A headless replay of `log` over `root`: the final `state_hash` and the
/// replay digest (which covers the frame).
fn replayed(root: &Path, log: &str) -> (u64, String) {
    let args = crate::preview::PreviewArgs {
        corpus_dir: Some(root.into()),
        preview_map: Some("maps/synth.map".into()),
        player_gcd: Some("premade/synthetic.gcd".into()),
        headless: true,
        ..Default::default()
    };
    let session =
        crate::session::SessionRuntime::start(crate::session::SessionConfig::replay(args))
            .unwrap()
            .unwrap();
    let mut replay = crate::replay::Replay::new(session).unwrap();
    replay.run(log.as_bytes()).unwrap();
    let hash = replay.world().unwrap().host.world.state_hash();
    (hash, replay.finish(None).unwrap().state_sha256)
}

/// Brief §5.1-§5.3: a replay of one input log (a walk ordered by a click,
/// and the clock running) ends in the same `state_hash` with and without
/// the backdrop; with it the digest, which covers the frame, differs from
/// the plain map's and is the same on every run.
#[test]
fn a_replay_keeps_its_world_and_a_stable_frame_digest_with_a_backdrop() {
    const LOG: &str = r#"{"command_id":1,"kind":"focus","focused":true}
{"command_id":2,"kind":"tick","now_ms":100}
{"command_id":3,"kind":"pointer_moved","x":420.5,"y":300.5}
{"command_id":4,"kind":"tick","now_ms":132}
{"command_id":5,"kind":"pointer_button","button":"Left","pressed":true}
{"command_id":6,"kind":"pointer_button","button":"Left","pressed":false}
{"command_id":7,"kind":"tick","now_ms":400}
{"command_id":8,"kind":"tick","now_ms":900}
{"command_id":9,"kind":"pointer_moved","x":300.5,"y":200.5}
{"command_id":10,"kind":"tick","now_ms":1500}
"#;
    let plain = corpus();
    let dir = corpus();
    floor_backdrop(dir.path());
    let without = replayed(plain.path(), LOG);
    let with = replayed(dir.path(), LOG);
    assert_eq!(with.0, without.0, "the backdrop changed the world");
    assert_ne!(with.1, without.1, "the digest covers the backdrop's frame");
    assert_eq!(replayed(dir.path(), LOG), with, "a stable digest");
}

fn chunk(bytes: usize) -> Arc<BackdropChunk> {
    Arc::new(BackdropChunk {
        origin: [0, 0],
        size: [bytes as u16, 1],
        colour: vec![1; bytes],
        depth: None,
        fade: None,
        under: None,
    })
}

/// Brief §3.10.2: eviction is least-recently-drawn, ties by ascending
/// (elevation, row, column), and the current refresh's chunks are never
/// evicted, even past the budget.
#[test]
fn the_chunk_cache_evicts_least_recently_drawn_then_by_key() {
    let mut cache = ChunkCache::default();
    let budget = 300;
    // Refresh 1 draws three chunks: all fit.
    cache.stamp = 1;
    for key in [(0, 1, 0), (0, 0, 1), (0, 0, 0)] {
        cache.insert(key, chunk(100), budget);
    }
    assert_eq!(cache.entries.len(), 3);
    // Refresh 2 draws (0, 0, 1) again and one new chunk: of the two drawn
    // last in refresh 1, the lower key (0, 0, 0) goes first.
    cache.stamp = 2;
    assert!(cache.touch((0, 0, 1)).is_some());
    cache.insert((1, 0, 0), chunk(100), budget);
    let keys: Vec<_> = cache.entries.keys().copied().collect();
    assert_eq!(keys, [(0, 0, 1), (0, 1, 0), (1, 0, 0)]);
    // Refresh 3 needs five chunks: the older ones go, its own all stay.
    cache.stamp = 3;
    for column in 0..5 {
        cache.insert((2, 0, column), chunk(100), budget);
    }
    let keys: Vec<_> = cache.entries.keys().copied().collect();
    assert_eq!(
        keys,
        (0..5).map(|column| (2, 0, column)).collect::<Vec<_>>()
    );
    assert_eq!(cache.bytes, 500);
    // The next refresh trims back to the budget, lowest keys first.
    cache.stamp = 4;
    cache.evict(budget);
    let keys: Vec<_> = cache.entries.keys().copied().collect();
    assert_eq!(keys, [(2, 0, 2), (2, 0, 3), (2, 0, 4)]);
}

/// A budget smaller than one chunk still draws every chunk the refresh
/// needs, so the canvas is the same as under the default budget; between
/// refreshes the cache keeps only what fits.
#[test]
fn a_tiny_cache_budget_draws_the_same_canvas() {
    let dir = corpus();
    floor_backdrop(dir.path());
    let mut roomy = open(dir.path());
    roomy.tick(16).unwrap();
    let expected = roomy.map_view_image().unwrap();
    assert_eq!(roomy.backdrops.borrow().cached().len(), 20);
    let mut tiny = open(dir.path());
    tiny.backdrops.get_mut().set_budget(1);
    tiny.tick(16).unwrap();
    for _ in 0..3 {
        tiny.thaw_view();
        let image = tiny.map_view_image().unwrap();
        assert!(image.pixels() == expected.pixels());
    }
    tiny.backdrops.get_mut().set_budget(1);
    assert!(tiny.backdrops.borrow().cached().is_empty());
}

// SPEC-022 revision 6: picking through faded pixels (§3.17.7) and the
// under-floor colour plane (§3.17.10), end to end through the session.

/// An unlit under-floor colour (229-255 never go through the intensity
/// table, so the floor pass draws it as it is).
const UNDER: u8 = 242;
/// The player's hex in the synthetic map.
const PLAYER_HEX: i32 = 20100;
/// A group hex in front of every object near the player: past the
/// player's hex and at or past the NPC's (20099), the container's (20300)
/// and the door's (20301).
const FRONT: u16 = 20301;
/// The wall's size and the image pixel placed on the player's hex.
const WALL: [u32; 2] = [400, 300];
const WALL_ORIGIN: [i32; 2] = [200, 150];

/// Write a [`WALL`] of [`GROUP`] around the player's hex, every pixel of
/// group hex `group`, with or without fade bits, with suppression
/// `suppression`, and with the under-floor plane `under` (one value for
/// every pixel) when given.
fn wall(root: &Path, group: u16, fade: bool, under: Option<u8>, suppression: u8) {
    let mut elevation = uniform(WALL, PLAYER_HEX, WALL_ORIGIN, GROUP, Some(group + 1), fade);
    elevation.suppression = suppression;
    let under = under.map(|value| vec![value; (WALL[0] * WALL[1]) as usize]);
    let files = build_with_under(128, false, palette_hash(root), &[elevation], &[under]);
    write(root, &files);
}

/// `object`'s sprite centre in `view`.
fn centre(preview: &MapPreview, view: MapView, object: ObjectRef) -> [i64; 2] {
    let (corner, size) = sprite(preview, view, object);
    [corner[0] + size[0] / 2, corner[1] + size[1] / 2]
}

/// The objects a front wall hides near the player, each with its sprite
/// centre in `view`: the NPC (a critter), the container on hex 20300 and
/// the door (scenery).
fn behind(preview: &MapPreview, view: MapView) -> Vec<(ObjectRef, [i32; 2])> {
    let world = &preview.host.world;
    let container = world
        .iter()
        .find(|(_, object)| object.category() == Category::Item && object.raw.hex == Some(20300))
        .unwrap()
        .0;
    [npc(preview), container, first(preview, Category::Scenery)]
        .into_iter()
        .map(|object| (object, centre(preview, view, object).map(|v| v as i32)))
        .collect()
}

/// The rectangle `[x0, y0, x1, y1]` of the player's mask in `view` with
/// the player on `hex` (SPEC-014 §3.37: the hex centre less (64, 72)).
fn mask_rect(view: &MapView, hex: i32) -> [i64; 4] {
    let [x, y] = view.grid.hex_center(hex).unwrap();
    [x - 64, y - 72, x - 64 + 129, y - 72 + 98]
}

fn inside([x0, y0, x1, y1]: [i64; 4], [x, y]: [i64; 2]) -> bool {
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

/// The Vanilla view's first frame of the map at `root`, on `renderer`.
fn vanilla_frame(root: &Path, renderer: Option<SharedRenderer>) -> (MapPreview, IndexedImage) {
    let mut preview = open(root);
    if let Some(renderer) = renderer {
        preview.set_scene_renderer(renderer);
    }
    preview.tick(16).unwrap();
    let image = preview.map_view_image().unwrap();
    (preview, image)
}

/// The player's mask covers each object's centre, and the front wall is
/// drawn there through it (its colour does not show); the pick reaches
/// each object behind the faded pixels. With the player hidden, moved
/// away, the wall without fade bits or the mask at weight 0, the same
/// pixels are the wall's and cover every object there.
#[test]
fn a_faded_wall_pixel_in_the_player_mask_does_not_stop_a_pick() {
    let plain = corpus();
    with_egg(plain.path());
    let (mut baseline, _) = vanilla_frame(plain.path(), None);
    let (who, hex) = player(&baseline);
    assert_eq!(hex, PLAYER_HEX);
    assert!(i32::from(FRONT) > hex, "the wall is past the player");
    let targets = behind(&baseline, baseline.view);
    let mask = mask_rect(&baseline.view, hex);
    for &(object, point) in &targets {
        let hex = baseline.host.world.get(object).unwrap().raw.hex.unwrap();
        assert!(i32::from(FRONT) >= hex, "the wall covers {object}");
        assert!(
            inside(mask, point.map(i64::from)),
            "{point:?} is in the mask"
        );
        assert_eq!(
            baseline.object_at(point),
            Some(object),
            "without a backdrop"
        );
    }
    let faded = corpus();
    with_egg(faded.path());
    wall(faded.path(), FRONT, true, None, 0);
    let (mut preview, image) = vanilla_frame(faded.path(), None);
    assert!(preview.backdrops.borrow().loaded());
    for &(object, point) in &targets {
        assert_ne!(
            at(&image, point.map(i64::from)),
            GROUP,
            "faded at {point:?}"
        );
        assert_eq!(
            preview.object_at(point),
            Some(object),
            "picked through the faded wall at {point:?}"
        );
    }
    // A hidden player fades nothing: every wall pixel covers.
    preview.host.world.get_mut(who).unwrap().raw.flags.0 |= BasicFlags::HIDDEN.0;
    preview.thaw_view();
    let image = preview.map_view_image().unwrap();
    for &(_, point) in &targets {
        assert_eq!(
            at(&image, point.map(i64::from)),
            GROUP,
            "opaque at {point:?}"
        );
        assert_eq!(preview.object_at(point), None, "covered at {point:?}");
    }
    // The player ten rows up: the group is still past the player's hex,
    // but the mask's rectangle ends above the objects.
    let (mut preview, _) = vanilla_frame(faded.path(), None);
    let far = PLAYER_HEX - 10 * 200;
    for preview in [&mut baseline, &mut preview] {
        preview.host.world.move_object(who, far, 0, false).unwrap();
        preview.thaw_view();
    }
    assert!(i32::from(FRONT) > far);
    let image = preview.map_view_image().unwrap();
    assert_eq!(behind(&preview, preview.view), targets, "the view stayed");
    let mask = mask_rect(&preview.view, far);
    for &(object, point) in &targets {
        assert!(
            !inside(mask, point.map(i64::from)),
            "{point:?} left the mask"
        );
        assert_eq!(
            baseline.object_at(point),
            Some(object),
            "without a backdrop"
        );
        assert_eq!(
            at(&image, point.map(i64::from)),
            GROUP,
            "opaque at {point:?}"
        );
        assert_eq!(preview.object_at(point), None, "covered at {point:?}");
    }
    // Without fade bits the wall covers inside the mask.
    let opaque = corpus();
    with_egg(opaque.path());
    wall(opaque.path(), FRONT, false, None, 0);
    let (preview, image) = vanilla_frame(opaque.path(), None);
    for &(_, point) in &targets {
        assert_eq!(
            at(&image, point.map(i64::from)),
            GROUP,
            "opaque at {point:?}"
        );
        assert_eq!(preview.object_at(point), None, "covered at {point:?}");
    }
    // A mask of weight 0 leaves the faded pixels opaque, and they cover.
    let zero = corpus();
    with_egg_weight(zero.path(), 0);
    wall(zero.path(), FRONT, true, None, 0);
    let (preview, _) = vanilla_frame(zero.path(), None);
    for &(_, point) in &targets {
        assert_eq!(preview.object_at(point), None, "m = 0 covers at {point:?}");
    }
}

/// An arrow-mode click on the NPC behind the faded wall selects it and
/// runs its default action, Talk: four seconds later its conversation is
/// open. Behind the same wall without fade bits the click selects nothing
/// and no conversation opens.
#[test]
fn an_arrow_click_through_a_faded_wall_selects_the_object_behind_it() {
    let clicked = |fade: bool| {
        let dir = corpus();
        with_egg(dir.path());
        wall(dir.path(), FRONT, fade, None, 0);
        let (mut preview, _) = vanilla_frame(dir.path(), None);
        let target = npc(&preview);
        let point = centre(&preview, preview.view, target).map(|v| v as i32);
        preview.hud.mode = Mode::Arrow;
        preview.click(point, false);
        preview.release(Some(point), false);
        let mut now = 16;
        for _ in 0..100 {
            now += 40;
            preview.tick(now).unwrap();
        }
        (preview.selected, target, preview.host.world.dialogue.open)
    };
    let (selected, target, talking) = clicked(true);
    assert_eq!(selected, Some(target));
    assert!(talking, "the click's Talk opened the NPC's conversation");
    let (selected, _, talking) = clicked(false);
    assert_eq!(selected, None);
    assert!(!talking);
}

/// The pointer at surface point `point` of `layout`, as the shell reports
/// it.
fn pointer_at(layout: &EnhancedLayout, point: [f64; 2]) -> crate::enhanced::PointerAt {
    crate::enhanced::PointerAt {
        ui: layout.ui_pixel(point),
        world: layout.world_point(point),
        side: layout.in_side_panel(point),
    }
}

/// The surface point at the middle of canvas pixel `pixel`.
fn surface(layout: &EnhancedLayout, pixel: [i64; 2]) -> [f64; 2] {
    let per_world = f64::from(layout.ui_scale * layout.zoom);
    [0, 1].map(|axis| f64::from(layout.world_rect[axis]) + (pixel[axis] as f64 + 0.5) * per_world)
}

/// The unlocked `enhanced` canvas (1920 by 1080 surface, zoom 1, arrow
/// mode) of the map at `root` under roof peek `peek`, with the pointer on
/// the canvas pixel `aim` picks in the canvas's view; the preview, the
/// view and the canvas.
fn peek_canvas(
    root: &Path,
    peek: crate::enhanced::RoofPeek,
    renderer: Option<SharedRenderer>,
    aim: impl Fn(&MapPreview, MapView) -> [i64; 2],
) -> (MapPreview, MapView, IndexedImage) {
    let mut preview = open(root);
    if let Some(renderer) = renderer {
        preview.set_scene_renderer(renderer);
    }
    preview.hud.mode = Mode::Arrow;
    preview.set_enhanced(Some(crate::enhanced::EnhancedSettings {
        smooth_camera: false,
        roof_peek: peek,
        ..Default::default()
    }));
    preview.tick(16).unwrap();
    let layout = EnhancedLayout::compute([1920, 1080], None, preview.enhanced_zoom()).unwrap();
    preview.enhanced_frame(&layout).unwrap().unwrap();
    let view = preview.enhanced_view().unwrap();
    let pixel = aim(&preview, view);
    preview.enhanced_pointer(pointer_at(&layout, surface(&layout, pixel)));
    assert!(preview.pointer.world);
    assert_eq!(preview.pointer.at, Some(pixel.map(|v| v as i32)));
    let frame = preview.enhanced_frame(&layout).unwrap().unwrap();
    assert_eq!(
        preview.enhanced_view().unwrap().grid.origin,
        view.grid.origin
    );
    (preview, view, frame.world)
}

/// The hex under the roof peek's centre for a pick at canvas `point`.
fn peek_hex(preview: &MapPreview, point: [i32; 2]) -> Option<i32> {
    let (tile, _, cutaway) = preview.enhanced_pick(point)?;
    let center = cutaway?.center.map(|v| v as i32);
    tile.grid.pick_hex(center)
}

/// Under the `enhanced` cursor X-ray, a foreground group past the hex
/// under the pointer is dissolved where the peek removes roofs: with the
/// pointer on the NPC behind it, the canvas shows the NPC there and the
/// pick reaches it; with the peek off, the wall shows and covers it. The
/// group is the NPC's own hex, not past the player's, so the player's
/// mask fades nothing here. In the peek's dithered ring each sprite pixel
/// picks exactly as the canvas shows it. The instanced path draws the
/// same canvas.
#[test]
fn the_roof_peek_lets_the_pointer_pick_through_a_faded_wall() {
    use crate::enhanced::RoofPeek;
    const GROUP_HEX: u16 = 20099;
    let on_npc = |preview: &MapPreview, view: MapView| centre(preview, view, npc(preview));
    let plain = corpus();
    with_egg(plain.path());
    let (base, _, base_canvas) = peek_canvas(plain.path(), RoofPeek::CursorXray, None, on_npc);
    let target = npc(&base);
    let point = base.pointer.at.unwrap();
    assert_eq!(base.object_at(point), Some(target), "without a backdrop");
    let dir = corpus();
    with_egg(dir.path());
    wall(dir.path(), GROUP_HEX, true, None, 0);
    let (on, _, canvas) = peek_canvas(dir.path(), RoofPeek::CursorXray, None, on_npc);
    assert_eq!(on.pointer.at, Some(point));
    let npc_hex = on.host.world.get(target).unwrap().raw.hex.unwrap();
    assert_eq!(npc_hex, i32::from(GROUP_HEX), "the group covers the NPC");
    assert!(i32::from(GROUP_HEX) <= PLAYER_HEX, "not past the player");
    let cursor = peek_hex(&on, point).expect("the cursor X-ray peeks");
    assert!(cursor < i32::from(GROUP_HEX), "{cursor}");
    let pixel = point.map(i64::from);
    assert_eq!(at(&canvas, pixel), at(&base_canvas, pixel), "the NPC shows");
    assert_ne!(at(&canvas, pixel), GROUP);
    assert_eq!(on.object_at(point), Some(target), "picked through the peek");
    let (_, _, instanced) = peek_canvas(
        dir.path(),
        RoofPeek::CursorXray,
        Some(cpu_renderer()),
        on_npc,
    );
    assert!(instanced.pixels() == canvas.pixels(), "the paths differ");
    // The peek off: the wall shows and covers.
    let (off, _, canvas) = peek_canvas(dir.path(), RoofPeek::Vanilla, None, on_npc);
    assert_eq!(peek_hex(&off, point), None);
    assert_eq!(at(&canvas, pixel), GROUP, "the wall shows");
    assert_eq!(off.object_at(point), None, "covered without the peek");
    // The pointer 115 pixels above the NPC: its sprite lies in the ring
    // (96 to 144 pixels out at zoom 1), dithered.
    let above = |preview: &MapPreview, view: MapView| {
        let [x, y] = on_npc(preview, view);
        [x, y - 115]
    };
    let (ring, view, canvas) = peek_canvas(dir.path(), RoofPeek::CursorXray, None, above);
    let cursor = peek_hex(&ring, ring.pointer.at.unwrap()).unwrap();
    assert!(cursor < i32::from(GROUP_HEX), "{cursor}");
    let (corner, size) = sprite(&ring, view, target);
    let (mut shown, mut covered) = (0, 0);
    for y in corner[1]..corner[1] + size[1] {
        for x in corner[0]..corner[0] + size[0] {
            let visible = at(&canvas, [x, y]) != GROUP;
            let picked = ring.object_at([x as i32, y as i32]) == Some(target);
            assert_eq!(picked, visible, "({x}, {y})");
            shown += usize::from(visible);
            covered += usize::from(!visible);
        }
    }
    assert!(shown > 0 && covered > 0, "{shown} shown, {covered} covered");
}

/// [`corpus`] whose map has no floor tile on elevation 0: its one tile
/// square (5050, floor and roof tile 2) becomes the blank tile like every
/// other square.
fn floorless_corpus() -> tempfile::TempDir {
    let dir = corpus();
    let path = dir.path().join("maps/synth.map");
    let mut bytes = std::fs::read(&path).unwrap();
    // The 248-byte header, then elevation 0's squares.
    let square = 248 + 5050 * 4;
    assert_eq!(bytes[square..square + 4], 0x0002_0002_u32.to_be_bytes());
    bytes[square..square + 4].copy_from_slice(&0x0001_0001_u32.to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    with_egg(dir.path());
    dir
}

/// The floorless corpus with the front wall (fade bits per `fade`,
/// under-floor `under`).
fn floorless(fade: bool, under: Option<u8>) -> tempfile::TempDir {
    let dir = floorless_corpus();
    wall(dir.path(), FRONT, fade, under, 0);
    dir
}

/// The canvas pixel 110 pixels left of and 60 above the player's sprite
/// centre: on the wall, left of the player's mask, over no object.
fn beside_player(preview: &MapPreview, view: MapView) -> [i64; 2] {
    let [x, y] = centre(preview, view, player(preview).0);
    [x - 110, y - 60]
}

/// The two frames of a floorless scene, each on its own `renderer()`: the
/// Vanilla view (the player's mask fades the wall) and the cursor X-ray
/// canvas beside the player.
fn floorless_frames(
    root: &Path,
    renderer: impl Fn() -> Option<SharedRenderer>,
) -> [IndexedImage; 2] {
    let (_, vanilla) = vanilla_frame(root, renderer());
    let (_, _, canvas) = peek_canvas(
        root,
        crate::enhanced::RoofPeek::CursorXray,
        renderer(),
        beside_player,
    );
    [vanilla, canvas]
}

/// SPEC-022 §3.17.10 on a map with no floor tile: a `.bkd` with plane bit
/// 3 loads, and where the player's mask blends the front wall the blend's
/// destination is the under-floor colour (without the plane, the cleared
/// canvas); where the cursor X-ray's inner disc removes the wall the
/// canvas holds the under-floor colour exactly (without the plane, the
/// cleared canvas). Outside the fades the frames are the same with and
/// without the plane. The instanced path (CPU executor, and the GPU when
/// there is one) draws the same frames, without refusing a refresh.
#[test]
fn the_under_floor_plane_fills_the_faded_wall_on_a_floorless_map() {
    use crate::enhanced::RoofPeek;
    // The map really has no floor: every square of elevation 0 is the
    // blank tile, and the plain frame is the cleared canvas but for the
    // objects' sprites.
    let plain = floorless_corpus();
    let (preview, image) = vanilla_frame(plain.path(), None);
    let squares = preview.host.world.map.tiles[0].as_ref().unwrap();
    assert!(squares.iter().all(|square| square.word & 0xffff == 1));
    let sprites: Vec<_> = preview
        .host
        .world
        .iter()
        .map(|(object, _)| sprite(&preview, preview.view, object))
        .collect();
    let on_sprite = |sprites: &[([i64; 2], [i64; 2])], p: [i64; 2]| {
        sprites.iter().any(|&(corner, size)| {
            inside(
                [
                    corner[0],
                    corner[1],
                    corner[0] + size[0],
                    corner[1] + size[1],
                ],
                p,
            )
        })
    };
    let cleared = 0;
    for y in 0..i64::from(image.height()) {
        for x in 0..i64::from(image.width()) {
            if !on_sprite(&sprites, [x, y]) {
                assert_eq!(at(&image, [x, y]), cleared, "({x}, {y}) is drawn");
            }
        }
    }
    let (_, _, plain_canvas) = peek_canvas(plain.path(), RoofPeek::CursorXray, None, beside_player);
    // The expected blend: the wall relit at its group's level without the
    // 229-255 exemption, over the destination at the egg's weight.
    let world = &preview.host.world;
    let light = world.tile_light[0][usize::from(FRONT)]
        .min(65536)
        .max(i64::from(world.ambient));
    let level = (light.clamp(0, 65536) / 512) as usize;
    let palette = preview.game_palette();
    let relit = palette.intensity_table()[usize::from(GROUP) * 256 + level];
    let over_under = palette.mask_blend(relit, UNDER, EGG_WEIGHT);
    let over_cleared = palette.mask_blend(relit, cleared, EGG_WEIGHT);
    assert_ne!(over_under, over_cleared);
    let with = floorless(true, Some(UNDER));
    let without = floorless(true, None);
    let (loaded, _) = vanilla_frame(with.path(), None);
    assert!(loaded.backdrops.borrow().loaded(), "plane bit 3 loads");
    let [vanilla, canvas] = floorless_frames(with.path(), || None);
    let [vanilla_without, canvas_without] = floorless_frames(without.path(), || None);
    // The Vanilla view: the mask's blends, and the same frame elsewhere.
    let mask = mask_rect(&preview.view, PLAYER_HEX);
    let (mut blended, mut equal) = (0, 0);
    for y in 0..i64::from(vanilla.height()) {
        for x in 0..i64::from(vanilla.width()) {
            let p = [x, y];
            if !inside(mask, p) {
                assert_eq!(at(&vanilla, p), at(&vanilla_without, p), "{p:?}");
                equal += 1;
            } else if !on_sprite(&sprites, p) {
                assert_eq!(at(&vanilla, p), over_under, "{p:?}");
                assert_eq!(at(&vanilla_without, p), over_cleared, "{p:?}");
                blended += 1;
            }
        }
    }
    assert!(blended > 9000 && equal > 0, "{blended} {equal}");
    // The cursor X-ray canvas: the inner disc (96 pixels at zoom 1) holds
    // the under-floor colour on the wall, off the mask and every sprite.
    let (peek, view, _) = peek_canvas(with.path(), RoofPeek::CursorXray, None, beside_player);
    let centre_px = peek.pointer.at.unwrap();
    let cursor = peek_hex(&peek, centre_px).unwrap();
    assert!(cursor < i32::from(FRONT), "{cursor}");
    let mask = mask_rect(&view, PLAYER_HEX);
    let corner = offset(&view, PLAYER_HEX, WALL_ORIGIN);
    let wall_rect = [
        corner[0],
        corner[1],
        corner[0] + i64::from(WALL[0]),
        corner[1] + i64::from(WALL[1]),
    ];
    let mut revealed = 0;
    for dy in -80_i64..=80 {
        for dx in -80_i64..=80 {
            if dx * dx + dy * dy > 80 * 80 {
                continue;
            }
            let p = [i64::from(centre_px[0]) + dx, i64::from(centre_px[1]) + dy];
            if inside(mask, p) || !inside(wall_rect, p) || at(&plain_canvas, p) != cleared {
                continue;
            }
            assert_eq!(at(&canvas, p), UNDER, "{p:?}");
            assert_eq!(at(&canvas_without, p), cleared, "{p:?}");
            revealed += 1;
        }
    }
    assert!(revealed > 10000, "{revealed}");
    // Both paths.
    let renderer = cpu_renderer();
    for (dir, expected) in [
        (&with, [&vanilla, &canvas]),
        (&without, [&vanilla_without, &canvas_without]),
    ] {
        let frames = floorless_frames(dir.path(), || Some(renderer.clone()));
        for (index, (image, expected)) in frames.iter().zip(expected).enumerate() {
            assert!(
                image.pixels() == expected.pixels(),
                "frame {index} differs between the paths"
            );
        }
    }
    let totals = renderer.session_totals();
    assert_eq!(
        totals.refused,
        0,
        "{totals:?} {:?}",
        renderer.logged_causes()
    );
    assert!(totals.instanced >= 4, "{totals:?}");
    let _gpu = gpu_lock();
    if let Some(gpu) = gpu_renderer() {
        let renderer = SharedRenderer::from_renderer(gpu);
        let frames = floorless_frames(with.path(), || Some(renderer.clone()));
        for (index, (image, expected)) in frames.iter().zip([&vanilla, &canvas]).enumerate() {
            assert!(
                image.pixels() == expected.pixels(),
                "GPU frame {index} differs from the reference"
            );
        }
        let totals = renderer.session_totals();
        println!("GPU under-floor frames: {totals:?}");
        assert_eq!(
            totals.refused,
            0,
            "{totals:?} {:?}",
            renderer.logged_causes()
        );
        drop(frames);
        drop(renderer);
    }
}

/// A version-1 file set without plane bit 3 draws as revision 5 did: the
/// same scenes with an under-floor plane of zeros, or with non-zero
/// under-floor values under pixels that are not foreground (no fade bits),
/// draw byte for byte the frames of the plane-less files.
#[test]
fn an_unused_under_floor_plane_changes_no_canvas_byte() {
    let without = floorless_frames(floorless(true, None).path(), || None);
    let zeros = floorless_frames(floorless(true, Some(0)).path(), || None);
    for (index, (image, expected)) in zeros.iter().zip(&without).enumerate() {
        assert!(
            image.pixels() == expected.pixels(),
            "zeros: frame {index} differs"
        );
    }
    let opaque = floorless_frames(floorless(false, None).path(), || None);
    let ignored = floorless_frames(floorless(false, Some(UNDER)).path(), || None);
    for (index, (image, expected)) in ignored.iter().zip(&opaque).enumerate() {
        assert!(
            image.pixels() == expected.pixels(),
            "no fade: frame {index} differs"
        );
    }
    assert!(
        opaque[0].pixels() != without[0].pixels(),
        "the mask fades the wall"
    );
}

/// A chunk whose plane byte disagrees with its elevation record about
/// plane bit 3 (either way) disables the elevation for the session with
/// one warning: it draws without the backdrop and without suppression.
#[test]
fn a_chunk_disagreeing_about_the_under_floor_plane_disables_the_elevation() {
    let plain = corpus();
    let mut baseline = open(plain.path());
    baseline.tick(16).unwrap();
    let base = baseline.map_view_image().unwrap();
    for index_has_plane in [true, false] {
        let dir = corpus();
        let mut walls = uniform(
            [300, 200],
            PLAYER_HEX,
            [150, 100],
            GROUP,
            Some(FRONT + 1),
            true,
        );
        walls.suppression = 1;
        let under = index_has_plane.then(|| vec![UNDER; 300 * 200]);
        write(
            dir.path(),
            &build_with_under(64, false, palette_hash(dir.path()), &[walls], &[under]),
        );
        let chunk = dir.path().join("maps/synth/e0/2_1.bkc");
        let mut bytes = std::fs::read(&chunk).unwrap();
        assert_eq!(bytes[7] & 0x08 != 0, index_has_plane);
        bytes[7] ^= 0x08;
        std::fs::write(&chunk, bytes).unwrap();
        let ((images, loaded, prepared), warnings) = backdrop_warnings(|| {
            let mut preview = open(dir.path());
            preview.tick(16).unwrap();
            let images: Vec<_> = (0..3)
                .map(|_| {
                    preview.thaw_view();
                    preview.map_view_image().unwrap()
                })
                .collect();
            let view = preview.view;
            let backdrops = preview.backdrops.get_mut();
            let prepared = backdrops
                .prepare(&*preview.host.assets.vfs, &view)
                .is_some();
            (images, backdrops.loaded(), prepared)
        });
        let case = if index_has_plane { "index" } else { "chunk" };
        assert!(loaded, "{case}: the index itself is valid");
        assert!(!prepared, "{case}: the elevation is disabled");
        assert_eq!(warnings.len(), 1, "{case}: {warnings:?}");
        for image in images {
            assert!(
                image.pixels() == base.pixels(),
                "{case}: drawn as without it"
            );
        }
    }
}

fn chunk_with_under(bytes: usize) -> Arc<BackdropChunk> {
    let mut chunk = Arc::unwrap_or_clone(chunk(bytes));
    chunk.under = Some(vec![UNDER; bytes]);
    Arc::new(chunk)
}

/// The under-floor plane counts its w × h bytes toward the cache budget:
/// a 100-pixel chunk with it is 200 bytes, so two no longer fit a budget
/// of 300 that two without it fit.
#[test]
fn the_under_floor_plane_counts_toward_the_cache_budget() {
    let budget = 300;
    let mut cache = ChunkCache {
        stamp: 1,
        ..ChunkCache::default()
    };
    cache.insert((0, 0, 0), chunk(100), budget);
    cache.stamp = 2;
    cache.insert((0, 0, 1), chunk(100), budget);
    assert_eq!(cache.bytes, 200);
    assert_eq!(cache.entries.len(), 2);
    let mut cache = ChunkCache {
        stamp: 1,
        ..ChunkCache::default()
    };
    cache.insert((0, 0, 0), chunk_with_under(100), budget);
    assert_eq!(cache.bytes, 200);
    cache.stamp = 2;
    cache.insert((0, 0, 1), chunk_with_under(100), budget);
    let keys: Vec<_> = cache.entries.keys().copied().collect();
    assert_eq!(keys, [(0, 0, 1)], "the older chunk is evicted");
    assert_eq!(cache.bytes, 200);
    // Through the session: the same backdrop with the plane caches exactly
    // W × H more bytes.
    let cached = |under: Option<u8>| {
        let dir = corpus();
        wall(dir.path(), FRONT, true, under, 0);
        let (preview, _) = vanilla_frame(dir.path(), None);
        let backdrops = preview.backdrops.borrow();
        (backdrops.cached(), backdrops.cache.bytes)
    };
    let (keys, plain) = cached(None);
    let (keys_under, with) = cached(Some(UNDER));
    assert_eq!(keys, keys_under);
    assert_eq!(keys.len(), 12, "every 128-pixel chunk of the wall");
    assert_eq!(with - plain, (WALL[0] * WALL[1]) as usize);
}

/// The fixture builder writes SPEC-022 §3.17.10's chunk vector: a stored
/// 2 by 1 chunk with all four planes is the 16-byte header (planes `0F`,
/// payload 9) and 9 payload bytes, which parse back with the under-floor
/// plane; without the plane the planes byte is `07` and the payload ends
/// after the fade byte.
#[test]
fn the_fixture_writes_the_four_plane_chunk_vector() {
    let elevation = Elevation {
        elevation: 0,
        width: 2,
        height: 1,
        origin_px: [0, 0],
        origin_hex: 0,
        colour: vec![7, 7],
        depth: Some(vec![0, 0x501D]),
        fade: Some(vec![false, true]),
        suppression: 0,
        pids: Vec::new(),
    };
    let header = |planes: u8, length: u8| {
        [
            0x56, 0x42, 0x4B, 0x43, 0x00, 0x01, 0x00, planes, 0, 0, 0, 0, 0, 0, 0, length,
        ]
    };
    let four = build_with_under(
        64,
        false,
        0,
        std::slice::from_ref(&elevation),
        &[Some(vec![0, 5])],
    );
    let mut expected = header(0x0F, 9).to_vec();
    expected.extend([0x07, 0x07, 0x00, 0x00, 0x50, 0x1D, 0x40, 0x00, 0x05]);
    assert_eq!(four.chunks.len(), 1);
    assert_eq!(four.chunks[0].3, expected);
    assert_eq!(four.chunks[0].3.len(), 25);
    assert_eq!(four.index[24 + 1], 0x0F, "the elevation record's planes");
    let index = BackdropIndex::parse(&four.index).unwrap();
    let chunk = BackdropChunk::parse(&four.chunks[0].3, &index, 0).unwrap();
    assert_eq!(chunk.under.as_deref(), Some(&[0, 5][..]));
    let three = build(64, false, 0, std::slice::from_ref(&elevation));
    let mut expected = header(0x07, 7).to_vec();
    expected.extend([0x07, 0x07, 0x00, 0x00, 0x50, 0x1D, 0x40]);
    assert_eq!(three.chunks[0].3, expected);
    assert_eq!(three.index[24 + 1], 0x07);
    // The plane-less builder is the old one: `build` and
    // `build_with_under` without planes write the same bytes.
    let again = build_with_under(64, false, 0, std::slice::from_ref(&elevation), &[None]);
    assert!(again.index == three.index && again.chunks == three.chunks);
}
