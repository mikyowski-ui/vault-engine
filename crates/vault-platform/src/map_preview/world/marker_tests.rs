//! SPEC-014 §3.40 "Hit area" on the Fallout 1 town map: a marker reacts
//! where `hotspot1.frm` (the hollow triangle) or `hotspot2.frm` (the
//! filled one) is not transparent, so the filled triangle's shape, the
//! hollow one's inside included; the label and the rest of the button do
//! not react. Synthetic triangles
//! ([`vault_fixtures::world::marker_triangles`]) in place of the solid
//! rectangles the other tests use, on Vault 13's town map before tick
//! 864000 (its Cavern Entrance alone, the triangle at (214, 309)).
use super::{super::TownScreen, TownOrigin, click, corpus, preview};
use crate::map_preview::{MapPreview, Screen};
use vault_core::{ui::ColorKey, worldmap::screen};
use vault_fixtures::world::{marker_filled, marker_outline, marker_triangles};

const HOLLOW: u8 = 7;
const FILLED: u8 = 8;
/// The Cavern Entrance's triangle.
const TRIANGLE: [i32; 2] = [214, 309];
/// The centroid of the synthetic downward triangle: a transparent pixel of
/// the hollow art inside the filled one.
const CENTRE: [i32; 2] = [12, 4];
/// A picture pixel far from the marker, its button and its label.
const AWAY: [i32; 2] = [100, 100];
/// Interior points: transparent in the hollow art, opaque in the filled.
const INTERIOR: [[i32; 2]; 5] = [CENTRE, [8, 3], [16, 6], [12, 10], [12, 1]];
/// Outline points: opaque in both arts.
const OUTLINE: [[i32; 2]; 7] = [[0, 0], [24, 0], [12, 0], [12, 12], [5, 5], [19, 5], [9, 9]];
/// Inside the 25-by-13 box but outside the filled triangle.
const CORNERS: [[i32; 2]; 5] = [[0, 12], [24, 12], [0, 6], [23, 10], [1, 2]];

/// Which marker arts the corpus holds.
#[derive(Clone, Copy, Debug)]
enum Arts {
    Both,
    HollowOnly,
    FilledOnly,
    Neither,
}

/// The world-map corpus with the synthetic triangles in place of the solid
/// markers (`arts` of them), and font 101 so the hover label draws.
fn corpus_with(arts: Arts) -> tempfile::TempDir {
    let dir = corpus();
    let interface = dir.path().join("art/intrface");
    let (hollow, filled) = marker_triangles(HOLLOW, FILLED);
    let (one, two) = match arts {
        Arts::Both => (Some(hollow), Some(filled)),
        Arts::HollowOnly => (Some(hollow), None),
        Arts::FilledOnly => (None, Some(filled)),
        Arts::Neither => (None, None),
    };
    for (name, art) in [("hotspot1.frm", one), ("hotspot2.frm", two)] {
        match art {
            Some(bytes) => std::fs::write(interface.join(name), bytes).unwrap(),
            None => std::fs::remove_file(interface.join(name)).unwrap(),
        }
    }
    std::fs::write(
        dir.path().join("font1.aaf"),
        vault_fixtures::state::preview_aaf(),
    )
    .unwrap();
    // The marker's label: `worldmap.msg` 200 + 10t + k for town 0, slot 0.
    let messages = dir.path().join("text/english/game/worldmap.msg");
    let mut text = std::fs::read(&messages).unwrap_or_default();
    text.extend_from_slice(b"{200}{}{Test Entrance}\n");
    std::fs::write(messages, text).unwrap();
    dir
}
/// Window pixel of local marker pixel `local`.
fn at([x, y]: [i32; 2]) -> [i32; 2] {
    [TRIANGLE[0] + x, TRIANGLE[1] + y]
}
fn town(preview: &MapPreview) -> &TownScreen {
    match &preview.screen {
        Screen::Town(town) => town,
        _ => panic!("the town map is not open"),
    }
}
/// The current town's (Vault 13's) town map, as an exit grid's map -1
/// opens it, with its one marker.
fn town_map(root: &std::path::Path) -> MapPreview {
    let mut preview = preview(root);
    preview.open_town_map();
    let town = town(&preview);
    assert_eq!((town.town, town.origin), (0, TownOrigin::Transition));
    assert_eq!(town.buttons.len(), 1);
    assert_eq!(screen::marker_triangle(town.buttons[0].rect), TRIANGLE);
    assert_eq!(town.buttons[0].label, 200);
    preview
}
/// The pointer moves to `point`; the marker the town map's hit test finds.
fn hover(preview: &mut MapPreview, point: [i32; 2]) -> Option<usize> {
    preview.hover(point);
    assert_eq!(preview.pointer.at, Some(point));
    preview.marker_at(town(preview), point)
}
/// Whether the marker's label shows: key 992 in its button's top ten rows.
fn label_shown(preview: &mut MapPreview) -> bool {
    let [x, y, w, _] = town(preview).buttons[0].rect;
    let image = preview.image().unwrap();
    let key = ColorKey(screen::LABEL_KEY).resolve(&preview.palette);
    (y..y + 10).any(|row| {
        (x..x + w)
            .any(|column| image.pixels()[(row * image.width() as i32 + column) as usize] == key)
    })
}
/// A press at `point` and a release away from the marker (which chooses
/// nothing): the marker the press took.
fn press_only(preview: &mut MapPreview, point: [i32; 2]) -> Option<usize> {
    preview.click(point, false);
    let pressed = town(preview).press.pressed();
    preview.hover(AWAY);
    preview.release(Some(AWAY), false);
    assert!(matches!(preview.screen, Screen::Town(_)));
    assert_eq!(town(preview).press.pressed(), None);
    pressed
}
/// Whether local pixel `local` reacts with `arts`.
fn reacts(arts: Arts, [x, y]: [i32; 2]) -> bool {
    let inside = (0..25).contains(&x) && (0..13).contains(&y);
    let (x, y) = (x.max(0) as usize, y.max(0) as usize);
    inside
        && match arts {
            Arts::Both | Arts::FilledOnly => marker_filled(x, y),
            Arts::HollowOnly => marker_outline(x, y),
            Arts::Neither => true,
        }
}
/// The release loaded the Cavern Entrance's map (V13ENT).
fn entered(preview: &MapPreview) {
    assert!(
        matches!(preview.screen, Screen::Map),
        "{}",
        String::from_utf8_lossy(&preview.status)
    );
    assert_eq!(
        preview.host.world.current_map_name().as_deref(),
        Some("V13ENT.SAV")
    );
}

