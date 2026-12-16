//! Owner brief `docs/seamless-overland-edges.md` §3.5, §4 and §5 in the
//! shell: the camera across a seamless crossing (in `enhanced.rs`, through
//! [`MapPreview::seamless_crossing_pending`]), the neighbour preload
//! trigger, and the border skirt (a neighbour's floor drawn beyond a
//! declared border).
//!
//! Everything here is inert on a map without `[[seamless_edges]]` rows:
//! the trigger finds no edge and the refresh gets no skirt, so such a map
//! draws, plays and hashes exactly as before.
//!
//! Determinism: the preload is synchronous, on the first frame on the map
//! screen (after the world step) where the player stands within an edge's
//! `preload_margin`; no worker thread runs, so the frame a skirt first
//! shows depends only on the inputs and the `seamless_preload` setting
//! (which a replay takes from its `scaling` record). The preload changes no
//! world state (the core's contract), so `state_hash` and the saves are the
//! same with the setting on or off.
use super::{MapPreview, MapSprites};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use vault_core::{WorldEffect, seamless};
use vault_formats::{
    MapFile,
    map::MapObjects,
    mod_manifest::{EdgeSide, SeamlessEdge},
};
use vault_render::map::{BorderSkirt, hex_displacement_pixels};

/// The shell's seamless-edge state of one world.
pub(crate) struct Seamless {
    /// `seamless_preload` (default on): preload neighbours and draw their
    /// skirts. Off, neither happens, and a skirt never draws.
    preload: bool,
    /// The neighbours' floor art, by map number, bound when the neighbour
    /// is preloaded (which also decodes its tile frames into the world's
    /// art cache).
    art: BTreeMap<i32, MapSprites>,
    /// Neighbours whose preload or floor art failed: neither is tried
    /// again (the files do not change), and no skirt draws for them.
    failed: BTreeSet<i32>,
    /// The strip's squares by the neighbour's border side and depth.
    strips: BTreeMap<(u8, u8), Arc<Vec<bool>>>,
}

impl Default for Seamless {
    fn default() -> Self {
        Self {
            preload: true,
            art: BTreeMap::new(),
            failed: BTreeSet::new(),
            strips: BTreeMap::new(),
        }
    }
}

/// The side facing `side` across a border.
pub(crate) fn opposite(side: EdgeSide) -> EdgeSide {
    match side {
        EdgeSide::North => EdgeSide::South,
        EdgeSide::South => EdgeSide::North,
        EdgeSide::East => EdgeSide::West,
        EdgeSide::West => EdgeSide::East,
    }
}

fn side_index(side: EdgeSide) -> u8 {
    match side {
        EdgeSide::North => 0,
        EdgeSide::South => 1,
        EdgeSide::East => 2,
        EdgeSide::West => 3,
    }
}

/// The neighbour squares of a skirt `depth` hexes deep: those with a hex
/// at border distance 0 to `depth - 1` from the neighbour's own inside
/// border on `side` (the side facing the current map). The neighbour's
/// border line lies one hex beyond the current map's, so these are the
/// hexes just beyond the current map's line, up to `depth` deep. A square
/// is two hexes by two.
pub(crate) fn strip_squares(side: EdgeSide, depth: u8) -> Vec<bool> {
    let depth = i32::from(depth);
    (0..10000)
        .map(|square: i32| {
            let (column, row) = (2 * (square % 100), 2 * (square / 100));
            [(0, 0), (1, 0), (0, 1), (1, 1)]
                .into_iter()
                .any(|(dc, dr)| {
                    let hex = (column + dc) + 200 * (row + dr);
                    (0..depth).contains(&seamless::border_distance(hex, side))
                })
        })
        .collect()
}

/// One skirt's inputs, gathered before a frame's refreshes borrow the
/// world.
pub(crate) struct SkirtInput {
    to_map: i32,
    map: Arc<MapFile>,
    elevation: u8,
    offset: [i64; 2],
    squares: Arc<Vec<bool>>,
}

