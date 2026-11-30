//! A mod layer's own `data/city.txt` (SPEC-018 §4.3 through the layered
//! VFS): the base areas kept but switched off, and a new `[Area 49]` with
//! its town map picture, label art and entrances (one with a marker, one at
//! -1, -1 without, one not yet known). The town list, the town map from the
//! world map and from an exit grid's map -1 (SPEC-013 §3.22), entering a
//! marker, and slot save and load keep to the layer's table.
use super::{super::Town2Screen, click, corpus, open, run, state};
use crate::{
    config::ModList,
    map_preview::{MapPreview, Screen, world::TownOrigin},
    preview::PreviewArgs,
    storage::{MemoryStorage, StorageBackend},
};
use std::{path::Path, sync::Arc};
use vault_core::{
    host_save::SaveInfo,
    ui::{ColorKey, fallout2 as ui2, fallout2::panel},
};
use vault_formats::{LocalDirProvider, Vfs};

/// The new area's number, display name and map.
const AREA: usize = 49;
const NAME: &str = "Test Town";
const MAP: i32 = 4;
/// `intrface.lst` rows of its picture and label, and their colours.
const PICTURE_ROW: usize = 110;
const LABEL_ROW: usize = 111;
const PICTURE: u8 = 86;
const LABEL: u8 = 85;
/// The frame's colour around its hole (the corpus's `wmapbox.frm`).
const FRAME: u8 = 9;
/// Entrance 0's marker on the picture, so anchor (220, 170).
const MARKER: [i32; 2] = [200, 150];
const ANCHOR: [i32; 2] = [220, 170];

/// The layer's `data/city.txt`: the corpus's four areas, every one off
/// (the locked one too), and area 49 on, Medium, with picture and label
/// rows and three entrances: 0 with a marker into its own map, 1 at -1, -1
/// (no marker) into Test Village, and 2 with a marker but not known.
fn city() -> String {
    format!(
        "[Area 00]\narea_name=Arroyo\nworld_pos=175,125\nstart_state=Off\n\
         size=Large\ntownmap_art_idx=105\ntownmap_label_art_idx=106\n\
         entrance_0=On,100,200,Temple,-1,-1,0\nentrance_1=On,150,220,Test Village,-1,-1,0\n\
         [Area 01]\narea_name=Klamath\nworld_pos=500,400\nstart_state=Off\nsize=Medium\n\
         entrance_0=On,10,10,Test Village,-1,-1,0\n\
         [Area 02]\narea_name=Secret\nworld_pos=300,100\nstart_state=Off\nsize=Small\n\
         entrance_0=On,10,10,Test Village,-1,-1,0\n\
         [Area 03]\narea_name=Locked\nworld_pos=300,450\nstart_state=Off\nlock_state=On\n\
         entrance_0=On,10,10,Test Village,-1,-1,0\n\
         [Area {AREA}]\narea_name={NAME}\nworld_pos=600,500\nstart_state=On\nsize=Medium\n\
         townmap_art_idx={PICTURE_ROW}\ntownmap_label_art_idx={LABEL_ROW}\n\
         entrance_0=On,{},{},{NAME},-1,-1,0\n\
         entrance_1=On,-1,-1,Test Village,-1,-1,0\n\
         entrance_2=Off,300,300,{NAME},-1,-1,0\n",
        MARKER[0], MARKER[1],
    )
}

