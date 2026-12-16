//! SPEC-025's synthetic overland: four 200-by-200-hex maps in a 2-by-2 grid,
//! registered by a mod layer's `[[maps]]` rows and joined by
//! `[[seamless_edges]]` rows both ways, with exit-grid lines just beyond the
//! shared inside-border lines that lead on with hex 0 ("use edge
//! alignment"). A map script counts its `map_exit_p_proc` and
//! `map_enter_p_proc` runs in two globals. Also a layer registering many
//! maps, for the map-count headroom checks. Everything here is authored for
//! Vault Engine and named for the fixture. It holds no game data.
//!
//! The writers go over a corpus that `state::write_corpus` and then
//! `campaign::write_campaign` (Fallout 1) wrote at the same root: they use
//! its exit-grid, critter, item and wall prototypes.
use crate::{campaign, fallout2, state, world};
use std::path::{Path, PathBuf};

/// The maps, as (number, file stem), in the grid:
///
/// ```text
///   700 (ov_nw) | 701 (ov_ne)        north
///   ------------+------------   west       east
///   702 (ov_sw) | 703 (ov_se)        south
/// ```
pub const NORTH_WEST: u32 = 700;
pub const NORTH_EAST: u32 = 701;
pub const SOUTH_WEST: u32 = 702;
pub const SOUTH_EAST: u32 = 703;
pub const MAPS: [(u32, &str); 4] = [
    (NORTH_WEST, "ov_nw"),
    (NORTH_EAST, "ov_ne"),
    (SOUTH_WEST, "ov_sw"),
    (SOUTH_EAST, "ov_se"),
];
/// The layer's folder below the root.
pub const LAYER: &str = "mods/overland";
/// Every map's entrance: column 100, row 100.
pub const ENTRY: i32 = 100 + 200 * 100;
/// The globals the map script counts its `map_exit_p_proc` and
/// `map_enter_p_proc` runs in.
pub const EXIT_GLOBAL: i32 = 1;
pub const ENTER_GLOBAL: i32 = 2;
/// The inside-border lines (SPEC-025 §2.1): rows 45 and 154, columns 45
/// and 155. The exit grids lie one hex beyond them.
pub const NORTH_ROW: i32 = 45;
pub const SOUTH_ROW: i32 = 154;
pub const EAST_COLUMN: i32 = 45;
pub const WEST_COLUMN: i32 = 155;
/// The exit grids' facing, which a seamless crossing ignores.
pub const GRID_FACING: i32 = 5;
/// The container on the south-west map, and where it stands.
pub const CRATE: u32 = 90;
pub const CRATE_HEX: i32 = 110 + 200 * 110;
/// The companion critter on the south-west map, and where it stands.
pub const COMPANION: u32 = 91;
pub const COMPANION_HEX: i32 = 102 + 200 * 100;
/// An exit grid of the south-east map that leads to the north-west map,
/// which has no edge row from it: an ordinary transition.
pub const PLAIN_GRID_HEX: i32 = 120 + 200 * 100;

/// The edges, as (from map, side, to map): every shared border both ways.
pub const EDGES: [(u32, &str, u32); 8] = [
    (SOUTH_WEST, "north", NORTH_WEST),
    (NORTH_WEST, "south", SOUTH_WEST),
    (NORTH_WEST, "east", NORTH_EAST),
    (NORTH_EAST, "west", NORTH_WEST),
    (NORTH_EAST, "south", SOUTH_EAST),
    (SOUTH_EAST, "north", NORTH_EAST),
    (SOUTH_EAST, "west", SOUTH_WEST),
    (SOUTH_WEST, "east", SOUTH_EAST),
];

