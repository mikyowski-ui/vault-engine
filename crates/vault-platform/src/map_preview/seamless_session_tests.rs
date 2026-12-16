//! Owner brief `docs/seamless-overland-edges.md` §3.5, §4, §5 and §7 on
//! real sessions over `vault_fixtures::seamless`'s 2-by-2 overland: the
//! camera across a crossing under both presets, the preload trigger, the
//! border skirt on every render path, and replays across two borders with
//! `seamless_preload` on and off.
use super::super::{MapPreview, SharedRenderer, test_support};
use crate::{
    config::ModList,
    enhanced::EnhancedSettings,
    input::InputCommand,
    preview::PreviewArgs,
    replay::{CheckpointOptions, Replay, interactive_world},
    session::{SessionConfig, SessionRuntime},
};
use std::path::Path;
use vault_fixtures::{
    campaign::{self, Edition},
    gallery,
    seamless::{self as overland, NORTH_EAST, NORTH_WEST, PLAIN_GRID_HEX, SOUTH_EAST, SOUTH_WEST},
    state,
};
use vault_formats::HexGrid;
use vault_render::IndexedImage;

/// Hex `column`, `row`.
fn hex(column: i32, row: i32) -> i32 {
    column + 200 * row
}

/// How the fixture's floors are changed (the synthetic tile 1 is the
/// ordinary blank tile, drawn but entirely transparent; tile 2 is opaque).
#[derive(Clone, Copy, PartialEq)]
enum Floors {
    /// As written: every floor blank.
    Blank,
    /// The north-west map's floor opaque (tile 2): a skirt of it shows
    /// through the south-west map's blank squares.
    Neighbour,
    /// That, and the south-west map's squares up to its north border line
    /// (rows 0-45) opaque too.
    Covered,
}

/// Set the floor index of elevation 0's squares `squares` of `map` to 2.
fn opaque(layer: &Path, map: &str, squares: std::ops::Range<usize>) {
    let path = layer.join(format!("maps/{map}.map"));
    let mut bytes = std::fs::read(&path).unwrap();
    // Elevation 0's squares start after the fixture map's 248-byte header
    // and globals; each is a big-endian word, the floor index in bits 0-11.
    for square in squares {
        let at = 248 + 4 * square;
        let word = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        bytes[at..at + 4].copy_from_slice(&((word & !0xfff) | 2).to_be_bytes());
    }
    std::fs::write(&path, bytes).unwrap();
}

/// The corpus with the overland layer; `edit` may change the layer's
/// manifest text.
fn corpus(edit: impl FnOnce(String) -> String, floors: Floors) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    state::write_corpus(dir.path());
    gallery::write_hud(dir.path());
    campaign::write_campaign(dir.path(), Edition::Fallout1);
    let written = overland::write_overland(dir.path(), false, "");
    let manifest = written.layer.join("vault-mod.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, edit(text)).unwrap();
    if floors != Floors::Blank {
        opaque(&written.layer, "ov_nw", 0..10000);
    }
    if floors == Floors::Covered {
        opaque(&written.layer, "ov_sw", 0..23 * 100);
    }
    dir
}

/// The manifest with the south-west map's north edge drawing no skirt.
fn no_skirt(text: String) -> String {
    let row =
        "from_map = 702\nfrom_elevation = 0\nside = \"north\"\nto_map = 700\nto_elevation = 0\n";
    assert!(text.contains(row));
    text.replace(row, &format!("{row}skirt_hexes = 0\n"))
}

fn args(root: &Path, preload: Option<bool>) -> PreviewArgs {
    PreviewArgs {
        corpus_dir: Some(root.into()),
        preview_map: Some("maps/ov_sw.map".into()),
        seed: Some(1),
        headless: true,
        mods: Some(ModList::File(root.join("load_order.toml"))),
        seamless_preload: preload,
        ..Default::default()
    }
}

/// A session on the south-west map (702), as a replay starts it.
fn session(root: &Path, preload: Option<bool>) -> SessionRuntime {
    SessionRuntime::start(SessionConfig::replay(args(root, preload)))
        .unwrap()
        .unwrap()
}

fn world(session: &mut SessionRuntime) -> &mut MapPreview {
    interactive_world(session).unwrap()
}

fn map_number(preview: &MapPreview) -> u32 {
    preview.host.world.map.header.map_number as u32
}

fn player_hex(preview: &MapPreview) -> i32 {
    preview.player_hex().unwrap()
}

