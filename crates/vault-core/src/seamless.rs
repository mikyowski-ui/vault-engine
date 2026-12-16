//! SPEC-025 seamless map edges (owner brief `docs/seamless-overland-edges.md`):
//! the sides of a map's inside border, where a neighbouring map lies, where a
//! crossing arrives, and the crossing itself. Nothing here runs for a map
//! without a `[[seamless_edges]]` row: every other transition is SPEC-013
//! §3.22's, unchanged.
//!
//! Hex coordinates are SPEC-003's: column `hex % 200`, row `hex / 200`. The
//! sides are the four lines of the inside-border rectangle
//! ([`crate::ui::cursor::inside_border`]): north is the lowest row (the
//! screen-top side), south the highest row, east the lowest column (the
//! screen-right side) and west the highest column.
use crate::{
    WorldEffect, WorldError, WorldHost,
    assets::WorldAssets,
    ui::cursor::{BORDER_COLUMNS, BORDER_ROWS, inside_border},
    world::Transition,
};
use std::sync::Arc;
pub use vault_formats::mod_manifest::{EdgeSide, SeamlessEdge};
use vault_formats::{HexGrid, MapFile};

/// The north side's border line: the lowest inside-border row.
pub const NORTH_ROW: i32 = BORDER_ROWS.0 + 1;
/// The south side's border line: the highest inside-border row.
pub const SOUTH_ROW: i32 = BORDER_ROWS.1 - 1;
/// The east side's border line: the lowest inside-border column.
pub const EAST_COLUMN: i32 = 199 - (BORDER_COLUMNS.1 - 1);
/// The west side's border line: the highest inside-border column.
pub const WEST_COLUMN: i32 = 199 - (BORDER_COLUMNS.0 + 1);
/// A north or south neighbour's row shift: the inside border's height, so
/// its opposite line lies one row beyond ours.
pub const ROW_SHIFT: i32 = SOUTH_ROW - NORTH_ROW + 1;
/// An east or west neighbour's column shift: the inside border's width
/// (111) rounded up to the even 112, as only an even column shift keeps
/// the hex lattice's column parity and the 2-by-2-hex floor squares
/// aligned. Its opposite line lies two columns beyond ours.
pub const COLUMN_SHIFT: i32 = WEST_COLUMN - EAST_COLUMN + 2;
/// How many rings around the computed arrival hex are searched.
pub const SNAP_RINGS: i32 = 4;

/// The border line of `side`: a row for north and south, a column for
/// east and west.
pub fn border_line(side: EdgeSide) -> i32 {
    match side {
        EdgeSide::North => NORTH_ROW,
        EdgeSide::South => SOUTH_ROW,
        EdgeSide::East => EAST_COLUMN,
        EdgeSide::West => WEST_COLUMN,
    }
}

/// Rows or columns from `hex` to `side`'s border line: 0 on the line, more
/// inside the border, negative beyond it. A hex off the grid is
/// `i32::MAX` away.
pub fn border_distance(hex: i32, side: EdgeSide) -> i32 {
    if !(0..40000).contains(&hex) {
        return i32::MAX;
    }
    let (column, row) = (hex % 200, hex / 200);
    match side {
        EdgeSide::North => row - NORTH_ROW,
        EdgeSide::South => SOUTH_ROW - row,
        EdgeSide::East => column - EAST_COLUMN,
        EdgeSide::West => WEST_COLUMN - column,
    }
}

/// Where `edge`'s neighbour lies: (columns, rows) added to a hex of the
/// neighbour map gives its place in this map's hex coordinates. The
/// neighbour's opposite border line lies beyond this map's line on
/// `edge.side`, shifted along the shared border by `-axis_offset`.
pub fn displacement(edge: &SeamlessEdge) -> (i32, i32) {
    let along = -edge.axis_offset;
    match edge.side {
        EdgeSide::North => (along, -ROW_SHIFT),
        EdgeSide::South => (along, ROW_SHIFT),
        EdgeSide::East => (-COLUMN_SHIFT, along),
        EdgeSide::West => (COLUMN_SHIFT, along),
    }
}