/// The hexes of the exit-grid line beyond `side`'s border line: the whole
/// line's length, one hex outside it.
pub fn grid_line(side: &str) -> Vec<i32> {
    let columns = EAST_COLUMN..=WEST_COLUMN;
    let rows = NORTH_ROW..=SOUTH_ROW;
    match side {
        "north" => columns
            .map(|column| column + 200 * (NORTH_ROW - 1))
            .collect(),
        "south" => columns
            .map(|column| column + 200 * (SOUTH_ROW + 1))
            .collect(),
        "east" => rows.map(|row| EAST_COLUMN - 1 + 200 * row).collect(),
        "west" => rows.map(|row| WEST_COLUMN + 1 + 200 * row).collect(),
        _ => panic!("fixture side"),
    }
}

/// The map script: `map_exit_p_proc` and `map_enter_p_proc` each add 1 to
/// their global.
fn counting_script() -> Vec<u8> {
    let add = |global: i32| {
        [
            state::push(global),
            state::push(global),
            state::instruction(0x80c5),
            state::push(1),
            state::instruction(0x8039),
            state::instruction(0x80c6),
        ]
        .concat()
    };
    state::program(
        &[],
        &[
            (b"start", state::returning(Vec::new())),
            (b"map_enter_p_proc", state::returning(add(ENTER_GLOBAL))),
            (b"map_exit_p_proc", state::returning(add(EXIT_GLOBAL))),
        ],
    )
}

/// A map named `name` with map number `number`, map script reference
/// `script` (0 for none) and `objects` on elevation 0, over the synthetic
/// floor on all three elevations, entered at [`ENTRY`] facing 0. Its flags
/// are a fresh map's.
pub fn overland_map(name: &str, number: u32, script: i32, objects: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = world::preview_map();
    bytes.truncate(248 + 120000);
    // No map script records in any of the five categories.
    bytes.extend(world::words(&[0; 5]));
    bytes.extend(world::words(&[objects.len() as i32, objects.len() as i32]));
    for record in objects {
        bytes.extend(record);
    }
    bytes.extend(world::words(&[0, 0]));
    let mut bytes = fallout2::named_map(bytes, name, script, ENTRY, 0);
    world::word(&mut bytes, 0x28, 0);
    world::word(&mut bytes, 0x34, number as i32);
    bytes
}

/// A wall (the synthetic wall prototype) with object id `id` on `hex`: it
/// blocks movement.
pub fn wall(id: u32, hex: i32) -> Vec<u8> {
    world::object(3, hex, id, &[])
}

fn companion() -> Vec<u8> {
    let mut record = world::object(1, COMPANION_HEX, COMPANION, &[]);
    world::word(&mut record, 0x6c, 0);
    world::word(&mut record, 0x74, 30);
    record
}

fn container() -> Vec<u8> {
    let mut record = world::object(0, CRATE_HEX, CRATE, &[]);
    world::word(&mut record, 0x24, 16);
    world::word(&mut record, 0x2c, 1);
    record
}

/// Append `row` to the base `scripts.lst` and return its index.
fn add_script_row(root: &Path, row: &str) -> i32 {
    let list = root.join("scripts/scripts.lst");
    let mut text = std::fs::read_to_string(&list).unwrap();
    let index = text.lines().count() as i32;
    text.push_str(row);
    text.push('\n');
    std::fs::write(&list, text).unwrap();
    index
}

/// What [`write_overland`] wrote: the layer folder and the map script's
/// `scripts.lst` index.
pub struct Overland {
    pub layer: PathBuf,
    pub script: i32,
}