/// The player's drawn position in the camera's coordinates.
fn player_point(preview: &MapPreview) -> [f64; 2] {
    let player = preview.host.world.get(preview.host.world.player).unwrap();
    let [x, y] = super::super::camera::hex_point(player.raw.hex.unwrap()).unwrap();
    let [dx, dy] = player.raw.displacement.map(f64::from);
    [x + dx, y + dy]
}

/// Put the player on `at` (a test's setup, not a step).
fn place(preview: &mut MapPreview, at: i32, now: &mut u64) {
    let player = preview.host.world.player;
    preview
        .host
        .world
        .move_object(player, at, 0, false)
        .unwrap();
    preview.host.world.set_view_center(at);
    *now += 16;
    preview.tick(*now).unwrap();
}

/// Walk the player toward `to`, ticking until it stands there or the map
/// changes; `each` sees the preview after every tick. Returns the frames.
fn walk_with(
    preview: &mut MapPreview,
    to: i32,
    now: &mut u64,
    mut each: impl FnMut(&mut MapPreview),
) -> usize {
    let start = map_number(preview);
    let player = preview.host.world.player;
    assert!(preview.host.walk_to(player, to).unwrap(), "walk to {to}");
    for frame in 1..4000 {
        *now += 16;
        preview.tick(*now).unwrap();
        each(preview);
        if map_number(preview) != start || player_hex(preview) == to {
            return frame;
        }
    }
    panic!("the walk to {to} never ended");
}

fn walk(preview: &mut MapPreview, to: i32, now: &mut u64) -> usize {
    walk_with(preview, to, now, |_| {})
}

/// Brief §3.5 under the Vanilla preset: the view is centred on the
/// player's hex on every step, the crossing's included, as before.
#[test]
fn the_vanilla_camera_centres_on_the_player_across_a_crossing() {
    let dir = corpus(|text| text, Floors::Blank);
    let mut session = session(dir.path(), None);
    let preview = world(&mut session);
    assert_eq!(map_number(preview), SOUTH_WEST);
    assert_eq!(preview.host.edges_here().len(), 2);
    let mut now = 0;
    place(preview, hex(100, 50), &mut now);
    walk_with(preview, hex(100, 44), &mut now, |preview| {
        let center = preview.host.world.camera_hex;
        assert_eq!(center, player_hex(preview));
        assert_eq!(
            preview.view.grid,
            HexGrid::centered(center, 640, 380).unwrap()
        );
    });
    assert_eq!(map_number(preview), NORTH_WEST);
    assert_eq!(player_hex(preview), hex(100, 152));
    assert!(
        preview.host.world.effects.is_empty(),
        "the crossing drained"
    );
}

/// The unlocked view, snapping, zoomed to 1.5, not following, its center
/// two columns beside the player.
fn enhanced_offset(preview: &mut MapPreview, now: &mut u64) -> [f64; 2] {
    preview.set_enhanced(Some(EnhancedSettings {
        smooth_camera: false,
        ..Default::default()
    }));
    *now += 16;
    preview.tick(*now).unwrap();
    let player = player_point(preview);
    let beside = super::super::camera::hex_point(player_hex(preview) + 2).unwrap();
    let offset = [beside[0] - player[0], beside[1] - player[1]];
    let enhanced = preview.enhanced.as_mut().unwrap();
    enhanced.camera.zoom = 1.5;
    enhanced.camera.follow = false;
    enhanced
        .camera
        .snap([player[0] + offset[0], player[1] + offset[1]]);
    *now += 16;
    preview.tick(*now).unwrap();
    offset
}

fn camera_offset(preview: &MapPreview) -> [f64; 2] {
    let player = player_point(preview);
    let center = preview.enhanced.as_ref().unwrap().camera.center;
    [center[0] - player[0], center[1] - player[1]]
}