/// The arrival hex on `edge`'s target map for a player leaving from
/// `departing`, before the walkability snap: along the shared border the
/// departing coordinate plus `axis_offset`, clamped to the inside border;
/// across it the target's opposite border line, `arrival_inset` hexes
/// inward. `None` for a departing hex off the grid.
pub fn arrival_hex(edge: &SeamlessEdge, departing: i32) -> Option<i32> {
    let [column, row] = HexGrid::coordinates(departing).ok()?;
    let inset = i32::from(edge.arrival_inset);
    let columns = |value: i32| value.clamp(EAST_COLUMN, WEST_COLUMN);
    let rows = |value: i32| value.clamp(NORTH_ROW, SOUTH_ROW);
    let (column, row) = match edge.side {
        EdgeSide::North => (columns(column + edge.axis_offset), SOUTH_ROW - inset),
        EdgeSide::South => (columns(column + edge.axis_offset), NORTH_ROW + inset),
        EdgeSide::East => (WEST_COLUMN - inset, rows(row + edge.axis_offset)),
        EdgeSide::West => (EAST_COLUMN + inset, rows(row + edge.axis_offset)),
    };
    Some(column + 200 * row)
}

/// The hexes the arrival snap tries, in order: `hex`, then each ring 1 to
/// [`SNAP_RINGS`] around it. A ring of radius k starts k steps from `hex`
/// in direction 4 and walks k steps in each direction 0 to 5. Hexes off the
/// grid are left out.
pub fn snap_order(hex: i32) -> Vec<i32> {
    let mut order = Vec::new();
    if !(0..40000).contains(&hex) {
        return order;
    }
    order.push(hex);
    let step = |hex: Option<i32>, direction: u8| {
        hex.and_then(|hex| HexGrid::neighbor(hex, direction).ok().flatten())
    };
    for radius in 1..=SNAP_RINGS {
        let mut at = (0..radius).try_fold(hex, |at, _| step(Some(at), 4));
        for direction in 0..6 {
            for _ in 0..radius {
                if let Some(hex) = at {
                    order.push(hex);
                }
                at = step(at, direction);
            }
        }
    }
    order
}

