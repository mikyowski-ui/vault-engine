//! SPEC-024a Revision 12 §7.9: three manifest-scripting gaps.
//!
//! - `mod_request_map_update()` asks for one deferred `map_update_p_proc`
//!   broadcast, SPEC-006 step 9's, served at the start of the next frame
//!   (background pass, SPEC-006 R1-rev1); the scheduled map-update event is
//!   not moved.
//! - `mod_critter_heal_injury(critter, mask)` clears the cripple and blind
//!   bits `mask & 0x7C` of a critter's combat-result flags (SPEC-005's
//!   `critter_injure` in reverse).
//! - `mod_marker_set(id, map, elevation, hex)` and `mod_marker_clear(id)`
//!   keep up to [`MARKER_LIMIT`] objective markers, drawn on the automap of
//!   their map and elevation and on the world map at the area (Fallout 2)
//!   or town (Fallout 1) that holds their map (SPEC-014 R1-rev15 §3.47). They are saved as the `[objective_markers]` table of the
//!   slot's `VAULTENG.TOML` and hashed as SPEC-021 Revision 9's optional
//!   `MARK` part, both only while a marker exists.
use crate::{
    ObjectRef, WorldHost, WorldState, assets::WorldAssets, critical::effect, host_sfall::SfallValue,
};
use std::collections::BTreeMap;
use vault_formats::{map::ObjectState, pro::Category};

/// SPEC-024a Revision 12: `mod_request_map_update()`.
pub const MOD_REQUEST_MAP_UPDATE: u16 = 0x8311;
/// SPEC-024a Revision 12: `mod_critter_heal_injury(critter, mask)`.
pub const MOD_CRITTER_HEAL_INJURY: u16 = 0x8312;
/// SPEC-024a Revision 12: `mod_marker_set(id, map, elevation, hex)`.
pub const MOD_MARKER_SET: u16 = 0x8313;
/// SPEC-024a Revision 12: `mod_marker_clear(id)`.
pub const MOD_MARKER_CLEAR: u16 = 0x8314;
/// The most objective markers a game keeps at once.
pub const MARKER_LIMIT: usize = 32;
/// The injury bits the heal word can clear: both legs, both arms and
/// blindness, as `critter_injure` sets them (SPEC-005 `0x8127`).
pub const INJURY_BITS: u32 = effect::CRIPPLED_LEGS | effect::CRIPPLED_ARMS | effect::BLIND;
/// The sidecar table of the markers.
pub const TABLE: &str = "objective_markers";
/// The hex range of a map (SPEC-003's 200 by 200 grid).
pub const HEXES: std::ops::RangeInclusive<i32> = 0..=39_999;

/// One objective marker: a hex of an elevation of a numbered map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Marker {
    pub map: i32,
    pub elevation: u8,
    pub hex: i32,
}
/// The markers of this game, by the script's integer id.
pub type Markers = BTreeMap<i32, Marker>;

/// The sidecar's `[objective_markers]` table, one
/// `"<id>" = "<map>:<elevation>:<hex>"` line per marker in ascending id;
/// nothing when there are none.
pub fn write_table(markers: &Markers) -> String {
    if markers.is_empty() {
        return String::new();
    }
    let mut text = format!("[{TABLE}]\n");
    for (id, marker) in markers {
        text += &format!(
            "\"{id}\" = \"{}:{}:{}\"\n",
            marker.map, marker.elevation, marker.hex
        );
    }
    text
}
/// The markers a sidecar's `[objective_markers]` table records; other
/// tables are skipped, and a malformed line, an elevation outside 0-2, a
/// hex outside the grid or more than [`MARKER_LIMIT`] markers is an error
/// naming the line.
pub fn parse_table(text: &str) -> Result<Markers, String> {
    let mut markers = Markers::new();
    let mut inside = false;
    for (index, line) in text.lines().enumerate() {
        let at = |message: String| {
            format!(
                "{} line {}: {message}",
                crate::companion::SIDECAR,
                index + 1
            )
        };
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            inside = name.trim() == TABLE;
            continue;
        }
        if !inside {
            continue;
        }
        let expected = || at("expected `\"<id>\" = \"<map>:<elevation>:<hex>\"`".into());
        let unquote = |text: &str| {
            text.trim()
                .strip_prefix('"')
                .and_then(|text| text.strip_suffix('"'))
                .map(str::to_owned)
        };
        let (id, value) = line.split_once('=').ok_or_else(expected)?;
        let id: i32 = unquote(id)
            .ok_or_else(expected)?
            .parse()
            .map_err(|_| expected())?;
        let value = unquote(value).ok_or_else(expected)?;
        let mut fields = value.split(':');
        let (Some(map), Some(elevation), Some(hex), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(expected());
        };
        let map: i32 = map.parse().map_err(|_| expected())?;
        let elevation: u8 = elevation
            .parse()
            .ok()
            .filter(|elevation| *elevation <= 2)
            .ok_or_else(|| at(format!("`{elevation}` is not an elevation 0-2")))?;
        let hex: i32 = hex
            .parse()
            .ok()
            .filter(|hex| HEXES.contains(hex))
            .ok_or_else(|| at(format!("`{hex}` is not a hex 0-39999")))?;
        if markers
            .insert(
                id,
                Marker {
                    map,
                    elevation,
                    hex,
                },
            )
            .is_some()
        {
            return Err(at(format!("marker {id} twice")));
        }
        if markers.len() > MARKER_LIMIT {
            return Err(at(format!("more than {MARKER_LIMIT} markers")));
        }
    }
    Ok(markers)
}

