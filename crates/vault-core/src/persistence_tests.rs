//! SPEC-008 §2.4/§2.9/§3.3: working saved maps, automap capture, and
//! save-slot round trips through the synthetic world corpus.
use crate::{
    CharacterSheet, Perk, WorldHost, WorldState,
    assets::{VfsWorldAssets, WorldAssets},
    combat_state::{CombatProgress, NoAi},
    fixture_state as fixture,
    host_save::{SaveInfo, slot_directory},
    queue::EventKind,
    test_support::dir_assets,
};
use std::{fs, path::Path, sync::Arc};
use vault_formats::{MapFile, ParseError, map::ObjectState, pro::BasicFlags, savegame::SaveHeader};

/// The interactive fixture map as a fresh stream whose header names it
/// `<NAME>.MAP` (SPEC-008 §3.10 assigns the number from that name), with
/// the given map script reference and map-number word.
fn fixture_map(name: &str, script: i32, number: i32) -> Vec<u8> {
    let mut map = fixture::interactive_map();
    let header = format!("{}.MAP", name.to_ascii_uppercase());
    map[4..20].fill(0);
    map[4..4 + header.len()].copy_from_slice(header.as_bytes());
    fixture::world::word(&mut map, 0x24, script);
    fixture::world::word(&mut map, 0x28, 0);
    fixture::world::word(&mut map, 0x34, number);
    map
}
/// The corpus `map.msg` (SPEC-008 §3.10): the 66 table names, with the
/// synthetic maps standing in for the overridden numbers.
fn write_map_msg(dir: &Path, overrides: &[(i32, &str)]) {
    let text: String = crate::worldmap::MAP_TABLE
        .iter()
        .enumerate()
        .map(|(number, entry)| {
            let name = overrides
                .iter()
                .find(|(over, _)| *over == number as i32)
                .map_or(entry.name, |(_, name)| name);
            format!("{{{number}}}{{}}{{{name}}}\n")
        })
        .collect();
    fs::write(dir.join("text/english/game/map.msg"), text).unwrap();
}
/// The interactive fixture map as fresh `synth.map` (map script, number 7)
/// and `second.map` (no map script, number 8), both with 8.3 names that
/// `map.msg` lists under those numbers (19 and 36 are reserved for the
/// desert and broken maps some tests add).
fn corpus() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fixture::write_corpus(dir.path());
    for (name, script, number) in [("synth", 1, 7), ("second", 0, 8)] {
        fs::write(
            dir.path().join(format!("maps/{name}.map")),
            fixture_map(name, script, number),
        )
        .unwrap();
    }
    write_map_msg(
        dir.path(),
        &[
            (7, "SYNTH.MAP"),
            (8, "SECOND.MAP"),
            (19, "DESERT.MAP"),
            (36, "BROKEN.MAP"),
        ],
    );
    dir
}
fn host(dir: &Path) -> WorldHost<VfsWorldAssets> {
    let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let mut host = WorldHost::new(world, dir_assets(dir));
    host.load_campaign().unwrap();
    host
}
fn parse_saved(host: &WorldHost<VfsWorldAssets>, name: &str) -> MapFile {
    let lookup = |pid| {
        host.assets
            .prototype(pid)
            .map(|p| p.info())
            .map_err(|error| ParseError {
                format: "PRO",
                offset: 0,
                message: error.to_string(),
            })
    };
    MapFile::parse(&host.world.persistence.maps[name], &lookup).unwrap()
}
fn queue_summary(host: &WorldHost<VfsWorldAssets>) -> Vec<(u64, i32, i64, EventKind)> {
    host.world
        .queue
        .events()
        .map(|event| {
            let owner = host
                .world
                .get(event.object)
                .map_or(-2, |o| i64::from(o.raw.id));
            (event.due, event.kind.type_number(), owner, event.kind)
        })
        .collect()
}
/// Fixture objects by prototype and hex (identities shift on import when
/// they collide with the player's).
fn find(host: &WorldHost<VfsWorldAssets>, pid: u32, hex: Option<i32>) -> crate::ObjectRef {
    host.world
        .iter()
        .find(|(_, o)| o.raw.pid == pid && (hex.is_none() || o.raw.hex == hex))
        .map(|(reference, _)| reference)
        .unwrap()
}
const ITEM: u32 = 0x0000_0001;
const CRITTER: u32 = 0x0100_0001;
const SCENERY: u32 = 0x0200_0001;
const WALL: u32 = 0x0300_0001;

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn spec008_left_maps_join_the_working_saved_set_with_automap_capture() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    assert_eq!(
        host.world.persistence.current_map.as_deref(),
        Some("SYNTH.SAV")
    );
    assert_eq!(host.world.mvars, [4, -1], "fresh maps take the .GAM values");
    host.world.mvars[0] = 99;
    let wall = find(&host, WALL, None);
    host.world.get_mut(wall).unwrap().raw.flags.0 |= BasicFlags::SEEN.0;
    let scenery = find(&host, SCENERY, None);
    let scenery_id = host.world.get(scenery).unwrap().raw.id;
    host.world.move_object(scenery, 20500, 0, false).unwrap();
    host.world.clock.set(5000);
    host.load_map("maps/second.map").unwrap();

    let saved = parse_saved(&host, "SYNTH.SAV");
    assert_eq!(saved.header.flags.0 & 1, 1, "saved-state bit");
    assert_eq!(saved.header.last_visit, 5000);
    assert_eq!(saved.mvars, [99, -1]);
    // Placed map objects only: no player, no hidden temporary script owner.
    assert_eq!(saved.objects.total, 5);
    let moved = saved.objects.elevations[0]
        .iter()
        .find(|object| object.id == scenery_id)
        .unwrap();
    assert_eq!(moved.hex, Some(20500));
    // The critter script persists; the per-load map script does not.
    assert_eq!(saved.scripts[4].active().count(), 1);
    assert_eq!(saved.scripts[0].active().count(), 0);
    // Seen wall at 20101: X = 99, byte 24 + 50 x 100, shift 0.
    let raster = host
        .world
        .persistence
        .automap
        .raster(7, 0)
        .unwrap()
        .unwrap();
    assert_eq!(raster[5024] & 3, 1);
    assert_eq!(raster.iter().filter(|byte| **byte != 0).count(), 1);
    // SPEC-014 §3.35: leaving captures only the player's elevation.
    assert!(
        host.world
            .persistence
            .automap
            .raster(7, 1)
            .unwrap()
            .is_none()
    );

    // Returning restores from the working save: embedded values are kept.
    host.load_map("maps/synth.map").unwrap();
    assert!(host.world.persistence.maps.contains_key("SECOND.SAV"));
    assert_eq!(host.world.mvars, [99, -1]);
    let scenery = host.world.reference_for_id(scenery_id).unwrap();
    assert_eq!(host.world.get(scenery).unwrap().raw.pid, SCENERY);
    assert_eq!(host.world.get(scenery).unwrap().raw.hex, Some(20500));
    let system = host.world.scripts.keys().filter(|sid| **sid >> 24 == 0);
    assert_eq!(system.count(), 1, "one map script after re-entry");
    assert!(host.world.scripts.contains_key(&0x0400_0001));
}

#[test]
fn spec014_loading_a_save_keeps_the_program_run_preferences() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    host.world.verbose_combat_messages = false;
    host.world.combat_speed = 30;
    host.world.player_speedup = true;
    host.world.target_highlight = 1;
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    host.load_game(root.path(), 1).unwrap();
    // `fallout.cfg` preferences the world reads are not in the save: the
    // reset before a restore keeps them.
    assert!(!host.world.verbose_combat_messages);
    assert_eq!(host.world.combat_speed, 30);
    assert!(host.world.player_speedup);
    assert_eq!(host.world.target_highlight, 1);
}

#[test]
fn spec009_loading_a_save_keeps_the_combat_ai_tables() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let keys = [
        "packet_num=0",
        "max_dist=8",
        "min_to_hit=40",
        "min_hp=0",
        "aggression=0",
        "hurt_too_much=",
        "secondary_freq=4",
        "called_freq=3",
        "font=101",
        "color=145",
        "outline_color=-1",
        "chance=100",
        "run_start=1000",
        "move_start=1010",
        "attack_start=1020",
        "miss_start=1030",
        "hit_head_start=1040",
        "hit_left_arm_start=1050",
        "hit_right_arm_start=1060",
        "hit_torso_start=1070",
        "hit_right_leg_start=1080",
        "hit_left_leg_start=1090",
        "hit_eyes_start=1100",
        "hit_groin_start=1110",
        "last_msg=1119",
    ];
    let text = format!("[Guard]\r\n{}\r\n", keys.join("\r\n"));
    let packets = Arc::new(vault_formats::ai::Packets::parse(text.as_bytes()).unwrap());
    host.world.ai.packets = Some(packets.clone());
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    host.load_game(root.path(), 1).unwrap();
    // The reset before a restore keeps the packet table, so NPC turns are
    // not skipped as "packets not loaded" after a load.
    assert!(
        host.world
            .ai
            .packets
            .as_ref()
            .is_some_and(|loaded| Arc::ptr_eq(loaded, &packets))
    );
}