impl<A: WorldAssets> WorldHost<A> {
    /// SPEC-025 §2.2: whether this session can load map `map` as a
    /// transition's destination (map 0 opens the world map, so it is never
    /// one).
    fn edge_map_resolves(&self, map: u32) -> bool {
        i32::try_from(map)
            .ok()
            .filter(|map| *map > 0)
            .and_then(|map| self.transition_map_path(map))
            .is_some()
    }
    /// The merged `[[seamless_edges]]` rows leaving the current map on the
    /// current elevation, in side order, without the rows whose maps this
    /// session cannot load (SPEC-025 §2.2). Empty without a loaded map.
    pub fn edges_here(&self) -> Vec<SeamlessEdge> {
        let Some(registry) = self.assets.mod_registry() else {
            return Vec::new();
        };
        if registry.seamless_edges.is_empty() || self.world.unloaded {
            return Vec::new();
        }
        let Ok(here) = u32::try_from(self.world.map.header.map_number) else {
            return Vec::new();
        };
        registry
            .edges_from(here, self.world.elevation)
            .filter(|edge| self.edge_map_resolves(edge.from_map))
            .filter(|edge| self.edge_map_resolves(edge.to_map))
            .copied()
            .collect()
    }
    /// SPEC-025 §5: parse map number `map` into the prefetch cache. It
    /// changes nothing a result depends on or the frame shows: no world
    /// state, diagnostics, scripts or random numbers. A failure returns
    /// false, leaving any report to the caller, and the path is not tried
    /// again until the cache is emptied. Returns whether the cache holds
    /// the map.
    pub fn prefetch_map(&self, map: i32) -> bool {
        self.transition_map_path(map)
            .is_some_and(|path| self.assets.prefetch_map(&path).unwrap_or(false))
    }
    /// SPEC-025 §5: the prefetched parse of map number `map`, for drawing a
    /// neighbour's border strip. It is the map file as stored, never the
    /// working `.SAV` copy.
    pub fn cached_map(&self, map: i32) -> Option<Arc<MapFile>> {
        let path = self.transition_map_path(map)?;
        self.assets.cached_map(&path)
    }
    /// SPEC-025 §3.1: the edge row a grid's `transition` crosses, if any:
    /// a row leaving the current map and elevation for the transition's map
    /// and elevation. With several, the side nearest the player wins, then
    /// the first in side order.
    pub(crate) fn seamless_edge_for(&self, transition: Transition) -> Option<SeamlessEdge> {
        let hex = self
            .world
            .get(self.world.player)
            .and_then(|player| player.raw.hex)?;
        self.edges_here()
            .into_iter()
            .filter(|edge| {
                i64::from(edge.to_map) == i64::from(transition.map)
                    && i32::from(edge.to_elevation) == transition.elevation
            })
            .min_by_key(|edge| (border_distance(hex, edge.side).unsigned_abs(), edge.side))
    }
    /// SPEC-025 §3.2-3.6: SPEC-013 §3.22's steps for a seamless crossing.
    /// The load is the same (exit and enter procedures, the working `.SAV`
    /// set, the town move); the player then arrives at the grid's hex, or
    /// for hex 0 at the edge's arrival hex snapped to a free hex, keeping
    /// the facing it had; the party follows. Then the crossing is reported.
    pub(crate) fn seamless_transition(
        &mut self,
        map: i32,
        transition: Transition,
        edge: SeamlessEdge,
    ) -> Result<(), WorldError> {
        let player = self.world.player;
        let (departing, facing) = self
            .world
            .get(player)
            .map_or((None, 0), |object| (object.raw.hex, object.raw.orientation));
        let from_map = self.world.map.header.map_number;
        let path = self
            .transition_map_path(map)
            .ok_or_else(|| WorldError::Invalid(format!("map {map} is not available")))?;
        self.load_map(&path)?;
        self.move_to_map_town()?;
        let elevation = edge.to_elevation;
        let arrival = match transition.hex {
            0 => {
                let snapped = departing
                    .and_then(|hex| arrival_hex(&edge, hex))
                    .and_then(|hex| self.snap_arrival(hex, elevation));
                if snapped.is_none() {
                    self.world.diagnostic(format!(
                        "seamless crossing to map {map}: no free hex near the arrival point; \
                         the map's entrance is used"
                    ));
                }
                snapped
            }
            hex if (1..40000).contains(&hex) => Some(hex),
            // -1 (and a hex off the grid) keeps the entrance, as today.
            _ => None,
        };
        if let Some(hex) = arrival {
            self.place_player(hex, elevation, facing)?;
            self.world.place_party()?;
        }
        if let Some(object) = self.world.get_mut(player) {
            object.raw.orientation = facing;
        }
        self.world.emit(WorldEffect::SeamlessCrossing {
            from_map,
            to_map: map,
            side: edge.side,
            displacement: displacement(&edge),
        });
        Ok(())
    }
    /// SPEC-025 §3.3: the first hex of [`snap_order`] around `hex` that is
    /// inside the border and that nothing blocks the player on.
    fn snap_arrival(&self, hex: i32, elevation: u8) -> Option<i32> {
        let player = self.world.player;
        let occupancy = self.world.occupancy(elevation);
        snap_order(hex).into_iter().find(|hex| {
            inside_border(*hex)
                && self
                    .world
                    .movement_blocker_in(&occupancy, *hex, player)
                    .is_none()
        })
    }
    /// SPEC-025 §7, once per session: a registered map whose working copy
    /// cannot be saved (its file stem is longer than 8 bytes) and an edge
    /// row naming a map this session cannot load are each one diagnostic;
    /// such an edge row is ignored. Under Fallout 2 registered maps are not
    /// used, so only the edges are checked.
    pub(crate) fn check_mod_maps(&mut self) {
        self.mod_maps_checked = true;
        let Some(registry) = self.assets.mod_registry() else {
            return;
        };
        let mut messages = Vec::new();
        if self.world.fallout2.is_none() {
            for map in registry.maps.values() {
                let saved = crate::persistence::saved_map_name(map.file.as_bytes());
                let savable = saved.as_deref().is_some_and(|name| {
                    name.len() <= vault_formats::savegame::MAX_MAP_NAME
                        && crate::host_save::valid_companion_name(name)
                });
                if !savable {
                    messages.push(format!(
                        "mod map {} (maps/{}): its file stem is not an 8.3 save name of up to \
                         8 bytes, so a game on it cannot be saved",
                        map.number, map.file
                    ));
                }
            }
        }
        for edge in registry.seamless_edges.values() {
            let unknown = [edge.from_map, edge.to_map]
                .into_iter()
                .find(|map| !self.edge_map_resolves(*map));
            if let Some(map) = unknown {
                messages.push(format!(
                    "seamless edge of map {} elevation {} ({} side): map {map} cannot be \
                     loaded in this session; the row is ignored",
                    edge.from_map, edge.from_elevation, edge.side
                ));
            }
        }
        for message in messages {
            self.world.diagnostic(message);
        }
    }
}
