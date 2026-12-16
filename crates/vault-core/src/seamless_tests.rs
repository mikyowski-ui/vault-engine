//! SPEC-025 seamless map edges: the side geometry and its vectors, the
//! crossing over the synthetic 2-by-2 overland (`tests/fixtures/seamless/`),
//! the transitions that stay ordinary, the prefetch cache, and the map-count
//! headroom.
use crate::{
    CharacterSheet, ScriptEvent, Transition, WorldEffect, WorldHost, WorldState,
    assets::{MAP_CACHE_CAPACITY, VfsWorldAssets, WorldAssets},
    host_save::SaveInfo,
    seamless::{
        self, COLUMN_SHIFT, EdgeSide, ROW_SHIFT, SeamlessEdge, arrival_hex, border_distance,
        displacement, snap_order,
    },
    test_support::gvar,
    ui::cursor::inside_border,
    world::WorldTrace,
};
use std::{path::Path, sync::Arc};
use vault_fixtures::{
    campaign::{self, Edition},
    seamless as fixture,
};
use vault_formats::{HexGrid, LayeredVfs, LocalDirProvider, ModLayer, Vfs};

type Host = WorldHost<VfsWorldAssets>;

fn hex(column: i32, row: i32) -> i32 {
    column + 200 * row
}

fn edge(side: EdgeSide, axis_offset: i32, arrival_inset: u8) -> SeamlessEdge {
    SeamlessEdge {
        from_map: 700,
        side,
        to_map: 701,
        axis_offset,
        arrival_inset,
        ..SeamlessEdge::default()
    }
}

/// SPEC-025 vector G1: the sides on screen. The midpoints of the four
/// inside-border lines, projected by SPEC-003's hex geometry, are the
/// topmost (north), bottommost (south), rightmost (east) and leftmost
/// (west) of the four.
#[test]
fn spec025_g1_north_is_the_screen_top_side() {
    assert_eq!(
        (
            seamless::NORTH_ROW,
            seamless::SOUTH_ROW,
            seamless::EAST_COLUMN,
            seamless::WEST_COLUMN
        ),
        (45, 154, 45, 155)
    );
    let grid = HexGrid::default();
    let center = |hex: i32| grid.hex_center(hex).unwrap();
    let north = center(hex(100, 45));
    let south = center(hex(100, 154));
    let east = center(hex(45, 100));
    let west = center(hex(155, 100));
    assert_eq!(center(hex(100, 100)), [4000, 620]);
    assert_eq!(
        [north, south, east, west],
        [[3120, -40], [4864, 1268], [5312, 284], [2672, 944]]
    );
    let all = [north, south, east, west];
    assert_eq!(all.iter().map(|point| point[1]).min(), Some(north[1]));
    assert_eq!(all.iter().map(|point| point[1]).max(), Some(south[1]));
    assert_eq!(all.iter().map(|point| point[0]).max(), Some(east[0]));
    assert_eq!(all.iter().map(|point| point[0]).min(), Some(west[0]));
    // The lines' ends are inside the border, one hex beyond them is not.
    for (inside, outside) in [
        (hex(45, 45), hex(45, 44)),
        (hex(155, 154), hex(155, 155)),
        (hex(45, 100), hex(44, 100)),
        (hex(155, 100), hex(156, 100)),
    ] {
        assert!(inside_border(inside) && !inside_border(outside));
    }
}

/// SPEC-025 vectors G2 and G3: border distances, and where each side's
/// neighbour lies.
#[test]
fn spec025_g2_g3_border_distance_and_displacement() {
    let here = hex(100, 100);
    assert_eq!(
        EdgeSide::ALL.map(|side| border_distance(here, side)),
        [55, 54, 55, 55]
    );
    assert_eq!(border_distance(hex(100, 44), EdgeSide::North), -1);
    assert_eq!(border_distance(hex(100, 45), EdgeSide::North), 0);
    assert_eq!(border_distance(hex(44, 100), EdgeSide::East), -1);
    assert_eq!(border_distance(hex(156, 100), EdgeSide::West), -1);
    assert_eq!(border_distance(hex(100, 155), EdgeSide::South), -1);
    assert_eq!(border_distance(-1, EdgeSide::North), i32::MAX);
    assert_eq!(border_distance(40_000, EdgeSide::West), i32::MAX);
    assert_eq!((ROW_SHIFT, COLUMN_SHIFT), (110, 112));
    assert_eq!(
        EdgeSide::ALL.map(|side| displacement(&edge(side, 0, 2))),
        [(0, -110), (0, 110), (-112, 0), (112, 0)]
    );
    assert_eq!(
        EdgeSide::ALL.map(|side| displacement(&edge(side, 6, 2))),
        [(-6, -110), (-6, 110), (-112, -6), (112, -6)]
    );
    // The neighbour's opposite line, displaced, lies beyond ours: one row
    // for north and south, two columns (an even shift) for east and west.
    for side in EdgeSide::ALL {
        let (columns, rows) = displacement(&edge(side, 0, 2));
        let opposite = seamless::border_line(side.opposite());
        let placed = match side {
            EdgeSide::North | EdgeSide::South => opposite + rows,
            EdgeSide::East | EdgeSide::West => opposite + columns,
        };
        let beyond = match side {
            EdgeSide::North | EdgeSide::East => seamless::border_line(side) - placed,
            EdgeSide::South | EdgeSide::West => placed - seamless::border_line(side),
        };
        let expected = if matches!(side, EdgeSide::North | EdgeSide::South) {
            1
        } else {
            2
        };
        assert_eq!(beyond, expected, "{side}");
    }
}