#[test]
fn spec008_save_slot_round_trip_restores_the_world() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/second.map").unwrap();
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    host.world.move_object(player, 20400, 0, false).unwrap();
    let sheet = host.world.player_sheet_mut().unwrap();
    sheet.name = b"Saver".to_vec();
    sheet.invested[3] = 12;
    sheet.tags = [3, 8, -1, -1];
    sheet.traits = [1, -1];
    sheet.level = 3;
    sheet.experience = 3100;
    sheet.karma = 25;
    sheet.perks.insert(Perk::Awareness, 1);
    sheet.current_hp = 17;
    host.world.kills[4] = 2;
    host.world.gvars.as_mut().unwrap()[0] = 1234;
    host.world.clock.set(3 * 864000 + 600);
    let critter = find(&host, CRITTER, None);
    let critter_id = host.world.get(critter).unwrap().raw.id;
    host.world.party.insert(critter);
    let item = find(&host, ITEM, Some(20300));
    let item_id = host.world.get(item).unwrap().raw.id;
    host.world.add_item(player, item, 1, false).unwrap();
    let now = host.world.clock.ticks;
    for (delay, object, kind) in [
        (600, critter, EventKind::Knockout),
        (
            900,
            0,
            EventKind::Drug {
                stats: [1, 2, 3],
                modifiers: [-1, -2, -3],
            },
        ),
        (
            1200,
            player,
            EventKind::Radiation {
                level: 3,
                healing: 1,
            },
        ),
        (1500, 0, EventKind::Other(9)),
    ] {
        host.world.queue.insert(now, delay, object, kind).unwrap();
    }
    host.world.world_map.set_position([300, 400]);
    host.world.world_map.saved.discovery[300] = 2;
    host.world.persistence.automap_flags = 0x5;
    host.world.persistence.movies[3] = 1;
    host.world.difficulty = 2;
    let queue = queue_summary(&host);
    let info = SaveInfo {
        description: b"Round trip".to_vec(),
        host_date: [17, 10, 2026],
        host_time: 12 + 34,
        thumbnail: None,
    };
    host.save_game(root.path(), 1, &info).unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    assert!(slot.ends_with("SAVEGAME/SLOT01"));
    assert_eq!(
        files(&slot),
        ["AUTOMAP.SAV", "SAVE.DAT", "SECOND.SAV", "SYNTH.SAV"]
    );
    let central = fs::read(slot.join("SAVE.DAT")).unwrap();
    let header = SaveHeader::parse(&central).unwrap();
    assert_eq!(header.name_text(), b"Saver");
    assert_eq!(header.description_text(), b"Round trip");
    // SPEC-008 §3.10: the working name's stem and a lower-case `.sav`.
    assert_eq!(header.map_file_text(), b"SYNTH.sav");
    assert_eq!(
        (header.game_ticks, header.map, header.host_time),
        (now as u32, 7, 46)
    );
    assert_eq!(header.game_date, crate::host_save::game_date(now));
    // The automap companion length is recorded in the manifest component.
    assert_eq!(
        fs::read(slot.join("AUTOMAP.SAV")).unwrap(),
        host.world.persistence.automap.bytes()
    );

    // Scramble live state, then restore.
    host.world.gvars.as_mut().unwrap()[0] = 0;
    host.load_map("maps/second.map").unwrap();
    host.world.clock.set(5);
    host.world.kills = [0; 15];
    host.load_game(root.path(), 1).unwrap();

    let world = &host.world;
    assert_eq!(world.persistence.current_map.as_deref(), Some("SYNTH.SAV"));
    assert_eq!(world.gvars.as_ref().unwrap()[0], 1234);
    assert_eq!(world.clock.ticks, now);
    assert_eq!(world.kills[4], 2);
    assert_eq!(world.difficulty, 2);
    assert_eq!(world.persistence.automap_flags, 5);
    assert_eq!(world.persistence.movies[3], 1);
    assert_eq!(world.world_map.position(), [300, 400]);
    assert_eq!(world.world_map.saved.discovery[300], 2);
    let player = world.player;
    let object = world.get(player).unwrap();
    assert_eq!(object.raw.hex, Some(20400));
    assert_eq!(object.name, b"Saver");
    let sheet = object.character.as_ref().unwrap();
    assert_eq!(sheet.invested[3], 12);
    assert_eq!((sheet.tags, sheet.traits), ([3, 8, -1, -1], [1, -1]));
    assert_eq!((sheet.level, sheet.experience, sheet.karma), (3, 3100, 25));
    assert_eq!(sheet.rank(Perk::Awareness), 1);
    assert_eq!(sheet.current_hp, 17);
    let carried: Vec<_> = object
        .inventory
        .iter()
        .map(|(child, quantity)| (world.get(*child).unwrap().raw.id, *quantity))
        .collect();
    assert_eq!(carried, [(item_id, 1)]);
    let carried = world.get(object.inventory[0].0).unwrap();
    assert_eq!((carried.raw.pid, carried.owner), (ITEM, Some(player)));
    let critter = world.reference_for_id(critter_id).unwrap();
    assert_eq!(world.get(critter).unwrap().raw.pid, CRITTER);
    assert!(world.party.contains(&critter));
    assert!(!world.combat);
    assert_eq!(queue_summary(&host), queue);

    // A second save replaces the slot without leaving backups.
    host.load_map("maps/second.map").unwrap();
    host.save_game(root.path(), 1, &info).unwrap();
    assert_eq!(
        files(&slot),
        ["AUTOMAP.SAV", "SAVE.DAT", "SECOND.SAV", "SYNTH.SAV"]
    );
    let header = SaveHeader::parse(&fs::read(slot.join("SAVE.DAT")).unwrap()).unwrap();
    assert_eq!(header.map_file_text(), b"SECOND.sav");
}

#[test]
fn spec008_slot_loading_validates_companions_before_changing_state() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    assert!(slot_directory(root.path(), 0).is_err());
    assert!(slot_directory(root.path(), 11).is_err());
    assert_eq!(
        slot_directory(root.path(), 10).unwrap(),
        root.path().join("SAVEGAME/SLOT10")
    );
    host.load_map("maps/synth.map").unwrap();
    host.save_game(root.path(), 2, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 2).unwrap();
    host.load_map("maps/second.map").unwrap();
    host.world.gvars.as_mut().unwrap()[0] = 77;
    let check_unchanged = |host: &WorldHost<VfsWorldAssets>| {
        assert_eq!(host.world.gvars.as_ref().unwrap()[0], 77);
        assert_eq!(
            host.world.persistence.current_map.as_deref(),
            Some("SECOND.SAV")
        );
    };
    // A wrong automap length.
    let automap = fs::read(slot.join("AUTOMAP.SAV")).unwrap();
    fs::write(slot.join("AUTOMAP.SAV"), &automap[..automap.len() - 1]).unwrap();
    assert!(host.load_game(root.path(), 2).is_err());
    check_unchanged(&host);
    // A missing automap or map companion.
    fs::remove_file(slot.join("AUTOMAP.SAV")).unwrap();
    assert!(host.load_game(root.path(), 2).is_err());
    fs::write(slot.join("AUTOMAP.SAV"), &automap).unwrap();
    let map = fs::read(slot.join("SYNTH.SAV")).unwrap();
    fs::remove_file(slot.join("SYNTH.SAV")).unwrap();
    assert!(host.load_game(root.path(), 2).is_err());
    check_unchanged(&host);
    // A truncated companion map is rejected before any state changes.
    fs::write(slot.join("SYNTH.SAV"), &map[..map.len() - 4]).unwrap();
    assert!(host.load_game(root.path(), 2).is_err());
    check_unchanged(&host);
    fs::remove_file(slot.join("SYNTH.SAV")).unwrap();
    // Companion names match case-insensitively.
    fs::write(slot.join("synth.sav"), &map).unwrap();
    // A truncated central file.
    let central = fs::read(slot.join("SAVE.DAT")).unwrap();
    fs::write(slot.join("SAVE.DAT"), &central[..central.len() - 3]).unwrap();
    assert!(host.load_game(root.path(), 2).is_err());
    check_unchanged(&host);
    fs::write(slot.join("SAVE.DAT"), &central).unwrap();
    host.load_game(root.path(), 2).unwrap();
    assert_eq!(
        host.world.persistence.current_map.as_deref(),
        Some("SYNTH.SAV")
    );
    assert!(host.load_game(root.path(), 3).is_err());
}

#[test]
fn spec008_failed_slot_write_leaves_the_old_slot_untouched() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/second.map").unwrap();
    host.load_map("maps/synth.map").unwrap();
    host.save_game(root.path(), 4, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 4).unwrap();
    let snapshot = |slot: &std::path::Path| {
        let mut files: Vec<_> = fs::read_dir(slot)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect();
        files.sort();
        files
    };
    let before = snapshot(&slot);
    // SECOND.SAV.TMP is a directory, so staging that companion fails; the
    // safe-rule writer then leaves every committed file byte-identical.
    fs::create_dir_all(slot.join("SECOND.SAV.TMP/blocker")).unwrap();
    host.world.clock.set(999_999);
    assert!(
        host.save_game(root.path(), 4, &SaveInfo::default())
            .is_err()
    );
    assert_eq!(snapshot(&slot), before);
    // Once staging succeeds, the slot is replaced and no backups remain.
    fs::remove_dir_all(slot.join("SECOND.SAV.TMP")).unwrap();
    host.save_game(root.path(), 4, &SaveInfo::default())
        .unwrap();
    let central = before
        .iter()
        .find(|(path, _)| path.ends_with("SAVE.DAT"))
        .unwrap();
    assert_ne!(fs::read(slot.join("SAVE.DAT")).unwrap(), central.1);
    assert!(fs::read_dir(&slot).unwrap().all(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|e| e != "BAK" && e != "TMP")
    }));
}

#[test]
fn spec008_saved_active_combat_resumes_the_player_turn() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    let critter = find(&host, CRITTER, None);
    host.start_combat(player, critter).unwrap();
    assert_eq!(
        host.advance_combat(&mut NoAi).unwrap(),
        CombatProgress::PlayerTurn
    );
    if let Some(ObjectState::Critter(state)) = host.world.get_mut(player).map(|o| &mut o.raw.state)
    {
        state.ap = 3;
    }
    host.world.free_movement = 1;
    host.save_game(root.path(), 5, &SaveInfo::default())
        .unwrap();
    host.end_combat().unwrap();
    host.load_game(root.path(), 5).unwrap();
    let critter = find(&host, CRITTER, None);
    let world = &host.world;
    assert!(world.combat && world.combat_state.resumed);
    assert_eq!(world.combat_state.list, [world.player, critter]);
    assert_eq!(
        (world.combat_state.active, world.combat_state.cursor),
        (2, 0)
    );
    assert_eq!(world.free_movement, 1);
    // The resumed player turn does not refill AP.
    assert_eq!(
        host.advance_combat(&mut NoAi).unwrap(),
        CombatProgress::PlayerTurn
    );
    let ap = host.world.critter_state(host.world.player).unwrap().ap;
    assert_eq!(ap, 3);
}

#[test]
fn spec008_missing_map_script_does_not_trap_map_transitions() {
    let dir = corpus();
    // Map script index 9 has no scripts.lst entry or compiled program.
    fs::write(
        dir.path().join("maps/broken.map"),
        fixture_map("broken", 10, 36),
    )
    .unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/broken.map").unwrap();
    host.world.effects.clear();
    host.load_map("maps/second.map").unwrap();
    assert_eq!(
        host.world.persistence.current_map.as_deref(),
        Some("SECOND.SAV")
    );
    assert!(host.world.persistence.maps.contains_key("BROKEN.SAV"));
    assert!(host.world.effects.iter().any(|effect| matches!(
        effect,
        crate::WorldEffect::Diagnostic(text) if text.starts_with("map-load script request")
    )));
}

