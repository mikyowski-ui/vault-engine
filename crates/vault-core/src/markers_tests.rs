//! SPEC-024a Revision 12 §7.9: `mod_request_map_update` (SPEC-006's step 9
//! broadcast on request), `mod_critter_heal_injury`, and the objective
//! markers with their SPEC-021 Revision 9 `MARK` part.
use crate::fixture_state as fixture;
use crate::{
    CharacterSheet, ObjectRef, ScriptEvent, WorldHost, WorldState,
    critical::effect,
    markers::{
        MARKER_LIMIT, MOD_CRITTER_HEAL_INJURY, MOD_MARKER_CLEAR, MOD_MARKER_SET,
        MOD_REQUEST_MAP_UPDATE, Marker, parse_table, write_table,
    },
    queue::EventKind,
    spec024_tests::{
        Op::{self, I, S, W},
        diagnostics, run_as,
    },
    state_hash::{MARKER_TAG, MarkerRecord},
    test_support::{TestAssets as Assets, count, gvar, npc_prototype, record, requested, stream},
    world::{empty_map, object_record},
};
use vault_formats::{MapFile, map::ScriptPrefix, pro::BasicFlags};
use vault_vm::{IntProgram, WordSet};

fn mods() -> WordSet {
    WordSet::FALLOUT2.with_mods(true)
}
/// A program of returning `procedures`, loaded with manifest scripting.
fn program(procedures: &[(&[u8], Vec<u8>)]) -> IntProgram {
    let procedures: Vec<(&[u8], Vec<u8>)> = procedures
        .iter()
        .map(|(name, body)| (*name, fixture::returning(body.clone())))
        .collect();
    IntProgram::parse_in(&fixture::program(&[], &procedures), &mods(), false).unwrap()
}
/// `gvar[index] = mod_request_map_update()`.
fn request_into(index: i32) -> Vec<u8> {
    [
        fixture::push(index),
        fixture::instruction(MOD_REQUEST_MAP_UPDATE),
        fixture::instruction(0x80c6),
    ]
    .concat()
}
/// A map whose map script is file 0, with one critter of file 1 per hex.
fn map(critters: &[i32]) -> MapFile {
    let mut map = empty_map();
    map.header.script_reference = 1;
    let mut records = Vec::new();
    for (index, hex) in critters.iter().enumerate() {
        let id = 0x0400_0001 + index as u32;
        let mut object = object_record(0x0100_0001, index as u32 + 1);
        object.hex = Some(*hex);
        object.script_id = id as i32;
        map.objects.elevations[0].push(object);
        records.push(record(id, 1, ScriptPrefix::None));
    }
    map.scripts[4] = stream(records);
    map
}
/// Script files: 0, the map script: `map_update_p_proc` counts gvar 10
/// and, with `again`, asks for another update into gvar 12; 1, the
/// critters': `map_update_p_proc` counts gvar 11. Every path loads `map`.
fn host(map: MapFile, again: bool) -> WorldHost<Assets> {
    let mut world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    world.gvars = Some(vec![0; 16]);
    world.drop_player_script();
    let mut update = count(10);
    if again {
        update.extend(request_into(12));
    }
    let mut assets = Assets {
        any_map: Some(map),
        ..Assets::default()
    }
    .with_program(
        "mapscr.int",
        program(&[(b"start", Vec::new()), (b"map_update_p_proc", update)]),
    )
    .with_program(
        "npc.int",
        program(&[(b"start", Vec::new()), (b"map_update_p_proc", count(11))]),
    );
    assets.by_type.insert(1, npc_prototype());
    WorldHost::new(world, assets)
}
fn words(host: &mut WorldHost<Assets>, ops: &[Op]) -> Vec<i32> {
    run_as(host, ops, &mods(), 60).ints()
}
fn request(host: &mut WorldHost<Assets>) -> i32 {
    words(host, &[W(MOD_REQUEST_MAP_UPDATE)])[0]
}
fn loaded(critters: &[i32], again: bool) -> WorldHost<Assets> {
    let mut host = host(map(critters), again);
    host.load_map("maps/synth.map").unwrap();
    host.world.trace.clear();
    host
}

