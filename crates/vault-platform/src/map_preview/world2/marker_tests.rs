//! SPEC-014 §3.40 "Hit area", as SPEC-019 §3.13 keeps it for the Fallout 2
//! town map: a marker reacts where `hotspot1.frm` (the hollow triangle) or
//! `hotspot2.frm` (the filled one) is not transparent, so the filled
//! triangle's shape, the hollow one's inside included; the label and the
//! rest of the button do not react. Synthetic triangles
//! ([`vault_fixtures::world::marker_triangles`]) in place of the solid
//! rectangles the other tests use. Then the same points reached through
//! the shell's pointer mappings: the Vanilla frame letterboxed in the
//! window, and the unlocked widescreen layout's interface frame.
use super::{super::Town2Screen, click, corpus, open, preview, state};
use crate::{
    enhanced::{EnhancedSettings, PointerButton, ViewportMode},
    map_preview::{MapPreview, Screen, world::TownOrigin},
    preview::AssetPreview,
};
use vault_core::{
    ui::{ColorKey, fallout2 as ui2},
    worldmap::screen,
};
use vault_fixtures::world::{marker_filled, marker_outline, marker_triangles};
use vault_render::{EnhancedLayout, ScalingMode};

const HOLLOW: u8 = 7;
const FILLED: u8 = 8;
/// Arroyo's entrance 1 (Test Village, map 1): marker (150, 220) on the
/// picture at (20, 20), so anchor (170, 240) and triangle (182, 246).
const ANCHOR: [i32; 2] = [170, 240];
/// The entrance's index among the town map's markers.
const MARKER: usize = 1;
/// The centroid of the synthetic downward triangle (0, 0), (24, 0),
/// (12, 12): a transparent pixel of the hollow art inside the filled one.
const CENTRE: [i32; 2] = [12, 4];
/// A picture pixel far from every marker, button and label.
const AWAY: [i32; 2] = [300, 100];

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
    dir
}

/// The town map's triangle origin of entrance 1.
fn triangle() -> [i32; 2] {
    ui2::entrance_triangle(ANCHOR)
}
/// Window pixel of local marker pixel `local`.
fn at([x, y]: [i32; 2]) -> [i32; 2] {
    let [ox, oy] = triangle();
    [ox + x, oy + y]
}
fn town(preview: &MapPreview) -> &Town2Screen {
    match &preview.screen {
        Screen::Town2(town) => town,
        _ => panic!("the Fallout 2 town map is not open"),
    }
}
/// A game on `artemple.map` with Arroyo's town map open from the world
/// map's Town/World button.
fn town_map(root: &std::path::Path) -> MapPreview {
    let mut preview = preview(root);
    open(&mut preview);
    click(&mut preview, [522, 441]);
    let town = town(&preview);
    assert_eq!((town.city, town.origin), (0, TownOrigin::TownWorld));
    assert_eq!(town.markers, [(0, [120, 220]), (MARKER, ANCHOR)]);
    preview
}
/// The pointer moves to `point` (as the shell's hover does); the marker it
/// hovers, as the town map's hit test answers.
fn hover(preview: &mut MapPreview, point: [i32; 2]) -> Option<usize> {
    preview.hover(point);
    assert_eq!(preview.pointer.at, Some(point));
    preview.marker2_at(town(preview), point)
}
/// Whether entrance 1's label shows: key 992 within its button's top ten
/// rows, above the triangle (SPEC-014 §3.40 label at button y 0).
fn label_shown(preview: &mut MapPreview) -> bool {
    let image = preview.image().unwrap();
    let key = ColorKey(screen::LABEL_KEY).resolve(&preview.palette);
    let button = ui2::entrance_button(ANCHOR);
    (button.y..button.y + 10).any(|y| {
        (button.x..button.x + button.w)
            .any(|x| image.pixels()[(y * image.width() as i32 + x) as usize] == key)
    })
}
/// A press at `point`, then a release away from every marker (which
/// chooses nothing): the marker the press took.
fn press_only(preview: &mut MapPreview, point: [i32; 2]) -> Option<usize> {
    preview.click(point, false);
    let pressed = town(preview).press.pressed();
    preview.hover(AWAY);
    preview.release(Some(AWAY), false);
    assert!(matches!(preview.screen, Screen::Town2(_)));
    assert_eq!(town(preview).press.pressed(), None);
    pressed
}
/// Whether local pixel `local` reacts with `arts`: SPEC-014 §3.40's union
/// of the two arts' opaque pixels, or the whole box when neither exists.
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