/// A raw-member (`0x20`) archive of the corpus files selected by `keep`, with
/// case-insensitively sorted directory and file keys.
fn raw_dat(root: &Path, keep: impl Fn(&str) -> bool) -> Vec<u8> {
    use std::collections::BTreeMap;
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                let relative = path.strip_prefix(base).unwrap().to_str().unwrap();
                out.push((relative.replace('\\', "/"), fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files);
    let mut directories: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    directories.entry(".".into()).or_default();
    for (path, bytes) in files.into_iter().filter(|(path, _)| keep(path)) {
        let upper = path.to_ascii_uppercase();
        let (directory, name) = upper.rsplit_once('/').unwrap_or((".", &upper));
        directories
            .entry(directory.replace('/', "\\"))
            .or_default()
            .insert(name.to_string(), bytes);
    }
    let word = |out: &mut Vec<u8>, value: usize| out.extend((value as u32).to_be_bytes());
    let tables: usize = 16
        + directories.keys().map(|d| 1 + d.len()).sum::<usize>()
        + directories
            .values()
            .map(|files| 16 + files.keys().map(|n| 17 + n.len()).sum::<usize>())
            .sum::<usize>();
    let mut out = Vec::new();
    for value in [directories.len(), directories.len(), 0, 0] {
        word(&mut out, value);
    }
    for directory in directories.keys() {
        out.push(directory.len() as u8);
        out.extend(directory.as_bytes());
    }
    let mut offset = tables;
    let mut payload: Vec<u8> = Vec::new();
    for files in directories.values() {
        for value in [files.len(), files.len(), 16, 0] {
            word(&mut out, value);
        }
        for (name, bytes) in files {
            out.push(name.len() as u8);
            out.extend(name.as_bytes());
            for value in [0x20, offset, bytes.len(), bytes.len()] {
                word(&mut out, value);
            }
            offset += bytes.len();
            payload.extend(bytes);
        }
    }
    assert_eq!(out.len(), tables);
    out.extend(payload);
    out
}

#[test]
fn spec008_world_host_runs_from_selected_dat_databases() {
    use vault_formats::{DatArchive, DatProvider, Database, Vfs};
    let dir = corpus();
    let archive = |critters: bool| {
        let bytes = raw_dat(dir.path(), |path| {
            path.starts_with("art/critters/") == critters
        });
        Database {
            loose: None,
            archive: Some(Arc::new(DatArchive::parse(bytes).unwrap())),
        }
    };
    let provider = DatProvider::new(archive(false), archive(true));
    // Critter art resolves only through the critter database.
    assert!(provider.read("art/critters/sampleaa.frm").is_ok());
    assert!(provider.master.read("art/critters/sampleaa.frm").is_err());
    assert!(provider.critter.read("maps/synth.map").is_err());
    assert!(
        provider
            .files()
            .any(|path| path.as_str() == "maps/synth.map")
    );
    let assets = VfsWorldAssets::new(Arc::new(provider), "english").unwrap();
    let mut host = WorldHost::new(
        WorldState::new(CharacterSheet::default(), 1).unwrap(),
        assets,
    );
    host.load_campaign().unwrap();
    host.load_map("maps/synth.map").unwrap();
    assert_eq!(host.world.mvars, [4, -1]);
    let critter = find(&host, CRITTER, None);
    let art = host.world.get(critter).unwrap().raw.art_id;
    assert!(host.assets.object_art(art).is_ok());
    host.load_map("maps/second.map").unwrap();
    assert!(host.world.persistence.maps.contains_key("SYNTH.SAV"));
}

#[test]
fn spec008_timed_event_with_a_missing_owner_restores_without_one() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    let now = host.world.clock.ticks;
    host.world
        .queue
        .insert(now, 600, player, EventKind::Other(9))
        .unwrap();
    let mut save = host.build_save(&SaveInfo::default()).unwrap();
    let record = save
        .queue
        .iter_mut()
        .find(|record| record.kind == 9)
        .unwrap();
    record.owner = 999_999;
    let maps = host.world.persistence.maps.clone();
    let automap = host.world.persistence.automap.clone();
    host.apply_save(save, maps, automap).unwrap();
    let restored: Vec<_> = host
        .world
        .queue
        .events()
        .filter(|event| event.kind == EventKind::Other(9))
        .map(|event| (event.due, event.object))
        .collect();
    assert_eq!(restored, [(now + 600, 0)]);
}

/// SPEC-011 §3.24 rule 4 and §4.13 Fixture L: armed at tick 0 for tick 100,
/// dropped at tick 40, saved and loaded at tick 60, it fires at tick 100 at
/// the hex where it lies. The event and its owner survive, on the same id.
#[test]
fn spec011_fixture_l_a_dropped_explosive_keeps_its_event_across_a_save() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    let item = find(&host, ITEM, Some(20300));
    host.world.add_item(player, item, 1, false).unwrap();
    host.world.get_mut(item).unwrap().raw.flags.0 |= BasicFlags::USED.0;
    let start = host.world.clock.ticks;
    host.world
        .queue
        .insert(start, 100, item, EventKind::Other(8))
        .unwrap();
    host.world.clock.set(start + 40);
    host.world.drop_item(player, item, 1).unwrap();
    let id = host.world.get(item).unwrap().raw.id;
    let place = host.world.get(player).unwrap().raw.hex;
    host.world.clock.set(start + 60);
    let save = host.build_save(&SaveInfo::default()).unwrap();
    assert!(
        save.queue
            .iter()
            .any(|record| record.kind == 8 && record.owner == id as i32),
        "saved with its owner"
    );
    let maps = host.world.persistence.maps.clone();
    let automap = host.world.persistence.automap.clone();
    host.apply_save(save, maps, automap).unwrap();
    let (due, owner) = host
        .world
        .queue
        .events()
        .find(|event| event.kind == EventKind::Other(8))
        .map(|event| (event.due, event.object))
        .unwrap();
    assert_eq!(due, start + 100);
    let restored = host.world.get(owner).unwrap();
    assert_eq!((restored.raw.id, restored.raw.hex), (id, place));
    assert_eq!(restored.owner, None, "still on the ground");
    assert!(restored.raw.flags.contains(BasicFlags::USED));
    host.world.clock.set(start + 100);
    host.process_queue().unwrap();
    assert!(host.world.get(owner).is_none(), "fired and destroyed");
    let blast = host.world.explosion.as_ref().unwrap();
    assert_eq!(Some(blast.hex), place);
}

#[test]
fn spec014_seen_state_marks_a_window_around_visited_hexes() {
    // SPEC-014 §3.33: a visited hex at the start of its byte (hex 20000,
    // byte 2500) marks bytes 2500 + 25k + d for k -16..=15, d -2..=2 on the
    // player's elevation; the set is then cleared.
    let mut world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let player = world.player;
    world.move_object(player, 20000, 0, false).unwrap();
    let place = |world: &mut WorldState, hex: i32, elevation: u8| {
        let prototype =
            Arc::new(vault_formats::Prototype::parse(&fixture::world::prototype(3, 0)).unwrap());
        world.spawn(prototype, hex, elevation).unwrap()
    };
    let inside = [
        place(&mut world, 20000 + 16, 0),
        place(&mut world, 20000 + 15 * 200, 0),
        place(&mut world, 20000 - 16 * 200, 0),
    ];
    let outside = [
        place(&mut world, 20000 + 24, 0),
        place(&mut world, 20000 + 16 * 200, 0),
        place(&mut world, 20000 - 17 * 200, 0),
        place(&mut world, 20000, 1),
    ];
    assert!(world.visited.iter().any(|byte| *byte != 0));
    world.process_seen();
    let seen = |world: &WorldState, object| {
        world
            .get(object)
            .unwrap()
            .raw
            .flags
            .contains(BasicFlags::SEEN)
    };
    assert!(inside.iter().all(|object| seen(&world, *object)));
    assert!(outside.iter().all(|object| !seen(&world, *object)));
    assert!(world.visited.iter().all(|byte| *byte == 0));
    // A capture processes first, so the flags reach the raster.
    world.mark_visited(39999);
    world.process_seen();
    assert!(world.visited.iter().all(|byte| *byte == 0));
}

/// The corpus plus `desert.map`, map 19: an excluded encounter map.
fn corpus_with_desert() -> tempfile::TempDir {
    let dir = corpus();
    fs::write(
        dir.path().join("maps/desert.map"),
        fixture_map("desert", 0, 19),
    )
    .unwrap();
    dir
}
fn save_info() -> SaveInfo {
    SaveInfo {
        description: b"Working set".to_vec(),
        host_date: [20, 10, 2026],
        host_time: 1,
        thumbnail: None,
    }
}

#[test]
fn spec014_excluded_maps_are_rebuilt_but_a_saved_game_keeps_the_current_one() {
    let dir = corpus_with_desert();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    host.load_map("maps/desert.map").unwrap();
    assert!(host.world.persistence.maps.contains_key("SYNTH.SAV"));
    // Leaving the desert writes nothing: it comes back from its `.MAP`.
    let scenery = find(&host, SCENERY, None);
    host.world.move_object(scenery, 20500, 0, false).unwrap();
    host.load_map("maps/second.map").unwrap();
    assert!(!host.world.persistence.maps.contains_key("DESERT.SAV"));
    host.load_map("maps/desert.map").unwrap();
    let scenery = find(&host, SCENERY, None);
    assert_eq!(host.world.get(scenery).unwrap().raw.hex, Some(20301));
    // Saving a game writes the current map without leaving it, marked
    // saved with the current time, even though it is excluded.
    host.world.clock.set(7000);
    host.save_game(root.path(), 1, &save_info()).unwrap();
    let saved = parse_saved(&host, "DESERT.SAV");
    assert_eq!(
        (saved.header.flags.0 & 1, saved.header.last_visit),
        (1, 7000)
    );
    let slot = slot_directory(root.path(), 1).unwrap();
    assert!(files(&slot).contains(&"DESERT.SAV".to_string()));
    // Leaving it then deletes that working copy again.
    host.load_map("maps/second.map").unwrap();
    assert!(!host.world.persistence.maps.contains_key("DESERT.SAV"));
    assert!(host.world.persistence.maps.contains_key("SECOND.SAV"));
}