impl MapPreview {
    /// Whether seamless neighbours preload and their skirts draw
    /// (`seamless_preload`).
    pub fn seamless_preload(&self) -> bool {
        self.seamless.preload
    }
    /// `seamless_preload` from now on (a replay applies its logged value).
    pub fn set_seamless_preload(&mut self, preload: bool) {
        if self.seamless.preload != preload {
            self.seamless.preload = preload;
            self.thaw_view();
            self.frame = None;
        }
    }
    /// Brief §3.5: a seamless crossing completed in this frame's world
    /// step, onto the current map, and its effect is not drained yet.
    pub(crate) fn seamless_crossing_pending(&self) -> bool {
        let map = self.host.world.map.header.map_number;
        self.host.world.effects.iter().any(|effect| {
            matches!(effect, WorldEffect::SeamlessCrossing { to_map, .. }
                if i64::from(*to_map) == i64::from(map))
        })
    }
    /// The player's hex on the current map.
    fn player_hex(&self) -> Option<i32> {
        self.host.world.get(self.host.world.player)?.raw.hex
    }
    /// Brief §4 the preload trigger, once per frame on the map screen
    /// after the world step: the first edge of this map and elevation whose
    /// border the player stands within `preload_margin` hexes of, and whose
    /// neighbour is not cached, has its neighbour parsed now (at most one
    /// map per frame), and the neighbour's floor art bound. Returns whether
    /// a neighbour was preloaded (its skirt may show).
    pub(super) fn seamless_tick(&mut self) -> bool {
        if !self.seamless.preload {
            return false;
        }
        let edges = self.host.edges_here();
        if edges.is_empty() {
            return false;
        }
        let Some(hex) = self.player_hex() else {
            return false;
        };
        let due = edges.iter().find(|edge| {
            let map = edge.to_map as i32;
            seamless::border_distance(hex, edge.side) <= i32::from(edge.preload_margin)
                && !self.seamless.failed.contains(&map)
                && self.host.cached_map(map).is_none()
        });
        let Some(edge) = due.cloned() else {
            return false;
        };
        let map = edge.to_map as i32;
        if !self.host.prefetch_map(map) {
            tracing::warn!(map, "seamless neighbour could not be preloaded");
            self.seamless.failed.insert(map);
            return false;
        }
        self.bind_neighbour(&edge);
        self.thaw_view();
        true
    }
    /// The neighbour's floor art, bound once per preloaded neighbour: its
    /// tile frames decode into the world's art cache now, not at the
    /// crossing. A neighbour whose art cannot bind draws no skirt.
    fn bind_neighbour(&mut self, edge: &SeamlessEdge) -> Option<Arc<MapFile>> {
        let map = edge.to_map as i32;
        if self.seamless.failed.contains(&map) {
            return None;
        }
        let file = self.host.cached_map(map)?;
        if self.seamless.art.contains_key(&map) {
            return Some(file);
        }
        let mut art = MapSprites::default();
        let objects = MapObjects {
            total: 0,
            elevations: Default::default(),
            consumed_len: 0,
        };
        let name = neighbour_file_name(&file);
        if let Err(error) = art.bind(&self.host.assets, &file, &objects, name.as_deref()) {
            tracing::warn!(map, %error, "seamless neighbour's floor art unavailable; no skirt");
            self.seamless.failed.insert(map);
            return None;
        }
        self.seamless.art.insert(map, art);
        Some(file)
    }
    /// Brief §5 the skirts of this frame: one per edge of the current map
    /// and elevation with `skirt_hexes > 0` whose neighbour is cached and
    /// bound, while `seamless_preload` is on; none otherwise (the refresh
    /// draws as without the field).
    pub(super) fn skirt_inputs(&mut self) -> Vec<SkirtInput> {
        if !self.seamless.preload {
            return Vec::new();
        }
        let edges = self.host.edges_here();
        // Only the neighbours of this map keep their bound art (the
        // decoded frames stay in the world's art cache).
        if !self.seamless.art.is_empty() {
            self.seamless
                .art
                .retain(|map, _| edges.iter().any(|edge| edge.to_map as i32 == *map));
        }
        let mut inputs = Vec::new();
        for edge in edges.iter().filter(|edge| edge.skirt_hexes > 0) {
            let Some(map) = self.bind_neighbour(edge) else {
                continue;
            };
            let side = opposite(edge.side);
            let squares = self
                .seamless
                .strips
                .entry((side_index(side), edge.skirt_hexes))
                .or_insert_with(|| Arc::new(strip_squares(side, edge.skirt_hexes)))
                .clone();
            let (columns, rows) = seamless::displacement(edge);
            inputs.push(SkirtInput {
                to_map: edge.to_map as i32,
                map,
                elevation: edge.to_elevation,
                offset: hex_displacement_pixels(columns, rows),
                squares,
            });
        }
        inputs
    }
    /// The render inputs of `inputs`, borrowing their art.
    pub(super) fn skirts<'a>(&'a self, inputs: &'a [SkirtInput]) -> Vec<BorderSkirt<'a>> {
        inputs
            .iter()
            .filter_map(|input| {
                Some(BorderSkirt {
                    map: &input.map,
                    elevation: input.elevation,
                    art: self.seamless.art.get(&input.to_map)?,
                    offset: input.offset,
                    squares: &input.squares,
                })
            })
            .collect()
    }
}

/// A neighbour's file name under `maps/` from its header name (its tile
/// remap's key), lowercase with `.map`, as the current map's.
fn neighbour_file_name(map: &MapFile) -> Option<String> {
    let end = map
        .header
        .name
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(map.header.name.len());
    let name = String::from_utf8_lossy(&map.header.name[..end]).to_ascii_lowercase();
    let stem = name.split_once('.').map_or(name.as_str(), |(stem, _)| stem);
    (!stem.is_empty()).then(|| format!("{stem}.map"))
}

#[cfg(test)]
#[path = "seamless_session_tests.rs"]
mod session_tests;
#[cfg(test)]
#[path = "seamless_tests.rs"]
mod tests;