/// Interior points: transparent in the hollow art, opaque in the filled.
const INTERIOR: [[i32; 2]; 5] = [CENTRE, [8, 3], [16, 6], [12, 10], [12, 1]];
/// Outline points: opaque in both arts (the corners, the top edge, the
/// apex and both slanted edges).
const OUTLINE: [[i32; 2]; 7] = [[0, 0], [24, 0], [12, 0], [12, 12], [5, 5], [19, 5], [9, 9]];
/// Inside the 25-by-13 box but outside the filled triangle.
const CORNERS: [[i32; 2]; 5] = [[0, 12], [24, 12], [0, 6], [23, 10], [1, 2]];

#[test]
fn spec014_hit_area_the_hollow_triangles_inside_reacts_and_enters() {
    let dir = corpus_with(Arts::Both);
    // The synthetic arts are what this test means: transparent at the
    // centre of the hollow one, opaque there in the filled one.
    assert!(!marker_outline(12, 4) && marker_filled(12, 4));
    let mut preview = town_map(dir.path());
    let image = preview.image().unwrap();
    let pixel = |local: [i32; 2]| {
        let [x, y] = at(local);
        image.pixels()[(y * image.width() as i32 + x) as usize]
    };
    assert_eq!(pixel([0, 0]), HOLLOW, "the hollow triangle's corner");
    assert_eq!(pixel([12, 12]), HOLLOW, "its apex");
    assert_ne!(pixel(CENTRE), HOLLOW, "the picture through its inside");
    assert!(!label_shown(&mut preview), "no label at rest");
    for local in INTERIOR.into_iter().chain(OUTLINE) {
        let point = at(local);
        assert_eq!(hover(&mut preview, point), Some(MARKER), "hover {local:?}");
        assert!(label_shown(&mut preview), "the label over {local:?}");
        assert_eq!(
            press_only(&mut preview, point),
            Some(MARKER),
            "press {local:?}"
        );
    }
    // Held on the centre, the pressed (filled) triangle shows.
    let centre = at(CENTRE);
    preview.hover(centre);
    preview.click(centre, false);
    let image = preview.image().unwrap();
    let [x, y] = centre;
    assert_eq!(
        image.pixels()[(y * image.width() as i32 + x) as usize],
        FILLED
    );
    // Released there: Test Village loads with entrance 1, as a press on
    // the outline does in `spec019_town_map_markers_labels_and_entering`.
    preview.release(Some(centre), false);
    assert!(
        matches!(preview.screen, Screen::Map),
        "{}",
        String::from_utf8_lossy(&preview.status)
    );
    assert_eq!(preview.host.world.map.header.map_number, 1);
    assert_eq!(state(&mut preview).entrance, 1);
    assert_eq!(state(&mut preview).area, 0);
}

#[test]
fn spec014_hit_area_corners_the_label_and_the_button_do_not_react() {
    let dir = corpus_with(Arts::Both);
    let mut preview = town_map(dir.path());
    let button = ui2::entrance_button(ANCHOR);
    let [tx, _] = triangle();
    let points = CORNERS.map(at).into_iter().chain([
        // The button rectangle left of the triangle, and its label row
        // straight above it.
        [button.x + 4, button.y + 12],
        [tx + 12, button.y + 2],
        [button.x + button.w - 2, button.y + button.h - 1],
        // Just outside the 25-by-13 box, and well away.
        at([25, 0]),
        at([-1, 0]),
        at([12, 13]),
        AWAY,
        [600, 20],
    ]);
    // The game starts on the temple, Arroyo's entrance 0.
    let entrance = state(&mut preview).entrance;
    assert_eq!(entrance, 0);
    let map = preview.host.world.map.header.map_number;
    for point in points {
        assert_eq!(hover(&mut preview, point), None, "hover {point:?}");
        assert!(!label_shown(&mut preview), "no label at {point:?}");
        click(&mut preview, point);
        assert!(
            matches!(preview.screen, Screen::Town2(_)),
            "{point:?} chose nothing"
        );
        assert_eq!(town(&preview).press.pressed(), None);
        assert_eq!(state(&mut preview).entrance, entrance);
        assert_eq!(
            preview.host.world.map.header.map_number, map,
            "no map loaded"
        );
    }
    // A press on a corner released on the triangle chooses nothing either:
    // the choice needs the press on the marker.
    preview.click(at([0, 12]), false);
    preview.release(Some(at(CENTRE)), false);
    assert!(matches!(preview.screen, Screen::Town2(_)));
}