#[test]
fn spec014_revisits_unjam_heal_calm_and_leave_remains() {
    let dir = corpus();
    // Miscellaneous PID 4 is the remains, whose art has nine frames.
    let proto = dir.path().join("proto/misc");
    fs::write(
        proto.join("misc.lst"),
        b"synthetic.pro\nsynthetic.pro\nsynthetic.pro\nremains.pro\n",
    )
    .unwrap();
    let mut remains = fixture::world::prototype(5, 0);
    fixture::world::word(&mut remains, 0, 0x0500_0004);
    fixture::world::word(&mut remains, 8, 0x0500_0001);
    fs::write(proto.join("remains.pro"), remains).unwrap();
    fs::write(
        dir.path().join("art/misc/misc.lst"),
        b"sample.frm\nrscorpbl.frm\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("art/misc/rscorpbl.frm"),
        fixture::animated_frame(4, 4, &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    )
    .unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let chest = find(&host, ITEM, Some(20300));
    let jam = |host: &mut WorldHost<VfsWorldAssets>| {
        let object = host.world.get_mut(chest).unwrap();
        let mut lock = object.lock().unwrap();
        lock.0 |= vault_formats::pro::LockFlags::JAMMED.0;
        object.set_lock(lock);
    };
    let jammed = |host: &WorldHost<VfsWorldAssets>| {
        let chest = find(host, ITEM, Some(20300));
        host.world
            .get(chest)
            .and_then(|object| object.lock())
            .is_some_and(|lock| lock.contains(vault_formats::pro::LockFlags::JAMMED))
    };
    let critter = find(&host, CRITTER, None);
    let maximum = host
        .world
        .get(critter)
        .unwrap()
        .character
        .as_ref()
        .unwrap()
        .stat(7, host.world.context(critter));
    let wound = |host: &mut WorldHost<VfsWorldAssets>| {
        host.world.set_hit_points(critter, 2);
        host.world.critter_state_mut(critter).unwrap().maneuvers |=
            crate::critical::maneuver::FLEEING;
    };
    jam(&mut host);
    wound(&mut host);
    // 50 minutes away: nothing changes.
    host.world.clock.set(1000);
    host.load_map("maps/second.map").unwrap();
    host.world.clock.set(1000 + 30_000);
    host.load_map("maps/synth.map").unwrap();
    let critter = find(&host, CRITTER, None);
    assert!(jammed(&host));
    assert_eq!(host.world.hit_points(critter), Some(2));
    // Five hours: no longer fleeing, 14 * trunc(5 / 3) HP healed, still
    // jammed.
    host.load_map("maps/second.map").unwrap();
    let now = host.world.clock.ticks;
    host.world.clock.set(now + 5 * 36_000);
    host.load_map("maps/synth.map").unwrap();
    let critter = find(&host, CRITTER, None);
    assert_eq!(host.world.hit_points(critter), Some(2 + 14));
    assert_eq!(
        host.world.critter_state(critter).unwrap().maneuvers & crate::critical::maneuver::FLEEING,
        0
    );
    assert!(jammed(&host));
    // A day: the lock is unjammed, and healing stops at the maximum.
    host.load_map("maps/second.map").unwrap();
    let now = host.world.clock.ticks;
    host.world.clock.set(now + 24 * 36_000);
    host.load_map("maps/synth.map").unwrap();
    let critter = find(&host, CRITTER, None);
    assert!(!jammed(&host));
    assert_eq!(host.world.hit_points(critter), Some(maximum));
    // Dead for more than six days: remains replace the corpse, which
    // drops what it carried on its hex.
    let item = find(&host, ITEM, Some(20100));
    let item_id = host.world.get(item).unwrap().raw.id;
    host.world.add_item(critter, item, 1, true).unwrap();
    host.world.set_hit_points(critter, 0);
    host.world.critter_state_mut(critter).unwrap().results.0 |= crate::critical::effect::DEAD;
    let corpse_hex = host.world.get(critter).unwrap().raw.hex;
    host.load_map("maps/second.map").unwrap();
    let now = host.world.clock.ticks;
    host.world.clock.set(now + 145 * 36_000);
    host.load_map("maps/synth.map").unwrap();
    assert!(
        host.world
            .iter()
            .all(|(_, object)| object.raw.pid != CRITTER)
    );
    let remains = find(&host, 0x0500_0004, corpse_hex);
    assert!((3..=5).contains(&host.world.get(remains).unwrap().raw.frame));
    let dropped = host.world.reference_for_id(item_id).unwrap();
    let dropped = host.world.get(dropped).unwrap();
    assert_eq!((dropped.owner, dropped.raw.hex), (None, corpse_hex));
}

#[test]
fn spec013_the_world_and_town_maps_save_and_clear_the_outgoing_map() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    host.world.clock.set(4000);
    // An exit grid holding map 0: the world map.
    host.request_transition(crate::Transition {
        map: 0,
        elevation: 0,
        hex: 20100,
        facing: 2,
    });
    host.world.effects.clear();
    assert!(host.process_transition().unwrap());
    assert!(host.world.unloaded);
    assert_eq!(parse_saved(&host, "SYNTH.SAV").header.last_visit, 4000);
    assert!(host.world.effects.contains(&crate::WorldEffect::WorldMap));
    assert_eq!(host.world.current_map_name(), None);
    assert_eq!(host.world.iter().count(), 1, "only the player remains");
    // Entering a location loads its saved copy.
    host.load_map("maps/synth.map").unwrap();
    assert!(!host.world.unloaded);
    assert_eq!(host.world.current_map_name().as_deref(), Some("SYNTH.SAV"));
    // The town map (-1) saves first too.
    host.request_transition(crate::Transition {
        map: -1,
        elevation: -1,
        hex: -1,
        facing: -1,
    });
    host.world.effects.clear();
    assert!(host.process_transition().unwrap());
    assert!(host.world.unloaded);
    assert!(host.world.effects.contains(&crate::WorldEffect::TownMap));
}

/// A corpus map file with no map script and world-map map number `number`.
/// A fixture map under one of the SPEC-008 §3.10 table names (the corpus
/// `map.msg` lists it under `number`).
fn corpus_map(dir: &Path, name: &str, number: i32) {
    assert_eq!(
        crate::worldmap::map_table_name(number),
        Some(format!("{}.MAP", name.to_ascii_uppercase()).as_str())
    );
    fs::write(
        dir.join(format!("maps/{name}.map")),
        fixture_map(name, 0, number),
    )
    .unwrap();
}

#[test]
fn spec013_transitions_move_the_world_map_to_the_destination_town() {
    let dir = corpus();
    // JUNKENT.MAP is map 10, town 3 Junktown (SPEC-008 §3.10).
    corpus_map(dir.path(), "junkent", 10);
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    // A direct load moves nothing: the party is still at Vault 13.
    assert_eq!(host.world.world_map.cell(), Some([16, 1]));
    let to = |map: i32| crate::Transition {
        map,
        elevation: -1,
        hex: -1,
        facing: -1,
    };
    // SPEC-013 §3.22 step 3: the party travels to the map's town by the
    // script-directed town travel of SPEC-008 §3.4, which charges game
    // time and ends within 16 pixels of the town center.
    let start = host.world.clock.ticks;
    host.request_transition(to(10));
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.map.header.map_number, 10);
    // SPEC-014 §3.39: neither map changes nor script-directed travel
    // change the current town.
    assert_eq!(host.world.world_map.saved.town, 0);
    assert_eq!(host.world.world_map.cell(), Some([17, 10]));
    let [x, y] = host.world.world_map.position();
    assert!((x - (17 * 50 + 25)).abs() <= 16 && (y - (10 * 50 + 25)).abs() <= 16);
    assert!(host.world.world_map.travel.is_none());
    assert!(host.world.clock.ticks > start, "travel charges time");
    // Already in that town's cell: nothing moves and no time passes.
    let (position, now) = (host.world.world_map.position(), host.world.clock.ticks);
    host.request_transition(to(10));
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.world_map.position(), position);
    assert_eq!(host.world.clock.ticks, now);
    // Every numbered map has a table town: SECOND.MAP stands in for map 8,
    // whose town is 1 (Vault 15).
    host.request_transition(to(8));
    assert!(host.process_transition().unwrap());
    assert_eq!(host.world.world_map.saved.town, 0);
    assert_eq!(host.world.world_map.cell(), Some([25, 1]));
    // SPEC-008 §3.4: the trip made no discovery reveal on the way.
    assert_eq!(host.world.world_map.discovery([20, 1]), 0);
}

#[test]
fn spec014_leaving_requeues_the_game_time_event_restores_the_roof_and_starts_city_music() {
    let dir = corpus();
    corpus_map(dir.path(), "v13ent", 35);
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let music = |host: &WorldHost<VfsWorldAssets>| -> Vec<String> {
        host.world
            .effects
            .iter()
            .filter_map(|effect| match effect {
                crate::WorldEffect::Music(name) => Some(name.clone()),
                _ => None,
            })
            .collect()
    };
    // SPEC-008 §3.10: loading starts `wind2`; once the number is known the
    // table track replaces it (map 7, VAULTENT's number, plays 13carvrn).
    assert_eq!(music(&host), ["wind2", "13carvrn"]);
    // SPEC-014 §3.36: the entrance placement hid the roofed square (index
    // 2) over the entry hex, square 5050.
    assert_eq!(host.world.hidden_roof_squares(0), [5050]);
    host.world.effects.clear();
    host.load_map("maps/v13ent.map").unwrap();
    assert_eq!(music(&host), ["wind2", "06vault"]);
    // Leaving restored the group from the last square (SPEC-014 §3.35
    // step 3), so the saved copy shows the roof again.
    let saved = parse_saved(&host, "SYNTH.SAV");
    assert_eq!(
        saved.tiles[0].as_ref().unwrap()[5050].stored & 0x1000_0000,
        0
    );
    // Leaving for the world map queues the game-time (midnight) event
    // again, so the days go on while the map is cleared.
    host.world.effects.clear();
    host.request_transition(crate::Transition {
        map: -2,
        elevation: -1,
        hex: -1,
        facing: -1,
    });
    assert!(host.process_transition().unwrap());
    assert!(host.world.unloaded);
    assert!(
        host.world
            .queue
            .events()
            .any(|event| event.kind == EventKind::Midnight)
    );
    // SPEC-008 §3.10: the world map plays 03wrldmp.
    assert_eq!(music(&host), ["03wrldmp"]);
}

#[test]
fn spec008_disabled_music_records_the_request_and_resumes_the_last_track() {
    let dir = corpus();
    let mut host = host(dir.path());
    let music = |host: &WorldHost<VfsWorldAssets>| -> Vec<String> {
        host.world
            .effects
            .iter()
            .filter_map(|effect| match effect {
                crate::WorldEffect::Music(name) => Some(name.clone()),
                _ => None,
            })
            .collect()
    };
    host.set_music_enabled(false);
    host.load_map("maps/synth.map").unwrap();
    assert!(music(&host).is_empty(), "nothing plays while disabled");
    assert_eq!(host.last_music.as_deref(), Some("13carvrn"));
    host.set_music_enabled(true);
    assert_eq!(music(&host), ["13carvrn"]);
    // Enabling music that is already on replays nothing.
    host.world.effects.clear();
    host.set_music_enabled(true);
    assert!(music(&host).is_empty());
}