/// SPEC-025 vector A1: arrival hexes before the snap.
#[test]
fn spec025_a1_arrival_hexes() {
    for (edge, departing, arrival) in [
        (edge(EdgeSide::North, 0, 2), hex(100, 44), hex(100, 152)),
        (edge(EdgeSide::North, 10, 2), hex(100, 44), hex(110, 152)),
        (edge(EdgeSide::North, -60, 0), hex(100, 44), hex(45, 154)),
        (edge(EdgeSide::North, 0, 2), hex(30, 44), hex(45, 152)),
        (edge(EdgeSide::South, 0, 2), hex(100, 155), hex(100, 47)),
        (edge(EdgeSide::South, 0, 20), hex(170, 155), hex(155, 65)),
        (edge(EdgeSide::East, 0, 2), hex(44, 100), hex(153, 100)),
        (edge(EdgeSide::East, -3, 5), hex(44, 100), hex(150, 97)),
        (edge(EdgeSide::West, 0, 2), hex(156, 100), hex(47, 100)),
        (edge(EdgeSide::West, 200, 2), hex(156, 100), hex(47, 154)),
    ] {
        assert_eq!(arrival_hex(&edge, departing), Some(arrival), "{edge:?}");
        assert!(inside_border(arrival));
    }
    assert_eq!(arrival_hex(&edge(EdgeSide::North, 0, 2), -1), None);
    // The arrival agrees with the displacement: the departing hex, moved
    // into the neighbour's coordinates, lies on the neighbour's opposite
    // line for north and south, then moves `arrival_inset` inward.
    let north = edge(EdgeSide::North, 7, 2);
    let (columns, rows) = displacement(&north);
    let [column, row] = HexGrid::coordinates(hex(90, 44)).unwrap();
    assert_eq!(
        arrival_hex(&north, hex(90, 44)),
        Some(hex(column - columns, row - rows - 2))
    );
}

/// SPEC-025 vector A2: the snap order is the hex, then rings 1 to 4, each
/// of 6k hexes at distance k, starting k steps in direction 4.
#[test]
fn spec025_a2_snap_order_rings() {
    let center = hex(100, 152);
    let order = snap_order(center);
    assert_eq!(order.len(), 61);
    assert_eq!(order[0], center);
    let mut seen = std::collections::BTreeSet::new();
    let mut start = 1;
    for radius in 1..=4 {
        let ring = &order[start..start + 6 * radius as usize];
        assert_eq!(ring[0], HexGrid::step(center, 4, radius).unwrap());
        for hex in ring {
            assert_eq!(HexGrid::lattice_distance(center, *hex).unwrap(), radius);
            assert!(seen.insert(*hex));
        }
        start += 6 * radius as usize;
    }
    assert_eq!(
        &order[1..7],
        [
            hex(101, 152),
            hex(100, 151),
            hex(99, 152),
            hex(99, 153),
            hex(100, 153),
            hex(101, 153)
        ]
    );
    assert!(snap_order(-1).is_empty());
}

fn corpus(walled: bool, extra: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    vault_fixtures::state::write_corpus(dir.path());
    campaign::write_campaign(dir.path(), Edition::Fallout1);
    fixture::write_overland(dir.path(), walled, extra);
    dir
}

fn assets(dir: &Path, layers: &[&str]) -> VfsWorldAssets {
    let base: Arc<dyn Vfs> = Arc::new(LocalDirProvider::mount(dir).unwrap());
    let layers = layers
        .iter()
        .map(|layer| {
            let loose = LocalDirProvider::mount(dir.join(layer)).unwrap();
            ModLayer::new(*layer, Some(loose), None, None)
        })
        .collect();
    VfsWorldAssets::new(Arc::new(LayeredVfs::new(base, layers)), "english").unwrap()
}