#[test]
fn spec014_hit_area_with_one_art_or_none() {
    for arts in [Arts::HollowOnly, Arts::FilledOnly, Arts::Neither] {
        let dir = corpus_with(arts);
        let mut preview = town_map(dir.path());
        for y in -1..=13 {
            for x in -1..=25 {
                let point = at([x, y]);
                let expected = reacts(arts, [x, y]).then_some(MARKER);
                assert_eq!(
                    hover(&mut preview, point),
                    expected,
                    "{arts:?} hover {:?}",
                    [x, y]
                );
            }
        }
        // The centre and a corner through press and release.
        for local in [CENTRE, [0, 12], [5, 5]] {
            let expected = reacts(arts, local).then_some(MARKER);
            preview.hover(at(local));
            assert_eq!(
                press_only(&mut preview, at(local)),
                expected,
                "{arts:?} press {local:?}"
            );
        }
        // A reacting pixel of each enters: on the hollow art's outline, in
        // the filled art's inside, at a corner of the box with no art.
        let local = match arts {
            Arts::HollowOnly => [5, 5],
            Arts::FilledOnly => CENTRE,
            Arts::Neither => [0, 12],
            Arts::Both => unreachable!(),
        };
        click(&mut preview, at(local));
        assert!(matches!(preview.screen, Screen::Map), "{arts:?}");
        assert_eq!(state(&mut preview).entrance, 1, "{arts:?}");
    }
}

/// The ways a window position reaches the town map in the shell.
#[derive(Clone, Copy, Debug)]
enum Mapping {
    /// The Vanilla frame (or the enhanced preset's fixed viewport) scaled
    /// into the window: `vault_render::frame_point_with`, then the frame
    /// pixel's hover, press and release.
    /// `frame` is where the frame is expected: its left and top edges
    /// and its scale.
    Vanilla {
        surface: [u32; 2],
        mode: ScalingMode,
        frame: [f64; 3],
    },
    /// The unlocked viewport: `replay::enhanced_layout`, `pointer_at`,
    /// then `enhanced_pointer` and `enhanced_button`.
    Unlocked {
        surface: [u32; 2],
        ui_scale: Option<f32>,
        zoom: f32,
    },
}