#[test]
fn spec008_unnumbered_maps_keep_wind2_and_save_only_with_a_game() {
    let dir = corpus();
    // A header name `map.msg` does not list: no number, no town, no city
    // music; leaving writes no working `.SAV` (SPEC-008 §3.10, SPEC-014
    // §3.35 step 5).
    fs::write(
        dir.path().join("maps/caravan.map"),
        fixture_map("caravan", 0, 7),
    )
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let position = host.world.world_map.position();
    host.world.effects.clear();
    host.load_map("maps/caravan.map").unwrap();
    assert_eq!(host.world.map.header.map_number, -1);
    // Its working name still comes from its file name.
    assert_eq!(
        host.world.current_map_name().as_deref(),
        Some("CARAVAN.SAV")
    );
    let music: Vec<_> = host
        .world
        .effects
        .iter()
        .filter_map(|effect| match effect {
            crate::WorldEffect::Music(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(music, ["wind2"]);
    assert_eq!(host.world.world_map.position(), position);
    // A game save on it writes its working `.SAV` (the exclusion is tested
    // only when leaving), with map number -1 and no automap capture.
    let automap = host.world.persistence.automap.clone();
    host.save_game(root.path(), 1, &save_info()).unwrap();
    assert!(host.world.persistence.maps.contains_key("CARAVAN.SAV"));
    assert_eq!(host.world.persistence.automap, automap);
    let slot = slot_directory(root.path(), 1).unwrap();
    let header = SaveHeader::parse(&fs::read(slot.join("SAVE.DAT")).unwrap()).unwrap();
    assert_eq!(
        (header.map_file_text(), header.map),
        (b"CARAVAN.sav".as_slice(), 0xffff)
    );
    // The next departure deletes it again.
    host.load_map("maps/second.map").unwrap();
    assert!(!host.world.persistence.maps.contains_key("CARAVAN.SAV"));
    assert_eq!(
        host.world.persistence.maps.keys().collect::<Vec<_>>(),
        ["SYNTH.SAV"]
    );
}

/// The SPEC-008 §4.5 working-name vectors: a fixture map stream with
/// header name `header` and word `0x34` `word`, opened as `MAPS\<file>`.
fn named_map(header: &str, word: i32) -> Vec<u8> {
    let mut map = fixture::interactive_map();
    map[4..20].fill(0);
    map[4..4 + header.len()].copy_from_slice(header.as_bytes());
    fixture::world::word(&mut map, 0x24, 0);
    fixture::world::word(&mut map, 0x28, 0);
    fixture::world::word(&mut map, 0x34, word);
    map
}

#[test]
fn spec008_fixture_working_sav_names_follow_the_opened_file() {
    let dir = corpus();
    // The fixture `map.msg` with the corpus names at 7, 34, 36 and 63.
    write_map_msg(dir.path(), &[(8, "SECOND.MAP")]);
    let mut host = host(dir.path());
    let numbers = |host: &WorldHost<VfsWorldAssets>| {
        (
            host.world.map.header.map_number,
            crate::worldmap::map_town(host.world.map.header.map_number),
            host.world.current_map_name(),
        )
    };
    // Row 1: `MAPS\HUBENT.MAP` with no saved copy, header `hubent.map`.
    fs::write(
        dir.path().join("maps/hubent.map"),
        named_map("hubent.map", 7),
    )
    .unwrap();
    host.load_map("maps/hubent.map").unwrap();
    assert_eq!(numbers(&host), (36, 6, Some("HUBENT.SAV".into())));
    host.load_map("maps/second.map").unwrap();
    assert_eq!(
        &parse_saved(&host, "HUBENT.SAV").header.name[..11],
        b"HUBENT.SAV\0"
    );
    // Row 3: a stream opened as `MAPS\HUBENT.SAV` whose header keeps word
    // 7 under a lower-case `.sav` name has map 7's number and town, but
    // still works as `HUBENT.SAV`, not `VAULTENT.SAV`.
    host.world
        .persistence
        .maps
        .insert("HUBENT.SAV".into(), named_map("hubent.sav", 7));
    host.load_map("maps/hubent.map").unwrap();
    assert_eq!(numbers(&host), (7, 1, Some("HUBENT.SAV".into())));
    host.load_map("maps/second.map").unwrap();
    assert!(!host.world.persistence.maps.contains_key("VAULTENT.SAV"));
    // Its written header name is the working name, so the next load gives
    // map 36 (row 2: `HUBENT.SAV` with word -1 matches by name).
    assert_eq!(
        &parse_saved(&host, "HUBENT.SAV").header.name[..11],
        b"HUBENT.SAV\0"
    );
    host.load_map("maps/hubent.map").unwrap();
    assert_eq!(numbers(&host), (36, 6, Some("HUBENT.SAV".into())));
    // Row 4 and a load by number: map 7 loads as `VAULTENT.MAP` and works
    // as `VAULTENT.SAV`.
    fs::write(
        dir.path().join("maps/mstrlr34.map"),
        named_map("MSTRLR34.MAP", 34),
    )
    .unwrap();
    host.load_map("maps/mstrlr34.map").unwrap();
    assert_eq!(numbers(&host), (34, 11, Some("MSTRLR34.SAV".into())));
    fs::write(
        dir.path().join("maps/vaultent.map"),
        named_map("VAULTENT.MAP", 7),
    )
    .unwrap();
    host.request_transition(crate::Transition {
        map: 7,
        elevation: -1,
        hex: -1,
        facing: -1,
    });
    assert!(host.process_transition().unwrap());
    assert_eq!(numbers(&host), (7, 1, Some("VAULTENT.SAV".into())));
    assert!(host.world.persistence.maps.contains_key("MSTRLR34.SAV"));
    // Row 5: an excluded map writes nothing and deletes its working copy.
    fs::write(
        dir.path().join("maps/descrvn4.map"),
        named_map("DESCRVN4.MAP", 63),
    )
    .unwrap();
    host.load_map("maps/descrvn4.map").unwrap();
    assert_eq!(numbers(&host), (63, 0, Some("DESCRVN4.SAV".into())));
    host.world
        .persistence
        .maps
        .insert("DESCRVN4.SAV".into(), named_map("DESCRVN4.SAV", 63));
    host.load_map("maps/second.map").unwrap();
    assert!(!host.world.persistence.maps.contains_key("DESCRVN4.SAV"));
    // A game save in row 3 stores `HUBENT.sav` and map number 7, and a
    // game load opens `HUBENT.SAV` again.
    let root = tempfile::tempdir().unwrap();
    host.world
        .persistence
        .maps
        .insert("HUBENT.SAV".into(), named_map("hubent.sav", 7));
    host.load_map("maps/hubent.map").unwrap();
    host.save_game(root.path(), 2, &save_info()).unwrap();
    let slot = slot_directory(root.path(), 2).unwrap();
    let header = SaveHeader::parse(&fs::read(slot.join("SAVE.DAT")).unwrap()).unwrap();
    assert_eq!(
        (header.map_file_text(), header.map),
        (b"HUBENT.sav".as_slice(), 7)
    );
    host.load_map("maps/second.map").unwrap();
    host.load_game(root.path(), 2).unwrap();
    assert_eq!(numbers(&host).2.as_deref(), Some("HUBENT.SAV"));
}

#[test]
fn spec003_saved_top_level_objects_follow_grid_position_and_skip_temporaries() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    // A temporary object (an explosion's art, a projectile) is never written.
    let critter =
        Arc::new(vault_formats::Prototype::parse(&crate::fixture_world::prototype(1, 0)).unwrap());
    let temporary = host.world.spawn(critter, 20500, 0).unwrap();
    host.world.get_mut(temporary).unwrap().raw.flags.0 |= BasicFlags::TEMPORARY.0;
    host.load_map("maps/second.map").unwrap();
    let saved = parse_saved(&host, "SYNTH.SAV");
    // SPEC-003 §3.3: the stream listed its objects at 20100, 20099, 20301,
    // 20101 and 20300; the save traverses grid positions in order.
    let hexes: Vec<i32> = saved.objects.elevations[0]
        .iter()
        .map(|object| object.hex.unwrap())
        .collect();
    assert_eq!(hexes, [20099, 20100, 20101, 20300, 20301]);
    assert!(
        saved.objects.elevations[0]
            .iter()
            .all(|object| !object.flags.contains(BasicFlags::TEMPORARY))
    );
    // SPEC-008 §3.10: the engine-written `.SAV` names itself `<NAME>.SAV`.
    assert_eq!(
        String::from_utf8_lossy(&saved.header.name).trim_end_matches('\0'),
        "SYNTH.SAV"
    );
}

#[test]
fn spec006_party_members_keep_their_scripts_and_locals_across_maps() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let companion = find(&host, CRITTER, None);
    // A companion with its own script instance and local state.
    let sid = host.world.add_script(companion, 0, 4, 2).unwrap();
    assert!(host.world.set_local(Some(sid), 0, 42));
    host.world.party.insert(companion);
    host.load_map("maps/second.map").unwrap();
    // SPEC-006 §3.5 steps 1 and 7: the member travels with its script and
    // locals, under an id that is not one of the new map's.
    assert!(host.world.get(companion).is_some());
    let carried = host
        .world
        .script_for(companion)
        .expect("the companion keeps a script");
    assert_eq!(host.world.local(Some(carried), 0), 42);
    assert_eq!(
        host.world.scripts.get(&carried).map(|script| script.owner),
        Some(companion)
    );
    assert_eq!(
        host.world
            .script_order
            .iter()
            .filter(|slot| slot.id == carried)
            .count(),
        1
    );
    // The new map's own critter still owns the new map's script.
    let stranger = host
        .world
        .iter()
        .find(|(reference, object)| object.raw.pid == CRITTER && *reference != companion)
        .map(|(reference, _)| reference)
        .expect("the new map's critter");
    assert_ne!(host.world.script_for(stranger), Some(carried));
}

#[test]
fn spec014_roofs_hide_at_the_entrance_restore_on_leaving_and_come_back_drawn() {
    use crate::roof::RoofTracker;
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    // SPEC-014 §3.36: the entrance placement, from "none", hides the roofed
    // square (index 2) over the entry hex 20100, square (50, 50).
    assert_eq!(host.world.hidden_roof_squares(0), [5050]);
    assert_eq!(
        host.world.roof,
        RoofTracker {
            column: 50,
            row: 50,
            elevation: 0,
            last_empty: false
        }
    );
    // A roofed square elsewhere, hidden by hand, stands in for a group the
    // player left hidden.
    host.world.map.tiles[0].as_mut().unwrap()[7000].word = 0x1002_0001;
    // SPEC-014 §3.35: saving without leaving writes the hide bits as they
    // are ...
    assert!(host.world.persist_current_map(true));
    let saved = parse_saved(&host, "SYNTH.SAV");
    let tiles = saved.tiles[0].as_ref().unwrap();
    assert_eq!(tiles[5050].stored & 0x1000_0000, 0x1000_0000);
    assert_eq!(tiles[7000].stored & 0x1000_0000, 0x1000_0000);
    // ... and loading clears them (SPEC-003 §2.8), so hidden roofs come
    // back drawn; the entrance placement hides the entry group again.
    assert!(!tiles[5050].roof_hidden() && !tiles[7000].roof_hidden());
    host.load_map("maps/synth.map").unwrap();
    assert_eq!(host.world.hidden_roof_squares(0), [5050]);
    // Leaving for another map restores the group under the player before
    // the map is written (§3.35 step 3): the saved copy stores no hide bit.
    host.load_map("maps/second.map").unwrap();
    let saved = parse_saved(&host, "SYNTH.SAV");
    assert!(
        saved.tiles[0]
            .as_ref()
            .unwrap()
            .iter()
            .all(|tile| tile.stored & 0x1000_0000 == 0)
    );
    // The new map starts from "none" and its own entrance group is hidden.
    assert_eq!(host.world.hidden_roof_squares(0), [5050]);
    // Leaving for the world map clears the map and the tracking state.
    host.request_transition(crate::Transition {
        map: -2,
        elevation: -1,
        hex: -1,
        facing: -1,
    });
    assert!(host.process_transition().unwrap());
    assert!(host.world.unloaded);
    assert_eq!(host.world.roof, RoofTracker::NONE);
}

#[test]
fn spec014_the_game_calendar_starts_on_5_december_2161() {
    use crate::host_save::game_date;
    // SPEC-014 §3.1 step 8 / Fixtures I and J: tick 264600 is 07:21 on
    // 5 December 2161; SPEC-008's save fixture: tick 864000 is 6 December.
    assert_eq!(game_date(0), [12, 5, 2161]);
    assert_eq!(game_date(264_600), [12, 5, 2161]);
    assert_eq!(game_date(864_000), [12, 6, 2161]);
    // 27 days on the year turns over on the fixed non-leap calendar.
    assert_eq!(game_date(27 * 864_000), [1, 1, 2162]);
    assert_eq!(game_date(27 * 864_000 + 59 * 864_000), [3, 1, 2162]);
}

#[test]
fn spec013_the_party_follows_map_changes_and_leaves_no_orphan_scripts() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let companion = find(&host, CRITTER, None);
    let id = host.world.get(companion).unwrap().raw.id as i32;
    let sid = host.world.add_script(companion, 0, 4, 2).unwrap();
    assert!(host.world.set_local(Some(sid), 0, 42));
    host.world.party.insert(companion);
    let player = host.world.player;
    let beside = |host: &WorldHost<VfsWorldAssets>| {
        let (a, b) = (
            host.world.get(player).unwrap(),
            host.world.get(companion).unwrap(),
        );
        a.raw.elevation == b.raw.elevation && host.world.distance(player, companion) == 1
    };
    let records = |map: &MapFile| -> Vec<i32> {
        map.scripts
            .iter()
            .flat_map(|category| category.active().map(|script| script.object_id))
            .collect()
    };
    // SPEC-006 §3.5 step 7 / SPEC-013 §3.22: on a map change the member is
    // placed next to the player's final placement.
    host.load_map("maps/second.map").unwrap();
    assert!(beside(&host));
    // SPEC-006 §3.5 step 1: the member's script left with it, so the left
    // map's `.SAV` holds neither its record nor its local variables.
    let saved = parse_saved(&host, "SYNTH.SAV");
    assert!(!records(&saved).contains(&id));
    let left = (records(&saved).len(), saved.lvars.len());
    // Revisits gain no orphan records or local variables.
    for _ in 0..2 {
        host.load_map("maps/synth.map").unwrap();
        assert!(beside(&host));
        host.load_map("maps/second.map").unwrap();
        let saved = parse_saved(&host, "SYNTH.SAV");
        assert_eq!((records(&saved).len(), saved.lvars.len()), left);
        assert!(!records(&parse_saved(&host, "SECOND.SAV")).contains(&id));
    }
    let carried = host.world.script_for(companion).unwrap();
    assert_eq!(host.world.local(Some(carried), 0), 42);
    // The kept map script records still resolve to objects on the map.
    let synth = parse_saved(&host, "SYNTH.SAV");
    assert!(records(&synth).iter().all(|owner| {
        *owner == -1
            || synth
                .objects
                .elevations
                .iter()
                .flatten()
                .any(|object| object.id as i32 == *owner)
    }));
    // A scripted elevation change (`move_to`) re-syncs the party too.
    host.world.move_object(player, 20300, 1, false).unwrap();
    assert!(beside(&host));
}