/// Brief §3.5 under the enhanced camera: a seamless crossing keeps the
/// zoom, the camera's offset from the player (the offset of the last
/// frame before it) and the follow state; an ordinary transition still
/// centres on the player.
#[test]
fn the_enhanced_camera_keeps_its_zoom_and_offset_across_a_crossing() {
    let dir = corpus(|text| text, Floors::Blank);
    let mut session = session(dir.path(), None);
    let preview = world(&mut session);
    let mut now = 0;
    place(preview, hex(100, 50), &mut now);
    let offset = enhanced_offset(preview, &mut now);
    assert!(offset[0].abs() > 10.0, "{offset:?}");
    let mut last = camera_offset(preview);
    walk_with(preview, hex(100, 44), &mut now, |preview| {
        if map_number(preview) == SOUTH_WEST {
            last = camera_offset(preview);
        }
    });
    assert_eq!(map_number(preview), NORTH_WEST);
    let kept = camera_offset(preview);
    assert!(
        (kept[0] - last[0]).abs() < 1e-6 && (kept[1] - last[1]).abs() < 1e-6,
        "{kept:?} != {last:?}"
    );
    let camera = &preview.enhanced.as_ref().unwrap().camera;
    assert_eq!(camera.zoom, 1.5);
    assert!(!camera.follow);
    // A few frames on: the view stays where it was put.
    for _ in 0..5 {
        now += 16;
        preview.tick(now).unwrap();
    }
    let still = camera_offset(preview);
    assert!((still[0] - kept[0]).abs() < 1e-6 && (still[1] - kept[1]).abs() < 1e-6);

    // An ordinary exit grid (south-east map to north-west, no edge row):
    // the camera centres on the player and follows as before.
    let mut session = self::session(dir.path(), None);
    let preview = world(&mut session);
    let mut now = 0;
    place(preview, hex(50, 100), &mut now);
    walk(preview, hex(44, 100), &mut now);
    assert_eq!(map_number(preview), SOUTH_EAST);
    enhanced_offset(preview, &mut now);
    walk(preview, PLAIN_GRID_HEX, &mut now);
    assert_eq!(map_number(preview), NORTH_WEST);
    assert_eq!(camera_offset(preview), [0.0, 0.0]);
    assert!(preview.enhanced.as_ref().unwrap().camera.follow);
}

/// Brief §4: the preload runs on the first frame the player stands within
/// `preload_margin` (18) of an edge, one map per frame, and never with
/// `seamless_preload = false`; neither changes the world.
#[test]
fn the_preload_trigger_loads_one_neighbour_per_frame_within_the_margin() {
    let dir = corpus(|text| text, Floors::Blank);
    let mut on = session(dir.path(), None);
    let mut off = session(dir.path(), Some(false));
    for session in [&mut on, &mut off] {
        let preview = world(session);
        let mut now = 0;
        // 19 rows from the north line: not yet.
        place(preview, hex(100, 64), &mut now);
        assert!(preview.host.cached_map(NORTH_WEST as i32).is_none());
        // 18 rows: the north neighbour, when preloading.
        place(preview, hex(100, 63), &mut now);
    }
    assert!(world(&mut on).host.cached_map(NORTH_WEST as i32).is_some());
    assert!(world(&mut off).host.cached_map(NORTH_WEST as i32).is_none());
    // The world is the same either way.
    assert_eq!(
        world(&mut on).host.world.state_hash(),
        world(&mut off).host.world.state_hash()
    );
    // Near the corner both edges are due: one map per frame.
    let mut corner = session(dir.path(), None);
    let preview = world(&mut corner);
    let mut now = 0;
    let cached = |preview: &MapPreview| {
        [NORTH_WEST, SOUTH_EAST].map(|map| preview.host.cached_map(map as i32).is_some())
    };
    assert_eq!(cached(preview), [false, false]);
    place(preview, hex(50, 50), &mut now);
    assert_eq!(cached(preview).iter().filter(|cached| **cached).count(), 1);
    now += 16;
    preview.tick(now).unwrap();
    assert_eq!(cached(preview), [true, true]);
}

/// One frame's map view at the player on (100, 50) of the south-west map,
/// after the preload frame.
fn north_view(
    root: &Path,
    preload: Option<bool>,
    renderer: Option<SharedRenderer>,
) -> IndexedImage {
    let mut session = session(root, preload);
    let preview = world(&mut session);
    if let Some(renderer) = renderer {
        preview.set_scene_renderer(renderer);
    }
    let mut now = 0;
    place(preview, hex(100, 50), &mut now);
    preview.map_view_image().unwrap()
}