/// A town map session reached through `mapping`.
struct Shell {
    session: AssetPreview,
    mapping: Mapping,
    layout: Option<EnhancedLayout>,
}
impl Shell {
    fn new(root: &std::path::Path, mapping: Mapping) -> Self {
        let mut world = town_map(root);
        if let Mapping::Unlocked { ui_scale, zoom, .. } = mapping {
            world.set_enhanced(Some(EnhancedSettings {
                viewport: ViewportMode::Unlocked,
                default_zoom: zoom,
                smooth_camera: false,
                ui_scale,
                ..Default::default()
            }));
        }
        let mut shell = Self {
            session: AssetPreview::Map(Box::new(world)),
            mapping,
            layout: None,
        };
        if let Mapping::Unlocked { surface, .. } = mapping {
            let layout = crate::replay::enhanced_layout(&mut shell.session, surface)
                .expect("the unlocked layout");
            // The frame the shell presents installs the layout.
            assert!(matches!(shell.session.enhanced_frame(&layout), Some(Ok(_))));
            shell.layout = Some(layout);
        }
        shell
    }
    fn world(&self) -> &MapPreview {
        match &self.session {
            AssetPreview::Map(world) => world,
            _ => unreachable!(),
        }
    }
    /// The window position at the centre of frame pixel `pixel`.
    fn surface(&self, pixel: [i32; 2]) -> [f64; 2] {
        match (self.mapping, self.layout) {
            (Mapping::Vanilla { frame, .. }, _) => {
                let scale = frame[2];
                [0, 1].map(|axis| frame[axis] + (f64::from(pixel[axis]) + 0.5) * scale)
            }
            (Mapping::Unlocked { .. }, Some(layout)) => {
                let scale = f64::from(layout.ui_scale);
                [0, 1].map(|axis| {
                    f64::from(layout.ui_rect[axis]) + (f64::from(pixel[axis]) + 0.5) * scale
                })
            }
            (Mapping::Unlocked { .. }, None) => unreachable!(),
        }
    }
    /// The pointer moves to window position `point`; the frame pixel the
    /// world saw.
    fn move_to(&mut self, point: [f64; 2]) -> Option<[i32; 2]> {
        match (self.mapping, self.layout) {
            (Mapping::Vanilla { surface, mode, .. }, _) => {
                let framed = vault_render::frame_point_with(surface, [640, 480], mode, point)?;
                self.session.pointer_moved(framed);
            }
            (Mapping::Unlocked { .. }, Some(layout)) => {
                let at = crate::replay::pointer_at(&layout, Some(point));
                self.session.enhanced_pointer(at);
            }
            (Mapping::Unlocked { .. }, None) => unreachable!(),
        }
        self.world().pointer.at
    }
    /// A left press or release at window position `point`.
    fn button(&mut self, point: [f64; 2], pressed: bool) {
        match (self.mapping, self.layout) {
            (Mapping::Vanilla { surface, mode, .. }, _) => {
                let pixel = vault_render::frame_point_with(surface, [640, 480], mode, point)
                    .map(|framed| framed.pixel);
                if pressed {
                    self.session.click(pixel.unwrap(), false);
                } else {
                    self.session.release(pixel, false);
                }
            }
            (Mapping::Unlocked { .. }, Some(layout)) => {
                let at = crate::replay::pointer_at(&layout, Some(point));
                self.session
                    .enhanced_button(at, PointerButton::Left, pressed);
            }
            (Mapping::Unlocked { .. }, None) => unreachable!(),
        }
    }
    /// The marker the town map's hit test finds under the pointer.
    fn hovered(&self) -> Option<usize> {
        let world = self.world();
        world.marker2_at(town(world), world.pointer.at?)
    }
    /// A press at `point` and a release away: the marker pressed.
    fn press_only(&mut self, point: [f64; 2]) -> Option<usize> {
        self.move_to(point);
        self.button(point, true);
        let pressed = match &self.world().screen {
            Screen::Town2(town) => town.press.pressed(),
            _ => panic!("the town map closed on a press"),
        };
        let away = self.surface(AWAY);
        self.move_to(away);
        self.button(away, false);
        assert!(matches!(self.world().screen, Screen::Town2(_)));
        pressed
    }
}

/// The filled triangle's edge pixels: the top row, and each row's first
/// and last pixel down to the apex.
fn edges() -> Vec<[i32; 2]> {
    let mut edges: Vec<[i32; 2]> = (0..25).map(|x| [x, 0]).collect();
    for y in 1..13 {
        edges.push([y, y]);
        edges.push([24 - y, y]);
    }
    edges
}
/// The pixels just outside them: left and right of each row, above the
/// top row's ends and below the apex.
fn outside_edges() -> Vec<[i32; 2]> {
    let mut outside = vec![[-1, 0], [25, 0], [12, 13], [11, 12], [13, 12]];
    for y in 1..13 {
        outside.push([y - 1, y]);
        outside.push([25 - y, y]);
    }
    outside
}