/// Write the overland layer at `root/`[`LAYER`] over the corpus at `root`
/// (see the module comment): its four maps, the counting map script (in
/// the base `scripts.lst`), and the manifest with the `[[maps]]` and
/// `[[seamless_edges]]` rows. `extra_rows` is appended to the manifest.
/// With `walled`, the north-west map holds a block of walls over every hex
/// within 4 of where a crossing from the south-west map's column 100
/// arrives (column 100, row 152), so the arrival snap finds no free hex.
pub fn write_overland(root: &Path, walled: bool, extra_rows: &str) -> Overland {
    // SPEC-007: the player's walk art, from the stand art.
    std::fs::copy(
        root.join("art/critters/sampleaa.frm"),
        root.join("art/critters/sampleab.frm"),
    )
    .unwrap();
    std::fs::write(root.join("scripts/ovmap.int"), counting_script()).unwrap();
    let script = add_script_row(root, "ovmap.int # local_vars=0");
    let layer = root.join(LAYER);
    std::fs::create_dir_all(layer.join("maps")).unwrap();
    let mut manifest = String::from("name = \"Synthetic overland\"\nversion = \"1.0.0\"\n");
    for (number, stem) in MAPS {
        let mut objects = Vec::new();
        let mut id = 100;
        for (from, side, to) in EDGES {
            if from != number {
                continue;
            }
            for hex in grid_line(side) {
                objects.push(campaign::exit_to(id, hex, to as i32, 0, 0, GRID_FACING));
                id += 1;
            }
        }
        if number == SOUTH_WEST {
            objects.push(container());
            objects.push(companion());
        }
        if number == SOUTH_EAST {
            objects.push(campaign::exit_to(
                id,
                PLAIN_GRID_HEX,
                NORTH_WEST as i32,
                0,
                0,
                GRID_FACING,
            ));
            id += 1;
        }
        if walled && number == NORTH_WEST {
            for row in 147..=SOUTH_ROW {
                for column in 94..=106 {
                    objects.push(wall(id, column + 200 * row));
                    id += 1;
                }
            }
        }
        objects.sort_by_key(|record| i32::from_be_bytes(record[4..8].try_into().unwrap()));
        let name = format!("{}.map", stem.to_ascii_uppercase());
        let bytes = overland_map(&name, number, script + 1, &objects);
        std::fs::write(layer.join(format!("maps/{stem}.map")), bytes).unwrap();
        manifest += &format!("\n[[maps]]\nfile = \"{stem}.map\"\nnumber = {number}\n");
    }
    for (from, side, to) in EDGES {
        manifest += &format!(
            "\n[[seamless_edges]]\nfrom_map = {from}\nfrom_elevation = 0\nside = \"{side}\"\n\
             to_map = {to}\nto_elevation = 0\n"
        );
    }
    manifest += extra_rows;
    std::fs::write(layer.join("vault-mod.toml"), manifest).unwrap();
    std::fs::write(
        root.join("load_order.toml"),
        format!("layers = [\"{LAYER}\"]\n"),
    )
    .unwrap();
    Overland { layer, script }
}

/// The folder of [`write_many_maps`]'s layer below the root.
pub const MANY_LAYER: &str = "mods/many";
/// The file stem of registered map `number`: at most 8 bytes.
pub fn many_stem(number: u32) -> String {
    format!("m{number}")
}

/// Write a layer at `root/`[`MANY_LAYER`] registering `count` maps,
/// numbers 66 up, each named [`many_stem`]. Only the first and the last
/// map files are written (a registration names a file; the registry does
/// not open it), each a plain [`overland_map`] with no objects. Returns the
/// layer folder.
pub fn write_many_maps(root: &Path, count: u32) -> PathBuf {
    let layer = root.join(MANY_LAYER);
    std::fs::create_dir_all(layer.join("maps")).unwrap();
    let mut manifest = String::from("name = \"Many maps\"\n");
    let last = 66 + count - 1;
    for number in 66..=last {
        let stem = many_stem(number);
        manifest += &format!("\n[[maps]]\nfile = \"{stem}.map\"\nnumber = {number}\n");
        if number == 66 || number == last {
            let name = format!("{}.MAP", stem.to_ascii_uppercase());
            std::fs::write(
                layer.join(format!("maps/{stem}.map")),
                overland_map(&name, number, 0, &[]),
            )
            .unwrap();
        }
    }
    std::fs::write(layer.join("vault-mod.toml"), manifest).unwrap();
    layer
}