/// A host over the corpus at `dir` with `layers` and no map.
fn bare_host(dir: &Path, layers: &[&str]) -> Host {
    let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let mut host = WorldHost::new(world, assets(dir, layers));
    host.load_campaign().unwrap();
    host
}

/// The overland host, with 16 globals, on the south-west map, the companion in the party,
/// after one tick (the session's setup checks).
fn overland_host(dir: &Path) -> Host {
    let mut host = bare_host(dir, &[fixture::LAYER]);
    host.world.gvars = Some(vec![0; 16]);
    host.load_map("maps/ov_sw.map").unwrap();
    let companion = host.world.reference_for_id(fixture::COMPANION).unwrap();
    host.world.party.insert(companion);
    host.tick(100).unwrap();
    host
}

fn player_hex(host: &Host) -> i32 {
    host.world.get(host.world.player).unwrap().raw.hex.unwrap()
}

fn facing(host: &Host) -> u8 {
    host.world.get(host.world.player).unwrap().raw.orientation
}

fn diagnostics(host: &Host) -> Vec<String> {
    host.world
        .effects
        .iter()
        .filter_map(|effect| match effect {
            WorldEffect::Diagnostic(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn crossings(host: &Host) -> Vec<WorldEffect> {
    host.world
        .effects
        .iter()
        .filter(|effect| matches!(effect, WorldEffect::SeamlessCrossing { .. }))
        .cloned()
        .collect()
}

/// One more tick, 100 ms on.
fn tick(host: &mut Host) {
    let now = host.world.elapsed_ms + 100;
    host.tick(now).unwrap();
}

/// A real walk of the player to `goal`, ticking until it and any
/// transition it requested are done.
fn walk(host: &mut Host, goal: i32) {
    let player = host.world.player;
    if player_hex(host) != goal {
        assert!(
            host.walk_toward(player, goal, false, 0).unwrap(),
            "walk to {goal}"
        );
    }
    for _ in 0..2000 {
        tick(host);
        if !host.moving(player) && host.world.pending_transition.is_none() {
            return;
        }
    }
    panic!("the walk to {goal} ends");
}

/// Real walks of the player towards `goal` in legs of at most 25 rows and
/// columns (a route search stops well short of a map's width), ending
/// `short` hexes before it on the straight row or column.
fn walk_toward_far(host: &mut Host, goal: i32, short: i32) {
    let [goal_column, goal_row] = HexGrid::coordinates(goal).unwrap();
    loop {
        let [column, row] = HexGrid::coordinates(player_hex(host)).unwrap();
        let leg = |from: i32, to: i32| {
            let left = to - from;
            let step = left.signum() * left.abs().saturating_sub(short).min(25);
            from + step
        };
        let next = hex(leg(column, goal_column), leg(row, goal_row));
        if next == player_hex(host) {
            return;
        }
        walk(host, next);
        assert_eq!(player_hex(host), next, "a leg of the walk to {goal}");
    }
}

/// The loop's crossings: (departing hex, side, destination, arrival hex).
const LOOP: [(i32, EdgeSide, u32, i32); 4] = [
    (
        100 + 200 * 44,
        EdgeSide::North,
        fixture::NORTH_WEST,
        100 + 200 * 152,
    ),
    (
        44 + 200 * 100,
        EdgeSide::East,
        fixture::NORTH_EAST,
        153 + 200 * 100,
    ),
    (
        100 + 200 * 155,
        EdgeSide::South,
        fixture::SOUTH_EAST,
        100 + 200 * 47,
    ),
    (
        156 + 200 * 100,
        EdgeSide::West,
        fixture::SOUTH_WEST,
        47 + 200 * 100,
    ),
];

/// What a loop run gives: the state and combat hashes after each walk and
/// crossing, and the slot image's files at the end.
struct LoopRun {
    hashes: Vec<(u64, u64)>,
    files: Vec<(String, Vec<u8>)>,
    prefetched: usize,
}

/// SPEC-025 vector C1: walk N, E, S and W round the 2-by-2 overland, each
/// crossing from the map's centre straight to the exit-grid line. With
/// `prefetch`, every neighbour of each map is prefetched first.
fn run_loop(prefetch: bool) -> LoopRun {
    let dir = corpus(false, "");
    let mut host = overland_host(dir.path());
    assert!(diagnostics(&host).is_empty(), "{:?}", diagnostics(&host));
    let companion = host.world.reference_for_id(fixture::COMPANION).unwrap();
    // The departing map's state: the crate is moved before leaving.
    let crate_ref = host.world.reference_for_id(fixture::CRATE).unwrap();
    host.world
        .move_object(crate_ref, fixture::CRATE_HEX + 2, 0, false)
        .unwrap();
    let mut hashes = Vec::new();
    let mut prefetched = 0;
    for (departing, side, to, arrival) in LOOP {
        let from = host.world.map.header.map_number;
        walk_toward_far(&mut host, fixture::ENTRY, 0);
        hashes.push((host.world.state_hash(), host.world.combat_hash()));
        let edges = host.edges_here();
        assert_eq!(edges.len(), 2, "map {from}: two neighbours");
        let crossed = *edges.iter().find(|edge| edge.side == side).unwrap();
        assert_eq!(crossed.to_map, to);
        if prefetch {
            for edge in &edges {
                assert!(host.prefetch_map(edge.to_map as i32));
                assert!(host.cached_map(edge.to_map as i32).is_some());
                prefetched += 1;
            }
        } else {
            assert!(host.cached_map(to as i32).is_none());
        }
        let counts = |host: &Host| {
            (
                gvar(host, fixture::EXIT_GLOBAL as usize),
                gvar(host, fixture::ENTER_GLOBAL as usize),
            )
        };
        let (exited, entered) = counts(&host);
        let traced = host.world.trace.len();
        walk_toward_far(&mut host, departing, 10);
        host.world.effects.clear();
        let player = host.world.player;
        assert!(host.walk_toward(player, departing, false, 0).unwrap());
        let mut kept = None;
        for _ in 0..2000 {
            if host.world.pending_transition.is_some() && kept.is_none() {
                kept = Some(facing(&host));
                assert_eq!(player_hex(&host), departing);
            }
            tick(&mut host);
            if host.world.map.header.map_number != from {
                break;
            }
        }
        let kept = kept.expect("the walk reached the grid");
        assert_eq!(host.world.map.header.map_number, to as i32, "{side}");
        assert_eq!(arrival_hex(&crossed, departing), Some(arrival));
        assert_eq!(player_hex(&host), arrival, "{side}: the arrival hex");
        assert_eq!(facing(&host), kept, "{side}: the facing is kept");
        // SPEC-006 §3.5 as on every load: the left map's script runs
        // `map_exit_p_proc`; the new map's script gets one `map_enter_p_proc`
        // request, its first, which starts the program, so that procedure's
        // body does not run.
        assert_eq!(
            counts(&host),
            (exited + 1, entered),
            "{side}: one exit and one entry"
        );
        let requests = |event: ScriptEvent| {
            host.world.trace[traced.min(host.world.trace.len())..]
                .iter()
                .filter(|entry| matches!(entry, WorldTrace::Script { event: seen, .. } if *seen == event))
                .count()
        };
        assert_eq!(
            (
                requests(ScriptEvent::MapExit),
                requests(ScriptEvent::MapEnter)
            ),
            (1, 1),
            "{side}"
        );
        let member = host.world.get(companion).unwrap();
        assert_eq!(member.raw.elevation, 0);
        assert_eq!(
            host.world.distance(player, companion),
            1,
            "{side}: the party follows"
        );
        assert_eq!(
            crossings(&host),
            [WorldEffect::SeamlessCrossing {
                from_map: from,
                to_map: to as i32,
                side,
                displacement: displacement(&crossed),
            }]
        );
        assert!(!host.world.effects.contains(&WorldEffect::WorldMap));
        assert!(diagnostics(&host).is_empty(), "{:?}", diagnostics(&host));
        hashes.push((host.world.state_hash(), host.world.combat_hash()));
    }
    // Back on the south-west map, from its working `.SAV`: the crate is
    // where it was moved.
    let crate_ref = host.world.reference_for_id(fixture::CRATE).unwrap();
    assert_eq!(
        host.world.get(crate_ref).unwrap().raw.hex,
        Some(fixture::CRATE_HEX + 2)
    );
    let mut names: Vec<_> = host.world.persistence.maps.keys().cloned().collect();
    names.sort();
    assert_eq!(names, ["OV_NE.SAV", "OV_NW.SAV", "OV_SE.SAV", "OV_SW.SAV"]);
    let files = host
        .slot_image(&SaveInfo::default())
        .unwrap()
        .files()
        .to_vec();
    LoopRun {
        hashes,
        files,
        prefetched,
    }
}

/// SPEC-025 vector C1 and §5.4: the loop crosses seamlessly each time, and
/// the hashes and the save are bit-identical with prefetching on and off.
#[test]
fn spec025_c1_the_loop_crosses_seamlessly_and_prefetching_changes_nothing() {
    let off = run_loop(false);
    let on = run_loop(true);
    assert_eq!(on.prefetched, 8);
    assert_eq!(off.prefetched, 0);
    assert_eq!(off.hashes.len(), 8);
    assert_eq!(on.hashes, off.hashes);
    assert_eq!(
        on.files.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        off.files.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    assert!(on.files.iter().any(|(name, _)| name == "SAVE.DAT"));
    assert!(on.files == off.files, "the slot files are identical");
}

/// SPEC-025 §3.1 and vector C2: a grid in combat ends combat and waits,
/// as a vanilla grid does; the crossing it requested is still seamless
/// once combat is over.
#[test]
fn spec025_c2_combat_waits_as_for_a_vanilla_grid() {
    let dir = corpus(false, "");
    let mut host = overland_host(dir.path());
    let player = host.world.player;
    host.world.combat = true;
    let departing = LOOP[0].0;
    host.world.move_object(player, departing, 0, false).unwrap();
    assert!(
        host.world.combat_state.flags & crate::critical::state::END_REQUESTED != 0,
        "the request asks combat to end"
    );
    assert!(!host.process_transition().unwrap(), "it waits");
    assert!(host.world.pending_transition.is_some());
    assert_eq!(host.world.map.header.map_number, fixture::SOUTH_WEST as i32);
    host.world.combat = false;
    host.world.effects.clear();
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.map.header.map_number, fixture::NORTH_WEST as i32);
    assert_eq!(player_hex(&host), LOOP[0].3);
    assert_eq!(crossings(&host).len(), 1);
}

/// SPEC-025 §3.1 and vector C3: transitions not made by a grid under the
/// player are ordinary, even to an edge's destination with a grid's own
/// values: a script's `load_map` and an elevator both request theirs.
#[test]
fn spec025_c3_requested_transitions_are_never_seamless() {
    let dir = corpus(false, "");
    let mut host = overland_host(dir.path());
    let player = host.world.player;
    // An elevator's request (SPEC-013 §3.23): a hex and facing 2.
    // A grid's own values too: hex 0 keeps the entrance.
    for (hex, requested, arrival, orientation) in [
        (fixture::ENTRY + 5, 2, fixture::ENTRY + 5, 2),
        (
            0,
            fixture::GRID_FACING,
            fixture::ENTRY,
            fixture::GRID_FACING as u8,
        ),
        (-1, -1, fixture::ENTRY, 0),
    ] {
        host.load_map("maps/ov_sw.map").unwrap();
        host.world.effects.clear();
        host.request_transition(Transition {
            map: fixture::NORTH_WEST as i32,
            elevation: if hex == -1 { -1 } else { 0 },
            hex,
            facing: requested,
        });
        assert!(host.process_transition().unwrap());
        assert_eq!(host.world.map.header.map_number, fixture::NORTH_WEST as i32);
        assert_eq!((player_hex(&host), facing(&host)), (arrival, orientation));
        assert!(crossings(&host).is_empty(), "hex {hex}");
    }
    // A script's request made after a grid's replaces it, and is not
    // seamless either.
    host.load_map("maps/ov_sw.map").unwrap();
    host.world.effects.clear();
    host.world.move_object(player, LOOP[0].0, 0, false).unwrap();
    assert!(host.world.grid_request.is_some());
    let grid = host.world.pending_transition.unwrap();
    host.request_transition(grid);
    assert!(host.world.grid_request.is_none());
    assert!(host.process_transition().unwrap());
    assert_eq!(player_hex(&host), fixture::ENTRY);
    assert!(crossings(&host).is_empty());
}

/// SPEC-025 §3.1: a grid on a map with edges that leads to a map no edge
/// row of this map names is an ordinary transition: hex 0 keeps the
/// entrance, and the grid's facing applies.
#[test]
fn spec025_a_grid_without_a_matching_row_is_ordinary() {
    let dir = corpus(false, "");
    let mut host = overland_host(dir.path());
    host.load_map("maps/ov_se.map").unwrap();
    host.world.effects.clear();
    let player = host.world.player;
    host.world
        .move_object(player, fixture::PLAIN_GRID_HEX, 0, false)
        .unwrap();
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.map.header.map_number, fixture::NORTH_WEST as i32);
    assert_eq!(
        (player_hex(&host), facing(&host)),
        (fixture::ENTRY, fixture::GRID_FACING as u8)
    );
    assert!(crossings(&host).is_empty());
}

/// SPEC-025 §3.3 and vector C4: with no free hex within 4 of the arrival
/// point, the crossing uses the map's entrance and says so once; the
/// facing is still kept.
#[test]
fn spec025_c4_the_snap_falls_back_to_the_entrance() {
    let dir = corpus(true, "");
    let mut host = overland_host(dir.path());
    let player = host.world.player;
    host.world.effects.clear();
    host.world.move_object(player, LOOP[0].0, 0, false).unwrap();
    host.world.get_mut(player).unwrap().raw.orientation = 3;
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.map.header.map_number, fixture::NORTH_WEST as i32);
    assert_eq!((player_hex(&host), facing(&host)), (fixture::ENTRY, 3));
    let notes: Vec<_> = diagnostics(&host)
        .into_iter()
        .filter(|text| text.contains("no free hex"))
        .collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(crossings(&host).len(), 1);
    // A free hex in the last ring is still found: open one.
    let dir = corpus(true, "");
    let mut host = overland_host(dir.path());
    let target = arrival_hex(
        &SeamlessEdge {
            side: EdgeSide::North,
            ..SeamlessEdge::default()
        },
        LOOP[0].0,
    )
    .unwrap();
    let last = *snap_order(target).last().unwrap();
    host.load_map("maps/ov_nw.map").unwrap();
    let wall = host
        .world
        .iter()
        .find(|(_, object)| object.raw.hex == Some(last) && object.raw.pid >> 24 == 3)
        .map(|(reference, _)| reference)
        .unwrap();
    host.world.move_object(wall, hex(10, 10), 0, false).unwrap();
    host.load_map("maps/ov_sw.map").unwrap();
    host.world.effects.clear();
    let player = host.world.player;
    host.world.move_object(player, LOOP[0].0, 0, false).unwrap();
    assert!(host.process_transition().unwrap());
    assert_eq!(player_hex(&host), last);
    assert!(
        diagnostics(&host)
            .iter()
            .all(|text| !text.contains("no free hex"))
    );
}

/// SPEC-025 §2.2 and vector M5: a row whose map this session cannot load
/// is one diagnostic at setup and is ignored.
#[test]
fn spec025_m5_an_unresolvable_row_is_diagnosed_and_ignored() {
    let extra = "\n[[seamless_edges]]\nfrom_map = 702\nfrom_elevation = 0\nside = \"west\"\n\
                 to_map = 9999\nto_elevation = 0\n\
                 \n[[seamless_edges]]\nfrom_map = 702\nfrom_elevation = 0\nside = \"south\"\n\
                 to_map = 0\nto_elevation = 0\n";
    let dir = corpus(false, extra);
    let mut host = overland_host(dir.path());
    let notes = diagnostics(&host);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|text| text.contains("map 9999 cannot be loaded")
                && text.contains("map 702 elevation 0 (west side)"))
    );
    assert!(
        notes
            .iter()
            .any(|text| text.contains("map 0 cannot be loaded"))
    );
    assert_eq!(
        host.edges_here()
            .iter()
            .map(|edge| edge.side)
            .collect::<Vec<_>>(),
        [EdgeSide::North, EdgeSide::East]
    );
    // Once only.
    host.world.effects.clear();
    tick(&mut host);
    assert!(diagnostics(&host).is_empty());
    assert!(!host.prefetch_map(9999));
    assert!(host.cached_map(9999).is_none());
}

