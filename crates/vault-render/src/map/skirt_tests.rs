//! Owner brief `docs/seamless-overland-edges.md` §5: the border skirt, a
//! neighbour map's floor drawn unlit under a refresh, beyond one border.
//! Both render paths start from the same skirted canvas, so the reference,
//! the CPU executor and the GPU executor (when a device exists) draw the
//! same pixels; without a skirt every refresh is drawn as before.
use super::instanced_tests::{Fixture, Options, gpu_executor, parity, pattern, scene_of, view_at};
use super::tests::Keyed;
use super::*;
use crate::layers::gpu;
use std::collections::BTreeMap;

/// The neighbour's tile art: its own patterns under the same indexes, so
/// the skirt's pixels are told apart from the current map's.
fn neighbour_art() -> Keyed {
    let mut art = BTreeMap::new();
    art.insert(
        (true, 4),
        pattern(80, 36, |x, y| match (x + 3 * y) % 13 {
            0 => 0,
            value => 60 + value as u8,
        }),
    );
    art.insert((true, 5), pattern(80, 36, |x, _| 80 + (x % 7) as u8));
    Keyed(art)
}

/// The squares of the neighbour's last three square columns (hex columns
/// 194-199): the strip six hexes deep that a neighbour displaced by -200
/// columns shows beyond the current map's column 0.
fn strip() -> Vec<bool> {
    (0..10000).map(|square| square % 100 >= 97).collect()
}

/// A view centred on hex 402 (column 2, row 2): the void beyond column 0
/// fills the right of the view.
fn corner_view() -> MapView {
    view_at(402, [640, 380])
}

#[test]
fn even_displacements_line_up_every_hex_and_square() {
    for (columns, rows) in [(0, 0), (-200, 0), (200, 4), (6, -200), (-4, 200), (2, 2)] {
        let offset = hex_displacement_pixels(columns, rows);
        let grid = HexGrid { origin: [0, 0] };
        for (column, row) in [(0, 0), (37, 101), (198, 199), (101, 0)] {
            let (moved_column, moved_row) = (column + columns, row + rows);
            if !(0..200).contains(&moved_column) || !(0..200).contains(&moved_row) {
                continue;
            }
            let at = grid.hex_reference(column + 200 * row).unwrap();
            let moved = grid.hex_reference(moved_column + 200 * moved_row).unwrap();
            assert_eq!(
                [at[0] + offset[0], at[1] + offset[1]],
                moved,
                "{columns},{rows} at {column},{row}"
            );
        }
        // A square two hexes wide moves by the same pixels.
        for square in [0, 4321, 9999] {
            let (sc, sr) = (square % 100 + columns / 2, square / 100 + rows / 2);
            if !(0..100).contains(&sc) || !(0..100).contains(&sr) {
                continue;
            }
            let at = grid.square_corner(square, false).unwrap();
            let moved = grid.square_corner(sc + 100 * sr, false).unwrap();
            assert_eq!([at[0] + offset[0], at[1] + offset[1]], moved);
        }
    }
    // Beyond the grid: 200 columns is 100 squares of 48 by -12 pixels.
    assert_eq!(hex_displacement_pixels(-200, 0), [4800, -1200]);
    assert_eq!(hex_displacement_pixels(0, -200), [-3200, -2400]);
}

#[test]
fn the_skirt_draws_the_same_canvas_on_every_path() {
    let _gpu = gpu::test_lock();
    let fixture = Fixture::new();
    let cutout = fixture.cutout();
    let art = neighbour_art();
    let squares = strip();
    let skirts = [BorderSkirt {
        map: &fixture.map,
        elevation: 0,
        art: &art,
        offset: hex_displacement_pixels(-200, 0),
        squares: &squares,
    }];
    let mut gpu = gpu_executor();
    let view = corner_view();
    for (label, options) in [
        ("skirt lit", Options::FULL),
        (
            "skirt unlit",
            Options {
                lit: false,
                cutout: false,
                outlines: false,
                cursor: false,
                overscan: false,
            },
        ),
    ] {
        let plain = scene_of(&fixture, &cutout, view, options);
        let skirted = MapScene {
            skirts: &skirts,
            ..plain
        };
        parity(
            label,
            &fixture.map,
            &fixture.objects,
            view,
            &fixture.art,
            skirted,
            &mut gpu,
        );
        let without =
            render_map_scene(&fixture.map, &fixture.objects, view, &fixture.art, plain).unwrap();
        let with =
            render_map_scene(&fixture.map, &fixture.objects, view, &fixture.art, skirted).unwrap();
        let changed: Vec<usize> = (0..with.pixels().len())
            .filter(|index| with.pixels()[*index] != without.pixels()[*index])
            .collect();
        assert!(changed.len() > 1000, "{label}: {} pixels", changed.len());
        // Under everything: only the void (index 0) shows the skirt, and
        // only beyond column 0, on the right of the view.
        for index in &changed {
            assert_eq!(without.pixels()[*index], 0, "{label}: pixel {index}");
            assert!(
                (60..=86).contains(&with.pixels()[*index]),
                "{label}: the neighbour's art"
            );
            assert!(index % 640 >= 320, "{label}: pixel {index} on the left");
        }
    }
}

#[test]
fn no_flagged_square_or_no_skirt_draws_as_before() {
    let fixture = Fixture::new();
    let cutout = fixture.cutout();
    let art = neighbour_art();
    let none = vec![false; 10000];
    let short = vec![true; 12];
    let view = corner_view();
    let plain = scene_of(&fixture, &cutout, view, Options::FULL);
    let want = render_map_scene(&fixture.map, &fixture.objects, view, &fixture.art, plain).unwrap();
    for (label, squares, elevation) in [
        ("no square", &none, 0),
        ("short flags", &short, 0),
        ("bad elevation", &strip(), 3),
    ] {
        let skirts = [BorderSkirt {
            map: &fixture.map,
            elevation,
            art: &art,
            offset: hex_displacement_pixels(-200, 0),
            squares,
        }];
        let scene = MapScene {
            skirts: &skirts,
            ..plain
        };
        let got =
            render_map_scene(&fixture.map, &fixture.objects, view, &fixture.art, scene).unwrap();
        super::instanced_tests::assert_canvas(label, &got, &want);
        let mut renderer = SceneRenderer::cpu();
        let got = renderer
            .render(&fixture.map, &fixture.objects, view, &fixture.art, scene)
            .unwrap();
        super::instanced_tests::assert_canvas(&format!("{label} (instanced)"), &got, &want);
    }
    // The skirt changes no instance: the instanced frame's list is the
    // same with and without it.
    let squares = strip();
    let skirts = [BorderSkirt {
        map: &fixture.map,
        elevation: 0,
        art: &art,
        offset: hex_displacement_pixels(-200, 0),
        squares: &squares,
    }];
    let tables = crate::layers::LookupTables::from_palette(&fixture.palette);
    let gather = |scene| {
        gather_map_frame(
            &fixture.map,
            &fixture.objects,
            view,
            &fixture.art,
            scene,
            Some(&tables),
        )
        .unwrap()
    };
    let plain_frame = gather(plain);
    let skirt_frame = gather(MapScene {
        skirts: &skirts,
        ..plain
    });
    assert!(plain_frame.base.is_none());
    assert!(skirt_frame.base.is_some());
    assert_eq!(
        plain_frame.records().unwrap(),
        skirt_frame.records().unwrap()
    );
}
