//! Seamless edges in the shell (owner brief
//! `docs/seamless-overland-edges.md` §3.5, §4 and §5): the strip a skirt
//! draws and its pixel offset. The sessions walking across borders are in
//! `seamless_session_tests.rs`.
use super::*;

/// The squares flagged in `strip`, as (column, row) ranges.
fn extent(strip: &[bool]) -> ([i32; 2], [i32; 2]) {
    let squares: Vec<i32> = (0..10000)
        .filter(|square| strip[*square as usize])
        .collect();
    let columns = squares.iter().map(|square| square % 100);
    let rows = squares.iter().map(|square| square / 100);
    (
        [columns.clone().min().unwrap(), columns.max().unwrap()],
        [rows.clone().min().unwrap(), rows.max().unwrap()],
    )
}

#[test]
fn the_strip_is_the_neighbours_squares_next_to_the_shared_border() {
    // A north neighbour shows its south side: rows 143-154 for 12 hexes,
    // square rows 71-77, every column.
    let south = strip_squares(EdgeSide::South, 12);
    assert_eq!(extent(&south), ([0, 99], [71, 77]));
    assert_eq!(south.iter().filter(|flag| **flag).count(), 700);
    // A south neighbour shows its north side: rows 45-56.
    assert_eq!(
        extent(&strip_squares(EdgeSide::North, 12)),
        ([0, 99], [22, 28])
    );
    // An east neighbour (screen right) shows its west side: columns
    // 144-155, square columns 72-77; a west neighbour its east side.
    assert_eq!(
        extent(&strip_squares(EdgeSide::West, 12)),
        ([72, 77], [0, 99])
    );
    assert_eq!(
        extent(&strip_squares(EdgeSide::East, 12)),
        ([22, 28], [0, 99])
    );
    // One hex deep: the squares holding the line itself.
    assert_eq!(
        extent(&strip_squares(EdgeSide::South, 1)),
        ([0, 99], [77, 77])
    );
    assert!(strip_squares(EdgeSide::South, 0).iter().all(|flag| !flag));
    for side in [
        EdgeSide::North,
        EdgeSide::South,
        EdgeSide::East,
        EdgeSide::West,
    ] {
        assert_eq!(opposite(opposite(side)), side);
    }
}

/// Every square of the strip, displaced onto the current map, has a hex
/// beyond the current map's border line on the edge's side, at most the
/// skirt's depth away (one more for east and west, whose neighbour line
/// lies two columns beyond), and none deeper than the squares reach.
#[test]
fn the_displaced_strip_lies_just_beyond_the_current_border() {
    for side in [
        EdgeSide::North,
        EdgeSide::South,
        EdgeSide::East,
        EdgeSide::West,
    ] {
        let edge = SeamlessEdge {
            side,
            skirt_hexes: 6,
            ..SeamlessEdge::default()
        };
        let (columns, rows) = seamless::displacement(&edge);
        let strip = strip_squares(opposite(side), edge.skirt_hexes);
        for square in (0..10000).filter(|square| strip[*square as usize]) {
            let (column, row) = (2 * (square % 100), 2 * (square / 100));
            let distances: Vec<i32> = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .into_iter()
                .map(|(dc, dr)| {
                    let (c, r) = (column + dc + columns, row + dr + rows);
                    // The current map's border distance, extended past
                    // its grid.
                    match side {
                        EdgeSide::North => r - seamless::NORTH_ROW,
                        EdgeSide::South => seamless::SOUTH_ROW - r,
                        EdgeSide::East => c - seamless::EAST_COLUMN,
                        EdgeSide::West => seamless::WEST_COLUMN - c,
                    }
                })
                .collect();
            let depth = i32::from(edge.skirt_hexes) + 1;
            assert!(
                distances.iter().any(|d| (-depth..0).contains(d)),
                "{side:?} square {square}: {distances:?}"
            );
            assert!(
                distances.iter().all(|d| (-depth - 1..=0).contains(d)),
                "{side:?} square {square}: {distances:?}"
            );
        }
        // The offset is the projection's for that displacement.
        let offset = hex_displacement_pixels(columns, rows);
        let grid = vault_formats::HexGrid::default();
        let here = 100 + 200 * 100;
        let there = (100 + columns) + 200 * (100 + rows);
        if (0..40000).contains(&there) && (0..200).contains(&(100 + columns)) {
            let [x0, y0] = grid.hex_reference(here).unwrap();
            let [x1, y1] = grid.hex_reference(there).unwrap();
            assert_eq!([x0 + offset[0], y0 + offset[1]], [x1, y1], "{side:?}");
        }
    }
}

#[test]
fn a_neighbours_file_name_comes_from_its_header() {
    let mut map = MapFile::parse(&vault_fixtures::world::preview_map(), &|pid: u32| {
        let category = (pid >> 24) as u8;
        Ok(
            vault_formats::pro::Prototype::parse(&vault_fixtures::world::prototype(
                category,
                if category == 0 { 1 } else { 5 },
            ))?
            .info(),
        )
    })
    .unwrap();
    map.header.name = *b"EDGE01.MAP\0\0\0\0\0\0";
    assert_eq!(neighbour_file_name(&map).as_deref(), Some("edge01.map"));
    map.header.name = [0; 16];
    assert_eq!(neighbour_file_name(&map), None);
}