/// SPEC-025 §3.1: a map without edge rows transitions exactly as before:
/// the campaign's grid gives the same arrival and the same hashes with and
/// without the overland layer mounted, and no crossing.
#[test]
fn spec025_a_map_without_edges_transitions_as_before() {
    let dir = corpus(false, "");
    let run = |layers: &[&str]| {
        let mut host = bare_host(dir.path(), layers);
        host.load_map(&campaign::start(Edition::Fallout1)).unwrap();
        tick(&mut host);
        host.world.effects.clear();
        let mut trail = vec![host.world.state_hash()];
        walk(&mut host, campaign::EXIT_HEX);
        trail.push(host.world.state_hash());
        assert_eq!(host.world.map.header.map_number, 11);
        assert!(crossings(&host).is_empty());
        let player = host.world.get(host.world.player).unwrap();
        (trail, player.raw.hex, player.raw.orientation)
    };
    let plain = run(&[]);
    let layered = run(&[fixture::LAYER]);
    assert_eq!(layered, plain);
    // Today's arrival: the grid's hex and facing.
    assert_eq!((plain.1, plain.2), (Some(campaign::ENTRY), 0));
}

fn debug(map: &vault_formats::MapFile) -> String {
    format!("{map:?}")
}

/// SPEC-025 §5 and vector P1: a prefetched map equals a fresh parse; the
/// cache holds 5 maps, least recently used out first; a virtual file or a
/// game profile change empties it; a map whose bytes changed is parsed
/// afresh; a failure is reported once.
#[test]
fn spec025_p1_the_prefetch_cache_gives_a_fresh_parse() {
    let dir = corpus(false, "");
    let assets = assets(dir.path(), &[fixture::LAYER]);
    let path = "maps/ov_nw.map";
    let fresh = assets.map(path).unwrap();
    assert!(assets.cached_map(path).is_none(), "a load caches nothing");
    assert!(assets.prefetch_map(path).unwrap());
    let cached = assets.cached_map(path).unwrap();
    assert_eq!(debug(&cached), debug(&fresh));
    let served = assets.map(path).unwrap();
    assert_eq!(debug(&served), debug(&fresh));
    assert_eq!(served.write().unwrap(), fresh.write().unwrap());
    // Capacity 5, least recently used first out.
    assert_eq!(MAP_CACHE_CAPACITY, 5);
    for stem in ["ov_ne", "ov_sw", "ov_se"] {
        assert!(assets.prefetch_map(&format!("maps/{stem}.map")).unwrap());
    }
    assert!(
        assets.cached_map("maps/ov_nw.map").is_some(),
        "now most recent"
    );
    assert!(assets.prefetch_map("maps/campa.map").unwrap());
    assert!(assets.prefetch_map("maps/campb.map").unwrap());
    assert!(
        assets.cached_map("maps/ov_ne.map").is_none(),
        "the oldest left"
    );
    assert!(assets.cached_map("maps/ov_nw.map").is_some());
    // A failure is an error once, then not retried.
    assert!(assets.prefetch_map("maps/absent.map").is_err());
    assert!(!assets.prefetch_map("maps/absent.map").unwrap());
    // A virtual file empties the cache.
    assets.set_virtual_file("maps/other.txt", Some(b"x".to_vec()));
    assert!(assets.cached_map("maps/ov_nw.map").is_none());
    assert!(
        assets.prefetch_map("maps/absent.map").is_err(),
        "failures go too"
    );
    // A changed map is parsed afresh even while an older parse is held.
    assert!(assets.prefetch_map(path).unwrap());
    let mut changed = std::fs::read(dir.path().join(fixture::LAYER).join(path)).unwrap();
    vault_fixtures::world::word(&mut changed, 20, fixture::ENTRY + 1);
    std::fs::write(dir.path().join(fixture::LAYER).join(path), &changed).unwrap();
    assert_eq!(
        assets.map(path).unwrap().header.entry_hex,
        fixture::ENTRY + 1
    );
    // A game profile change empties it.
    assert!(assets.prefetch_map("maps/campa.map").unwrap());
    assets.set_game_profile(crate::GameProfile::Fallout1);
    assert!(assets.cached_map("maps/campa.map").is_some(), "no change");
    assets.set_game_profile(crate::GameProfile::Fallout2);
    assert!(assets.cached_map("maps/campa.map").is_none());
}