#[test]
fn spec024a_rev12_map_update_pushes_zero_with_no_map_loaded() {
    let mut host = host(map(&[]), false);
    assert!(!host.world.map_loaded());
    assert_eq!(request(&mut host), 0);
    assert!(!host.map_update_pending());
    assert!(diagnostics(&mut host).is_empty());
}

#[test]
fn spec024a_rev12_two_requests_run_one_broadcast_map_script_first() {
    let mut host = loaded(&[20100, 20102], false);
    let map_script = host.world.map_script.unwrap();
    let before = (gvar(&host, 10), gvar(&host, 11));
    // Outside a frame (as from session setup or a dialogue reply): both
    // requests are taken, nothing runs yet.
    assert_eq!(request(&mut host), 1);
    assert_eq!(request(&mut host), 1);
    assert!(host.map_update_pending());
    assert!(requested(&host, ScriptEvent::MapUpdate).is_empty());
    // The next frame starts with one broadcast: the map script, then the
    // critters in stored order.
    host.tick(1000).unwrap();
    assert_eq!(
        requested(&host, ScriptEvent::MapUpdate),
        [map_script, 0x0400_0001, 0x0400_0002]
    );
    assert_eq!(gvar(&host, 10), before.0 + 1);
    assert_eq!(gvar(&host, 11), before.1 + 2);
    assert!(!host.map_update_pending());
    // Served once: the next frame runs none.
    host.world.trace.clear();
    host.tick(1001).unwrap();
    assert!(requested(&host, ScriptEvent::MapUpdate).is_empty());
}

#[test]
fn spec024a_rev12_a_request_inside_the_broadcast_waits_for_the_next_frame() {
    let mut host = loaded(&[20100], true);
    let map_script = host.world.map_script.unwrap();
    // The load's own step 9 asked again from inside its broadcast: that
    // broadcast did not re-enter, and one waits.
    assert_eq!(gvar(&host, 12), 1);
    assert!(host.map_update_pending());
    let counted = gvar(&host, 10);
    host.tick(1000).unwrap();
    // One broadcast this frame, whose map script asked once more.
    assert_eq!(
        requested(&host, ScriptEvent::MapUpdate),
        [map_script, 0x0400_0001]
    );
    assert_eq!(gvar(&host, 10), counted + 1);
    assert!(host.map_update_pending());
    // And one per frame after that, never two in one frame.
    host.world.trace.clear();
    host.tick(1001).unwrap();
    assert_eq!(requested(&host, ScriptEvent::MapUpdate).len(), 2);
}

#[test]
fn spec024a_rev12_the_scheduled_event_is_not_moved() {
    let mut host = loaded(&[20100], false);
    let scheduled = |host: &WorldHost<Assets>| {
        host.world
            .queue
            .events()
            .filter(|event| event.kind == EventKind::MapUpdate)
            .map(|event| event.due)
            .collect::<Vec<_>>()
    };
    let due = scheduled(&host);
    let ticks = host.world.clock.ticks;
    assert_eq!(request(&mut host), 1);
    host.world.background_enabled = false;
    // Map background processing off: the request waits.
    host.tick(1000).unwrap();
    assert!(requested(&host, ScriptEvent::MapUpdate).is_empty());
    assert!(host.map_update_pending());
    host.world.background_enabled = true;
    host.tick(1001).unwrap();
    assert_eq!(requested(&host, ScriptEvent::MapUpdate).len(), 2);
    assert_eq!(scheduled(&host), due);
    assert!(host.world.clock.ticks <= ticks + 1);
}

#[test]
fn spec024a_rev12_a_map_load_drops_a_pending_request() {
    let mut host = loaded(&[20100], false);
    assert_eq!(request(&mut host), 1);
    host.load_map("maps/synth.map").unwrap();
    assert!(!host.map_update_pending());
}