impl WorldState {
    /// Whether `map` names a map of this game's map table: Fallout 2's
    /// `maps.txt` records, else the campaign map table (SPEC-008 §3.10).
    pub fn map_number_known(&self, map: i32) -> bool {
        match self.fallout2.as_deref() {
            Some(state) => state.tables.maps.get(map).is_some(),
            None => self.rules.tables().map_row(map).is_some(),
        }
    }
    /// Whether the player has seen `map`: it is the loaded map, or, under
    /// Fallout 2, its visited flag is set (SPEC-018 §5.2), or, under
    /// Fallout 1, its working `.SAV` copy exists (the player left it).
    pub fn map_seen(&self, map: i32) -> bool {
        if self.map_loaded() && self.map.header.map_number == map {
            return true;
        }
        match self.fallout2.as_deref() {
            Some(state) => usize::try_from(map)
                .ok()
                .and_then(|map| state.map_flags.get(map))
                .is_some_and(|flags| flags & 0x02 != 0),
            None => crate::persistence::working_map_name(map, None)
                .is_some_and(|name| self.persistence.maps.contains_key(&name)),
        }
    }
    /// The hexes of the markers on `map`'s `elevation`, for its automap, in
    /// ascending id; none on a map the player has not seen.
    pub fn automap_markers(&self, map: i32, elevation: u8) -> Vec<i32> {
        if self.markers.is_empty() || !self.map_seen(map) {
            return Vec::new();
        }
        self.markers
            .values()
            .filter(|marker| marker.map == map && marker.elevation == elevation)
            .map(|marker| marker.hex)
            .collect()
    }
    /// The world-map pixel a marker on `map` shows at: under Fallout 2 the
    /// current position of the area (city circle) holding the map (SPEC-018
    /// §5.2's area of a map); under Fallout 1 the centre of its town's cell
    /// (SPEC-008 §3.10's town of a map). `None` for a map in no area.
    pub fn marker_world_place(&self, map: i32) -> Option<[i32; 2]> {
        match self.fallout2.as_deref() {
            Some(state) => {
                let area = usize::try_from(state.tables.city.area_of_map(map)).ok()?;
                Some(state.areas.get(area)?.position)
            }
            None => {
                let tables = self.rules.tables();
                let town = usize::try_from(tables.map_town(map)).ok()?;
                let [column, row] = tables.towns.get(town)?.cell;
                let cell = crate::worldmap::CELL;
                Some([column as i32 * cell + 25, row as i32 * cell + 25])
            }
        }
    }
    /// The world-map pixels of every marker, seen map or not, each place
    /// once, in ascending order.
    pub fn world_map_markers(&self) -> Vec<[i32; 2]> {
        let mut places: Vec<[i32; 2]> = self
            .markers
            .values()
            .filter_map(|marker| self.marker_world_place(marker.map))
            .collect();
        places.sort_unstable();
        places.dedup();
        places
    }
}