/// SPEC-025 §6 and vector H1: a layer registering 1,200 maps (66 to 1265,
/// stems of at most 8 bytes) builds; a transition reaches the highest map;
/// a save and load through a slot folder restores it.
#[test]
fn spec025_h1_twelve_hundred_registered_maps() {
    let dir = tempfile::tempdir().unwrap();
    vault_fixtures::state::write_corpus(dir.path());
    fixture::write_many_maps(dir.path(), 1200);
    let mut host = bare_host(dir.path(), &[fixture::MANY_LAYER]);
    let registry = host.assets.registry();
    assert_eq!(registry.maps.len(), 1200);
    assert_eq!(registry.maps.keys().next_back(), Some(&1265));
    assert_eq!(
        host.assets.map_path(1265).as_deref(),
        Some("maps/m1265.map")
    );
    assert_eq!(host.assets.map_index(b"M1265.SAV"), Some(1265));
    host.load_map("maps/m66.map").unwrap();
    tick(&mut host);
    assert!(diagnostics(&host).is_empty(), "{:?}", diagnostics(&host));
    assert_eq!(host.world.map.header.map_number, 66);
    host.request_transition(Transition {
        map: 1265,
        elevation: 0,
        hex: 20500,
        facing: 1,
    });
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.map.header.map_number, 1265);
    assert_eq!(player_hex(&host), 20500);
    let slot = tempfile::tempdir().unwrap();
    host.save_game_in(slot.path(), &SaveInfo::default())
        .unwrap();
    for file in ["SAVE.DAT", "M66.SAV", "M1265.SAV"] {
        assert!(slot.path().join(file).is_file(), "{file}");
    }
    let mut loaded = bare_host(dir.path(), &[fixture::MANY_LAYER]);
    loaded.load_game_from(slot.path()).unwrap();
    assert_eq!(loaded.world.map.header.map_number, 1265);
    assert_eq!(
        loaded.world.persistence.current_map.as_deref(),
        Some("M1265.SAV")
    );
    assert_eq!(player_hex(&loaded), 20500);
    // A load of the load hashes the same.
    let again = tempfile::tempdir().unwrap();
    loaded
        .save_game_in(again.path(), &SaveInfo::default())
        .unwrap();
    let mut third = bare_host(dir.path(), &[fixture::MANY_LAYER]);
    third.load_game_from(again.path()).unwrap();
    assert_eq!(third.world.state_hash(), loaded.world.state_hash());
}