/// A living critter with no script at `hex`.
fn critter(host: &mut WorldHost<Assets>, hex: i32) -> ObjectRef {
    let prototype = host.assets.by_type[&1].clone();
    let object = host.world.spawn(prototype, hex, 0).unwrap();
    host.world.get_mut(object).unwrap().raw.flags = BasicFlags(0);
    object
}
fn heal(host: &mut WorldHost<Assets>, critter: ObjectRef, mask: i32) -> i32 {
    words(
        host,
        &[I(critter as i32), I(mask), W(MOD_CRITTER_HEAL_INJURY)],
    )[0]
}
fn results(host: &WorldHost<Assets>, critter: ObjectRef) -> u32 {
    host.world.critter_state(critter).unwrap().results.0
}

#[test]
fn spec024a_rev12_heal_clears_only_the_masked_injury_bits() {
    let mut host = host(map(&[]), false);
    let guard = critter(&mut host, 20100);
    let injured = effect::CRIPPLED_LEFT_LEG
        | effect::CRIPPLED_RIGHT_ARM
        | effect::BLIND
        | effect::KNOCKED_DOWN
        | effect::ON_FIRE;
    host.world.critter_state_mut(guard).unwrap().results.0 = injured;
    // Only bits of 0x7C, and only those set, are cleared and pushed.
    assert_eq!(heal(&mut host, guard, 0x7fff_ffff & !0x40), 0x24);
    assert_eq!(
        results(&host, guard),
        effect::BLIND | effect::KNOCKED_DOWN | effect::ON_FIRE
    );
    assert_eq!(heal(&mut host, guard, 0x40 | 0x02), 0x40);
    assert_eq!(
        results(&host, guard),
        effect::KNOCKED_DOWN | effect::ON_FIRE
    );
    // Nothing left to heal: 0, no diagnostic.
    assert_eq!(heal(&mut host, guard, 0x7c), 0);
    assert!(diagnostics(&mut host).is_empty());
}

#[test]
fn spec024a_rev12_heal_refuses_null_dead_and_non_critters() {
    let mut host = host(map(&[]), false);
    let dead = critter(&mut host, 20100);
    host.world.critter_state_mut(dead).unwrap().results.0 = effect::DEAD | effect::BLIND;
    let scenery = host
        .world
        .spawn(crate::test_support::patched(2, 0, &[], &[]), 20104, 0)
        .unwrap();
    for target in [0, dead, scenery] {
        assert_eq!(heal(&mut host, target, 0x7c), 0, "{target}");
        let lines = diagnostics(&mut host);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("mod_critter_heal_injury"), "{lines:?}");
    }
    assert_eq!(results(&host, dead), effect::DEAD | effect::BLIND);
    // A failed operand pops both and pushes 0.
    let guard = critter(&mut host, 20102);
    host.world.critter_state_mut(guard).unwrap().results.0 = effect::BLIND;
    assert_eq!(
        words(
            &mut host,
            &[I(guard as i32), S(b"eyes"), W(MOD_CRITTER_HEAL_INJURY)]
        ),
        [0]
    );
    assert_eq!(diagnostics(&mut host).len(), 1);
    assert_eq!(results(&host, guard), effect::BLIND);
}

fn set(host: &mut WorldHost<Assets>, id: i32, map: i32, elevation: i32, hex: i32) -> i32 {
    words(
        host,
        &[I(id), I(map), I(elevation), I(hex), W(MOD_MARKER_SET)],
    )[0]
}
fn clear(host: &mut WorldHost<Assets>, id: i32) -> i32 {
    words(host, &[I(id), W(MOD_MARKER_CLEAR)])[0]
}