/// The world-map corpus (`super::corpus`) and, beside it, a mod layer with
/// that `city.txt`, `maps.txt` with map 4 "Test Town" (`testtown.map`, a
/// copy of the synthetic map), and `intrface.lst` with rows 110 and 111 for
/// the area's picture and label.
fn corpus_and_layer() -> (tempfile::TempDir, tempfile::TempDir) {
    let base = corpus();
    let layer = tempfile::tempdir().unwrap();
    let root = layer.path();
    for dir in ["data", "maps", "art/intrface"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("data/city.txt"), city()).unwrap();
    let maps = format!(
        "{}[Map 004]\nlookup_name={NAME}\nmap_name=testtown\n",
        vault_fixtures::fallout2::MAPS
    );
    std::fs::write(root.join("data/maps.txt"), maps).unwrap();
    let map = std::fs::read(base.path().join("maps/synthetic.map")).unwrap();
    std::fs::write(
        root.join("maps/testtown.map"),
        vault_fixtures::fallout2::named_map(map, "testtown.map", 0, 20100, 0),
    )
    .unwrap();
    let list = std::fs::read_to_string(base.path().join("art/intrface/intrface.lst")).unwrap();
    let mut rows: Vec<&str> = list.lines().collect();
    assert_eq!(rows.len(), PICTURE_ROW);
    rows.extend(["wtown49.frm", "wlabel49.frm"]);
    let interface = root.join("art/intrface");
    std::fs::write(interface.join("intrface.lst"), rows.join("\n") + "\n").unwrap();
    let frm = crate::map_preview::fixture::frm;
    std::fs::write(interface.join("wtown49.frm"), frm(453, 444, PICTURE)).unwrap();
    std::fs::write(interface.join("wlabel49.frm"), frm(60, 18, LABEL)).unwrap();
    (base, layer)
}

/// The base corpus with the layer mounted over it as the settings' mod
/// list mounts it.
fn mount(base: &Path, layer: &Path) -> Arc<dyn Vfs> {
    let vfs: Arc<dyn Vfs> = Arc::new(LocalDirProvider::mount(base).unwrap());
    PreviewArgs::mount_mods(vfs, &ModList::Paths(vec![layer.to_path_buf()])).unwrap()
}

/// A new Fallout 2 game on the layer's `testtown.map` (map 4, area 49),
/// begun as SPEC-018 §6.5 begins one (the game profile, the clock, the
/// 1000-map automap database a slot needs).
fn new_game(vfs: Arc<dyn Vfs>, storage: &Arc<dyn StorageBackend>) -> MapPreview {
    let mut preview = MapPreview::load(
        vfs,
        "maps/synthetic.map",
        "english",
        Some("premade/synthetic.gcd"),
        1,
    )
    .unwrap();
    preview.storage = Some(storage.clone());
    let tables = preview.host.load_fallout2_tables().unwrap();
    let start = tables.maps.match_name(b"testtown.map");
    assert_eq!(start, MAP);
    assert_eq!(tables.city.area_of_map(MAP), AREA as i32);
    preview
        .host
        .begin_fallout2_game_on(tables, "maps/testtown.map");
    preview.host.load_map("maps/testtown.map").unwrap();
    preview.image().unwrap();
    preview
}
fn pixel(image: &vault_render::IndexedImage, [x, y]: [i32; 2]) -> u8 {
    image.pixels()[(y * image.width() as i32 + x) as usize]
}
fn town(preview: &MapPreview) -> &Town2Screen {
    match &preview.screen {
        Screen::Town2(town) => town,
        _ => panic!("the Fallout 2 town map is not open"),
    }
}
/// The parts of the Fallout 2 state a load must give back.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    area: i32,
    entrance: i32,
    position: [i32; 2],
    /// Every area's known value, lock and entrance states.
    areas: Vec<(u8, bool, Vec<bool>)>,
    known_cities: Vec<usize>,
    map: i32,
}
fn kept(preview: &mut MapPreview) -> Kept {
    let known_cities = preview.known_cities();
    let map = preview.host.world.map.header.map_number;
    let state = state(preview);
    Kept {
        area: state.area,
        entrance: state.entrance,
        position: state.position,
        areas: state
            .areas
            .iter()
            .map(|area| (area.known, area.locked, area.entrances.clone()))
            .collect(),
        known_cities,
        map,
    }
}
/// The town list's rows on the world map: row 0 the area's label art, the
/// six others empty (the frame only, no name text and no label art).
fn check_town_list(preview: &mut MapPreview) {
    assert_eq!(preview.known_cities(), [AREA]);
    let image = preview.image().unwrap();
    let green = ColorKey::GREEN.resolve(&preview.palette);
    let [x, y] = panel::row_label(0);
    assert_eq!(pixel(&image, [x, y]), LABEL, "row 0 is {NAME}'s label");
    assert_eq!(pixel(&image, [x + 59, y + 17]), LABEL);
    for k in 1..panel::ROWS {
        let [x, y] = panel::row_label(k);
        for row in y..y + 18 {
            for column in x..x + 59 {
                let found = pixel(&image, [column, row]);
                assert_eq!(found, FRAME, "row {k} at {:?} is blank", [column, row]);
                assert_ne!(found, green);
            }
        }
    }
}
/// A town map as shown: its city, its markers (slot and anchor) and the
/// frame's pixels.
type TownView = (usize, Vec<(usize, [i32; 2])>, Vec<u8>);
/// The town map's picture, markers and rows, for comparing.
fn town_view(preview: &mut MapPreview) -> TownView {
    preview.hover([300, 60]);
    let image = preview.image().unwrap();
    let town = town(preview);
    (town.city, town.markers.clone(), image.pixels().to_vec())
}
/// The town map from the world map's Town/World button.
fn town_from_world(preview: &mut MapPreview) {
    open(preview);
    click(preview, [522, 441]);
    let town = town(preview);
    assert_eq!((town.city, town.origin), (AREA, TownOrigin::TownWorld));
}
fn save(preview: &mut MapPreview, slot: &str) {
    let info = SaveInfo {
        description: slot.as_bytes().to_vec(),
        host_date: [0; 3],
        host_time: 0,
        thumbnail: None,
    };
    preview.write_game_slot(slot, &info).unwrap();
}