impl<A: WorldAssets> WorldHost<A> {
    /// §7.9 the four words. `args` are in script order.
    pub(crate) fn mod_gap_word(&mut self, word: u16, args: &[SfallValue]) -> SfallValue {
        let int = |index: usize| args.get(index).map_or(0, SfallValue::int);
        let pushed = match word {
            MOD_REQUEST_MAP_UPDATE => i32::from(self.request_map_update()),
            MOD_CRITTER_HEAL_INJURY => self.heal_injury_word(int(0) as u32, int(1)) as i32,
            MOD_MARKER_SET => i32::from(self.set_marker(int(0), int(1), int(2), int(3))),
            MOD_MARKER_CLEAR => i32::from(self.world.markers.remove(&int(0)).is_some()),
            _ => 0,
        };
        SfallValue::Int(pushed)
    }
    /// `mod_request_map_update`: with a map loaded, one broadcast is
    /// pending (two requests before it runs give one); false with no map.
    pub fn request_map_update(&mut self) -> bool {
        if !self.world.map_loaded() {
            return false;
        }
        self.map_update_requested = true;
        true
    }
    /// The pending request's broadcast, at the start of a frame: SPEC-006
    /// step 9's broadcast, run as the scheduled event runs it, when scripts
    /// and map background processing are on and no dialogue is open;
    /// otherwise the request waits. A request made while this broadcast
    /// runs waits for the next frame. The scheduled event is not touched.
    pub(crate) fn serve_map_update_request(&mut self) -> Result<(), crate::WorldError> {
        if !self.map_update_requested {
            return Ok(());
        }
        if !self.world.map_loaded() {
            self.map_update_requested = false;
            return Ok(());
        }
        if !(self.world.scripts_enabled
            && self.world.background_enabled
            && !self.world.dialogue.open)
        {
            return Ok(());
        }
        self.map_update_requested = false;
        self.map_update()
    }
    /// Whether a requested broadcast waits for the next frame.
    pub fn map_update_pending(&self) -> bool {
        self.map_update_requested
    }
    fn heal_injury_word(&mut self, critter: ObjectRef, mask: i32) -> u32 {
        match self.heal_refusal(critter) {
            Some(why) => {
                self.world.diagnostic(format!(
                    "mod_critter_heal_injury: object {critter}: {why}; 0"
                ));
                0
            }
            None => self.heal_injury(critter, mask as u32),
        }
    }
    fn heal_refusal(&self, critter: ObjectRef) -> Option<&'static str> {
        let Some(object) = self.world.get(critter).filter(|_| critter != 0) else {
            return Some("null or gone");
        };
        if object.category() != Category::Critter
            || !matches!(object.raw.state, ObjectState::Critter(_))
        {
            return Some("not a critter");
        }
        self.world.is_dead(critter).then_some("dead")
    }
    /// Clear `mask & 0x7C` of a living critter's combat-result flags and
    /// return the bits that were set and are now clear; 0 for a null, gone,
    /// dead or non-critter object. The interface's item slot and every
    /// other reader take the flags as they are on their next use, as after
    /// `critter_injure`, so nothing else needs refreshing.
    pub fn heal_injury(&mut self, critter: ObjectRef, mask: u32) -> u32 {
        if self.heal_refusal(critter).is_some() {
            return 0;
        }
        let Some(state) = self.world.critter_state_mut(critter) else {
            return 0;
        };
        let cleared = state.results.0 & mask & INJURY_BITS;
        state.results.0 &= !cleared;
        cleared
    }
    /// `mod_marker_set`: a valid marker is placed (a known id moves); 0 with
    /// one diagnostic for an unknown map, an elevation outside 0-2, a hex
    /// outside the grid, or a new id past [`MARKER_LIMIT`].
    pub fn set_marker(&mut self, id: i32, map: i32, elevation: i32, hex: i32) -> bool {
        let why = if !self.world.map_number_known(map) {
            Some(format!("map {map} is not in the map table"))
        } else if !(0..=2).contains(&elevation) {
            Some(format!("elevation {elevation} is not 0-2"))
        } else if !HEXES.contains(&hex) {
            Some(format!("hex {hex} is not 0-39999"))
        } else if !self.world.markers.contains_key(&id) && self.world.markers.len() >= MARKER_LIMIT
        {
            Some(format!("{MARKER_LIMIT} markers are already set"))
        } else {
            None
        };
        if let Some(why) = why {
            self.world
                .diagnostic(format!("mod_marker_set: marker {id}: {why}; 0"));
            return false;
        }
        self.world.markers.insert(
            id,
            Marker {
                map,
                elevation: elevation as u8,
                hex,
            },
        );
        true
    }
}