/// Brief §5: the cached neighbour's floor shows beyond the north border
/// through the current map's blank squares; with `seamless_preload =
/// false` or `skirt_hexes = 0` the view is drawn exactly as without the
/// skirt; the skirt only fills void pixels, and lies under the current
/// map's own floor.
#[test]
fn the_skirt_shows_the_neighbours_floor_beyond_the_border() {
    let dir = corpus(|text| text, Floors::Neighbour);
    let unskirted = corpus(no_skirt, Floors::Neighbour);
    let with = north_view(dir.path(), None, None);
    let off = north_view(dir.path(), Some(false), None);
    let zero = north_view(unskirted.path(), None, None);
    assert_eq!(off.pixels(), zero.pixels(), "no skirt either way");
    let changed: Vec<usize> = (0..with.pixels().len())
        .filter(|at| with.pixels()[*at] != off.pixels()[*at])
        .collect();
    assert!(changed.len() > 5000, "{} pixels", changed.len());
    for at in &changed {
        assert_eq!(off.pixels()[*at], 0, "pixel {at} was not void");
        assert_eq!(with.pixels()[*at], 7, "pixel {at}: the neighbour's tile");
    }
    // The skirt lies beyond the north line: the hex under each changed
    // pixel is off the grid or in the rows up to the line (a square's art
    // reaches a little past its hexes).
    let grid = {
        let mut session = session(dir.path(), None);
        let preview = world(&mut session);
        let mut now = 0;
        place(preview, hex(100, 50), &mut now);
        preview.view.grid
    };
    for at in &changed {
        let point = [(at % 640) as i32, (at / 640) as i32];
        if let Some(under) = grid.pick_hex(point) {
            assert!(under / 200 <= 47, "pixel {point:?} over hex {under}");
        }
    }
    // Under the current map's own opaque floor the skirt does not show.
    let covered = corpus(|text| text, Floors::Covered);
    assert_eq!(
        north_view(covered.path(), None, None).pixels(),
        north_view(covered.path(), Some(false), None).pixels()
    );
}

/// Brief §5 and SPEC-022: the skirted view is the same on the reference
/// path, the instanced path's CPU executor and its GPU executor.
#[test]
fn the_skirt_draws_the_same_pixels_on_every_render_path() {
    let dir = corpus(|text| text, Floors::Neighbour);
    let reference = north_view(dir.path(), None, None);
    let instanced = |renderer: &SharedRenderer| {
        let totals = renderer.session_totals();
        assert!(totals.instanced > 0 && totals.refused == 0, "{totals:?}");
    };
    let renderer = test_support::cpu_renderer();
    let cpu = north_view(dir.path(), None, Some(renderer.clone()));
    instanced(&renderer);
    assert_eq!(cpu.pixels(), reference.pixels(), "CPU executor");
    let _lock = test_support::gpu_lock();
    if let Some(device) = test_support::gpu_renderer() {
        let renderer = SharedRenderer::from_renderer(device);
        let gpu = north_view(dir.path(), None, Some(renderer.clone()));
        instanced(&renderer);
        assert_eq!(gpu.pixels(), reference.pixels(), "GPU executor");
    }
}

/// A log built as it is replayed: each chunk runs at once, so the next
/// clicks can be placed from what the world shows.
struct Log {
    text: String,
    ids: vault_core::SequenceIds,
    now: u64,
}

impl Log {
    fn new() -> Self {
        Self {
            text: String::new(),
            ids: vault_core::SequenceIds::default(),
            now: 0,
        }
    }
    fn push(&mut self, replay: &mut Replay, commands: &[InputCommand]) {
        let mut chunk = Vec::new();
        for command in commands {
            crate::input::write_command(&mut chunk, &mut self.ids, command).unwrap();
        }
        replay.run(std::io::Cursor::new(&chunk)).unwrap();
        self.text.push_str(std::str::from_utf8(&chunk).unwrap());
    }
    fn ticks(&mut self, replay: &mut Replay, count: usize) {
        let ticks: Vec<InputCommand> = (0..count)
            .map(|_| {
                self.now += 16;
                InputCommand::Tick { now_ms: self.now }
            })
            .collect();
        self.push(replay, &ticks);
    }
    /// A left click on hex `to` of the map view.
    fn click(&mut self, replay: &mut Replay, to: i32) {
        let grid = replay.world().unwrap().view.grid;
        let [x, y] = grid.hex_center(to).unwrap();
        assert!((0..640).contains(&x) && (0..380).contains(&y), "{x},{y}");
        let button = |pressed| InputCommand::PointerButton {
            button: "Left".into(),
            pressed,
        };
        self.push(
            replay,
            &[
                InputCommand::PointerMoved {
                    x: x as f64,
                    y: y as f64,
                },
                button(true),
                button(false),
            ],
        );
    }
    /// Ticks until the player stands on `to` or the map changes.
    fn until(&mut self, replay: &mut Replay, to: i32) {
        let from = map_number(replay.world().unwrap());
        for _ in 0..600 {
            self.ticks(replay, 1);
            let preview = replay.world().unwrap();
            if map_number(preview) != from || player_hex(preview) == to {
                return;
            }
        }
        panic!("never reached {to}");
    }
    /// Click on each of `stops` in turn, walking to each.
    fn walk(&mut self, replay: &mut Replay, stops: &[i32]) {
        for stop in stops {
            self.click(replay, *stop);
            self.until(replay, *stop);
        }
    }
}