#[test]
fn spec013_a_failed_transition_is_a_diagnostic_and_clears_its_requests() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    host.world.effects.clear();
    host.request_transition(crate::Transition {
        map: 63,
        elevation: 0,
        hex: 20100,
        facing: 0,
    });
    assert!(host.process_transition().unwrap());
    assert!(host.world.pending_transition.is_none());
    assert!(host.world.effects.iter().any(|effect| matches!(
        effect,
        crate::WorldEffect::Diagnostic(text) if text.contains("map transition to 63")
    )));
    // A destination hex off the grid keeps the entrance.
    host.request_transition(crate::Transition {
        map: 8,
        elevation: 0,
        hex: 40_000,
        facing: 2,
    });
    assert!(host.process_transition().unwrap());
    let player = host.world.get(host.world.player).unwrap();
    assert_eq!((player.raw.hex, player.raw.orientation), (Some(20100), 2));
}

#[test]
fn spec006_a_save_writes_the_party_records_and_a_load_gives_a_fresh_player_record() {
    use crate::world::party_marks;
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    let companion = find(&host, CRITTER, None);
    let companion_id = host.world.get(companion).unwrap().raw.id as i32;
    let member = host.world.add_script(companion, 0, 4, 0).unwrap();
    host.world.party.insert(companion);
    host.world.scripts.get_mut(&member).unwrap().flags |= party_marks::BOTH;
    let sid = host.world.script_for(player).unwrap();
    assert_eq!(sid, 0x0400_0000 | 18000);
    host.world.scripts.get_mut(&sid).unwrap().event = 21;
    // An ordinary departure leaves the marked records out of the `.SAV`.
    assert!(host.world.persist_current_map(false));
    let saved = parse_saved(&host, "SYNTH.SAV");
    let has = |map: &MapFile, id: u32| map.scripts[4].active().any(|script| script.id == id);
    assert!(!has(&saved, sid) && !has(&saved, member));
    // A save clears the marks for the write, so the party records go into
    // the current map's `.SAV`, and sets them again.
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let saved = parse_saved(&host, "SYNTH.SAV");
    let record = saved.scripts[4]
        .active()
        .find(|script| script.id == sid)
        .unwrap();
    assert_eq!((record.flags.0 & party_marks::BOTH, record.event), (0, 21));
    assert!(has(&saved, member));
    for script in [sid, member] {
        let flags = host.world.scripts[&script].flags;
        assert_eq!(flags & party_marks::BOTH, party_marks::BOTH);
    }
    // A load: the saved player record (and its action code) is not
    // restored; the player gets a newly created record. The saved party's
    // records are marked again.
    host.load_map("maps/second.map").unwrap();
    host.load_game(root.path(), 1).unwrap();
    let player = host.world.player;
    let fresh = host.world.script_for(player).unwrap();
    assert_ne!(fresh, sid);
    assert!(!host.world.scripts.contains_key(&sid));
    let record = &host.world.scripts[&fresh];
    assert_eq!((record.event, record.initialized), (0, false));
    assert_eq!(record.flags & party_marks::BOTH, party_marks::BOTH);
    let owned = host
        .world
        .scripts
        .values()
        .filter(|script| script.owner == player)
        .count();
    assert_eq!(owned, 1);
    let companion = host.world.reference_for_id(companion_id as u32).unwrap();
    assert!(host.world.party.contains(&companion));
    let member = host.world.script_for(companion).unwrap();
    let flags = host.world.scripts[&member].flags;
    assert_eq!(flags & party_marks::BOTH, party_marks::BOTH);
}

#[test]
fn spec014_a_loaded_save_places_the_player_and_keeps_the_water_byte() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    host.world.move_object(player, 20400, 0, false).unwrap();
    let roof = host.world.roof;
    let hidden = host.world.hidden_roof_squares(0);
    // SPEC-012 §3.12: the water-movie byte is saved with the script state.
    host.world.persistence.campaign_status = 0x03;
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    host.load_map("maps/second.map").unwrap();
    host.world.persistence.campaign_status = 0;
    host.load_game(root.path(), 1).unwrap();
    // The restored player record is a placement: the roof tracking moved
    // from the entrance square to the player's.
    assert_eq!(host.world.get(player).unwrap().raw.hex, Some(20400));
    assert_eq!(host.world.roof, roof);
    assert_eq!(host.world.hidden_roof_squares(0), hidden);
    assert_eq!(host.world.persistence.campaign_status, 0x03);
}

#[test]
fn spec006_map_loads_normalize_last_attackers() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let player = host.world.player;
    let critter = find(&host, CRITTER, None);
    // A fresh map's critters store -1: no last attacker; intent bits stay.
    assert_eq!(host.world.get(critter).unwrap().opponent, 0);
    // The saved-map safe rule: a stored combat identifier resolves to the
    // critter with it, or to nothing.
    let object = host.world.get_mut(critter).unwrap();
    object.raw.combat_id = 3;
    if let ObjectState::Critter(state) = &mut object.raw.state {
        state.attacker = 3;
        state.maneuvers = 0x01;
    }
    host.world.get_mut(player).unwrap().opponent = critter;
    host.load_map("maps/second.map").unwrap();
    // Every load leaves the player with no last attacker.
    assert_eq!(host.world.get(player).unwrap().opponent, 0);
    host.load_map("maps/synth.map").unwrap();
    let critter = find(&host, CRITTER, None);
    let object = host.world.get(critter).unwrap();
    assert_eq!(object.opponent, critter);
    assert!(matches!(&object.raw.state, ObjectState::Critter(state) if state.maneuvers == 0x01));
    let object = host.world.get_mut(critter).unwrap();
    if let ObjectState::Critter(state) = &mut object.raw.state {
        state.attacker = 7;
    }
    host.load_map("maps/second.map").unwrap();
    host.load_map("maps/synth.map").unwrap();
    let critter = find(&host, CRITTER, None);
    assert_eq!(host.world.get(critter).unwrap().opponent, 0);
}