#[test]
fn spec024a_rev12_markers_set_move_clear_and_the_limit() {
    let mut host = host(map(&[]), false);
    assert_eq!(set(&mut host, -5, 7, 1, 12345), 1);
    assert_eq!(
        host.world.markers[&-5],
        Marker {
            map: 7,
            elevation: 1,
            hex: 12345
        }
    );
    // An existing id moves.
    assert_eq!(set(&mut host, -5, 8, 0, 100), 1);
    assert_eq!(host.world.markers.len(), 1);
    assert_eq!(host.world.markers[&-5].map, 8);
    assert!(diagnostics(&mut host).is_empty());
    // Refusals, each with one diagnostic and nothing changed.
    for (map, elevation, hex) in [
        (66, 0, 0),
        (-1, 0, 0),
        (7, 3, 0),
        (7, -1, 0),
        (7, 0, 40000),
        (7, 0, -1),
    ] {
        assert_eq!(set(&mut host, 9, map, elevation, hex), 0);
        let lines = diagnostics(&mut host);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("mod_marker_set"), "{lines:?}");
    }
    assert_eq!(host.world.markers.len(), 1);
    // The limit: 32 ids, then a new id is refused but a known one moves.
    for id in 0..MARKER_LIMIT as i32 - 1 {
        assert_eq!(set(&mut host, id, 0, 0, id), 1);
    }
    assert_eq!(host.world.markers.len(), MARKER_LIMIT);
    assert_eq!(set(&mut host, 1000, 0, 0, 0), 0);
    assert_eq!(diagnostics(&mut host).len(), 1);
    assert_eq!(set(&mut host, 3, 1, 2, 39999), 1);
    // Clear: 1 for a marker, 0 for none.
    assert_eq!(clear(&mut host, -5), 1);
    assert_eq!(clear(&mut host, -5), 0);
    assert_eq!(host.world.markers.len(), MARKER_LIMIT - 1);
    assert_eq!(set(&mut host, 1000, 0, 0, 0), 1);
    // A failed operand.
    assert_eq!(
        words(&mut host, &[I(1), S(b"map"), I(0), I(0), W(MOD_MARKER_SET)]),
        [0]
    );
    assert_eq!(diagnostics(&mut host).len(), 1);
    assert_eq!(words(&mut host, &[S(b"x"), W(MOD_MARKER_CLEAR)]), [0]);
    assert_eq!(diagnostics(&mut host).len(), 1);
}

#[test]
fn spec024a_rev12_the_words_load_only_with_manifest_scripting() {
    let load = |word: u16, words: &WordSet| {
        let body = fixture::returning(fixture::instruction(word));
        IntProgram::parse_in(&fixture::program(&[], &[(b"start", body)]), words, false).is_ok()
    };
    for set in [WordSet::FALLOUT1, WordSet::FALLOUT2] {
        for word in MOD_REQUEST_MAP_UPDATE..=MOD_MARKER_CLEAR {
            assert!(!load(word, &set), "{word:#06x}");
            assert!(load(word, &set.clone().with_mods(true)), "{word:#06x}");
        }
        assert!(!load(0x8315, &set.clone().with_mods(true)));
    }
}

#[test]
fn spec024a_rev12_the_table_round_trips_and_rejects_bad_lines() {
    let mut markers = crate::markers::Markers::new();
    assert_eq!(write_table(&markers), "");
    markers.insert(
        -2,
        Marker {
            map: 7,
            elevation: 2,
            hex: 39999,
        },
    );
    markers.insert(
        4,
        Marker {
            map: 0,
            elevation: 0,
            hex: 0,
        },
    );
    let text = write_table(&markers);
    assert_eq!(
        text,
        "[objective_markers]\n\"-2\" = \"7:2:39999\"\n\"4\" = \"0:0:0\"\n"
    );
    let sidecar = format!("[sleeping]\n\"SYNTH.SAV:3\" = 16777217\n{text}");
    assert_eq!(parse_table(&sidecar).unwrap(), markers);
    assert!(crate::companion::parse_sidecar(&sidecar).is_ok());
    for bad in [
        "\"1\" = \"7:3:0\"",
        "\"1\" = \"7:0:40000\"",
        "\"1\" = \"7:0\"",
        "1 = \"7:0:0\"",
        "\"x\" = \"7:0:0\"",
    ] {
        let text = format!("[objective_markers]\n{bad}\n");
        assert!(parse_table(&text).is_err(), "{bad}");
    }
}