/// SPEC-025 §6.2 and vector H2: a registered map whose file stem is
/// longer than 8 bytes still loads, with one diagnostic at setup naming
/// the row; a save on it fails as before.
#[test]
fn spec025_h2_a_long_map_stem_is_diagnosed_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    vault_fixtures::state::write_corpus(dir.path());
    let layer = dir.path().join("mods/long");
    std::fs::create_dir_all(layer.join("maps")).unwrap();
    std::fs::write(
        layer.join("maps/longname1.map"),
        fixture::overland_map("LONGNAME1.MAP", 66, 0, &[]),
    )
    .unwrap();
    std::fs::write(
        layer.join("vault-mod.toml"),
        "name = \"Long\"\n\n[[maps]]\nfile = \"longname1.map\"\nnumber = 66\n",
    )
    .unwrap();
    let mut host = bare_host(dir.path(), &["mods/long"]);
    host.load_map("maps/longname1.map").unwrap();
    tick(&mut host);
    let notes = diagnostics(&host);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("mod map 66 (maps/longname1.map)"),
        "{notes:?}"
    );
    assert_eq!(host.world.map.header.map_number, 66);
    let slot = tempfile::tempdir().unwrap();
    assert!(
        host.save_game_in(slot.path(), &SaveInfo::default())
            .is_err()
    );
    // An 8-byte stem is fine.
    let dir = tempfile::tempdir().unwrap();
    vault_fixtures::state::write_corpus(dir.path());
    fixture::write_many_maps(dir.path(), 1);
    let mut host = bare_host(dir.path(), &[fixture::MANY_LAYER]);
    tick(&mut host);
    assert!(diagnostics(&host).is_empty());
}