#[test]
fn spec008_crafted_manifest_names_never_leave_the_slot() {
    use crate::host_save::valid_companion_name;
    for good in ["SYNTH.SAV", "V13ENT.SAV", "DESERT_1.SAV", "A-B.SAV"] {
        assert!(valid_companion_name(good), "{good}");
    }
    for bad in [
        "../../X.SAV",
        "..\\X.SAV",
        "/tmp/X.SAV",
        "C:X.SAV",
        "x.sav",
        "Synth.SAV",
        "SYNTH.MAP",
        "SYNTH",
        ".SAV",
        "..SAV",
        "A.B.SAV",
        "A B.SAV",
        "SAVE.DAT",
        "",
    ] {
        assert!(!valid_companion_name(bad), "{bad:?}");
    }

    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    host.save_game(root.path(), 2, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 2).unwrap();
    let companion = fs::read(slot.join("SYNTH.SAV")).unwrap();
    // Sentinels outside the slot that are perfectly valid map images: an
    // unchecked lookup would read one and load it under the crafted name.
    let sentinels = [
        root.path().join("X.SAV"),
        root.path().join("SAVEGAME/X.SAV"),
    ];
    for sentinel in &sentinels {
        fs::write(sentinel, &companion).unwrap();
    }
    let listing = |dir: &Path| {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let outside = |root: &Path| {
        (
            sentinels
                .iter()
                .map(|p| fs::read(p).unwrap())
                .collect::<Vec<_>>(),
            listing(root),
            listing(&root.join("SAVEGAME")),
        )
    };
    let before = outside(root.path());
    host.load_map("maps/second.map").unwrap();
    host.world.gvars.as_mut().unwrap()[0] = 77;
    let template = host.build_save(&SaveInfo::default()).unwrap();
    for bad in [
        "../../X.SAV",
        "../X.SAV",
        "..\\X.SAV",
        "/tmp/X.SAV",
        "C:X.SAV",
        "x.sav",
        "X.sav",
        "A B.SAV",
    ] {
        let mut save = template.clone();
        save.maps = vec![b"SYNTH.SAV".to_vec(), bad.as_bytes().to_vec()];
        fs::write(slot.join("SAVE.DAT"), save.write().unwrap()).unwrap();
        let error = host.load_game(root.path(), 2).unwrap_err();
        assert!(
            error.to_string().contains("not a plain map name"),
            "{bad:?}: {error}"
        );
        // Nothing changed and the crafted name never entered the set.
        assert_eq!(host.world.gvars.as_ref().unwrap()[0], 77);
        assert_eq!(
            host.world.persistence.current_map.as_deref(),
            Some("SECOND.SAV")
        );
        assert!(!host.world.persistence.maps.contains_key(bad));
        assert!(
            host.world
                .persistence
                .maps
                .keys()
                .all(|name| valid_companion_name(name))
        );
    }
    assert_eq!(outside(root.path()), before);

    // A crafted name planted in the working set is refused by the writer
    // before anything is staged, and nothing lands outside the slot.
    host.world
        .persistence
        .maps
        .insert("../../X.SAV".into(), companion.clone());
    let slot_before = listing(&slot);
    assert!(
        host.save_game(root.path(), 2, &SaveInfo::default())
            .is_err()
    );
    assert_eq!(listing(&slot), slot_before);
    assert_eq!(outside(root.path()), before);
}

#[test]
fn enhanced_companion_distances_live_in_a_sidecar_beside_save_dat() {
    use crate::{
        EnginePreset,
        companion::{Distance, SIDECAR},
    };
    let dir = corpus();
    let save = |preset: EnginePreset| {
        let root = tempfile::tempdir().unwrap();
        let mut host = host(dir.path());
        host.set_preset(preset);
        host.load_map("maps/synth.map").unwrap();
        host.world.companion_distance.insert(18000, Distance::Hold);
        host.save_game(root.path(), 1, &SaveInfo::default())
            .unwrap();
        (root, host)
    };
    let (vanilla_root, _) = save(EnginePreset::Vanilla);
    let (enhanced_root, mut host) = save(EnginePreset::Enhanced);
    let slot = |root: &tempfile::TempDir| root.path().join("SAVEGAME/SLOT01");
    // Vanilla writes no sidecar; SAVE.DAT is the same either way.
    assert!(!slot(&vanilla_root).join(SIDECAR).exists());
    assert!(slot(&enhanced_root).join(SIDECAR).is_file());
    assert_eq!(
        fs::read(slot(&vanilla_root).join("SAVE.DAT")).unwrap(),
        fs::read(slot(&enhanced_root).join("SAVE.DAT")).unwrap()
    );
    // An enhanced load restores the distances.
    host.world.companion_distance.clear();
    host.load_game(enhanced_root.path(), 1).unwrap();
    assert_eq!(
        host.world.companion_distance.get(&18000),
        Some(&Distance::Hold)
    );
    // A Vanilla load never reads it.
    host.set_preset(EnginePreset::Vanilla);
    host.load_game(enhanced_root.path(), 1).unwrap();
    assert!(host.world.companion_distance.is_empty());
    // A malformed sidecar fails an enhanced load before any state changes.
    host.set_preset(EnginePreset::Enhanced);
    fs::write(slot(&enhanced_root).join(SIDECAR), "[party]").unwrap();
    assert!(host.load_game(enhanced_root.path(), 1).is_err());
}

#[test]
fn a_save_without_enhanced_settings_removes_a_stale_sidecar() {
    use crate::{
        EnginePreset,
        companion::{Distance, SIDECAR},
    };
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let sidecar = root.path().join("SAVEGAME/SLOT01").join(SIDECAR);
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    // An enhanced save with a companion setting writes the sidecar.
    host.set_preset(EnginePreset::Enhanced);
    host.world.companion_distance.insert(18000, Distance::Hold);
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert!(sidecar.is_file());
    // A Vanilla save over that slot removes it...
    host.set_preset(EnginePreset::Vanilla);
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert!(!sidecar.exists());
    // ...so an enhanced load of the overwritten slot has no settings.
    host.set_preset(EnginePreset::Enhanced);
    host.load_game(root.path(), 1).unwrap();
    assert!(host.world.companion_distance.is_empty());
    // An enhanced save with no settings left removes it too.
    host.world.companion_distance.insert(18000, Distance::Close);
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert!(sidecar.is_file());
    host.world.companion_distance.clear();
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert!(!sidecar.exists());
}

#[test]
fn enhanced_opened_doors_round_trip_through_the_sidecar() {
    use crate::{
        EnginePreset,
        companion::SIDECAR,
        doors::{DoorKey, EnhancedState},
    };
    let dir = corpus();
    let door = DoorKey {
        map: "SYNTH.SAV".into(),
        id: 18000,
        pid: 0x0200_0001,
    };
    let save = |preset: EnginePreset| {
        let root = tempfile::tempdir().unwrap();
        let mut host = host(dir.path());
        host.set_preset(preset);
        host.load_map("maps/synth.map").unwrap();
        host.world.enhanced.opened_doors.insert(door.clone());
        host.save_game(root.path(), 1, &SaveInfo::default())
            .unwrap();
        (root, host)
    };
    let (vanilla_root, _) = save(EnginePreset::Vanilla);
    let (enhanced_root, mut host) = save(EnginePreset::Enhanced);
    let slot = |root: &tempfile::TempDir| root.path().join("SAVEGAME/SLOT01");
    // Vanilla writes no sidecar; SAVE.DAT is the same either way.
    assert!(!slot(&vanilla_root).join(SIDECAR).exists());
    let text = fs::read_to_string(slot(&enhanced_root).join(SIDECAR)).unwrap();
    assert!(text.contains("[opened_doors]\n\"SYNTH.SAV:18000\" = 33554433\n"));
    assert_eq!(
        fs::read(slot(&vanilla_root).join("SAVE.DAT")).unwrap(),
        fs::read(slot(&enhanced_root).join("SAVE.DAT")).unwrap()
    );
    // An enhanced load restores the doors; a Vanilla load never reads them.
    host.world.enhanced = EnhancedState::default();
    host.load_game(enhanced_root.path(), 1).unwrap();
    assert!(host.world.enhanced.opened_doors.contains(&door));
    assert!(host.world.companion_distance.is_empty());
    host.set_preset(EnginePreset::Vanilla);
    host.load_game(enhanced_root.path(), 1).unwrap();
    assert!(host.world.enhanced.is_empty());
    // An enhanced save with neither doors nor companion settings removes
    // the stale sidecar.
    host.set_preset(EnginePreset::Enhanced);
    host.load_game(enhanced_root.path(), 1).unwrap();
    host.world.enhanced = EnhancedState::default();
    host.save_game(enhanced_root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert!(!slot(&enhanced_root).join(SIDECAR).exists());
    // A malformed door line fails an enhanced load.
    fs::write(
        slot(&enhanced_root).join(SIDECAR),
        "[opened_doors]\n\"SYNTH.SAV:x\" = 1\n",
    )
    .unwrap();
    assert!(host.load_game(enhanced_root.path(), 1).is_err());
}

#[test]
fn a_folder_save_removes_stale_maps_and_keeps_every_other_file() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    fs::write(slot.join("DEN.SAV"), "stale").unwrap();
    fs::write(slot.join("old map.sav"), "stale").unwrap();
    fs::write(slot.join("NOTES.TXT"), "kept").unwrap();
    fs::write(slot.join("DEN.SAV.OLD"), "kept").unwrap();
    fs::create_dir(slot.join("FOLDER.SAV")).unwrap();

    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();

    assert!(!slot.join("DEN.SAV").exists());
    assert!(!slot.join("old map.sav").exists());
    assert_eq!(fs::read(slot.join("NOTES.TXT")).unwrap(), b"kept");
    assert_eq!(fs::read(slot.join("DEN.SAV.OLD")).unwrap(), b"kept");
    assert!(slot.join("FOLDER.SAV").is_dir());
    assert!(slot.join("SAVE.DAT").is_file());
}

/// `host` with sfall mode's state on. The slot code does not ask which game
/// the save belongs to, so the synthetic Fallout 1 corpus serves.
fn sfall_on(host: &mut WorldHost<VfsWorldAssets>) {
    host.sfall = Some(Default::default());
    host.hook_host = Some(Default::default());
    host.world.sfall = Some(Default::default());
}

#[test]
fn spec024_a_slot_keeps_saved_arrays_and_globals_and_nothing_else() {
    use crate::sfall::{GlobalKey, SIDECAR};
    use vault_vm::{sfall::SfallValue, sfall_arrays::Storage};
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    sfall_on(&mut host);
    let state = host.world.sfall.as_deref_mut().unwrap();
    let saved = state.arrays.create(2, 0, Storage::Permanent);
    state
        .arrays
        .set(saved, SfallValue::Int(1), SfallValue::text("kept"));
    state.arrays.save(SfallValue::text("traps"), saved);
    let plain = state.arrays.create(1, 0, Storage::Permanent);
    let temporary = state.arrays.create(1, 0, Storage::Temporary);
    state
        .globals
        .insert(GlobalKey::Int(7), SfallValue::float(0.5));
    let next = state.arrays.next_id();
    let hash = host.world.state_hash();

    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    assert!(slot.join(SIDECAR).is_file());
    // SPEC-021's stream does not see any of it.
    assert_eq!(host.world.state_hash(), hash);

    host.world.sfall.as_deref_mut().unwrap().arrays.free(saved);
    host.load_game(root.path(), 1).unwrap();
    let state = host.world.sfall.as_deref_mut().unwrap();
    assert_eq!(state.arrays.next_id(), next);
    assert_eq!(state.arrays.load(&SfallValue::text("traps")), saved);
    assert_eq!(
        state.arrays.get(saved, &SfallValue::Int(1)),
        SfallValue::text("kept")
    );
    assert_eq!(
        state.arrays.len(plain),
        -1,
        "a load deletes what was not saved"
    );
    assert_eq!(state.arrays.len(temporary), -1);
    assert_eq!(state.globals[&GlobalKey::Int(7)], SfallValue::float(0.5));
    // The last-created record does not survive: an expression does nothing.
    state
        .arrays
        .expression(SfallValue::Int(0), SfallValue::Int(9));
    assert_eq!(
        state.arrays.get(saved, &SfallValue::Int(0)),
        SfallValue::Int(0)
    );
}

#[test]
fn spec024_a_sidecar_is_always_written_and_a_vanilla_slot_starts_empty() {
    use crate::sfall::SIDECAR;
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut vanilla = host(dir.path());
    vanilla.load_map("maps/synth.map").unwrap();
    vanilla
        .save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    assert!(!slot.join(SIDECAR).exists());
    // A vanilla save can start using sfall.
    let mut modded = host(dir.path());
    modded.load_map("maps/synth.map").unwrap();
    sfall_on(&mut modded);
    modded.load_game(root.path(), 1).unwrap();
    let state = modded.world.sfall.as_deref().unwrap();
    assert_eq!(state.arrays.next_id(), 1);
    assert!(state.arrays.is_empty() && state.globals.is_empty());
    // An empty state is still written, as vector F3's layout with its tag.
    modded
        .save_game(root.path(), 2, &SaveInfo::default())
        .unwrap();
    let written = fs::read(slot_directory(root.path(), 2).unwrap().join(SIDECAR)).unwrap();
    let mut empty = crate::spec024_arrays_tests::vector_bytes("F3", "stream");
    empty[..4].copy_from_slice(b"VSFL");
    assert_eq!(written, empty);
}

/// §4.11: what a save keeps of the promoted rows, through a real slot.
#[test]
fn spec024_a_slot_keeps_the_next_unique_id_and_the_pending_encounter() {
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    sfall_on(&mut host);
    let state = host.world.sfall.as_deref_mut().unwrap();
    state.next_unique = 0x1000_0009;
    (state.forced_map, state.forced_flags) = (7, 0x12);
    host.save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let saved = host.world.sfall_hash();
    let state = host.world.sfall.as_deref_mut().unwrap();
    state.next_unique = 0x1000_0000;
    (state.forced_map, state.forced_flags) = (-1, 0);
    assert_ne!(host.world.sfall_hash(), saved, "both are hashed");
    host.load_game(root.path(), 1).unwrap();
    let state = host.world.sfall.as_deref().unwrap();
    assert_eq!(state.next_unique, 0x1000_0009);
    assert_eq!((state.forced_map, state.forced_flags), (7, 0x12));
    assert_eq!(host.world.sfall_hash(), saved);
}

/// Every file of a slot folder, by name.
fn slot_files(slot: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fs::read_dir(slot)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().to_string_lossy().into_owned(),
                fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

/// Decision D-32 on a real slot: vector MG1's revision 1 sidecar loads, and
/// the load writes no file. The next save writes revision 2's exact bytes.
#[test]
fn spec024_a_revision_1_slot_loads_stays_as_it_is_and_its_next_save_is_revision_2() {
    use crate::{
        sfall::SIDECAR,
        spec024_arrays_tests::{vector_bytes, vector_cell},
    };
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut modded = host(dir.path());
    modded.load_map("maps/synth.map").unwrap();
    sfall_on(&mut modded);
    modded
        .save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    let old = vector_bytes("MG1", "sidecar-r1");
    fs::write(slot.join(SIDECAR), &old).unwrap();
    let before = slot_files(&slot);
    modded.load_game(root.path(), 1).unwrap();
    assert_eq!(slot_files(&slot), before, "a load rewrites no file");
    let hash = u64::from_str_radix(vector_cell("MG1", "sfall_hash", 3), 16).unwrap();
    assert_eq!(modded.world.sfall_hash(), hash);
    let state = modded.world.sfall.as_deref().unwrap();
    assert_eq!(
        crate::spec024_arrays_tests::state(&state.arrays),
        vector_cell("MG1", "2", 4)
    );
    assert_eq!(state.next_unique, 0x1000_0000);
    assert_eq!((state.forced_map, state.forced_flags), (-1, 0));
    modded
        .save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert_eq!(
        fs::read(slot.join(SIDECAR)).unwrap(),
        vector_bytes("MG1", "sidecar")
    );
    // That revision 2 slot loads to the same hash.
    modded.load_game(root.path(), 1).unwrap();
    assert_eq!(modded.world.sfall_hash(), hash);
    // An empty revision 1 sidecar gives vector F3's value.
    fs::write(slot.join(SIDECAR), vector_bytes("MG1", "sidecar-r1-empty")).unwrap();
    modded.load_game(root.path(), 1).unwrap();
    let empty = u64::from_str_radix(vector_cell("F3", "sfall_hash", 3), 16).unwrap();
    assert_eq!(modded.world.sfall_hash(), empty);
}

/// Vector MG2 on a real slot, and revision 1 with the mode off.
#[test]
fn spec024_each_refused_sidecar_refuses_the_slot_and_changes_nothing() {
    use crate::{sfall::SIDECAR, spec024_arrays_tests::vector_bytes};
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut modded = host(dir.path());
    modded.load_map("maps/synth.map").unwrap();
    sfall_on(&mut modded);
    modded
        .save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    let before = (modded.world.state_hash(), modded.world.sfall_hash());
    for (step, reason) in [
        ("refused-r0", "revision 0"),
        ("refused-r3", "revision 3"),
        ("refused-r1-truncated", "ends early"),
        ("refused-r1-oversized", "follow the last record"),
    ] {
        fs::write(slot.join(SIDECAR), vector_bytes("MG2", step)).unwrap();
        let error = modded.load_game(root.path(), 1).unwrap_err().to_string();
        assert!(error.contains(SIDECAR) && error.contains(reason), "{error}");
        assert_eq!(
            (modded.world.state_hash(), modded.world.sfall_hash()),
            before,
            "{step}"
        );
    }
    // Sfall mode off refuses a sidecar of either revision.
    fs::write(slot.join(SIDECAR), vector_bytes("MG1", "sidecar-r1")).unwrap();
    let mut vanilla = host(dir.path());
    vanilla.load_map("maps/synth.map").unwrap();
    let error = vanilla.load_game(root.path(), 1).unwrap_err().to_string();
    assert!(error.contains("sfall mode"), "{error}");
}

#[test]
fn spec024_a_sidecar_refuses_the_slot_when_it_cannot_apply() {
    use crate::sfall::SIDECAR;
    let dir = corpus();
    let root = tempfile::tempdir().unwrap();
    let mut modded = host(dir.path());
    modded.load_map("maps/synth.map").unwrap();
    sfall_on(&mut modded);
    modded
        .save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    let slot = slot_directory(root.path(), 1).unwrap();
    // Sfall mode off: the slot is refused, with an explicit message.
    let mut vanilla = host(dir.path());
    vanilla.load_map("maps/synth.map").unwrap();
    let before = vanilla.world.state_hash();
    let error = vanilla.load_game(root.path(), 1).unwrap_err().to_string();
    assert!(
        error.contains(SIDECAR) && error.contains("sfall mode"),
        "{error}"
    );
    assert_eq!(vanilla.world.state_hash(), before);
    // A damaged sidecar is refused too, and nothing changes.
    let mut bytes = fs::read(slot.join(SIDECAR)).unwrap();
    bytes[4] = 9;
    fs::write(slot.join(SIDECAR), &bytes).unwrap();
    let before = modded.world.state_hash();
    let error = modded.load_game(root.path(), 1).unwrap_err().to_string();
    assert!(error.contains("revision 9"), "{error}");
    assert_eq!(modded.world.state_hash(), before);
    // A save with the mode off removes the old sidecar by name, on a folder
    // as on a backend, and the slot then loads.
    vanilla
        .save_game(root.path(), 1, &SaveInfo::default())
        .unwrap();
    assert!(!slot.join(SIDECAR).exists());
    vanilla.load_game(root.path(), 1).unwrap();
}

/// SPEC-024a Revision 11 §7.8: a sleeper keeps sleeping when the player
/// leaves its map and comes back, and through a save and a load; its key
/// is the `[sleeping]` table of `VAULTENG.TOML`, under any preset.
#[test]
fn spec024a_rev11_a_sleeper_survives_a_map_change_and_a_save() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let guard = find(&host, CRITTER, None);
    let id = host.world.get(guard).unwrap().raw.id;
    host.fall_asleep(guard);
    assert!(host.world.is_sleeping(guard));
    host.load_map("maps/second.map").unwrap();
    // Another map: nothing of the second map sleeps, the key is kept.
    assert!(host.world.sleeping_critters().is_empty());
    assert_eq!(host.world.sleepers.len(), 1);
    host.load_map("maps/synth.map").unwrap();
    let guard = find(&host, CRITTER, None);
    assert_eq!(host.world.get(guard).unwrap().raw.id, id);
    assert!(host.world.is_sleeping(guard));
    // Saved beside SAVE.DAT, never in it.
    let rng = host.world.rng.clone();
    let mut image = host.slot_image(&SaveInfo::default()).unwrap();
    let sidecar = image
        .files()
        .iter()
        .find(|(name, _)| name == crate::companion::SIDECAR)
        .map(|(_, bytes)| String::from_utf8(bytes.clone()).unwrap())
        .unwrap();
    assert!(
        sidecar.ends_with(&format!("[sleeping]\n\"SYNTH.SAV:{id}\" = {CRITTER}\n")),
        "{sidecar}"
    );
    assert!(
        !sidecar.contains("[companion_distance]"),
        "Vanilla: {sidecar}"
    );
    let mut loaded = self::host(dir.path());
    loaded.world.rng = rng;
    loaded.load_slot(&mut image).unwrap();
    let guard = find(&loaded, CRITTER, None);
    assert!(loaded.world.is_sleeping(guard));
    // The hash sees it again (SPEC-021 Revision 8 §2.9).
    assert_eq!(loaded.world.state_snapshot().sleepers.len(), 1);
    // A load of a slot with no sleeper clears the set.
    loaded.wake(guard);
    let mut awake = loaded.slot_image(&SaveInfo::default()).unwrap();
    assert!(!awake.has_sidecar());
    host.load_slot(&mut awake).unwrap();
    assert!(host.world.sleepers.is_empty());
}

/// SPEC-024a Revision 11 §7.8: a game in which no critter sleeps (or every
/// sleeper woke) saves byte for byte as before, with no sidecar.
#[test]
fn spec024a_rev11_a_save_without_a_sleeper_is_byte_identical() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let before = host.slot_image(&SaveInfo::default()).unwrap();
    let hash = host.world.state_hash();
    let guard = find(&host, CRITTER, None);
    host.fall_asleep(guard);
    assert_ne!(host.world.state_hash(), hash);
    host.wake(guard);
    let after = host.slot_image(&SaveInfo::default()).unwrap();
    assert!(!after.has_sidecar());
    assert_eq!(after.files(), before.files());
    assert_eq!(host.world.state_hash(), hash);
}