#[test]
fn spec021_rev9_the_markers_part_is_written_only_while_one_exists() {
    let mut host = host(map(&[]), false);
    let hash = host.world.state_hash();
    let combat = host.world.combat_hash();
    let bytes = host.world.state_snapshot().canonical_bytes();
    assert!(host.world.state_snapshot().markers.is_empty());
    assert_eq!(set(&mut host, 3, 7, 1, 513), 1);
    let snapshot = host.world.state_snapshot();
    assert_eq!(
        snapshot.markers,
        [MarkerRecord {
            id: 3,
            map: 7,
            elevation: 1,
            hex: 513
        }]
    );
    let mut expected = bytes.clone();
    expected.extend(MARKER_TAG);
    expected.extend(1_u32.to_le_bytes());
    for value in [3_i32, 7, 1, 513] {
        expected.extend(value.to_le_bytes());
    }
    assert_eq!(snapshot.canonical_bytes(), expected);
    assert_ne!(host.world.state_hash(), hash);
    assert_eq!(host.world.combat_hash(), combat);
    assert_eq!(clear(&mut host, 3), 1);
    assert_eq!(host.world.state_hash(), hash);
    assert_eq!(host.world.state_snapshot().canonical_bytes(), bytes);
}

#[test]
fn spec024a_rev12_an_unseen_map_shows_on_the_world_map_only_under_fallout1() {
    let mut host = loaded(&[], false);
    host.world.map.header.map_number = 7;
    // Map 7 is loaded (seen); map 8 has never been left (unseen).
    assert_eq!(set(&mut host, 1, 7, 0, 20100), 1);
    assert_eq!(set(&mut host, 2, 8, 0, 20200), 1);
    assert_eq!(set(&mut host, 3, 7, 1, 20300), 1);
    assert_eq!(host.world.automap_markers(7, 0), [20100]);
    assert_eq!(host.world.automap_markers(7, 1), [20300]);
    assert!(host.world.automap_markers(8, 0).is_empty());
    let tables = host.world.rules.tables();
    let place = |map: i32| {
        let [column, row] = tables.towns[tables.map_town(map) as usize].cell;
        [column as i32 * 50 + 25, row as i32 * 50 + 25]
    };
    let mut places = vec![place(7), place(8)];
    places.sort_unstable();
    places.dedup();
    assert_eq!(host.world.world_map_markers(), places);
    // Once its working copy exists, map 8 is seen.
    let name = crate::persistence::working_map_name(8, None).unwrap();
    host.world.persistence.maps.insert(name, Vec::new());
    assert_eq!(host.world.automap_markers(8, 0), [20200]);
}

#[test]
fn spec024a_rev12_fallout2_places_a_marker_on_the_area_holding_its_map() {
    let mut host = host(map(&[]), false);
    let tables = crate::spec017_tests::tables();
    host.world.fallout2 = Some(Box::new(crate::fallout2::Fallout2World::new_game(
        tables, -1,
    )));
    // Area 1 holds maps 3 and 4; map 5 is in no area; map 10 is unknown.
    assert_eq!(set(&mut host, 1, 3, 0, 100), 1);
    assert_eq!(set(&mut host, 2, 4, 1, 200), 1);
    assert_eq!(set(&mut host, 3, 5, 0, 300), 1);
    assert_eq!(set(&mut host, 4, 10, 0, 300), 0);
    assert_eq!(diagnostics(&mut host).len(), 1);
    let area = host.world.fallout2.as_ref().unwrap().areas[1].position;
    assert_eq!(host.world.world_map_markers(), [area]);
    // Map 3 is unvisited: no automap marker until its visited flag is set.
    assert!(host.world.automap_markers(3, 0).is_empty());
    host.world.fallout2.as_mut().unwrap().map_flags[3] = 0x01;
    assert!(host.world.automap_markers(3, 0).is_empty());
    host.world.fallout2.as_mut().unwrap().map_flags[3] = 0x03;
    assert_eq!(host.world.automap_markers(3, 0), [100]);
}