#[test]
fn spec014_hit_area_through_the_vanilla_and_widescreen_pointer_mappings() {
    let dir = corpus_with(Arts::Both);
    let mappings = [
        // The Vanilla frame 1:1, letterboxed at integer scale 2, and
        // aspect-fit at 2.25 on a 1920-by-1080 window.
        Mapping::Vanilla {
            surface: [640, 480],
            mode: ScalingMode::Integer,
            frame: [0.0, 0.0, 1.0],
        },
        Mapping::Vanilla {
            surface: [1920, 1080],
            mode: ScalingMode::Integer,
            frame: [320.0, 60.0, 2.0],
        },
        Mapping::Vanilla {
            surface: [1920, 1080],
            mode: ScalingMode::AspectFit,
            frame: [240.0, 0.0, 2.25],
        },
        // The unlocked viewport: the interface frame fitted to the
        // window's height (scale 1 on 640 by 480, 2.25 on 1920 by 1080),
        // and at interface scales 1 and 1.5, at world zooms 1 and 2 (the
        // town map is interface frame only: the zoom does not move it).
        Mapping::Unlocked {
            surface: [640, 480],
            ui_scale: None,
            zoom: 1.0,
        },
        Mapping::Unlocked {
            surface: [1920, 1080],
            ui_scale: None,
            zoom: 1.0,
        },
        Mapping::Unlocked {
            surface: [1920, 1080],
            ui_scale: None,
            zoom: 2.0,
        },
        Mapping::Unlocked {
            surface: [1920, 1080],
            ui_scale: Some(1.0),
            zoom: 1.0,
        },
        Mapping::Unlocked {
            surface: [1920, 1080],
            ui_scale: Some(1.5),
            zoom: 2.0,
        },
    ];
    for mapping in mappings {
        let mut shell = Shell::new(dir.path(), mapping);
        if let Some(layout) = shell.layout {
            // Where the frame sits: bottom-centred at the interface scale.
            let expected = match mapping {
                Mapping::Unlocked {
                    surface: [640, 480],
                    ..
                } => [0.0, 0.0, 640.0, 480.0],
                Mapping::Unlocked { ui_scale: None, .. } => [240.0, 0.0, 1440.0, 1080.0],
                Mapping::Unlocked {
                    ui_scale: Some(1.0),
                    ..
                } => [640.0, 600.0, 640.0, 480.0],
                _ => [480.0, 360.0, 960.0, 720.0],
            };
            assert_eq!(layout.ui_rect, expected, "{mapping:?}");
            if let Mapping::Unlocked { zoom, .. } = mapping {
                assert_eq!(layout.zoom, zoom, "{mapping:?} world zoom");
            }
        }
        // Each pixel's centre, and its top-left corner (a fractional scale
        // floors there), lands on that pixel.
        let local = edges()
            .into_iter()
            .map(|local| (local, true))
            .chain(outside_edges().into_iter().map(|local| (local, false)))
            .chain(INTERIOR.into_iter().map(|local| (local, true)));
        for (local, hits) in local {
            let pixel = at(local);
            let centre = shell.surface(pixel);
            assert_eq!(shell.move_to(centre), Some(pixel), "{mapping:?} {local:?}");
            assert_eq!(
                shell.hovered(),
                hits.then_some(MARKER),
                "{mapping:?} hover {local:?}"
            );
            if let Some(layout) = shell.layout {
                let scale = f64::from(layout.ui_scale);
                let corner = [0, 1].map(|axis| centre[axis] - 0.5 * scale);
                assert_eq!(shell.move_to(corner), Some(pixel), "{mapping:?} {local:?}");
                assert_eq!(shell.hovered(), hits.then_some(MARKER));
            }
        }
        // A press and release per class of point, then the centre enters.
        for (local, hits) in [
            (CENTRE, true),
            ([0, 0], true),
            ([0, 12], false),
            ([12, 13], false),
        ] {
            let point = shell.surface(at(local));
            assert_eq!(
                shell.press_only(point),
                hits.then_some(MARKER),
                "{mapping:?} press {local:?}"
            );
        }
        let centre = shell.surface(at(CENTRE));
        shell.move_to(centre);
        if let AssetPreview::Map(world) = &mut shell.session {
            assert!(label_shown(world), "{mapping:?}: the label over the centre");
        }
        shell.button(centre, true);
        shell.button(centre, false);
        let world = shell.world();
        assert!(
            matches!(world.screen, Screen::Map),
            "{mapping:?}: {}",
            String::from_utf8_lossy(&world.status)
        );
        assert_eq!(world.host.world.map.header.map_number, 1, "{mapping:?}");
        assert_eq!(
            world.host.world.fallout2.as_deref().unwrap().entrance,
            1,
            "{mapping:?}"
        );
    }
}