/// SPEC-025 §6: a slot folder is read once per save, and a save still
/// keeps the spelling the folder's files have (SPEC-023 §3.8 rule 4).
#[test]
fn spec025_a_save_keeps_the_folders_spellings() {
    let dir = tempfile::tempdir().unwrap();
    vault_fixtures::state::write_corpus(dir.path());
    fixture::write_many_maps(dir.path(), 1);
    let mut host = bare_host(dir.path(), &[fixture::MANY_LAYER]);
    host.load_map("maps/m66.map").unwrap();
    let slot = tempfile::tempdir().unwrap();
    host.save_game_in(slot.path(), &SaveInfo::default())
        .unwrap();
    for (from, to) in [
        ("SAVE.DAT", "save.dat"),
        ("AUTOMAP.SAV", "Automap.sav"),
        ("M66.SAV", "m66.sav"),
    ] {
        std::fs::rename(slot.path().join(from), slot.path().join(to)).unwrap();
    }
    let player = host.world.player;
    host.world.move_object(player, 20500, 0, false).unwrap();
    host.save_game_in(slot.path(), &SaveInfo::default())
        .unwrap();
    let mut names: Vec<String> = std::fs::read_dir(slot.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["Automap.sav", "m66.sav", "save.dat"]);
    let mut loaded = bare_host(dir.path(), &[fixture::MANY_LAYER]);
    loaded.load_game_from(slot.path()).unwrap();
    assert_eq!(player_hex(&loaded), 20500);
}

/// SPEC-025 §5.2: a failed prefetch returns false and writes nothing to
/// the world: its diagnostics are on-screen text, so frames would differ
/// with prefetching on and off. The caller reports it.
#[test]
fn spec025_p2_a_failed_prefetch_leaves_the_world_untouched() {
    let dir = corpus(false, "");
    std::fs::write(
        dir.path().join(fixture::LAYER).join("maps/ov_ne.map"),
        b"not a map",
    )
    .unwrap();
    let mut host = overland_host(dir.path());
    host.world.effects.clear();
    let hash = host.world.state_hash();
    assert!(!host.prefetch_map(fixture::NORTH_EAST as i32));
    assert!(
        !host.prefetch_map(fixture::NORTH_EAST as i32),
        "not retried"
    );
    assert!(!host.prefetch_map(9999));
    assert!(host.world.effects.is_empty(), "{:?}", host.world.effects);
    assert_eq!(host.world.state_hash(), hash);
    assert!(host.cached_map(fixture::NORTH_EAST as i32).is_none());
    // A good neighbour still prefetches.
    assert!(host.prefetch_map(fixture::NORTH_WEST as i32));
    assert!(host.world.effects.is_empty());
}