/// The scaling record, carrying `seamless_preload` off when asked.
fn scaling(preload_off: bool) -> InputCommand {
    InputCommand::Scaling {
        aspect_fit: false,
        reader_text_scale: None,
        seamless_preload: preload_off.then_some(false),
    }
}

/// A walk from the south-west map's entrance across its north border,
/// then across the north-west map's east border, as clicks on the map view.
fn two_border_log(root: &Path) -> String {
    let mut replay = Replay::new(session(root, None)).unwrap();
    let mut log = Log::new();
    log.push(
        &mut replay,
        &[
            InputCommand::Surface {
                width: 640,
                height: 480,
            },
            scaling(false),
        ],
    );
    log.ticks(&mut replay, 2);
    assert_eq!(player_hex(replay.world().unwrap()), overland::ENTRY);
    let north: Vec<i32> = [88, 76, 64, 52, 44].map(|row| hex(100, row)).into();
    log.walk(&mut replay, &north);
    assert_eq!(map_number(replay.world().unwrap()), NORTH_WEST);
    assert_eq!(player_hex(replay.world().unwrap()), hex(100, 152));
    log.ticks(&mut replay, 2);
    // Away from the south border's exit grids first: a walk along a row
    // zigzags across rows.
    log.walk(&mut replay, &[hex(100, 140)]);
    let east: Vec<i32> = [90, 80, 70, 60, 50].map(|column| hex(column, 140)).into();
    log.walk(&mut replay, &east);
    assert_eq!(map_number(replay.world().unwrap()), NORTH_WEST);
    log.walk(&mut replay, &[hex(44, 140)]);
    assert_eq!(map_number(replay.world().unwrap()), NORTH_EAST);
    log.ticks(&mut replay, 4);
    // Preloading ran on the way: the east neighbour before the crossing.
    assert!(
        replay
            .world()
            .unwrap()
            .host
            .cached_map(NORTH_EAST as i32)
            .is_some()
    );
    log.text
}

/// The digest and the checkpoint stream of `text` on a fresh session.
fn replayed(root: &Path, text: &str, stream: &Path) -> (String, String) {
    let options = CheckpointOptions {
        out: Some(stream.into()),
        expected: None,
    };
    let report = crate::replay::replay_with_checkpoints(
        session(root, None),
        std::io::Cursor::new(text),
        None,
        options,
    )
    .unwrap();
    (
        report.state_sha256,
        std::fs::read_to_string(stream).unwrap(),
    )
}

/// Brief §4 and §7.2: a replay across two borders gives the same digest
/// twice, and the same `state_hash` checkpoints with `seamless_preload` on
/// and off (the off log carries it in its `scaling` record).
#[test]
fn a_walk_across_two_borders_replays_identically_with_preload_on_and_off() {
    let dir = corpus(|text| text, Floors::Blank);
    let text = two_border_log(dir.path());
    let on_line = serde_json::to_string(&scaling(false)).unwrap();
    assert!(!on_line.contains("seamless_preload"), "{on_line}");
    let off_text = {
        let mut ids = vault_core::SequenceIds::default();
        let mut lines = Vec::new();
        for line in text.lines() {
            let logged: crate::input::LoggedCommand = serde_json::from_str(line).unwrap();
            let command = match logged.command {
                InputCommand::Scaling { .. } => scaling(true),
                other => other,
            };
            crate::input::write_command(&mut lines, &mut ids, &command).unwrap();
        }
        String::from_utf8(lines).unwrap()
    };
    assert!(off_text.contains("\"seamless_preload\":false"));
    let streams = tempfile::tempdir().unwrap();
    let first = replayed(dir.path(), &text, &streams.path().join("a.tsv"));
    let second = replayed(dir.path(), &text, &streams.path().join("b.tsv"));
    assert_eq!(first, second, "the same log replays the same");
    let off = replayed(dir.path(), &off_text, &streams.path().join("c.tsv"));
    assert_eq!(off.1, first.1, "the checkpoints do not see the preload");
    // The off log's record turned the preload off for the whole run.
    let mut replay = Replay::new(session(dir.path(), None)).unwrap();
    replay.run(std::io::Cursor::new(&off_text)).unwrap();
    let preview = replay.world().unwrap();
    assert!(!preview.seamless_preload());
    assert_eq!(map_number(preview), NORTH_EAST);
    assert!(preview.host.cached_map(SOUTH_EAST as i32).is_none());
    let rows = first.1.lines().count();
    assert!(rows > 100, "{rows} rows");
}