/// SPEC-024a Revision 12 §7.9: the objective markers are saved as the
/// `[objective_markers]` table of `VAULTENG.TOML`, under any preset, and a
/// load restores them; a slot without the table loads with none.
#[test]
fn spec024a_rev12_markers_survive_a_save_and_a_load() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    assert!(host.set_marker(-1, 7, 0, 20100));
    assert!(host.set_marker(12, 8, 2, 39999));
    let markers = host.world.markers.clone();
    let rng = host.world.rng.clone();
    let mut image = host.slot_image(&SaveInfo::default()).unwrap();
    let sidecar = image
        .files()
        .iter()
        .find(|(name, _)| name == crate::companion::SIDECAR)
        .map(|(_, bytes)| String::from_utf8(bytes.clone()).unwrap())
        .unwrap();
    assert_eq!(
        sidecar,
        "# Vault Engine state (SAVE.DAT is unchanged).\n[objective_markers]\n\
         \"-1\" = \"7:0:20100\"\n\"12\" = \"8:2:39999\"\n"
    );
    let mut loaded = self::host(dir.path());
    loaded.world.rng = rng;
    loaded.load_slot(&mut image).unwrap();
    assert_eq!(loaded.world.markers, markers);
    assert_eq!(
        loaded.world.state_snapshot().markers,
        host.world.state_snapshot().markers
    );
    // A slot with no marker clears them.
    loaded.world.markers.clear();
    let mut none = loaded.slot_image(&SaveInfo::default()).unwrap();
    assert!(!none.has_sidecar());
    host.load_slot(&mut none).unwrap();
    assert!(host.world.markers.is_empty());
}

/// SPEC-024a Revision 12 §7.9: a game with no marker (or whose markers
/// were all cleared) saves and hashes byte for byte as before.
#[test]
fn spec024a_rev12_a_save_without_markers_is_byte_identical() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let before = host.slot_image(&SaveInfo::default()).unwrap();
    let hash = host.world.state_hash();
    assert!(host.set_marker(1, 7, 0, 5));
    assert_ne!(host.world.state_hash(), hash);
    host.world.markers.remove(&1);
    let after = host.slot_image(&SaveInfo::default()).unwrap();
    assert!(!after.has_sidecar());
    assert_eq!(after.files(), before.files());
    assert_eq!(host.world.state_hash(), hash);
}

#[test]
fn spec006_a_dismissed_companion_keeps_its_script_and_locals_on_its_map() {
    let dir = corpus();
    let mut host = host(dir.path());
    host.load_map("maps/synth.map").unwrap();
    let companion = find(&host, CRITTER, None);
    let id = host.world.get(companion).unwrap().raw.id;
    let sid = host.world.add_script(companion, 0, 4, 2).unwrap();
    assert!(host.world.set_local(Some(sid), 0, 1));
    host.world.party.insert(companion);
    host.load_map("maps/second.map").unwrap();
    let carried = host.world.script_for(companion).unwrap();
    assert!(host.world.set_local(Some(carried), 0, 7));
    // `party_remove` hands the record back to the map: its marks would
    // keep it out of the map's saved copy.
    assert!(host.world.leave_party(companion));
    assert!(!host.world.leave_party(companion), "no longer a member");
    let flags = host.world.scripts[&carried].flags;
    assert_eq!(flags & crate::world::party_marks::BOTH, 0);
    host.load_map("maps/synth.map").unwrap();
    assert!(
        host.world.reference_for_id(id).is_none(),
        "it stayed behind"
    );
    host.load_map("maps/second.map").unwrap();
    let back = host.world.reference_for_id(id).expect("it waits there");
    let script = host.world.script_for(back).expect("with its script");
    assert_eq!(host.world.local(Some(script), 0), 7);
}