#[test]
fn spec014_fallout1_hit_area_the_hollow_triangles_inside_reacts_and_enters() {
    let dir = corpus_with(Arts::Both);
    let mut preview = town_map(dir.path());
    let image = preview.image().unwrap();
    let pixel = |local: [i32; 2]| {
        let [x, y] = at(local);
        image.pixels()[(y * image.width() as i32 + x) as usize]
    };
    assert_eq!(pixel([0, 0]), HOLLOW, "the hollow triangle's corner");
    assert_eq!(pixel([12, 12]), HOLLOW, "its apex");
    assert_eq!(pixel(CENTRE), 60, "the picture through its inside");
    assert!(!label_shown(&mut preview), "no label at rest");
    for local in INTERIOR.into_iter().chain(OUTLINE) {
        let point = at(local);
        assert_eq!(hover(&mut preview, point), Some(0), "hover {local:?}");
        assert!(label_shown(&mut preview), "the label over {local:?}");
        assert_eq!(press_only(&mut preview, point), Some(0), "press {local:?}");
    }
    // Held on the centre, the pressed (filled) triangle shows; released
    // there, the entrance loads.
    let centre = at(CENTRE);
    preview.hover(centre);
    preview.click(centre, false);
    let image = preview.image().unwrap();
    assert_eq!(
        image.pixels()[(centre[1] * image.width() as i32 + centre[0]) as usize],
        FILLED
    );
    preview.release(Some(centre), false);
    entered(&preview);
}

#[test]
fn spec014_fallout1_hit_area_corners_the_label_and_the_button_do_not_react() {
    let dir = corpus_with(Arts::Both);
    let mut preview = town_map(dir.path());
    let [x, y, w, h] = town(&preview).buttons[0].rect;
    let points = CORNERS.map(at).into_iter().chain([
        // The button rectangle left of the triangle, its label row straight
        // above it, its far corner; just outside the box; well away.
        [x + 4, y + 12],
        [TRIANGLE[0] + 12, y + 2],
        [x + w - 2, y + h - 1],
        at([25, 0]),
        at([-1, 0]),
        at([12, 13]),
        AWAY,
    ]);
    for point in points {
        assert_eq!(hover(&mut preview, point), None, "hover {point:?}");
        assert!(!label_shown(&mut preview), "no label at {point:?}");
        click(&mut preview, point);
        assert!(
            matches!(preview.screen, Screen::Town(_)),
            "{point:?} chose nothing"
        );
        assert_eq!(town(&preview).press.pressed(), None);
    }
}

#[test]
fn spec014_fallout1_hit_area_with_one_art_or_none() {
    for arts in [Arts::HollowOnly, Arts::FilledOnly, Arts::Neither] {
        let dir = corpus_with(arts);
        let mut preview = town_map(dir.path());
        for y in -1..=13 {
            for x in -1..=25 {
                let expected = reacts(arts, [x, y]).then_some(0);
                assert_eq!(
                    hover(&mut preview, at([x, y])),
                    expected,
                    "{arts:?} hover {:?}",
                    [x, y]
                );
            }
        }
        for local in [CENTRE, [0, 12], [5, 5]] {
            let expected = reacts(arts, local).then_some(0);
            preview.hover(at(local));
            assert_eq!(
                press_only(&mut preview, at(local)),
                expected,
                "{arts:?} press {local:?}"
            );
        }
        let local = match arts {
            Arts::HollowOnly => [5, 5],
            Arts::FilledOnly => CENTRE,
            Arts::Neither => [0, 12],
            Arts::Both => unreachable!(),
        };
        click(&mut preview, at(local));
        entered(&preview);
    }
}