#[test]
fn a_mod_layer_city_table_adds_area_49_with_its_town_map_and_entrances() {
    let (base, layer) = corpus_and_layer();
    let storage: Arc<dyn StorageBackend> = Arc::new(MemoryStorage::new());
    let vfs = mount(base.path(), layer.path());
    let mut preview = new_game(vfs.clone(), &storage);
    // The layer's table, not the corpus's: 50 areas, 0-3 off and unknown,
    // 4-48 absent, 49 the current one, visited, at its entrance 0.
    {
        let state = state(&mut preview);
        assert_eq!(state.tables.city.count(), AREA + 1);
        assert_eq!(state.tables.city.get(AREA as i32).unwrap().name, NAME);
        assert!((4..AREA).all(|n| state.tables.city.get(n as i32).is_none()));
        assert_eq!((state.area, state.entrance), (AREA as i32, 0));
        assert_eq!(state.position, [600, 500]);
        assert!(state.areas[..AREA].iter().all(|area| area.known == 0));
        assert_eq!(state.areas[AREA].known, 2);
        assert_eq!(state.areas[AREA].entrances, [true, true, false]);
    }
    // A save on the area's map at once, before any world or town map.
    let fresh = kept(&mut preview);
    assert_eq!(fresh.map, MAP);
    save(&mut preview, "SLOT01");
    // The town list: Area 49 alone, cleanly; its town map from the
    // Town/World button, with the one known entrance that has a marker
    // (1 has none, 2 is not known).
    town_from_world(&mut preview);
    assert_eq!(town(&preview).markers, [(0, ANCHOR)]);
    let image = preview.image().unwrap();
    assert_eq!(pixel(&image, [30, 30]), PICTURE, "the area's picture");
    assert_eq!(
        pixel(&image, ui2::entrance_triangle(ANCHOR)),
        7,
        "its marker"
    );
    let first_view = town_view(&mut preview);
    click(&mut preview, [522, 441]);
    assert!(matches!(preview.screen, Screen::World2(_)));
    check_town_list(&mut preview);
    // Its row while the party is in it enters it: the town map again.
    click(&mut preview, [510, 140]);
    run(&mut preview, 1000, 100, |preview| {
        matches!(preview.screen, Screen::Town2(_))
    });
    let shown_town = town(&preview);
    assert_eq!(
        (shown_town.city, shown_town.origin),
        (AREA, TownOrigin::Entered)
    );
    assert_eq!(shown_town.markers, [(0, ANCHOR)]);
    // The marker's centre loads the area's map at entrance 0.
    let centre = {
        let [x, y] = ui2::entrance_triangle(ANCHOR);
        [x + 12, y + 4]
    };
    preview.hover(centre);
    click(&mut preview, centre);
    assert!(
        matches!(preview.screen, Screen::Map),
        "{}",
        String::from_utf8_lossy(&preview.status)
    );
    assert_eq!(preview.host.world.map.header.map_number, MAP);
    assert_eq!(state(&mut preview).area, AREA as i32);
    assert_eq!(state(&mut preview).entrance, 0);
    // An exit grid's map -1 on the area's map: the area's town map.
    preview.host.request_transition(vault_core::Transition {
        map: -1,
        elevation: -1,
        hex: -1,
        facing: -1,
    });
    assert!(preview.host.process_transition().unwrap());
    preview.image().unwrap();
    let shown_town = town(&preview);
    assert_eq!(
        (shown_town.city, shown_town.origin),
        (AREA, TownOrigin::Transition)
    );
    assert_eq!(shown_town.markers, [(0, ANCHOR)]);
    // No slot is written while the town map holds no loaded map (the save
    // screen opens only on the map).
    let info = SaveInfo {
        description: b"Town map".to_vec(),
        host_date: [0; 3],
        host_time: 0,
        thumbnail: None,
    };
    let refused = preview.write_game_slot("SLOT03", &info).unwrap_err();
    assert!(refused.to_string().contains("loaded map"), "{refused}");
    // Its marker's centre enters the area's map again.
    preview.hover(centre);
    click(&mut preview, centre);
    assert!(matches!(preview.screen, Screen::Map));
    assert_eq!(preview.host.world.map.header.map_number, MAP);
    // A script learns entrance 2; a second save, made on the map after the
    // world and town maps, keeps it.
    state(&mut preview).areas[AREA].entrances[2] = true;
    let travelled = kept(&mut preview);
    save(&mut preview, "SLOT02");
    town_from_world(&mut preview);
    assert_eq!(
        town(&preview).markers,
        [(0, ANCHOR), (2, [320, 320])],
        "entrance 2's marker"
    );
    let second_view = town_view(&mut preview);

    for (slot, expected, view) in [
        ("SLOT01", &fresh, &first_view),
        ("SLOT02", &travelled, &second_view),
    ] {
        let mut loaded = new_game(vfs.clone(), &storage);
        // Move the new game away from what the slot holds first.
        state(&mut loaded).areas[AREA].entrances[0] = false;
        state(&mut loaded).entrance = -1;
        loaded.read_game_slot(slot).unwrap();
        loaded.image().unwrap();
        let after = kept(&mut loaded);
        assert_eq!(after.area, expected.area, "{slot} current city");
        assert_eq!(after.entrance, expected.entrance, "{slot} entrance");
        assert_eq!(after.position, expected.position, "{slot} position");
        assert_eq!(
            after.areas, expected.areas,
            "{slot} known, visited, entrances"
        );
        assert_eq!(after.known_cities, [AREA], "{slot} town list");
        assert_eq!(after.map, MAP, "{slot} map");
        assert!(
            slot != "SLOT02" || after.areas[AREA].2[2],
            "{slot} entrance 2"
        );
        // The same town map and town list as before.
        town_from_world(&mut loaded);
        assert_eq!(&town_view(&mut loaded), view, "{slot} town map");
        click(&mut loaded, [522, 441]);
        check_town_list(&mut loaded);
    }
    assert_eq!(slots(&storage), ["slot01", "slot02"]);
}

/// The slot folders written.
fn slots(storage: &Arc<dyn StorageBackend>) -> Vec<String> {
    let mut slots: Vec<String> = storage
        .list(crate::storage::Namespace::Savegame, None)
        .unwrap()
        .into_iter()
        .filter_map(|key| key.split('/').next().map(str::to_owned))
        .collect();
    slots.dedup();
    slots
}
