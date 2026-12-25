//! `vault-mod.toml`: the optional manifest at the root of a mod layer's
//! loose folder, and the writer of a self-contained mod folder (the
//! manifest, the layer's files and a `README.txt`). Engine extension, not
//! part of any specification.
//!
//! The manifest names the mod (`name`, `version`, `author`,
//! `description`) and may carry an `[enhanced]` table with the `enhanced`
//! preset's launch settings, which an enabled layer applies on launch
//! below the command line's flags:
//!
//! ```toml
//! name = "Tactical camera"
//! version = "1.0.0"
//!
//! [enhanced]
//! preset = "enhanced"
//! viewport_mode = "unlocked_widescreen"
//! default_zoom = 1.25
//! smooth_camera = true
//! roof_peek = "cursor_xray"
//! camera_follow = "off"
//! camera_recenter_margin = 96
//! ```
//!
//! A world whose money is another item than Fallout's bottle caps names its
//! PID at the top level (SPEC-011 §3.16):
//!
//! ```toml
//! money_item = 5120         # an item PID; 41 without the key
//! ```
//!
//! It may also register additions without replacing whole files
//! ([`ModRegistry`]): scripts beyond `scripts.lst`, maps beyond the
//! SPEC-008 §3.10 table, and record patches of the campaign tables:
//!
//! ```toml
//! [[scripts]]
//! file = "camdemo.int"   # under scripts/
//! index = 4096           # past the base scripts.lst, unique across mods
//! local_vars = 0
//!
//! [[maps]]
//! file = "cam_demo.map"  # under maps/
//! number = 100           # 66 or more, unique across mods
//!
//! [[patches]]
//! table = "towns"
//! file = "data/mymod/towns.patch.txt"
//! ```
//!
//! Art and prototype rows past the base list files, and a map's tile remap
//! sidecar (`docs/extended-art-namespaces.md` §2.2):
//!
//! ```toml
//! [[art]]
//! category = "scenery"      # an ART_DIRECTORIES name
//! file = "tc_rock1.frm"    # a list name, under art/scenery/
//! index = 5000              # the list row; past the base list, unique across mods
//!
//! [[art]]
//! category = "heads"        # a talking head: `file` is its stem
//! file = "tchead"
//! index = 120
//! neutral_fidgets = 1       # optional, heads only: good_, neutral_, bad_fidgets
//!
//! [[protos]]
//! category = "items"        # a SPEC-003 §2.1 prototype category name
//! file = "00005000.pro"     # under proto/items/
//! index = 5000              # the one-based entry number
//!
//! [[tile_remap]]
//! map = "tc_hall.map"       # under maps/
//! file = "maps/tc_hall.tlx" # the VTLX sidecar (crate::tile_remap)
//! ```
//!
//! And it may attach `.INT` scripts to the engine's hook points (SPEC-024a
//! §2.2), which turns manifest scripting on:
//!
//! ```toml
//! id = "cheap-ap"
//! api = 1
//!
//! [settings]
//! ap_cost = 1
//!
//! [[global_scripts]]
//! file = "gl_cheapap.int"
//! repeat = 0
//! type = 0
//!
//! [[hooks]]
//! point = "HOOK_CALCAPCOST"
//! file = "gl_cheapap.int"
//! procedure = "ap_cost"
//! ```
//!
//! A `[[readers]]` row registers a document or terminal reader (owner brief
//! `docs/terminal-and-note-modal.md`, SPEC-024a Revision 7). It makes the
//! layer scripted, so the reader words load ([`crate::reader`] parses the
//! file it names):
//!
//! ```toml
//! [[readers]]
//! id = "cell_console"                      # [a-z0-9_-], unique across layers
//! file = "data/readers/cell_console.toml"  # a file of this layer
//! ```
//!
//! A `[[seamless_edges]]` row links a side of a map's inside border to a
//! neighbouring map for a seamless crossing on foot (SPEC-025, owner brief
//! `docs/seamless-overland-edges.md`). Rows of a higher layer replace a lower
//! layer's row with the same (`from_map`, `from_elevation`, `side`):
//!
//! ```toml
//! [[seamless_edges]]
//! from_map = 700
//! from_elevation = 0
//! side = "north"            # "north", "south", "east" or "west"
//! to_map = 701
//! to_elevation = 0
//! axis_offset = 0           # optional, -200 to 200
//! arrival_inset = 2         # optional, 0 to 20
//! preload_margin = 18       # optional, 0 to 100
//! skirt_hexes = 12          # optional, 0 to 40 (0 draws no skirt)
//! ```
//!
//! A `[[quest_log]]` row adds a line of text to a quest's log in the
//! Pip-Boy (SPEC-018 Revision 7, §5.10). It is display data: it does not
//! make the layer scripted. Rows of every layer add up, lowest layer first,
//! then in table order:
//!
//! ```toml
//! [[quest_log]]
//! quest = 2                 # the quests.txt row (SPEC-018 §8.7 numbering)
//! global = 7                # a campaign variable index
//! min = 2                   # shown while that variable is at least this
//! msg = "tc_quests.msg"     # under text/<language>/game/
//! line = 1200               # the message number
//! ```
//!
//! The file is the same TOML subset as `load_order.toml`: strings, `true`
//! and `false`, numbers, `#` comments, the `[enhanced]` table and the
//! array tables. Unknown keys and tables are errors (a misspelt setting
//! would otherwise do nothing).
use crate::vfs::{Vfs, VfsError, VfsPath, strip_comment, toml_string};
#[cfg(feature = "host-fs")]
use std::io;
use std::{collections::BTreeMap, fmt};

/// The manifest's file name at a layer's root.
pub const MANIFEST: &str = "vault-mod.toml";
/// The exported folder's instructions.
pub const README: &str = "README.txt";

/// `preset`'s values.
pub const PRESETS: [&str; 2] = ["vanilla", "enhanced"];
/// `viewport_mode`'s values.
pub const VIEWPORT_MODES: [&str; 2] = ["fixed_640x480", "unlocked_widescreen"];
/// `roof_peek`'s values.
pub const ROOF_PEEKS: [&str; 3] = ["vanilla", "cursor_xray", "hidden"];
/// `camera_follow`'s values (`docs/camera-follow-toggle.md`).
pub const CAMERA_FOLLOWS: [&str; 3] = ["off", "step", "smooth"];
/// `camera_recenter_margin`'s range: view pixels at zoom 1.
pub const RECENTER_MARGINS: std::ops::RangeInclusive<u32> = 0..=1024;
/// `default_zoom`'s range.
pub const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.5..=3.0;
/// `money_item`'s range: the PIDs of the item category, whose category byte
/// is 0 (SPEC-003 §2.1).
pub const MONEY_ITEMS: std::ops::RangeInclusive<u32> = 1..=0x00ff_ffff;
/// A registered script's `index` range (a script list row number).
pub const SCRIPT_INDEXES: std::ops::RangeInclusive<u32> = 0..=0x00ff_ffff;
/// A registered script's `local_vars` limit.
pub const MAX_LOCALS: u32 = 1_000_000;
/// A registered map's `number` range: past SPEC-008 §3.10's table of 66
/// maps, within a save's 16-bit map number.
pub const MAP_NUMBERS: std::ops::RangeInclusive<u32> = 66..=0xffff;
/// A registered art row's `index` range (an extended identifier's 24-bit
/// row).
pub const ART_INDEXES: std::ops::RangeInclusive<u32> = 0..=0x00ff_ffff;
/// The art `index` range for critters and heads, which stay capped at the
/// 4,096 rows plain identifiers address.
pub const CAPPED_ART_INDEXES: std::ops::RangeInclusive<u32> = 0..=4095;
/// SPEC-024a Revision 8: the largest idle-fidget count of a `heads` row.
/// A count above 3 selects the count itself as the variant (SPEC-006
/// §3.11), and the fidget file name and the packed identifier hold the
/// variant modulo 16, so 15 is the largest count whose fidget file the
/// name scheme addresses without wrapping (an implementing-side default).
pub const MAX_HEAD_FIDGETS: u32 = 15;
/// The optional `[[art]]` fidget keys of a `heads` row, in
/// [`ArtRegistration::fidgets`] order (good, neutral, bad).
pub const FIDGET_KEYS: [&str; 3] = ["good_fidgets", "neutral_fidgets", "bad_fidgets"];
/// A registered prototype's `index` range (a PID's one-based entry number).
pub const PROTO_INDEXES: std::ops::RangeInclusive<u32> = 1..=0x00ff_ffff;
/// SPEC-003 §2.1's prototype category names, in category order (the
/// `proto/` directories).
pub const PROTO_CATEGORIES: [&str; 6] = ["items", "critters", "scenery", "walls", "tiles", "misc"];

/// A single art list name as an `[[art]]` `file` holds it: 1 to 12 ASCII
/// bytes, no space, comma, semicolon, TAB or other control character, no
/// folder, and a valid VFS path component.
pub fn is_list_name(name: &str) -> bool {
    (1..=12).contains(&name.len())
        && name.is_ascii()
        && !name
            .bytes()
            .any(|byte| b" ,;/\\".contains(&byte) || byte.is_ascii_control())
        && VfsPath::new(name).is_ok()
}
/// The largest manifest read from a layer.
const MANIFEST_BYTES: usize = 1 << 20;
/// SPEC-024a §7.1: the word API this engine has, and the most `api` asks.
pub const MOD_API: u32 = 1;
/// §7.4: the most `[settings]` keys a mod has.
pub const MAX_SETTINGS: usize = 64;
/// §7.4: the longest string setting.
pub const MAX_SETTING_TEXT: usize = 255;
/// §2.2: the one list of hook points.
const HOOK_POINTS: &str = include_str!("../../../oracle/SPEC-024/hook-points.tsv");

/// The ID of the hook named `point`, as exact bytes (SPEC-024a §2.2). The
/// reserved range has no name.
pub fn hook_point(point: &str) -> Option<i32> {
    HOOK_POINTS.lines().skip(1).find_map(|line| {
        let mut cells = line.split('\t');
        let id = cells.next()?;
        (cells.next()? == point && point != "-")
            .then(|| id.parse().ok())
            .flatten()
    })
}

/// Which part of the manifest a line is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Top,
    Enhanced,
    Scripting,
    Script,
    Map,
    Patch,
    Settings,
    GlobalScript,
    Hook,
    Art,
    Proto,
    TileRemap,
    Reader,
    SeamlessEdge,
    QuestLog,
}

/// SPEC-025 §2.1: the side of a map's inside border a seamless edge
/// leaves by. North is the screen-top side (the lowest inside-border row),
/// south the bottom (the highest row), east the right (the lowest column)
/// and west the left (the highest column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeSide {
    North,
    South,
    East,
    West,
}

impl EdgeSide {
    /// Every side, in key order.
    pub const ALL: [Self; 4] = [Self::North, Self::South, Self::East, Self::West];
    /// The manifest value.
    pub fn name(self) -> &'static str {
        EDGE_SIDES[self as usize]
    }
    /// The side a manifest value names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|side| side.name() == name)
    }
    /// The side across the border: a neighbour is entered by its opposite
    /// side.
    pub fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
        }
    }
}

impl fmt::Display for EdgeSide {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// `side`'s values, in [`EdgeSide`] order.
pub const EDGE_SIDES: [&str; 4] = ["north", "south", "east", "west"];
/// A `[[seamless_edges]]` map number's range (a save's 16-bit map number).
pub const EDGE_MAP_NUMBERS: std::ops::RangeInclusive<u32> = 0..=0xffff;
/// A `[[seamless_edges]]` elevation's range.
pub const EDGE_ELEVATIONS: std::ops::RangeInclusive<u32> = 0..=2;
/// `axis_offset`'s range, in hexes along the shared border.
pub const AXIS_OFFSETS: std::ops::RangeInclusive<i32> = -200..=200;
/// `arrival_inset`'s range and default, in hexes inward from the target's
/// opposite border line.
pub const ARRIVAL_INSETS: std::ops::RangeInclusive<u32> = 0..=20;
pub const DEFAULT_ARRIVAL_INSET: u8 = 2;
/// `preload_margin`'s range and default, in hexes from the border line.
pub const PRELOAD_MARGINS: std::ops::RangeInclusive<u32> = 0..=100;
pub const DEFAULT_PRELOAD_MARGIN: u8 = 18;
/// `skirt_hexes`'s range and default; 0 draws no skirt.
pub const SKIRT_HEXES: std::ops::RangeInclusive<u32> = 0..=40;
pub const DEFAULT_SKIRT_HEXES: u8 = 12;

/// A `[[seamless_edges]]` entry (SPEC-025 §2): leaving map `from_map` on
/// `from_elevation` across its `side` border by an exit grid that leads to
/// (`to_map`, `to_elevation`) is a seamless crossing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeamlessEdge {
    pub from_map: u32,
    pub from_elevation: u8,
    pub side: EdgeSide,
    pub to_map: u32,
    pub to_elevation: u8,
    /// Added to the departing coordinate along the shared border.
    pub axis_offset: i32,
    /// Hexes inward from the target's opposite border line on arrival.
    pub arrival_inset: u8,
    /// Hexes from the border line at which the neighbour is preloaded.
    pub preload_margin: u8,
    /// Hexes of the neighbour drawn beyond the border; 0 draws none.
    pub skirt_hexes: u8,
}

impl Default for SeamlessEdge {
    fn default() -> Self {
        Self {
            from_map: 0,
            from_elevation: 0,
            side: EdgeSide::North,
            to_map: 0,
            to_elevation: 0,
            axis_offset: 0,
            arrival_inset: DEFAULT_ARRIVAL_INSET,
            preload_margin: DEFAULT_PRELOAD_MARGIN,
            skirt_hexes: DEFAULT_SKIRT_HEXES,
        }
    }
}

impl SeamlessEdge {
    /// The row's key: one row per (map, elevation, side) in a manifest,
    /// and across layers the highest layer's row.
    pub fn key(&self) -> (u32, u8, EdgeSide) {
        (self.from_map, self.from_elevation, self.side)
    }
}

/// One `[settings]` value (SPEC-024a §7.4). Its type never changes.
#[derive(Debug, Clone, PartialEq)]
pub enum ModSetting {
    Int(i32),
    Float(f32),
    Text(String),
}
impl ModSetting {
    /// §7.4 a value in the manifest's grammar: a TOML integer, `true` and
    /// `false` as 1 and 0, a decimal with a fraction or exponent, rounded
    /// to the nearest binary32, or a quoted string.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.starts_with(['"', '\'']) {
            let (string, rest) = toml_string(text).map_err(|error| match error {
                crate::VfsError::LoadOrder(message) => message,
                other => other.to_string(),
            })?;
            if !rest.trim().is_empty() {
                return Err(format!("unexpected `{}` after the value", rest.trim()));
            }
            if string.len() > MAX_SETTING_TEXT {
                return Err(format!(
                    "a string setting is at most {MAX_SETTING_TEXT} bytes"
                ));
            }
            return Ok(Self::Text(string));
        }
        match text {
            "true" => return Ok(Self::Int(1)),
            "false" => return Ok(Self::Int(0)),
            _ => {}
        }
        let number = text.replace('_', "");
        let bad = || format!("expected an integer, a decimal, a string or a flag at {text:?}");
        if number.contains(['.', 'e', 'E']) {
            let value: f32 = number.parse().map_err(|_| bad())?;
            return value
                .is_finite()
                .then_some(Self::Float(value))
                .ok_or_else(bad);
        }
        number.parse().map(Self::Int).map_err(|_| bad())
    }
    /// The value in the manifest's grammar, which [`Self::parse`] reads back.
    pub fn to_toml(&self) -> String {
        match self {
            Self::Int(value) => value.to_string(),
            Self::Float(value) => format!("{value:?}"),
            Self::Text(text) => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
        }
    }
    /// Whether `other` has this value's type.
    pub fn same_type(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// A `[settings]` key: `[A-Za-z0-9_]`, 1 to 31 bytes.
pub fn setting_key(key: &str) -> bool {
    (1..=31).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// A `[[global_scripts]]` entry: `scripts/<file>` is a global script
/// (SPEC-024a §4.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalScriptRegistration {
    /// The file name under `scripts/`, lowercase.
    pub file: String,
    /// Runs `start` every `repeat` steps, and 0 never.
    pub repeat: u32,
    /// As `set_global_script_type`: 0 to 3.
    pub kind: u32,
}

/// A `[[hooks]]` entry: `procedure` of `scripts/<file>` joins `point`'s chain
/// (SPEC-024a §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookRegistration {
    /// A public hook name ([`hook_point`]).
    pub point: String,
    /// The file name under `scripts/`, lowercase.
    pub file: String,
    pub procedure: String,
}

/// A `[[scripts]]` entry: `scripts/<file>` answers script list row
/// `index`, which the base `scripts.lst` must not have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptRegistration {
    /// The file name under `scripts/`, lowercase.
    pub file: String,
    pub index: u32,
    pub local_vars: u32,
}

/// A `[[maps]]` entry: `maps/<file>` is map `number`, reachable by its
/// name through `load_map` and by number from transitions and saves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapRegistration {
    /// The file name under `maps/`, lowercase.
    pub file: String,
    pub number: u32,
}

/// A `[[patches]]` entry: `file` replaces records of campaign table
/// `table` (`<record index>|<fields>` lines).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchRegistration {
    pub table: String,
    /// A VFS path.
    pub file: String,
}

/// An `[[art]]` entry: `art/<category directory>/<file>` is row `index` of
/// that category's resolved art list (`docs/extended-art-namespaces.md`
/// §3.4), which the served list file must not have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtRegistration {
    /// An art category 0-10 ([`crate::fid::ART_DIRECTORIES`]).
    pub category: u8,
    /// The list name, lowercase ([`is_list_name`]).
    pub file: String,
    /// The list row: [`ART_INDEXES`], and [`CAPPED_ART_INDEXES`] for
    /// critters (1) and heads (8).
    pub index: u32,
    /// SPEC-024a Revision 8: a `heads` row's idle-fidget counts, good,
    /// neutral and bad ([`FIDGET_KEYS`]), each 0 to [`MAX_HEAD_FIDGETS`];
    /// `[0; 3]` when the keys are absent, and always for other categories.
    pub fidgets: [u32; 3],
}

/// A `[[protos]]` entry: `proto/<category directory>/<file>` is the
/// prototype of entry number `index` (one-based) in that category, past the
/// served prototype list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProtoRegistration {
    /// A SPEC-003 §2.1 prototype category number 0-5 ([`PROTO_CATEGORIES`]).
    pub category: u8,
    /// The `.pro` file name, lowercase.
    pub file: String,
    /// The one-based entry number: [`PROTO_INDEXES`].
    pub index: u32,
}

/// A `[[tile_remap]]` entry: `file` (a layer-relative path) is the `VTLX`
/// sidecar ([`crate::tile_remap::TileRemap`]) of map `maps/<map>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TileRemapRegistration {
    /// The map's file name under `maps/`, lowercase.
    pub map: String,
    /// A normalized VFS path.
    pub file: String,
}

/// SPEC-018 Revision 7 §5.10: a `[[quest_log]]` row's `quest` range (a
/// `quests.txt` row number).
pub const QUEST_LOG_QUESTS: std::ops::RangeInclusive<u32> = 0..=0xffff;
/// §5.10: a `[[quest_log]]` row's `global` range (a campaign variable
/// index; one past the campaign's variables never shows).
pub const QUEST_LOG_GLOBALS: std::ops::RangeInclusive<u32> = 0..=0x00ff_ffff;
/// §5.10: a `[[quest_log]]` row's `line` range (a message number).
pub const QUEST_LOG_LINES: std::ops::RangeInclusive<u32> = 0..=0x7fff_ffff;

/// A `[[quest_log]]` entry (SPEC-018 Revision 7 §5.10): message `line` of
/// `text/<language>/game/<msg>` is a line of quest `quest`'s log while
/// campaign variable `global` is at least `min`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestLogRow {
    /// The `quests.txt` row number, from 0 ([`QUEST_LOG_QUESTS`]).
    pub quest: u32,
    /// A campaign variable index ([`QUEST_LOG_GLOBALS`]).
    pub global: u32,
    /// Any 32-bit signed integer.
    pub min: i32,
    /// A message file name ([`crate::reader::is_message_file`]), as written.
    pub msg: String,
    /// The message number ([`QUEST_LOG_LINES`]).
    pub line: i32,
}

/// A `[[readers]]` entry: reader `id` is defined by the file `file`
/// (SPEC-024a Revision 7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReaderRegistration {
    /// `[a-z0-9_-]`, 1 to 32 bytes ([`crate::reader::is_reader_id`]),
    /// unique across enabled layers.
    pub id: String,
    /// A normalized layer-relative VFS path.
    pub file: String,
}

/// A parsed `vault-mod.toml`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModManifest {
    /// Shown in the launcher's mod list; required and not empty.
    pub name: String,
    /// SPEC-024a §2.2: `[a-z0-9_-]`, needed with any table of that section.
    pub id: Option<String>,
    /// The word API the mod needs: [`MOD_API`], with the same need.
    pub api: Option<u32>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    /// The item PID that is money in this world, in place of 41
    /// (SPEC-011 §3.16).
    pub money_item: Option<u32>,
    /// The `[enhanced]` table, when present.
    pub enhanced: Option<EnhancedOverrides>,
    /// The `[scripting]` table's `sfall` key (SPEC-024b §3.1), when present.
    pub sfall: Option<bool>,
    pub scripts: Vec<ScriptRegistration>,
    pub maps: Vec<MapRegistration>,
    pub patches: Vec<PatchRegistration>,
    /// SPEC-024a §7.4: the declared settings, ascending by key bytes.
    pub settings: BTreeMap<String, ModSetting>,
    pub global_scripts: Vec<GlobalScriptRegistration>,
    pub hooks: Vec<HookRegistration>,
    /// `[[art]]` rows, in manifest order.
    pub art: Vec<ArtRegistration>,
    /// `[[protos]]` rows, in manifest order.
    pub protos: Vec<ProtoRegistration>,
    /// `[[tile_remap]]` rows, in manifest order.
    pub tile_remaps: Vec<TileRemapRegistration>,
    /// `[[readers]]` rows, in manifest order.
    pub readers: Vec<ReaderRegistration>,
    /// SPEC-025 `[[seamless_edges]]` rows, in manifest order.
    pub seamless_edges: Vec<SeamlessEdge>,
    /// SPEC-018 Revision 7 `[[quest_log]]` rows, in manifest order.
    pub quest_log: Vec<QuestLogRow>,
}

/// The `[enhanced]` table: launch settings, each validated against its
/// values (an absent key leaves the setting as the settings file has it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnhancedOverrides {
    /// One of [`PRESETS`].
    pub preset: Option<String>,
    /// One of [`VIEWPORT_MODES`].
    pub viewport_mode: Option<String>,
    /// In [`ZOOM_RANGE`].
    pub default_zoom: Option<f32>,
    pub smooth_camera: Option<bool>,
    /// One of [`ROOF_PEEKS`].
    pub roof_peek: Option<String>,
    /// One of [`CAMERA_FOLLOWS`].
    pub camera_follow: Option<String>,
    /// In [`RECENTER_MARGINS`].
    pub camera_recenter_margin: Option<u16>,
}

/// A malformed manifest: the line (one-based; 0 for the whole file) and
/// why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(formatter, "{MANIFEST}: {}", self.message)
        } else {
            write!(formatter, "{MANIFEST} line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for ManifestError {}

/// The position of `name`, which `one_of` checked, in `names`.
fn category_number(names: &[&str], name: &str) -> u8 {
    names
        .iter()
        .position(|candidate| *candidate == name)
        .and_then(|number| u8::try_from(number).ok())
        .expect("a checked category name")
}

/// One value of the subset.
enum Value {
    String(String),
    Bool(bool),
    Number(f64),
}

fn value(text: &str) -> Result<(Value, &str), String> {
    let text = text.trim_start();
    if text.starts_with(['"', '\'']) {
        let (string, rest) = toml_string(text).map_err(|error| match error {
            crate::VfsError::LoadOrder(message) => message,
            other => other.to_string(),
        })?;
        return Ok((Value::String(string), rest));
    }
    for (word, flag) in [("true", true), ("false", false)] {
        if let Some(rest) = text.strip_prefix(word)
            && !rest.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '_')
        {
            return Ok((Value::Bool(flag), rest));
        }
    }
    let end = text
        .find(|ch: char| !(ch.is_ascii_digit() || matches!(ch, '+' | '-' | '.' | '_' | 'e' | 'E')))
        .unwrap_or(text.len());
    let number = text[..end].replace('_', "");
    match number.parse::<f64>() {
        Ok(number) if number.is_finite() && end > 0 => Ok((Value::Number(number), &text[end..])),
        _ => Err(format!(
            "expected a string, true, false or a number at {text:?}"
        )),
    }
}

impl ModManifest {
    /// Parse a manifest; the first malformed line is an error naming it.
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let mut manifest = Self::default();
        let mut named = false;
        // Keys seen in the current section (each `[[...]]` entry is one).
        let mut seen: Vec<String> = Vec::new();
        let mut section = Section::Top;
        let mut section_scripting = false;
        let mut has_settings = false;
        // Where the current array entry began, for its missing-key error.
        let mut entry_line = 0;
        // Where each `[[art]]`, `[[protos]]` and `[[tile_remap]]` entry
        // began, for the checks that span rows.
        let mut row_lines: [Vec<usize>; 3] = Default::default();
        // Revision 8: each `[[art]]` entry's first fidget key and its line,
        // checked against the row's category once the row is complete.
        let mut fidget_keys: Vec<Option<(usize, &'static str)>> = Vec::new();
        // Where each `[[readers]]` entry began.
        let mut reader_lines: Vec<usize> = Vec::new();
        // SPEC-025: where each `[[seamless_edges]]` entry began.
        let mut edge_lines: Vec<usize> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let error = |message: String| ManifestError { line, message };
            let raw = if index == 0 {
                raw.strip_prefix('\u{feff}').unwrap_or(raw)
            } else {
                raw
            };
            let trimmed = strip_comment(raw).trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(header) = trimmed.strip_prefix('[') {
                Self::finish(section, entry_line, &seen)?;
                seen.clear();
                entry_line = line;
                if let Some(array) = header.strip_prefix('[') {
                    let name = array
                        .strip_suffix("]]")
                        .map(str::trim)
                        .ok_or_else(|| error("expected `[[table]]`".into()))?;
                    section = match name {
                        "scripts" => {
                            manifest.scripts.push(ScriptRegistration::default());
                            Section::Script
                        }
                        "maps" => {
                            manifest.maps.push(MapRegistration::default());
                            Section::Map
                        }
                        "patches" => {
                            manifest.patches.push(PatchRegistration::default());
                            Section::Patch
                        }
                        "global_scripts" => {
                            manifest
                                .global_scripts
                                .push(GlobalScriptRegistration::default());
                            Section::GlobalScript
                        }
                        "hooks" => {
                            manifest.hooks.push(HookRegistration {
                                point: String::new(),
                                file: String::new(),
                                procedure: "start".to_owned(),
                            });
                            Section::Hook
                        }
                        "art" => {
                            manifest.art.push(ArtRegistration::default());
                            row_lines[0].push(line);
                            fidget_keys.push(None);
                            Section::Art
                        }
                        "protos" => {
                            manifest.protos.push(ProtoRegistration::default());
                            row_lines[1].push(line);
                            Section::Proto
                        }
                        "tile_remap" => {
                            manifest.tile_remaps.push(TileRemapRegistration::default());
                            row_lines[2].push(line);
                            Section::TileRemap
                        }
                        "readers" => {
                            manifest.readers.push(ReaderRegistration::default());
                            reader_lines.push(line);
                            Section::Reader
                        }
                        "seamless_edges" => {
                            manifest.seamless_edges.push(SeamlessEdge::default());
                            edge_lines.push(line);
                            Section::SeamlessEdge
                        }
                        "quest_log" => {
                            manifest.quest_log.push(QuestLogRow::default());
                            Section::QuestLog
                        }
                        _ => {
                            return Err(error(format!(
                                "unknown table `[[{name}]]` (`[[scripts]]`, `[[maps]]`, \
                                 `[[patches]]`, `[[global_scripts]]`, `[[hooks]]`, `[[art]]`, \
                                 `[[protos]]`, `[[tile_remap]]`, `[[readers]]`, \
                                 `[[seamless_edges]]` or `[[quest_log]]`)"
                            )));
                        }
                    };
                    continue;
                }
                let table = header
                    .strip_suffix(']')
                    .map(str::trim)
                    .ok_or_else(|| error("expected `[table]`".into()))?;
                match table {
                    "enhanced" => {
                        if manifest.enhanced.is_some() {
                            return Err(error("duplicate table `[enhanced]`".into()));
                        }
                        manifest.enhanced = Some(EnhancedOverrides::default());
                        section = Section::Enhanced;
                    }
                    "scripting" => {
                        if section_scripting {
                            return Err(error("duplicate table `[scripting]`".into()));
                        }
                        section_scripting = true;
                        section = Section::Scripting;
                    }
                    "settings" => {
                        if has_settings {
                            return Err(error("duplicate table `[settings]`".into()));
                        }
                        has_settings = true;
                        section = Section::Settings;
                    }
                    _ => {
                        return Err(error(format!(
                            "unknown table `[{table}]` (only `[enhanced]`, `[scripting]` and \
                             `[settings]`)"
                        )));
                    }
                }
                continue;
            }
            let (key, rest) = trimmed
                .split_once('=')
                .ok_or_else(|| error("expected `key = value`".into()))?;
            let key = key.trim();
            let raw = rest.trim();
            let (value, rest) = value(rest).map_err(error)?;
            if !rest.trim().is_empty() {
                return Err(error(format!(
                    "unexpected `{}` after the value",
                    rest.trim()
                )));
            }
            if seen.iter().any(|seen| seen == key) {
                return Err(error(format!("duplicate key `{key}`")));
            }
            seen.push(key.to_owned());
            let string = |value: Value| match value {
                Value::String(text) => Ok(text),
                _ => Err(error(format!("`{key}` expects a string"))),
            };
            let one_of = |value: Value, allowed: &[&str]| {
                let text = string(value)?;
                if allowed.contains(&text.as_str()) {
                    Ok(text)
                } else {
                    Err(error(format!(
                        "`{key}` is one of {}, not \"{text}\"",
                        allowed
                            .iter()
                            .map(|allowed| format!("\"{allowed}\""))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )))
                }
            };
            // A whole number in `range`.
            let integer = |value: Value, range: std::ops::RangeInclusive<u32>| {
                let expects = format!(
                    "`{key}` is a whole number from {} to {}",
                    range.start(),
                    range.end()
                );
                match value {
                    Value::Number(number)
                        if number.fract() == 0.0
                            && (f64::from(*range.start())..=f64::from(*range.end()))
                                .contains(&number) =>
                    {
                        Ok(number as u32)
                    }
                    Value::Number(number) => Err(error(format!("{expects}, not {number}"))),
                    _ => Err(error(expects)),
                }
            };
            // `integer`, written as a decimal integer.
            let decimal = |value: Value, range: std::ops::RangeInclusive<u32>| {
                if raw.contains(['.', 'e', 'E']) {
                    return Err(error(format!("`{key}` is a decimal integer, not {raw}")));
                }
                integer(value, range)
            };
            // SPEC-024a §2.2: a script of the layer's `scripts/`.
            let script_file = |value: Value| {
                let name = string(value)?.to_ascii_lowercase();
                let base = name.strip_suffix(".int").unwrap_or_default();
                let valid = (1..=32).contains(&base.len())
                    && base
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
                if !valid {
                    return Err(error(format!(
                        "`{key}` is a base name of up to 32 letters, digits, `_` and `-`, then \
                         .int, not \"{name}\""
                    )));
                }
                if name.starts_with("hs_") {
                    return Err(error(format!(
                        "`{key}` cannot be \"{name}\": hs_ names are found by sfall mode"
                    )));
                }
                Ok(name)
            };
            // A file name with `extension`, directly in its folder.
            let file_name = |value: Value, extension: &str| {
                let name = string(value)?;
                let valid = !name.contains(['/', '\\'])
                    && name.to_ascii_lowercase().ends_with(extension)
                    && VfsPath::new(&name).is_ok();
                if valid {
                    Ok(name.to_ascii_lowercase())
                } else {
                    Err(error(format!(
                        "`{key}` is a {extension} file name with no folder, not \"{name}\""
                    )))
                }
            };
            match section {
                Section::Scripting => match key {
                    "sfall" => {
                        let Value::Bool(flag) = value else {
                            return Err(error("`sfall` expects true or false".into()));
                        };
                        manifest.sfall = Some(flag);
                    }
                    _ => return Err(error(format!("unknown key `{key}` in `[scripting]`"))),
                },
                Section::Enhanced => {
                    let enhanced = manifest.enhanced.as_mut().expect("the table exists");
                    match key {
                        "preset" => enhanced.preset = Some(one_of(value, &PRESETS)?),
                        "viewport_mode" => {
                            enhanced.viewport_mode = Some(one_of(value, &VIEWPORT_MODES)?);
                        }
                        "default_zoom" => {
                            let expects = "`default_zoom` is a number from 0.5 to 3.0";
                            let Value::Number(zoom) = value else {
                                return Err(error(expects.into()));
                            };
                            let zoom = zoom as f32;
                            if !ZOOM_RANGE.contains(&zoom) {
                                return Err(error(format!("{expects}, not {zoom}")));
                            }
                            enhanced.default_zoom = Some(zoom);
                        }
                        "smooth_camera" => {
                            let Value::Bool(flag) = value else {
                                return Err(error("`smooth_camera` expects true or false".into()));
                            };
                            enhanced.smooth_camera = Some(flag);
                        }
                        "roof_peek" => enhanced.roof_peek = Some(one_of(value, &ROOF_PEEKS)?),
                        "camera_follow" => {
                            enhanced.camera_follow = Some(one_of(value, &CAMERA_FOLLOWS)?);
                        }
                        "camera_recenter_margin" => {
                            let margin = decimal(value, RECENTER_MARGINS)?;
                            enhanced.camera_recenter_margin =
                                Some(u16::try_from(margin).expect("the range fits"));
                        }
                        _ => return Err(error(format!("unknown key `{key}` in `[enhanced]`"))),
                    }
                }
                Section::Script => {
                    let script = manifest.scripts.last_mut().expect("the entry exists");
                    match key {
                        "file" => script.file = file_name(value, ".int")?,
                        "index" => script.index = integer(value, SCRIPT_INDEXES)?,
                        "local_vars" => script.local_vars = integer(value, 0..=MAX_LOCALS)?,
                        _ => return Err(error(format!("unknown key `{key}` in `[[scripts]]`"))),
                    }
                }
                Section::Map => {
                    let map = manifest.maps.last_mut().expect("the entry exists");
                    match key {
                        "file" => map.file = file_name(value, ".map")?,
                        "number" => map.number = integer(value, MAP_NUMBERS)?,
                        _ => return Err(error(format!("unknown key `{key}` in `[[maps]]`"))),
                    }
                }
                Section::Patch => {
                    let patch = manifest.patches.last_mut().expect("the entry exists");
                    match key {
                        "table" => {
                            let table = string(value)?;
                            if table.is_empty()
                                || !table
                                    .bytes()
                                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
                            {
                                return Err(error(format!(
                                    "`table` is a table name, not \"{table}\""
                                )));
                            }
                            patch.table = table;
                        }
                        "file" => {
                            let file = string(value)?;
                            let path = VfsPath::new(&file).map_err(|reason| {
                                error(format!("`file` is a relative path: {reason}"))
                            })?;
                            patch.file = path.as_str().to_owned();
                        }
                        _ => return Err(error(format!("unknown key `{key}` in `[[patches]]`"))),
                    }
                }
                Section::Settings => {
                    if !setting_key(key) {
                        return Err(error(format!(
                            "`{key}` is not a setting key: up to 31 letters, digits and `_`"
                        )));
                    }
                    if manifest.settings.len() == MAX_SETTINGS {
                        return Err(error(format!("more than {MAX_SETTINGS} settings")));
                    }
                    let setting = ModSetting::parse(raw).map_err(error)?;
                    manifest.settings.insert(key.to_owned(), setting);
                }
                Section::GlobalScript => {
                    let script = manifest
                        .global_scripts
                        .last_mut()
                        .expect("the entry exists");
                    match key {
                        "file" => script.file = script_file(value)?,
                        "repeat" => script.repeat = decimal(value, 0..=i32::MAX as u32)?,
                        "type" => script.kind = decimal(value, 0..=3)?,
                        _ => {
                            return Err(error(format!(
                                "unknown key `{key}` in `[[global_scripts]]`"
                            )));
                        }
                    }
                }
                Section::Hook => {
                    let hook = manifest.hooks.last_mut().expect("the entry exists");
                    match key {
                        "point" => {
                            let point = string(value)?;
                            if hook_point(&point).is_none() {
                                return Err(error(format!("no hook point \"{point}\"")));
                            }
                            hook.point = point;
                        }
                        "file" => hook.file = script_file(value)?,
                        "procedure" => {
                            let procedure = string(value)?;
                            let valid = (1..=31).contains(&procedure.len())
                                && procedure
                                    .bytes()
                                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
                            if !valid {
                                return Err(error(format!(
                                    "`procedure` is up to 31 letters, digits and `_`, not \
                                     \"{procedure}\""
                                )));
                            }
                            hook.procedure = procedure;
                        }
                        _ => return Err(error(format!("unknown key `{key}` in `[[hooks]]`"))),
                    }
                }
                Section::Art => {
                    let art = manifest.art.last_mut().expect("the entry exists");
                    match key {
                        "category" => {
                            let name = one_of(value, &crate::fid::ART_DIRECTORIES)?;
                            art.category = category_number(&crate::fid::ART_DIRECTORIES, &name);
                        }
                        "file" => {
                            let name = string(value)?;
                            if !is_list_name(&name) {
                                return Err(error(format!(
                                    "`file` is a single list name of 1-12 bytes without space, \
                                     comma, semicolon, TAB or folder, not \"{name}\""
                                )));
                            }
                            art.file = name.to_ascii_lowercase();
                        }
                        "index" => art.index = decimal(value, ART_INDEXES)?,
                        _ => {
                            let Some(slot) = FIDGET_KEYS.iter().position(|name| *name == key)
                            else {
                                return Err(error(format!("unknown key `{key}` in `[[art]]`")));
                            };
                            art.fidgets[slot] = decimal(value, 0..=MAX_HEAD_FIDGETS)?;
                            let first = fidget_keys.last_mut().expect("the entry exists");
                            first.get_or_insert((line, FIDGET_KEYS[slot]));
                        }
                    }
                }
                Section::Proto => {
                    let proto = manifest.protos.last_mut().expect("the entry exists");
                    match key {
                        "category" => {
                            let name = one_of(value, &PROTO_CATEGORIES)?;
                            proto.category = category_number(&PROTO_CATEGORIES, &name);
                        }
                        "file" => {
                            let name = file_name(value, ".pro")?;
                            if name.contains(' ') {
                                return Err(error(format!(
                                    "`file` is a .pro file name without a space, not \"{name}\""
                                )));
                            }
                            proto.file = name;
                        }
                        "index" => proto.index = decimal(value, PROTO_INDEXES)?,
                        _ => return Err(error(format!("unknown key `{key}` in `[[protos]]`"))),
                    }
                }
                Section::TileRemap => {
                    let remap = manifest.tile_remaps.last_mut().expect("the entry exists");
                    match key {
                        "map" => remap.map = file_name(value, ".map")?,
                        "file" => {
                            let file = string(value)?;
                            let path = VfsPath::new(&file).map_err(|reason| {
                                error(format!("`file` is a layer-relative path: {reason}"))
                            })?;
                            remap.file = path.as_str().to_owned();
                        }
                        _ => {
                            return Err(error(format!("unknown key `{key}` in `[[tile_remap]]`")));
                        }
                    }
                }
                Section::Reader => {
                    let reader = manifest.readers.last_mut().expect("the entry exists");
                    match key {
                        "id" => {
                            let id = string(value)?;
                            if !crate::reader::is_reader_id(&id) {
                                return Err(error(format!(
                                    "`[[readers]]` `id` is up to 32 of a-z, 0-9, `_` and `-`, \
                                     not \"{id}\""
                                )));
                            }
                            reader.id = id;
                        }
                        "file" => {
                            let file = string(value)?;
                            let path = VfsPath::new(&file).map_err(|reason| {
                                error(format!("`file` is a layer-relative path: {reason}"))
                            })?;
                            reader.file = path.as_str().to_owned();
                        }
                        _ => return Err(error(format!("unknown key `{key}` in `[[readers]]`"))),
                    }
                }
                Section::SeamlessEdge => {
                    let edge = manifest
                        .seamless_edges
                        .last_mut()
                        .expect("the entry exists");
                    let small = |value: Value, range: std::ops::RangeInclusive<u32>| {
                        decimal(value, range)
                            .map(|number| u8::try_from(number).expect("the range fits"))
                    };
                    match key {
                        "from_map" => edge.from_map = decimal(value, EDGE_MAP_NUMBERS)?,
                        "to_map" => edge.to_map = decimal(value, EDGE_MAP_NUMBERS)?,
                        "from_elevation" => edge.from_elevation = small(value, EDGE_ELEVATIONS)?,
                        "to_elevation" => edge.to_elevation = small(value, EDGE_ELEVATIONS)?,
                        "side" => {
                            let side = one_of(value, &EDGE_SIDES)?;
                            edge.side = EdgeSide::from_name(&side).expect("a checked side");
                        }
                        "axis_offset" => {
                            let expects = format!(
                                "`axis_offset` is a decimal integer from {} to {}",
                                AXIS_OFFSETS.start(),
                                AXIS_OFFSETS.end()
                            );
                            match value {
                                Value::Number(number)
                                    if !raw.contains(['.', 'e', 'E'])
                                        && number.fract() == 0.0
                                        && (f64::from(*AXIS_OFFSETS.start())
                                            ..=f64::from(*AXIS_OFFSETS.end()))
                                            .contains(&number) =>
                                {
                                    edge.axis_offset = number as i32;
                                }
                                _ => return Err(error(format!("{expects}, not {raw}"))),
                            }
                        }
                        "arrival_inset" => edge.arrival_inset = small(value, ARRIVAL_INSETS)?,
                        "preload_margin" => edge.preload_margin = small(value, PRELOAD_MARGINS)?,
                        "skirt_hexes" => edge.skirt_hexes = small(value, SKIRT_HEXES)?,
                        _ => {
                            return Err(error(format!(
                                "unknown key `{key}` in `[[seamless_edges]]`"
                            )));
                        }
                    }
                }
                Section::QuestLog => {
                    let row = manifest.quest_log.last_mut().expect("the entry exists");
                    match key {
                        "quest" => row.quest = decimal(value, QUEST_LOG_QUESTS)?,
                        "global" => row.global = decimal(value, QUEST_LOG_GLOBALS)?,
                        "min" => {
                            let expects = format!(
                                "`min` is a decimal integer from {} to {}",
                                i32::MIN,
                                i32::MAX
                            );
                            match value {
                                Value::Number(number)
                                    if !raw.contains(['.', 'e', 'E'])
                                        && number.fract() == 0.0
                                        && (f64::from(i32::MIN)..=f64::from(i32::MAX))
                                            .contains(&number) =>
                                {
                                    row.min = number as i32;
                                }
                                _ => return Err(error(format!("{expects}, not {raw}"))),
                            }
                        }
                        "msg" => {
                            let msg = string(value)?;
                            if !crate::reader::is_message_file(&msg) {
                                return Err(error(format!(
                                    "`msg` is one file name ending .msg, with no folder, not \
                                     \"{msg}\""
                                )));
                            }
                            row.msg = msg;
                        }
                        "line" => {
                            let line = decimal(value, QUEST_LOG_LINES)?;
                            row.line = i32::try_from(line).expect("the range fits");
                        }
                        _ => return Err(error(format!("unknown key `{key}` in `[[quest_log]]`"))),
                    }
                }
                Section::Top => match key {
                    "name" => {
                        let name = string(value)?;
                        if name.trim().is_empty() {
                            return Err(error("`name` is empty".into()));
                        }
                        manifest.name = name;
                        named = true;
                    }
                    "id" => {
                        let id = string(value)?;
                        let valid = (1..=32).contains(&id.len())
                            && id.bytes().all(|byte| {
                                byte.is_ascii_lowercase()
                                    || byte.is_ascii_digit()
                                    || matches!(byte, b'_' | b'-')
                            });
                        if !valid {
                            return Err(error(format!(
                                "`id` is up to 32 of a-z, 0-9, `_` and `-`, not \"{id}\""
                            )));
                        }
                        manifest.id = Some(id);
                    }
                    "api" => {
                        let api = decimal(value, 1..=u32::MAX)?;
                        if api > MOD_API {
                            return Err(error(format!(
                                "`api` is {api}, and this engine has word API {MOD_API}"
                            )));
                        }
                        manifest.api = Some(api);
                    }
                    "version" => manifest.version = Some(string(value)?),
                    "author" => manifest.author = Some(string(value)?),
                    "description" => manifest.description = Some(string(value)?),
                    "money_item" => manifest.money_item = Some(decimal(value, MONEY_ITEMS)?),
                    _ => return Err(error(format!("unknown key `{key}`"))),
                },
            }
        }
        Self::finish(section, entry_line, &seen)?;
        if !named {
            return Err(ManifestError {
                line: 0,
                message: "`name` is missing".into(),
            });
        }
        manifest.check_scripting()?;
        manifest.check_rows(&row_lines, &fidget_keys)?;
        manifest.check_readers(&reader_lines)?;
        manifest.check_edges(&edge_lines)?;
        Ok(manifest)
    }
    /// SPEC-025 §2.2 within one manifest: a row leading to its own map
    /// and elevation, and two rows with one (map, elevation, side). `lines`
    /// are where each `[[seamless_edges]]` entry began.
    fn check_edges(&self, lines: &[usize]) -> Result<(), ManifestError> {
        for (row, edge) in self.seamless_edges.iter().enumerate() {
            let line = lines[row];
            if (edge.from_map, edge.from_elevation) == (edge.to_map, edge.to_elevation) {
                return Err(ManifestError {
                    line,
                    message: format!(
                        "`[[seamless_edges]]` leads map {} elevation {} to itself",
                        edge.from_map, edge.from_elevation
                    ),
                });
            }
            if self.seamless_edges[..row]
                .iter()
                .any(|other| other.key() == edge.key())
            {
                return Err(ManifestError {
                    line,
                    message: format!(
                        "two `[[seamless_edges]]` leave map {} elevation {} by its {} side",
                        edge.from_map, edge.from_elevation, edge.side
                    ),
                });
            }
        }
        Ok(())
    }
    /// `docs/extended-art-namespaces.md` §4 items 2, 4 and 5 within one
    /// manifest: the critter and head index cap, a (category, index)
    /// registered twice, and a second remap for one map. `lines` are where
    /// each `[[art]]`, `[[protos]]` and `[[tile_remap]]` entry began.
    /// SPEC-024a Revision 8: a fidget key (`fidget_keys`, each `[[art]]`
    /// entry's first, with its line) on a row whose category is not
    /// `heads`, whatever its value.
    fn check_rows(
        &self,
        lines: &[Vec<usize>; 3],
        fidget_keys: &[Option<(usize, &str)>],
    ) -> Result<(), ManifestError> {
        let at = |line: usize, message: String| Err(ManifestError { line, message });
        for (row, art) in self.art.iter().enumerate() {
            let line = lines[0][row];
            let directory = crate::fid::ART_DIRECTORIES[usize::from(art.category)];
            if let Some(&Some((key_line, key))) = fidget_keys.get(row)
                && art.category != crate::fid::HEAD_CATEGORY
            {
                return at(
                    key_line,
                    format!(
                        "`{key}` is only for `[[art]]` rows of category \"heads\", not \
                         \"{directory}\""
                    ),
                );
            }
            if matches!(
                art.category,
                crate::fid::CRITTER_CATEGORY | crate::fid::HEAD_CATEGORY
            ) && !CAPPED_ART_INDEXES.contains(&art.index)
            {
                return at(
                    line,
                    format!(
                        "`[[art]]` `index` is a whole number from 0 to 4095 for {directory}, \
                         not {}",
                        art.index
                    ),
                );
            }
            if self.art[..row]
                .iter()
                .any(|other| (other.category, other.index) == (art.category, art.index))
            {
                return at(
                    line,
                    format!("two `[[art]]` register {directory} row {}", art.index),
                );
            }
        }
        for (row, proto) in self.protos.iter().enumerate() {
            if self.protos[..row]
                .iter()
                .any(|other| (other.category, other.index) == (proto.category, proto.index))
            {
                return at(
                    lines[1][row],
                    format!(
                        "two `[[protos]]` register {} prototype {}",
                        PROTO_CATEGORIES[usize::from(proto.category)],
                        proto.index
                    ),
                );
            }
        }
        for (row, remap) in self.tile_remaps.iter().enumerate() {
            if self.tile_remaps[..row]
                .iter()
                .any(|other| other.map == remap.map)
            {
                return at(
                    lines[2][row],
                    format!("two `[[tile_remap]]` name map {}", remap.map),
                );
            }
        }
        Ok(())
    }
    /// Revision 7: two `[[readers]]` rows of one manifest with one `id`.
    fn check_readers(&self, lines: &[usize]) -> Result<(), ManifestError> {
        for (row, reader) in self.readers.iter().enumerate() {
            if self.readers[..row]
                .iter()
                .any(|other| other.id == reader.id)
            {
                return Err(ManifestError {
                    line: lines[row],
                    message: format!("two `[[readers]]` have id \"{}\"", reader.id),
                });
            }
        }
        Ok(())
    }
    /// Whether this manifest makes its layer scripted (SPEC-024a §2.1): a
    /// `[[hooks]]`, `[[global_scripts]]` or (Revision 7) `[[readers]]` row.
    pub fn scripted(&self) -> bool {
        !self.hooks.is_empty() || !self.global_scripts.is_empty() || !self.readers.is_empty()
    }
    /// SPEC-024a §2.2's rules that span rows.
    fn check_scripting(&self) -> Result<(), ManifestError> {
        let bad = |message: String| Err(ManifestError { line: 0, message });
        if self.scripted() || !self.settings.is_empty() {
            for (key, present) in [("id", self.id.is_some()), ("api", self.api.is_some())] {
                if !present {
                    return bad(format!(
                        "`{key}` is needed with `[settings]`, `[[hooks]]`, \
                         `[[global_scripts]]` or `[[readers]]`"
                    ));
                }
            }
        }
        for (index, script) in self.global_scripts.iter().enumerate() {
            if self.global_scripts[..index]
                .iter()
                .any(|other| other.file == script.file)
            {
                return bad(format!("two `[[global_scripts]]` name {}", script.file));
            }
        }
        for (index, hook) in self.hooks.iter().enumerate() {
            if self.hooks[..index]
                .iter()
                .any(|other| other.file == hook.file && other.point == hook.point)
            {
                return bad(format!(
                    "two `[[hooks]]` attach {} to {}",
                    hook.file, hook.point
                ));
            }
        }
        Ok(())
    }
    /// The array entry `section` ended (its keys `seen`): its required
    /// keys must be there.
    fn finish(section: Section, line: usize, seen: &[String]) -> Result<(), ManifestError> {
        let (table, required): (&str, &[&str]) = match section {
            Section::Script => ("scripts", &["file", "index"]),
            Section::Map => ("maps", &["file", "number"]),
            Section::Patch => ("patches", &["table", "file"]),
            Section::GlobalScript => ("global_scripts", &["file"]),
            Section::Hook => ("hooks", &["point", "file"]),
            Section::Art => ("art", &["category", "file", "index"]),
            Section::Proto => ("protos", &["category", "file", "index"]),
            Section::TileRemap => ("tile_remap", &["map", "file"]),
            Section::Reader => ("readers", &["id", "file"]),
            Section::QuestLog => ("quest_log", &["quest", "global", "min", "msg", "line"]),
            Section::SeamlessEdge => (
                "seamless_edges",
                &[
                    "from_map",
                    "from_elevation",
                    "side",
                    "to_map",
                    "to_elevation",
                ],
            ),
            Section::Top | Section::Enhanced | Section::Scripting | Section::Settings => {
                return Ok(());
            }
        };
        match required
            .iter()
            .find(|key| !seen.iter().any(|seen| seen == *key))
        {
            Some(key) => Err(ManifestError {
                line,
                message: format!("`[[{table}]]` needs `{key}`"),
            }),
            None => Ok(()),
        }
    }

    /// The manifest text, which [`Self::parse`] reads back to the same
    /// manifest. A string with a line break or control character, an
    /// empty name, or a setting outside its values cannot be written.
    pub fn to_toml(&self) -> Result<String, ManifestError> {
        let bad = |message: String| ManifestError { line: 0, message };
        let quote = |key: &str, text: &str| {
            if text.chars().any(char::is_control) {
                return Err(bad(format!("`{key}` has a control character")));
            }
            Ok(format!(
                "{key} = \"{}\"\n",
                text.replace('\\', "\\\\").replace('"', "\\\"")
            ))
        };
        if self.name.trim().is_empty() {
            return Err(bad("`name` is empty".into()));
        }
        let mut text = String::from("# A Vault Engine mod layer's manifest (see README.txt).\n");
        text += &quote("name", &self.name)?;
        if let Some(id) = &self.id {
            text += &quote("id", id)?;
        }
        if let Some(api) = self.api {
            text += &format!("api = {api}\n");
        }
        if let Some(pid) = self.money_item {
            text += &format!("money_item = {pid}\n");
        }
        for (key, value) in [
            ("version", &self.version),
            ("author", &self.author),
            ("description", &self.description),
        ] {
            if let Some(value) = value {
                text += &quote(key, value)?;
            }
        }
        if let Some(enhanced) = &self.enhanced {
            text += "\n[enhanced]\n";
            for (key, value, allowed) in [
                ("preset", &enhanced.preset, &PRESETS[..]),
                ("viewport_mode", &enhanced.viewport_mode, &VIEWPORT_MODES),
                ("roof_peek", &enhanced.roof_peek, &ROOF_PEEKS),
                ("camera_follow", &enhanced.camera_follow, &CAMERA_FOLLOWS),
            ] {
                if let Some(value) = value {
                    if !allowed.contains(&value.as_str()) {
                        return Err(bad(format!("`{key}` cannot be \"{value}\"")));
                    }
                    text += &quote(key, value)?;
                }
            }
            if let Some(zoom) = enhanced.default_zoom {
                if !ZOOM_RANGE.contains(&zoom) {
                    return Err(bad(format!("`default_zoom` cannot be {zoom}")));
                }
                text += &format!("default_zoom = {zoom:?}\n");
            }
            if let Some(smooth) = enhanced.smooth_camera {
                text += &format!("smooth_camera = {smooth}\n");
            }
            if let Some(margin) = enhanced.camera_recenter_margin {
                if !RECENTER_MARGINS.contains(&u32::from(margin)) {
                    return Err(bad(format!("`camera_recenter_margin` cannot be {margin}")));
                }
                text += &format!("camera_recenter_margin = {margin}\n");
            }
        }
        if let Some(sfall) = self.sfall {
            text += &format!("\n[scripting]\nsfall = {sfall}\n");
        }
        for script in &self.scripts {
            text += "\n[[scripts]]\n";
            text += &quote("file", &script.file)?;
            text += &format!(
                "index = {}\nlocal_vars = {}\n",
                script.index, script.local_vars
            );
        }
        for map in &self.maps {
            text += "\n[[maps]]\n";
            text += &quote("file", &map.file)?;
            text += &format!("number = {}\n", map.number);
        }
        for patch in &self.patches {
            text += "\n[[patches]]\n";
            text += &quote("table", &patch.table)?;
            text += &quote("file", &patch.file)?;
        }
        for art in &self.art {
            let category = crate::fid::ART_DIRECTORIES
                .get(usize::from(art.category))
                .ok_or_else(|| bad(format!("art category {} cannot be written", art.category)))?;
            text += "\n[[art]]\n";
            text += &quote("category", category)?;
            text += &quote("file", &art.file)?;
            text += &format!("index = {}\n", art.index);
            // Revision 8: a count of 0 is the default and is not written,
            // so a row without counts keeps its bytes.
            for (key, count) in FIDGET_KEYS.iter().zip(art.fidgets) {
                if count != 0 {
                    text += &format!("{key} = {count}\n");
                }
            }
        }
        for proto in &self.protos {
            let category = PROTO_CATEGORIES
                .get(usize::from(proto.category))
                .ok_or_else(|| {
                    bad(format!(
                        "prototype category {} cannot be written",
                        proto.category
                    ))
                })?;
            text += "\n[[protos]]\n";
            text += &quote("category", category)?;
            text += &quote("file", &proto.file)?;
            text += &format!("index = {}\n", proto.index);
        }
        for remap in &self.tile_remaps {
            text += "\n[[tile_remap]]\n";
            text += &quote("map", &remap.map)?;
            text += &quote("file", &remap.file)?;
        }
        if !self.settings.is_empty() {
            text += "\n[settings]\n";
            for (key, setting) in &self.settings {
                text += &format!("{key} = {}\n", setting.to_toml());
            }
        }
        for script in &self.global_scripts {
            text += "\n[[global_scripts]]\n";
            text += &quote("file", &script.file)?;
            text += &format!("repeat = {}\ntype = {}\n", script.repeat, script.kind);
        }
        for hook in &self.hooks {
            text += "\n[[hooks]]\n";
            text += &quote("point", &hook.point)?;
            text += &quote("file", &hook.file)?;
            text += &quote("procedure", &hook.procedure)?;
        }
        for reader in &self.readers {
            text += "\n[[readers]]\n";
            text += &quote("id", &reader.id)?;
            text += &quote("file", &reader.file)?;
        }
        // SPEC-025: the optional keys are written only when not the
        // default, so a row without them keeps its bytes.
        for edge in &self.seamless_edges {
            text += "\n[[seamless_edges]]\n";
            text += &format!(
                "from_map = {}\nfrom_elevation = {}\nside = \"{}\"\nto_map = {}\n\
                 to_elevation = {}\n",
                edge.from_map, edge.from_elevation, edge.side, edge.to_map, edge.to_elevation
            );
            for (key, value, default) in [
                ("axis_offset", edge.axis_offset, 0),
                (
                    "arrival_inset",
                    i32::from(edge.arrival_inset),
                    i32::from(DEFAULT_ARRIVAL_INSET),
                ),
                (
                    "preload_margin",
                    i32::from(edge.preload_margin),
                    i32::from(DEFAULT_PRELOAD_MARGIN),
                ),
                (
                    "skirt_hexes",
                    i32::from(edge.skirt_hexes),
                    i32::from(DEFAULT_SKIRT_HEXES),
                ),
            ] {
                if value != default {
                    text += &format!("{key} = {value}\n");
                }
            }
        }
        for row in &self.quest_log {
            text += "\n[[quest_log]]\n";
            text += &format!(
                "quest = {}\nglobal = {}\nmin = {}\n",
                row.quest, row.global, row.min
            );
            text += &quote("msg", &row.msg)?;
            text += &format!("line = {}\n", row.line);
        }
        // What is written must read back.
        Self::parse(&text).map_err(|error| bad(error.message))?;
        Ok(text)
    }

    /// The folder's `README.txt`: what the mod is, what it holds, and how
    /// to load it.
    pub fn readme(&self, files: &[String]) -> String {
        let mut text = format!("{}\n", self.name);
        text += &"=".repeat(self.name.chars().count().max(3));
        text += "\n\n";
        if let Some(version) = &self.version {
            text += &format!("Version: {version}\n");
        }
        if let Some(author) = &self.author {
            text += &format!("Author: {author}\n");
        }
        if let Some(description) = &self.description {
            text += &format!("\n{description}\n");
        }
        text += "\nA Vault Engine mod layer: a folder the engine mounts above the game data.\n";
        if let Some(enhanced) = &self.enhanced {
            text += "\nOn launch, while the layer is enabled, its vault-mod.toml applies these\n\
                     [enhanced] settings (command-line flags still win):\n";
            for (key, value) in [
                ("preset", enhanced.preset.clone()),
                ("viewport_mode", enhanced.viewport_mode.clone()),
                (
                    "default_zoom",
                    enhanced.default_zoom.map(|zoom| format!("{zoom:?}")),
                ),
                (
                    "smooth_camera",
                    enhanced.smooth_camera.map(|flag| flag.to_string()),
                ),
                ("roof_peek", enhanced.roof_peek.clone()),
                ("camera_follow", enhanced.camera_follow.clone()),
                (
                    "camera_recenter_margin",
                    enhanced
                        .camera_recenter_margin
                        .map(|margin| margin.to_string()),
                ),
            ] {
                if let Some(value) = value {
                    text += &format!("  {key} = {value}\n");
                }
            }
        }
        if files.is_empty() {
            text += "\nIt carries no game files: only the settings above.\n";
        } else {
            text += "\nFiles it adds or replaces:\n";
            for file in files {
                text += &format!("  {file}\n");
            }
        }
        if !self.scripts.is_empty()
            || !self.maps.is_empty()
            || !self.patches.is_empty()
            || !self.art.is_empty()
            || !self.protos.is_empty()
            || !self.tile_remaps.is_empty()
            || !self.readers.is_empty()
            || !self.seamless_edges.is_empty()
            || !self.quest_log.is_empty()
        {
            text += "\nIt registers, without replacing scripts.lst or whole tables:\n";
            for script in &self.scripts {
                text += &format!("  script row {}: scripts/{}\n", script.index, script.file);
            }
            for map in &self.maps {
                text += &format!("  map {}: maps/{}\n", map.number, map.file);
            }
            for patch in &self.patches {
                text += &format!("  {} table patch: {}\n", patch.table, patch.file);
            }
            for art in &self.art {
                let directory = crate::fid::ART_DIRECTORIES
                    .get(usize::from(art.category))
                    .copied()
                    .unwrap_or("?");
                text += &format!(
                    "  {directory} art row {}: art/{directory}/{}",
                    art.index, art.file
                );
                if art.fidgets != [0; 3] {
                    let [good, neutral, bad] = art.fidgets;
                    text += &format!(" (fidgets: good {good}, neutral {neutral}, bad {bad})");
                }
                text += "\n";
            }
            for proto in &self.protos {
                let directory = PROTO_CATEGORIES
                    .get(usize::from(proto.category))
                    .copied()
                    .unwrap_or("?");
                text += &format!(
                    "  {directory} prototype {}: proto/{directory}/{}\n",
                    proto.index, proto.file
                );
            }
            for remap in &self.tile_remaps {
                text += &format!("  tile remap of maps/{}: {}\n", remap.map, remap.file);
            }
            for reader in &self.readers {
                text += &format!("  reader {}: {}\n", reader.id, reader.file);
            }
            for edge in &self.seamless_edges {
                text += &format!(
                    "  seamless edge: map {} elevation {} {} side to map {} elevation {}\n",
                    edge.from_map, edge.from_elevation, edge.side, edge.to_map, edge.to_elevation
                );
            }
            for row in &self.quest_log {
                text += &format!(
                    "  quest {} log line: {} message {} from global {} at {}\n",
                    row.quest, row.msg, row.line, row.global, row.min
                );
            }
            if !self.art.is_empty() || !self.protos.is_empty() {
                text += "  (art and prototype rows add to the art and proto lists without \
                         replacing them)\n";
            }
        }
        let registered = |file: &String| {
            self.scripts
                .iter()
                .any(|script| *file == format!("scripts/{}", script.file))
        };
        if files
            .iter()
            .any(|file| file.starts_with("scripts/") && !registered(file))
        {
            text += "\nIts unregistered scripts use the enhanced opcode range, so they run with\n\
                     the enhanced preset only, when a map or scripts.lst row names them; this\n\
                     folder does not replace scripts.lst.\n";
        }
        text += "\nTo load it:\n\
                 1. Put this folder beside your load_order.toml (or vault-engine.toml),\n\
                 \x20  for example in mods/.\n\
                 2. Start the engine with --launcher and open the Mods tab.\n\
                 3. Type the folder's path (relative to the load order, such as\n\
                 \x20  mods/<this folder>), press Add, then Save.\n\
                 4. Press Play. The list shows the mod's name, and [enhanced] when it\n\
                 \x20  carries launch settings. Disable or remove the layer to stop using it.\n\
                 \nOr add it to load_order.toml by hand:\n\
                 \n  [[layer]]\n  path = \"mods/<this folder>\"\n";
        text
    }
}

/// The additions the enabled mod layers register, merged in load order
/// (scripts by row, maps by number, and every table patch in order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModRegistry {
    pub scripts: BTreeMap<u32, ScriptRegistration>,
    pub maps: BTreeMap<u32, MapRegistration>,
    /// Lowest layer first: a later patch wins a record.
    pub patches: Vec<PatchRegistration>,
    /// `[[art]]` rows by (category, index).
    pub art: BTreeMap<(u8, u32), ArtRegistration>,
    /// `[[protos]]` rows by (category, index).
    pub protos: BTreeMap<(u8, u32), ProtoRegistration>,
    /// `[[tile_remap]]` rows by map file name (lowercase).
    pub tile_remaps: BTreeMap<String, TileRemapRegistration>,
    /// Revision 7: `[[readers]]` rows by id.
    pub readers: BTreeMap<String, ReaderRegistration>,
    /// SPEC-025 `[[seamless_edges]]` rows by (map, elevation, side): the
    /// highest layer's row for each.
    pub seamless_edges: BTreeMap<(u32, u8, EdgeSide), SeamlessEdge>,
    /// SPEC-018 Revision 7 `[[quest_log]]` rows: every layer's, lowest
    /// layer first, each layer's in table order. Rows never conflict.
    pub quest_log: Vec<QuestLogRow>,
    /// The layers' `money_item`; `None` keeps PID 41.
    pub money_item: Option<u32>,
}

impl ModRegistry {
    /// The registrations of `mods` (lowest layer first). Two mods
    /// registering one script row, one map number or one map file name is
    /// an error naming both.
    pub fn build<'a>(mods: impl IntoIterator<Item = &'a ModManifest>) -> Result<Self, String> {
        let mut registry = Self::default();
        let mut script_owner: BTreeMap<u32, &str> = BTreeMap::new();
        let mut map_owner: BTreeMap<u32, &str> = BTreeMap::new();
        let mut map_files: BTreeMap<&str, &str> = BTreeMap::new();
        let mut art_owner: BTreeMap<(u8, u32), &str> = BTreeMap::new();
        let mut proto_owner: BTreeMap<(u8, u32), &str> = BTreeMap::new();
        let mut remap_owner: BTreeMap<String, &str> = BTreeMap::new();
        let mut reader_owner: BTreeMap<&str, &str> = BTreeMap::new();
        let mut money_owner = "";
        for manifest in mods {
            let name = manifest.name.as_str();
            // A world has one money item; naming the same one twice is fine.
            if let Some(pid) = manifest.money_item {
                if let Some(other) = registry.money_item.filter(|other| *other != pid) {
                    return Err(format!(
                        "the money item is {other} in \"{money_owner}\" and {pid} in \"{name}\""
                    ));
                }
                registry.money_item = Some(pid);
                money_owner = name;
            }
            for script in &manifest.scripts {
                if let Some(other) = script_owner.insert(script.index, name) {
                    return Err(format!(
                        "script index {} is registered by both \"{other}\" and \"{name}\"",
                        script.index
                    ));
                }
                registry.scripts.insert(script.index, script.clone());
            }
            for map in &manifest.maps {
                if let Some(other) = map_owner.insert(map.number, name) {
                    return Err(format!(
                        "map number {} is registered by both \"{other}\" and \"{name}\"",
                        map.number
                    ));
                }
                if let Some(other) = map_files.insert(map.file.as_str(), name) {
                    return Err(format!(
                        "map {} is registered by both \"{other}\" and \"{name}\"",
                        map.file
                    ));
                }
                registry.maps.insert(map.number, map.clone());
            }
            registry.patches.extend(manifest.patches.iter().cloned());
            for art in &manifest.art {
                let key = (art.category, art.index);
                if let Some(other) = art_owner.insert(key, name) {
                    let directory = crate::fid::ART_DIRECTORIES
                        .get(usize::from(art.category))
                        .copied()
                        .unwrap_or("?");
                    return Err(format!(
                        "{directory} art row {} is registered by both \"{other}\" and \"{name}\"",
                        art.index
                    ));
                }
                registry.art.insert(key, art.clone());
            }
            for proto in &manifest.protos {
                let key = (proto.category, proto.index);
                if let Some(other) = proto_owner.insert(key, name) {
                    let directory = PROTO_CATEGORIES
                        .get(usize::from(proto.category))
                        .copied()
                        .unwrap_or("?");
                    return Err(format!(
                        "{directory} prototype {} is registered by both \"{other}\" and \
                         \"{name}\"",
                        proto.index
                    ));
                }
                registry.protos.insert(key, proto.clone());
            }
            for remap in &manifest.tile_remaps {
                let map = remap.map.to_ascii_lowercase();
                if let Some(other) = remap_owner.insert(map.clone(), name) {
                    return Err(format!(
                        "tile remap of map {map} is registered by both \"{other}\" and \"{name}\""
                    ));
                }
                registry.tile_remaps.insert(map, remap.clone());
            }
            for reader in &manifest.readers {
                if let Some(other) = reader_owner.insert(reader.id.as_str(), name) {
                    return Err(format!(
                        "reader \"{}\" is registered by both \"{other}\" and \"{name}\"",
                        reader.id
                    ));
                }
                registry.readers.insert(reader.id.clone(), reader.clone());
            }
            // SPEC-025 §2.2: unlike the other rows, a higher layer's edge
            // replaces a lower layer's edge with the same key.
            for edge in &manifest.seamless_edges {
                registry.seamless_edges.insert(edge.key(), *edge);
            }
            registry
                .quest_log
                .extend(manifest.quest_log.iter().cloned());
        }
        Ok(registry)
    }
    /// SPEC-025: the merged `[[seamless_edges]]` rows leaving map `map` on
    /// `elevation`, in [`EdgeSide`] order.
    pub fn edges_from(&self, map: u32, elevation: u8) -> impl Iterator<Item = &SeamlessEdge> {
        self.seamless_edges
            .range((map, elevation, EdgeSide::North)..=(map, elevation, EdgeSide::West))
            .map(|(_, edge)| edge)
    }
    /// The `[[art]]` rows, ascending by (category, index).
    pub fn art(&self) -> impl Iterator<Item = &ArtRegistration> {
        self.art.values()
    }
    /// The `[[art]]` rows of `category`, ascending by index.
    pub fn art_rows(&self, category: u8) -> impl Iterator<Item = &ArtRegistration> {
        self.art
            .range((category, 0)..=(category, u32::MAX))
            .map(|(_, row)| row)
    }
    /// The `[[protos]]` rows, ascending by (category, index).
    pub fn protos(&self) -> impl Iterator<Item = &ProtoRegistration> {
        self.protos.values()
    }
    /// The `[[tile_remap]]` row of map file name `map`, compared without
    /// ASCII case.
    pub fn tile_remap(&self, map: &str) -> Option<&TileRemapRegistration> {
        self.tile_remaps.get(&map.to_ascii_lowercase())
    }
    /// The registrations of the manifests `vfs`'s mod layers carry
    /// ([`Vfs::layer_manifests`]). A malformed manifest or a conflict is an
    /// error naming it.
    pub fn from_vfs(vfs: &dyn Vfs) -> Result<Self, String> {
        let manifests = vfs
            .layer_manifests()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|(layer, bytes)| {
                let text = String::from_utf8(bytes)
                    .map_err(|_| format!("{layer}: {MANIFEST} is not UTF-8 text"))?;
                ModManifest::parse(&text).map_err(|error| format!("{layer}: {error}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::build(&manifests)
    }
    /// The bytes of a layer's manifest, bounded.
    pub(crate) fn read_layer_manifest(vfs: &dyn Vfs) -> Result<Option<Vec<u8>>, VfsError> {
        match vfs.read_bounded(MANIFEST, MANIFEST_BYTES) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(VfsError::NotFound(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
            && self.maps.is_empty()
            && self.patches.is_empty()
            && self.art.is_empty()
            && self.protos.is_empty()
            && self.tile_remaps.is_empty()
            && self.readers.is_empty()
            && self.seamless_edges.is_empty()
            && self.quest_log.is_empty()
            && self.money_item.is_none()
    }
    /// SPEC-018 Revision 7 §5.10: the `[[quest_log]]` rows of quest
    /// `quest`, in registry order.
    pub fn quest_log_rows(&self, quest: usize) -> impl Iterator<Item = &QuestLogRow> {
        self.quest_log
            .iter()
            .filter(move |row| usize::try_from(row.quest).is_ok_and(|row| row == quest))
    }
    /// Revision 7: the `[[readers]]` row of `id`, compared as exact bytes.
    pub fn reader(&self, id: &str) -> Option<&ReaderRegistration> {
        self.readers.get(id)
    }
    /// The registered map a `load_map` name names: the name uppercased with
    /// its first `.SAV` replaced by `.MAP` (SPEC-008 §3.10's normalization),
    /// compared with the registered file names uppercased.
    pub fn map_number(&self, name: &[u8]) -> Option<u32> {
        let name = std::str::from_utf8(name).ok()?.to_ascii_uppercase();
        let name = name.replacen(".SAV", ".MAP", 1);
        self.maps
            .values()
            .find(|map| map.file.to_ascii_uppercase() == name)
            .map(|map| map.number)
    }
}

/// The text of a `[[patches]]` file applied to a table's `text` (`#`
/// comment lines, then one `|`-separated record per line): each
/// `<record index>|<fields>` line replaces that record with `<fields>`.
/// Blank and `#` lines are skipped; an index past the records, or a line
/// without one, is an error naming the line.
pub fn apply_patch(text: &str, patch: &str) -> Result<String, String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let records: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            let line = line.trim();
            !line.is_empty() && !line.starts_with('#')
        })
        .map(|(index, _)| index)
        .collect();
    for (number, line) in patch.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let at = |message: String| format!("patch line {}: {message}", number + 1);
        let (index, fields) = trimmed
            .split_once('|')
            .ok_or_else(|| at("expected `<record index>|<fields>`".into()))?;
        let index: usize = index
            .trim()
            .parse()
            .map_err(|_| at(format!("`{}` is not a record index", index.trim())))?;
        let &line_index = records.get(index).ok_or_else(|| {
            at(format!(
                "record {index} is past the table's {} records",
                records.len()
            ))
        })?;
        lines[line_index] = fields.trim().to_owned();
    }
    let mut patched = lines.join("\n");
    if text.ends_with('\n') {
        patched.push('\n');
    }
    Ok(patched)
}

/// Write a mod folder at `output`: `vault-mod.toml`, each of `files` (a
/// VFS path, which must be relative and canonical-safe, and its bytes) and
/// `README.txt`. `output` must not exist or be an empty directory: an
/// export never overwrites.
#[cfg(feature = "host-fs")]
pub fn write_mod_folder(
    output: &std::path::Path,
    manifest: &ModManifest,
    files: &[(String, Vec<u8>)],
) -> io::Result<()> {
    let invalid = |message: String| io::Error::new(io::ErrorKind::InvalidInput, message);
    if output.exists() && output.read_dir()?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is not empty", output.display()),
        ));
    }
    let toml = manifest
        .to_toml()
        .map_err(|error| invalid(error.to_string()))?;
    let mut paths = Vec::with_capacity(files.len());
    for (path, _) in files {
        let path = VfsPath::new(path).map_err(|error| invalid(error.to_string()))?;
        if [MANIFEST, README].contains(&path.as_str()) {
            return Err(invalid(format!("{path} is the folder's own file")));
        }
        paths.push(path);
    }
    std::fs::create_dir_all(output)?;
    std::fs::write(output.join(MANIFEST), toml)?;
    for (path, (_, bytes)) in paths.iter().zip(files) {
        let target = path
            .as_str()
            .split('/')
            .fold(output.to_path_buf(), |target, part| target.join(part));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(target, bytes)?;
    }
    let listed: Vec<String> = paths.iter().map(|path| path.as_str().to_owned()).collect();
    std::fs::write(output.join(README), manifest.readme(&listed))?;
    Ok(())
}

#[cfg(all(test, feature = "host-fs"))]
mod tests {
    use super::*;

    /// The example layer every release archive ships
    /// (`mods/tactical-camera/`, written by `cargo xtask export-mod`) stays
    /// a valid settings-only manifest.
    #[test]
    fn the_shipped_tactical_camera_example_parses() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../mods/tactical-camera/vault-mod.toml"
        );
        let manifest = ModManifest::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(manifest.name, "tactical-camera");
        assert_eq!(
            manifest.enhanced,
            Some(EnhancedOverrides {
                preset: Some("enhanced".into()),
                viewport_mode: Some("unlocked_widescreen".into()),
                default_zoom: Some(1.25),
                smooth_camera: Some(true),
                roof_peek: Some("cursor_xray".into()),
                camera_follow: None,
                camera_recenter_margin: None,
            })
        );
        assert!(manifest.scripts.is_empty() && manifest.maps.is_empty());
        assert!(manifest.patches.is_empty());
    }

    fn full() -> ModManifest {
        ModManifest {
            name: "Tactical \"camera\"".into(),
            version: Some("1.2.0".into()),
            author: Some("someone".into()),
            description: Some("Zoom and peek".into()),
            enhanced: Some(EnhancedOverrides {
                preset: Some("enhanced".into()),
                viewport_mode: Some("unlocked_widescreen".into()),
                default_zoom: Some(1.25),
                smooth_camera: Some(true),
                roof_peek: Some("cursor_xray".into()),
                camera_follow: Some("off".into()),
                camera_recenter_margin: Some(48),
            }),
            ..ModManifest::default()
        }
    }

    #[test]
    fn manifests_parse_and_write_back() {
        let text = "\u{feff}# a mod\nname = 'Camera' # trailing\nversion = \"1.0\"\n\n\
                    [ enhanced ]\npreset = \"enhanced\"\ndefault_zoom = 2\n\
                    smooth_camera = false\nroof_peek = \"hidden\"\n";
        let manifest = ModManifest::parse(text).unwrap();
        assert_eq!(manifest.name, "Camera");
        assert_eq!(manifest.version.as_deref(), Some("1.0"));
        let enhanced = manifest.enhanced.clone().unwrap();
        assert_eq!(enhanced.default_zoom, Some(2.0));
        assert_eq!(enhanced.smooth_camera, Some(false));
        assert_eq!(enhanced.viewport_mode, None);
        for manifest in [
            manifest,
            full(),
            ModManifest {
                name: "plain".into(),
                ..Default::default()
            },
        ] {
            let text = manifest.to_toml().unwrap();
            assert_eq!(ModManifest::parse(&text).unwrap(), manifest, "{text}");
        }
        // A manifest without `[enhanced]` carries no settings.
        let plain = ModManifest::parse("name = \"Maps only\"").unwrap();
        assert_eq!(plain.enhanced, None);
        // The camera follow keys, each value and both margin limits.
        for (follow, margin) in [("off", 0), ("step", 96), ("smooth", 1024)] {
            let text = format!(
                "name = \"c\"\n[enhanced]\ncamera_follow = \"{follow}\"\n\
                 camera_recenter_margin = {margin}\n"
            );
            let manifest = ModManifest::parse(&text).unwrap();
            let enhanced = manifest.enhanced.clone().unwrap();
            assert_eq!(enhanced.camera_follow.as_deref(), Some(follow));
            assert_eq!(enhanced.camera_recenter_margin, Some(margin));
            let written = manifest.to_toml().unwrap();
            assert!(written.contains(&format!("camera_follow = \"{follow}\"\n")));
            assert!(written.contains(&format!("camera_recenter_margin = {margin}\n")));
            assert_eq!(ModManifest::parse(&written).unwrap(), manifest);
        }
        // The writer refuses what the reader would.
        let mut bad = full();
        bad.enhanced.as_mut().unwrap().camera_follow = Some("follow".into());
        assert!(bad.to_toml().is_err());
        let mut bad = full();
        bad.enhanced.as_mut().unwrap().camera_recenter_margin = Some(1025);
        assert!(bad.to_toml().is_err());
        // The README lists them with the other settings.
        let readme = full().readme(&[]);
        assert!(readme.contains("  camera_follow = off\n"), "{readme}");
        assert!(
            readme.contains("  camera_recenter_margin = 48\n"),
            "{readme}"
        );
    }

    #[test]
    fn malformed_manifests_name_the_line() {
        for (text, line, needle) in [
            ("version = \"1\"", 0, "`name` is missing"),
            ("name = \"\"", 1, "empty"),
            ("name = \"a\"\n[camera]", 2, "unknown table"),
            ("name = \"a\"\nnmae = \"b\"", 2, "unknown key `nmae`"),
            (
                "name = \"a\"\n[enhanced]\nzoom = 2",
                3,
                "unknown key `zoom`",
            ),
            (
                "name = \"a\"\n[enhanced]\ndefault_zoom = 4",
                3,
                "0.5 to 3.0",
            ),
            (
                "name = \"a\"\n[enhanced]\nroof_peek = \"xray\"",
                3,
                "\"cursor_xray\"",
            ),
            (
                "name = \"a\"\n[enhanced]\nsmooth_camera = \"yes\"",
                3,
                "true or false",
            ),
            (
                "name = \"a\"\n[enhanced]\ncamera_follow = \"follow\"",
                3,
                "`camera_follow` is one of \"off\", \"step\", \"smooth\", not \"follow\"",
            ),
            (
                "name = \"a\"\n[enhanced]\ncamera_follow = true",
                3,
                "`camera_follow` expects a string",
            ),
            (
                "name = \"a\"\n[enhanced]\ncamera_recenter_margin = 1025",
                3,
                "`camera_recenter_margin` is a whole number from 0 to 1024, not 1025",
            ),
            (
                "name = \"a\"\n[enhanced]\ncamera_recenter_margin = -1",
                3,
                "from 0 to 1024",
            ),
            (
                "name = \"a\"\n[enhanced]\ncamera_recenter_margin = 9.5",
                3,
                "decimal integer",
            ),
            (
                "name = \"a\"\n[enhanced]\npreset = \"modern\"",
                3,
                "\"enhanced\"",
            ),
            ("name = \"a\"\nname = \"b\"", 2, "duplicate key"),
            ("name = \"a\"\n[enhanced]\n[enhanced]", 3, "duplicate table"),
            ("name = \"a\" extra", 1, "unexpected"),
            ("name = \"a", 1, "unterminated"),
            ("name", 1, "key = value"),
        ] {
            let error = ModManifest::parse(text).unwrap_err();
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.message.contains(needle), "{text}: {error}");
        }
        // The same key in both places is not a duplicate.
        ModManifest::parse("name = \"a\"\n[enhanced]\npreset = \"vanilla\"").unwrap();
        let mut bad = full();
        bad.description = Some("two\nlines".into());
        assert!(bad.to_toml().is_err());
    }

    #[test]
    fn registrations_parse_write_back_and_name_missing_keys() {
        let text = "name = \"Demo\"\n[enhanced]\npreset = \"enhanced\"\n\
                    [[scripts]]\nfile = \"CamDemo.int\"\nindex = 4096\n\
                    [[maps]]\nfile = \"cam_demo.map\"\nnumber = 100\n\
                    [[scripts]] # a second\nfile = \"other.int\"\nindex = 4097\nlocal_vars = 3\n\
                    [[patches]]\ntable = \"towns\"\nfile = \"data/demo/towns.patch.txt\"\n";
        let manifest = ModManifest::parse(text).unwrap();
        assert_eq!(
            manifest.scripts,
            [
                ScriptRegistration {
                    file: "camdemo.int".into(),
                    index: 4096,
                    local_vars: 0
                },
                ScriptRegistration {
                    file: "other.int".into(),
                    index: 4097,
                    local_vars: 3
                },
            ]
        );
        assert_eq!(manifest.maps[0].number, 100);
        assert_eq!(manifest.patches[0].table, "towns");
        let written = manifest.to_toml().unwrap();
        assert_eq!(ModManifest::parse(&written).unwrap(), manifest, "{written}");
        for (text, line, needle) in [
            (
                "name = \"a\"\n[[scripts]]\nfile = \"a.int\"",
                2,
                "needs `index`",
            ),
            (
                "name = \"a\"\n[[maps]]\nnumber = 70\n[enhanced]",
                2,
                "needs `file`",
            ),
            (
                "name = \"a\"\n[[maps]]\nfile = \"a.map\"\nnumber = 65",
                4,
                "66 to 65535",
            ),
            (
                "name = \"a\"\n[[maps]]\nfile = \"maps/a.map\"",
                3,
                "no folder",
            ),
            (
                "name = \"a\"\n[[scripts]]\nfile = \"a.ssl\"",
                3,
                ".int file",
            ),
            ("name = \"a\"\n[[scripts]]\nindex = 1.5", 3, "whole number"),
            (
                "name = \"a\"\n[[patches]]\ntable = \"Towns\"",
                3,
                "table name",
            ),
            (
                "name = \"a\"\n[[patches]]\nfile = \"../x\"",
                3,
                "relative path",
            ),
            ("name = \"a\"\n[[mods]]", 2, "unknown table"),
            (
                "name = \"a\"\n[[scripts]]\nfile = \"a.int\"\nfile = \"b.int\"",
                4,
                "duplicate",
            ),
        ] {
            let error = ModManifest::parse(text).unwrap_err();
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.message.contains(needle), "{text}: {error}");
        }
        // Each entry has its own keys: two entries may both name `file`.
        ModManifest::parse(
            "name = \"a\"\n[[maps]]\nfile = \"a.map\"\nnumber = 70\n\
             [[maps]]\nfile = \"b.map\"\nnumber = 71",
        )
        .unwrap();
    }

    #[test]
    fn registries_merge_in_load_order_and_refuse_conflicts() {
        let manifest = |name: &str, text: &str| {
            ModManifest::parse(&format!("name = \"{name}\"\n{text}")).unwrap()
        };
        let one = manifest(
            "One",
            "[[scripts]]\nfile = \"a.int\"\nindex = 5000\n[[maps]]\nfile = \"a.map\"\nnumber = 70\n\
             [[patches]]\ntable = \"towns\"\nfile = \"one/towns.txt\"",
        );
        let two = manifest(
            "Two",
            "[[scripts]]\nfile = \"b.int\"\nindex = 5001\n[[patches]]\ntable = \"towns\"\nfile = \"two/towns.txt\"",
        );
        let registry = ModRegistry::build([&one, &two]).unwrap();
        assert_eq!(
            registry.scripts.keys().copied().collect::<Vec<_>>(),
            [5000, 5001]
        );
        assert_eq!(registry.patches[1].file, "two/towns.txt");
        assert_eq!(registry.map_number(b"a.map"), Some(70));
        assert_eq!(registry.map_number(b"A.SAV"), Some(70));
        assert_eq!(registry.map_number(b"maps/a.map"), None);
        for (text, needle) in [
            (
                "[[scripts]]\nfile = \"c.int\"\nindex = 5000",
                "script index 5000",
            ),
            ("[[maps]]\nfile = \"c.map\"\nnumber = 70", "map number 70"),
            ("[[maps]]\nfile = \"a.map\"\nnumber = 71", "map a.map"),
        ] {
            let three = manifest("Three", text);
            let error = ModRegistry::build([&one, &three]).unwrap_err();
            assert!(
                error.contains(needle) && error.contains("\"One\" and \"Three\""),
                "{error}"
            );
        }
    }

    #[test]
    fn patches_replace_records_by_index() {
        let table = "# header\n0|a|b\n\n  # note\n1|c|d\n2|e|f\n";
        let patched = apply_patch(table, "# mine\n2|2|x|y\n\n0 | 0|z|z\n").unwrap();
        assert_eq!(patched, "# header\n0|z|z\n\n  # note\n1|c|d\n2|x|y\n");
        assert!(
            apply_patch(table, "3|x")
                .unwrap_err()
                .contains("past the table's 3")
        );
        assert!(apply_patch(table, "x|y").unwrap_err().contains("line 1"));
        assert!(apply_patch(table, "nothing").is_err());
    }

    #[test]
    fn layered_vfs_reads_each_layers_own_manifest() {
        let dir = tempfile::tempdir().unwrap();
        for (layer, name) in [("low", "Low"), ("high", "High")] {
            std::fs::create_dir_all(dir.path().join(layer)).unwrap();
            std::fs::write(
                dir.path().join(layer).join(MANIFEST),
                format!(
                    "name = \"{name}\"\n[[maps]]\nfile = \"{layer}.map\"\nnumber = {}",
                    if layer == "low" { 70 } else { 71 }
                ),
            )
            .unwrap();
        }
        std::fs::create_dir_all(dir.path().join("plain")).unwrap();
        std::fs::create_dir_all(dir.path().join("base")).unwrap();
        let base: std::sync::Arc<dyn Vfs> =
            std::sync::Arc::new(crate::LocalDirProvider::mount(dir.path().join("base")).unwrap());
        let entry = |path: &str| crate::LayerEntry {
            path: Some(path.into()),
            ..Default::default()
        };
        let vfs = crate::LayeredVfs::from_entries(
            base,
            dir.path(),
            &[entry("low"), entry("plain"), entry("high")],
            crate::LoadOrderPolicy::default(),
        )
        .unwrap();
        let names: Vec<String> = vfs
            .layer_manifests()
            .unwrap()
            .into_iter()
            .map(|(layer, _)| layer)
            .collect();
        assert_eq!(names, ["low", "high"]);
        let registry = ModRegistry::from_vfs(&vfs).unwrap();
        assert_eq!(registry.maps.keys().copied().collect::<Vec<_>>(), [70, 71]);
        // A plain provider has none.
        let plain = crate::LocalDirProvider::mount(dir.path().join("low")).unwrap();
        assert!(plain.layer_manifests().unwrap().is_empty());
        assert!(ModRegistry::from_vfs(&plain).unwrap().is_empty());
    }

    #[test]
    fn mod_folders_hold_the_manifest_files_and_readme() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("mods/camera");
        let files = vec![
            ("data/vault-engine/towns.txt".to_owned(), b"towns".to_vec()),
            ("Scripts\\CamDemo.int".to_owned(), vec![1, 2, 3]),
        ];
        write_mod_folder(&output, &full(), &files).unwrap();
        let manifest = std::fs::read_to_string(output.join(MANIFEST)).unwrap();
        assert_eq!(ModManifest::parse(&manifest).unwrap(), full());
        assert_eq!(
            std::fs::read(output.join("data/vault-engine/towns.txt")).unwrap(),
            b"towns"
        );
        assert_eq!(
            std::fs::read(output.join("scripts/camdemo.int")).unwrap(),
            [1, 2, 3]
        );
        let readme = std::fs::read_to_string(output.join(README)).unwrap();
        for needle in [
            "Mods tab",
            "roof_peek = cursor_xray",
            "scripts/camdemo.int",
            "scripts.lst",
        ] {
            assert!(readme.contains(needle), "{needle}: {readme}");
        }
        // Never over an existing export, nor outside the folder.
        let error = write_mod_folder(&output, &full(), &[]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        for path in ["../escape.txt", "/etc/passwd", "vault-mod.toml"] {
            let other = dir.path().join("other");
            let error = write_mod_folder(&other, &full(), &[(path.into(), vec![])]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{path}");
            assert!(!other.exists(), "{path}");
        }
    }

    #[test]
    fn the_scripting_table_carries_the_sfall_key_and_round_trips() {
        let manifest = ModManifest::parse("name = \"a\"\n[scripting]\nsfall = true\n").unwrap();
        assert_eq!(manifest.sfall, Some(true));
        assert_eq!(ModManifest::parse("name = \"a\"").unwrap().sfall, None);
        let again = ModManifest::parse(&manifest.to_toml().unwrap()).unwrap();
        assert_eq!(again.sfall, Some(true));
        for (text, wanted) in [
            (
                "name = \"a\"\n[scripting]\nsfall = 1",
                "expects true or false",
            ),
            ("name = \"a\"\n[scripting]\nother = true", "unknown key"),
            ("name = \"a\"\n[scripting]\n[scripting]", "duplicate table"),
            ("name = \"a\"\n[odd]", "unknown table"),
        ] {
            let error = ModManifest::parse(text).unwrap_err().to_string();
            assert!(error.contains(wanted), "{error}");
        }
    }

    /// SPEC-024a §9.5's vectors that one manifest decides.
    #[test]
    fn spec024a_manifest_vectors() {
        const N1: &str = include_str!("../../../tests/fixtures/spec024a/vault-mod.toml");
        const N2: &str = include_str!("../../../tests/fixtures/spec024a/vault-mod-row.toml");
        let n1 = ModManifest::parse(N1).unwrap();
        assert!(n1.scripted(), "N1");
        assert_eq!(n1.id.as_deref(), Some("cheap-ap"));
        assert_eq!(n1.api, Some(1));
        assert_eq!(n1.settings["ap_cost"], ModSetting::Int(1));
        assert_eq!(n1.global_scripts[0].file, "gl_cheapap.int");
        assert_eq!(
            (n1.global_scripts[0].repeat, n1.global_scripts[0].kind),
            (0, 0)
        );
        let n2 = ModManifest::parse(N2).unwrap();
        assert!(n2.scripted(), "N2");
        assert_eq!(n2.hooks[0].procedure, "ap_cost");
        let stops = [
            (
                "N3",
                N1.replace("id = \"cheap-ap\"\n", ""),
                "`id` is needed",
            ),
            ("N4", N1.replace("api = 1\n", ""), "`api` is needed"),
            ("N5", N1.replace("api = 1", "api = 2"), "word API"),
            (
                "N6",
                N2.replace("HOOK_CALCAPCOST", "HOOK_CALCAPCOSTS"),
                "no hook point",
            ),
            (
                "N7",
                N1.replace("gl_cheapap.int", "hs_tohit.int"),
                "hs_ names",
            ),
            (
                "N9",
                format!(
                    "{N2}\n[[hooks]]\npoint = \"HOOK_CALCAPCOST\"\nfile = \"gl_cheapap.int\"\n"
                ),
                "two `[[hooks]]`",
            ),
        ];
        for (name, text, wanted) in stops {
            let error = ModManifest::parse(&text).unwrap_err().to_string();
            assert!(error.contains(wanted), "{name}: {error}");
        }
        let n12 = N1
            .lines()
            .take_while(|line| !line.starts_with("[[global_scripts]]"))
            .collect::<Vec<_>>()
            .join("\n");
        let n12 = ModManifest::parse(&n12).unwrap();
        assert!(!n12.scripted(), "N12");
        assert_eq!(n12.settings.len(), 1);
        let n13 = N2.replace("HOOK_CALCAPCOST", "HOOK_ONDEATH");
        assert!(ModManifest::parse(&n13).unwrap().scripted(), "N13");
        let n14 = N2.replace("procedure = \"ap_cost\"", "procedure = \"absent\"");
        assert!(ModManifest::parse(&n14).is_ok(), "N14");
        // What a parse keeps, a write gives back.
        for manifest in [n1, n2] {
            let text = manifest.to_toml().unwrap();
            assert_eq!(ModManifest::parse(&text).unwrap(), manifest);
        }
    }

    /// SPEC-024a §2.2's table and §7.4's values, past the vectors.
    #[test]
    fn spec024a_rows_and_settings_keep_their_rules() {
        let base = "name = \"a\"\nid = \"a\"\napi = 1\n";
        let bad = [
            ("id = \"A\"", "name = \"a\"\nid = \"A\"\napi = 1"),
            (
                "api = 1.0",
                "name = \"a\"\nid = \"a\"\napi = 1.0\n[settings]\nk = 1",
            ),
            ("api = 0", "name = \"a\"\nid = \"a\"\napi = 0"),
            ("a bad file", "[[global_scripts]]\nfile = \"a b.int\""),
            ("a folder", "[[global_scripts]]\nfile = \"s/a.int\""),
            ("no extension", "[[global_scripts]]\nfile = \"a\""),
            (
                "long file",
                "[[global_scripts]]\nfile = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.int\"",
            ),
            ("type 4", "[[global_scripts]]\nfile = \"a.int\"\ntype = 4"),
            (
                "repeat",
                "[[global_scripts]]\nfile = \"a.int\"\nrepeat = -1",
            ),
            (
                "repeat",
                "[[global_scripts]]\nfile = \"a.int\"\nrepeat = 1.5",
            ),
            (
                "twice",
                "[[global_scripts]]\nfile = \"a.int\"\n[[global_scripts]]\nfile = \"A.INT\"",
            ),
            (
                "procedure",
                "[[hooks]]\npoint = \"HOOK_TOHIT\"\nfile = \"a.int\"\nprocedure = \"a-b\"",
            ),
            ("no point", "[[hooks]]\nfile = \"a.int\""),
            ("no file", "[[hooks]]\npoint = \"HOOK_TOHIT\""),
            ("reserved", "[[hooks]]\npoint = \"-\"\nfile = \"a.int\""),
            (
                "a key",
                "[[hooks]]\npoint = \"HOOK_TOHIT\"\nfile = \"a.int\"\nother = 1",
            ),
            ("key", "[settings]\na-b = 1"),
            ("array", "[settings]\nk = [1]"),
            ("range", "[settings]\nk = 3000000000"),
        ];
        for (name, text) in bad {
            let text = if text.starts_with("name") {
                text.to_owned()
            } else {
                format!("{base}{text}")
            };
            assert!(ModManifest::parse(&text).is_err(), "{name}");
        }
        let many: String = (0..65).map(|key| format!("k{key} = 1\n")).collect();
        assert!(ModManifest::parse(&format!("{base}[settings]\n{many}")).is_err());
        let long = format!("{base}[settings]\nk = \"{}\"", "x".repeat(256));
        assert!(ModManifest::parse(&long).is_err());
        let values = "[settings]\nb = true\nc = false\nf = 0.1\ne = 1e2\ns = \"hi\"\ni = -3";
        let manifest = ModManifest::parse(&format!("{base}{values}")).unwrap();
        let get = |key: &str| manifest.settings[key].clone();
        assert_eq!(get("b"), ModSetting::Int(1));
        assert_eq!(get("c"), ModSetting::Int(0));
        assert_eq!(get("f"), ModSetting::Float(0.1));
        assert_eq!(get("e"), ModSetting::Float(100.0));
        assert_eq!(get("s"), ModSetting::Text("hi".into()));
        assert_eq!(get("i"), ModSetting::Int(-3));
        assert_eq!(ModSetting::Float(0.1).to_toml(), "0.1");
        assert_eq!(ModSetting::parse("0.1").unwrap().to_toml(), "0.1");
        assert_eq!(hook_point("HOOK_TOHIT"), Some(0));
        assert_eq!(hook_point("HOOK_BUILDSFXWEAPON"), Some(61));
        assert_eq!(hook_point("-"), None);
    }
}

/// `docs/extended-art-namespaces.md` §2.2 and §4 items 1-5: the `[[art]]`,
/// `[[protos]]` and `[[tile_remap]]` rows a manifest alone decides.
#[cfg(test)]
mod registration_tests {
    use super::*;

    const ROWS: &str = "name = \"Total conversion\"\n\
                        [[art]]\ncategory = \"scenery\"\nfile = \"TC_Rock1.frm\"\nindex = 5000\n\
                        [[art]] # a critter row stays below 4096\ncategory = \"critters\"\n\
                        file = \"tcmutn\"\nindex = 4095\n\
                        [[protos]]\ncategory = \"items\"\nfile = \"00005000.PRO\"\nindex = 5000\n\
                        [[protos]]\nindex = 16777215\ncategory = \"misc\"\nfile = \"last.pro\"\n\
                        [[tile_remap]]\nmap = \"TC_Hall.map\"\nfile = \"Maps\\\\tc_hall.tlx\"\n";

    #[test]
    fn extended_rows_parse_write_back_and_list_in_the_readme() {
        let manifest = ModManifest::parse(ROWS).unwrap();
        assert_eq!(
            manifest.art,
            [
                ArtRegistration {
                    category: 2,
                    file: "tc_rock1.frm".into(),
                    index: 5000,
                    fidgets: [0; 3],
                },
                ArtRegistration {
                    category: 1,
                    file: "tcmutn".into(),
                    index: 4095,
                    fidgets: [0; 3],
                },
            ]
        );
        assert_eq!(
            manifest.protos,
            [
                ProtoRegistration {
                    category: 0,
                    file: "00005000.pro".into(),
                    index: 5000
                },
                ProtoRegistration {
                    category: 5,
                    file: "last.pro".into(),
                    index: 0x00ff_ffff
                },
            ]
        );
        assert_eq!(
            manifest.tile_remaps,
            [TileRemapRegistration {
                map: "tc_hall.map".into(),
                file: "maps/tc_hall.tlx".into()
            }]
        );
        let written = manifest.to_toml().unwrap();
        assert!(
            written.contains("[[art]]\ncategory = \"scenery\"\n"),
            "{written}"
        );
        assert!(
            written.contains("[[tile_remap]]\nmap = \"tc_hall.map\"\n"),
            "{written}"
        );
        assert_eq!(ModManifest::parse(&written).unwrap(), manifest, "{written}");
        let readme = manifest.readme(&[]);
        for needle in [
            "scenery art row 5000: art/scenery/tc_rock1.frm",
            "critters art row 4095: art/critters/tcmutn",
            "items prototype 5000: proto/items/00005000.pro",
            "tile remap of maps/tc_hall.map: maps/tc_hall.tlx",
        ] {
            assert!(readme.contains(needle), "{needle}: {readme}");
        }
        // Every art category name, and both index limits.
        for (number, name) in crate::fid::ART_DIRECTORIES.iter().enumerate() {
            let index = if matches!(number, 1 | 8) {
                4095
            } else {
                0x00ff_ffff
            };
            let text = format!(
                "name = \"a\"\n[[art]]\ncategory = \"{name}\"\nfile = \"x\"\nindex = {index}\n\
                 [[art]]\ncategory = \"{name}\"\nfile = \"y\"\nindex = 0"
            );
            let manifest = ModManifest::parse(&text).unwrap();
            assert_eq!(usize::from(manifest.art[0].category), number);
            assert_eq!(manifest.art[0].index, index);
            let again = ModManifest::parse(&manifest.to_toml().unwrap()).unwrap();
            assert_eq!(again, manifest);
        }
        // The writer refuses a category that has no name.
        let mut bad = manifest.clone();
        bad.art[0].category = 11;
        assert!(bad.to_toml().is_err());
        let mut bad = manifest.clone();
        bad.protos[0].category = 6;
        assert!(bad.to_toml().is_err());
        let mut bad = manifest;
        bad.art[0].file = "two words".into();
        assert!(bad.to_toml().is_err());
    }

    #[test]
    fn extended_rows_refuse_malformed_entries_naming_the_line() {
        let art = |body: &str| format!("name = \"a\"\n[[art]]\n{body}");
        let proto = |body: &str| format!("name = \"a\"\n[[protos]]\n{body}");
        let remap = |body: &str| format!("name = \"a\"\n[[tile_remap]]\n{body}");
        let art_row = "category = \"scenery\"\nfile = \"a.frm\"\nindex = 5000\n";
        let proto_row = "category = \"items\"\nfile = \"a.pro\"\nindex = 5000\n";
        let remap_row = "map = \"a.map\"\nfile = \"maps/a.tlx\"\n";
        for (text, line, needle) in [
            (
                art("category = \"scenery\"\nfile = \"a.frm\""),
                2,
                "needs `index`",
            ),
            (art("file = \"a.frm\"\nindex = 1"), 2, "needs `category`"),
            (art("category = \"items\"\nindex = 1"), 2, "needs `file`"),
            (art("category = \"walls2\""), 3, "`category` is one of"),
            (art("category = 2"), 3, "expects a string"),
            (art("file = \"two words\""), 3, "single list name"),
            (art("file = \"a,b\""), 3, "single list name"),
            (art("file = \"a;b\""), 3, "single list name"),
            (art("file = \"a\tb\""), 3, "single list name"),
            (art("file = \"\""), 3, "single list name"),
            (art("file = \"thirteen.frmx\""), 3, "single list name"),
            (art("file = \"scenery/a.frm\""), 3, "single list name"),
            (art("index = 16777216"), 3, "from 0 to 16777215"),
            (art("index = -1"), 3, "from 0 to 16777215"),
            (art("index = 5000.5"), 3, "decimal integer"),
            (art("other = 1"), 3, "unknown key `other` in `[[art]]`"),
            // Vector D: critters (and heads) stop at 4095.
            (
                art("category = \"critters\"\nfile = \"a\"\nindex = 4096"),
                2,
                "from 0 to 4095 for critters",
            ),
            (
                art("index = 9999\nfile = \"a\"\ncategory = \"heads\""),
                2,
                "from 0 to 4095 for heads",
            ),
            (
                format!("{}[[art]]\n{art_row}", art(art_row)),
                6,
                "two `[[art]]` register scenery row 5000",
            ),
            // Vector D: `[[protos]] index = 0`.
            (proto("index = 0"), 3, "from 1 to 16777215, not 0"),
            (proto("index = 16777216"), 3, "from 1 to 16777215"),
            (
                proto("category = \"scenery\"\nfile = \"a.pro\""),
                2,
                "needs `index`",
            ),
            (proto("file = \"a.pro\"\nindex = 1"), 2, "needs `category`"),
            (proto("category = \"heads\""), 3, "`category` is one of"),
            (proto("file = \"a.frm\""), 3, ".pro file name"),
            (proto("file = \"items/a.pro\""), 3, ".pro file name"),
            (proto("file = \"a b.pro\""), 3, "without a space"),
            (
                proto("procedure = 1"),
                3,
                "unknown key `procedure` in `[[protos]]`",
            ),
            (
                format!("{}[[protos]]\n{proto_row}", proto(proto_row)),
                6,
                "two `[[protos]]` register items prototype 5000",
            ),
            (remap("map = \"a.map\""), 2, "needs `file`"),
            (remap("file = \"maps/a.tlx\""), 2, "needs `map`"),
            (
                remap("map = \"maps/a.map\""),
                3,
                ".map file name with no folder",
            ),
            (remap("map = \"a.sav\""), 3, ".map file name"),
            (remap("file = \"../a.tlx\""), 3, "layer-relative path"),
            (remap("file = \"/a.tlx\""), 3, "layer-relative path"),
            (
                remap("index = 1"),
                3,
                "unknown key `index` in `[[tile_remap]]`",
            ),
            (
                format!(
                    "{}[[tile_remap]]\nmap = \"A.MAP\"\nfile = \"maps/b.tlx\"\n",
                    remap(remap_row)
                ),
                5,
                "two `[[tile_remap]]` name map a.map",
            ),
            (
                "name = \"a\"\n[[tile_remaps]]".to_owned(),
                2,
                "`[[tile_remap]]`",
            ),
        ] {
            let error = ModManifest::parse(&text).unwrap_err();
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.message.contains(needle), "{text}: {error}");
        }
        // One (category, index) in two categories, and one index in art and
        // prototypes, are not duplicates.
        ModManifest::parse(&format!(
            "{}[[art]]\ncategory = \"walls\"\nfile = \"a.frm\"\nindex = 5000\n\
             [[protos]]\n{proto_row}[[protos]]\ncategory = \"walls\"\nfile = \"a.pro\"\nindex = 5000\n",
            art(art_row)
        ))
        .unwrap();
    }

    /// SPEC-024a Revision 8: `good_fidgets`, `neutral_fidgets` and
    /// `bad_fidgets` on a `heads` row, each defaulting to 0; the writer
    /// carries the non-zero ones only.
    #[test]
    fn head_fidget_counts_parse_default_and_write_back() {
        let text = "name = \"Heads\"\n\
                    [[art]]\ncategory = \"heads\"\nfile = \"tchead\"\nindex = 120\n\
                    neutral_fidgets = 1\n\
                    [[art]]\nbad_fidgets = 15\ngood_fidgets = 3\ncategory = \"heads\"\n\
                    file = \"tcboss\"\nindex = 121\nneutral_fidgets = 0\n\
                    [[art]]\ncategory = \"heads\"\nfile = \"tcplain\"\nindex = 122\n";
        let manifest = ModManifest::parse(text).unwrap();
        assert_eq!(
            manifest
                .art
                .iter()
                .map(|row| (row.file.as_str(), row.fidgets))
                .collect::<Vec<_>>(),
            [
                ("tchead", [0, 1, 0]),
                ("tcboss", [3, 0, 15]),
                ("tcplain", [0; 3])
            ]
        );
        let written = manifest.to_toml().unwrap();
        assert!(
            written.contains(
                "[[art]]\ncategory = \"heads\"\nfile = \"tchead\"\nindex = 120\n\
                 neutral_fidgets = 1\n\n"
            ),
            "{written}"
        );
        assert!(
            written.contains("index = 121\ngood_fidgets = 3\nbad_fidgets = 15\n\n"),
            "{written}"
        );
        assert!(
            written.ends_with("file = \"tcplain\"\nindex = 122\n"),
            "{written}"
        );
        assert!(!written.contains("= 0\n"), "{written}");
        assert_eq!(ModManifest::parse(&written).unwrap(), manifest);
        let readme = manifest.readme(&[]);
        assert!(
            readme.contains(
                "  heads art row 121: art/heads/tcboss (fidgets: good 3, neutral 0, bad 15)\n"
            ),
            "{readme}"
        );
        assert!(
            readme.contains("  heads art row 122: art/heads/tcplain\n"),
            "{readme}"
        );
        // The registry keeps the counts.
        let registry = ModRegistry::build([&manifest]).unwrap();
        assert_eq!(
            registry
                .art_rows(crate::fid::HEAD_CATEGORY)
                .map(|row| row.fidgets)
                .collect::<Vec<_>>(),
            [[0, 1, 0], [3, 0, 15], [0; 3]]
        );
        // The writer refuses counts it could not read back.
        let mut bad = manifest.clone();
        bad.art[0].fidgets[1] = MAX_HEAD_FIDGETS + 1;
        assert!(bad.to_toml().is_err());
        let mut bad = ModManifest::parse(ROWS).unwrap();
        bad.art[0].fidgets = [1, 0, 0];
        assert!(bad.to_toml().is_err(), "a scenery row carries no counts");
    }

    /// SPEC-024a Revision 8: a manifest without the fidget keys parses to
    /// counts of 0 and writes exactly the bytes it wrote before them.
    #[test]
    fn manifests_without_fidget_keys_keep_their_bytes() {
        let manifest = ModManifest::parse(ROWS).unwrap();
        assert!(manifest.art.iter().all(|row| row.fidgets == [0; 3]));
        assert_eq!(
            manifest.to_toml().unwrap(),
            "# A Vault Engine mod layer's manifest (see README.txt).\n\
             name = \"Total conversion\"\n\
             \n[[art]]\ncategory = \"scenery\"\nfile = \"tc_rock1.frm\"\nindex = 5000\n\
             \n[[art]]\ncategory = \"critters\"\nfile = \"tcmutn\"\nindex = 4095\n\
             \n[[protos]]\ncategory = \"items\"\nfile = \"00005000.pro\"\nindex = 5000\n\
             \n[[protos]]\ncategory = \"misc\"\nfile = \"last.pro\"\nindex = 16777215\n\
             \n[[tile_remap]]\nmap = \"tc_hall.map\"\nfile = \"maps/tc_hall.tlx\"\n"
        );
        let heads = ModManifest::parse(
            "name = \"h\"\n[[art]]\ncategory = \"heads\"\nfile = \"modhd\"\nindex = 1\n",
        )
        .unwrap();
        assert_eq!(
            heads.art,
            [ArtRegistration {
                category: crate::fid::HEAD_CATEGORY,
                file: "modhd".into(),
                index: 1,
                fidgets: [0; 3],
            }]
        );
        assert_eq!(
            heads.to_toml().unwrap(),
            "# A Vault Engine mod layer's manifest (see README.txt).\nname = \"h\"\n\
             \n[[art]]\ncategory = \"heads\"\nfile = \"modhd\"\nindex = 1\n"
        );
        let readme = manifest.readme(&[]);
        assert!(
            readme.contains("  scenery art row 5000: art/scenery/tc_rock1.frm\n"),
            "{readme}"
        );
    }

    /// SPEC-024a Revision 8's refusals, naming the line as the other
    /// `[[art]]` values do: a fidget key on a row of another category
    /// (whatever its value), a negative count, a count above 15, and a
    /// value that is not a decimal integer.
    #[test]
    fn head_fidget_counts_refuse_bad_values_naming_the_line() {
        let head = |key: &str| {
            format!("name = \"a\"\n[[art]]\ncategory = \"heads\"\nfile = \"h\"\nindex = 1\n{key}\n")
        };
        for (text, line, needle) in [
            (
                "name = \"a\"\n[[art]]\ncategory = \"scenery\"\nfile = \"a.frm\"\nindex = 5000\n\
                 good_fidgets = 1\n"
                    .to_owned(),
                6,
                "`good_fidgets` is only for `[[art]]` rows of category \"heads\", not \"scenery\"",
            ),
            (
                // The category may follow the key; a 0 is refused too.
                "name = \"a\"\n[[art]]\nbad_fidgets = 0\nneutral_fidgets = 2\n\
                 category = \"critters\"\nfile = \"a\"\nindex = 1\n"
                    .to_owned(),
                3,
                "`bad_fidgets` is only for `[[art]]` rows of category \"heads\", not \"critters\"",
            ),
            (
                head("neutral_fidgets = -1"),
                6,
                "`neutral_fidgets` is a whole number from 0 to 15, not -1",
            ),
            (
                head("good_fidgets = 16"),
                6,
                "`good_fidgets` is a whole number from 0 to 15, not 16",
            ),
            (
                head("bad_fidgets = 1.5"),
                6,
                "`bad_fidgets` is a decimal integer, not 1.5",
            ),
            (
                head("bad_fidgets = 1e0"),
                6,
                "`bad_fidgets` is a decimal integer",
            ),
            (
                head("good_fidgets = \"1\""),
                6,
                "`good_fidgets` is a whole number from 0 to 15",
            ),
            (
                head("good_fidgets = true"),
                6,
                "`good_fidgets` is a decimal integer, not true",
            ),
            (
                head("good_fidgets = 1\ngood_fidgets = 2"),
                7,
                "duplicate key `good_fidgets`",
            ),
            (head("fidgets = 1"), 6, "unknown key `fidgets` in `[[art]]`"),
            (
                "name = \"a\"\n[[protos]]\ncategory = \"items\"\nfile = \"a.pro\"\nindex = 1\n\
                 good_fidgets = 1\n"
                    .to_owned(),
                6,
                "unknown key `good_fidgets` in `[[protos]]`",
            ),
        ] {
            let error = ModManifest::parse(&text).unwrap_err();
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.message.contains(needle), "{text}: {error}");
        }
        // Both limits are accepted.
        for count in [0, MAX_HEAD_FIDGETS] {
            let manifest = ModManifest::parse(&head(&format!("good_fidgets = {count}"))).unwrap();
            assert_eq!(manifest.art[0].fidgets, [count, 0, 0]);
        }
    }

    /// SPEC-024a §9.8 vectors F1 to F9, as written there.
    #[test]
    fn spec024a_fidget_vectors_f1_to_f9() {
        const BASE: &str = "category = \"heads\"\nfile = \"modhd\"\nindex = 1\n";
        let row = |body: &str| format!("name = \"a\"\n[[art]]\n{body}");
        let counts = |body: &str| ModManifest::parse(&row(body)).unwrap().art[0].fidgets;
        // F1.
        assert_eq!(counts(&format!("{BASE}neutral_fidgets = 1\n")), [0, 1, 0]);
        // F2: the same bytes as before Revision 8.
        let f2 = ModManifest::parse(&row(BASE)).unwrap();
        assert_eq!(f2.art[0].fidgets, [0; 3]);
        assert_eq!(
            f2.to_toml().unwrap(),
            "# A Vault Engine mod layer's manifest (see README.txt).\nname = \"a\"\n\
             \n[[art]]\ncategory = \"heads\"\nfile = \"modhd\"\nindex = 1\n"
        );
        // F3.
        let f3 = ModManifest::parse(&row(&format!(
            "bad_fidgets = 15\ngood_fidgets = 3\n{BASE}neutral_fidgets = 0\n"
        )))
        .unwrap();
        assert_eq!(f3.art[0].fidgets, [3, 0, 15]);
        let written = f3.to_toml().unwrap();
        assert!(
            written.ends_with("index = 1\ngood_fidgets = 3\nbad_fidgets = 15\n"),
            "{written}"
        );
        assert!(!written.contains("neutral_fidgets"), "{written}");
        assert_eq!(ModManifest::parse(&written).unwrap(), f3);
        // F4 to F9: (body, line, message).
        let scenery = "category = \"scenery\"\nfile = \"a.frm\"\nindex = 5000\n";
        for (body, line, message) in [
            (
                format!("{scenery}neutral_fidgets = 1\n"),
                6,
                "`neutral_fidgets` is only for `[[art]]` rows of category \"heads\", not \
                 \"scenery\"",
            ),
            (
                format!("{scenery}neutral_fidgets = 0\n"),
                6,
                "`neutral_fidgets` is only for `[[art]]` rows of category \"heads\", not \
                 \"scenery\"",
            ),
            (
                "bad_fidgets = 0\ncategory = \"critters\"\nfile = \"a\"\nindex = 1\n".to_owned(),
                3,
                "`bad_fidgets` is only for `[[art]]` rows of category \"heads\", not \
                 \"critters\"",
            ),
            (
                format!("{BASE}neutral_fidgets = -1\n"),
                6,
                "`neutral_fidgets` is a whole number from 0 to 15, not -1",
            ),
            (
                format!("{BASE}bad_fidgets = 16\n"),
                6,
                "`bad_fidgets` is a whole number from 0 to 15, not 16",
            ),
            (
                format!("{BASE}good_fidgets = 1.5\n"),
                6,
                "`good_fidgets` is a decimal integer, not 1.5",
            ),
        ] {
            let error = ModManifest::parse(&row(&body)).unwrap_err();
            assert_eq!(
                (error.line, error.message.as_str()),
                (line, message),
                "{body}"
            );
        }
    }

    #[test]
    fn extended_registries_merge_and_refuse_cross_mod_conflicts() {
        let manifest = |name: &str, text: &str| {
            ModManifest::parse(&format!("name = \"{name}\"\n{text}")).unwrap()
        };
        let one = manifest(
            "One",
            "[[art]]\ncategory = \"scenery\"\nfile = \"one.frm\"\nindex = 5000\n\
             [[art]]\ncategory = \"items\"\nfile = \"one.frm\"\nindex = 4100\n\
             [[protos]]\ncategory = \"items\"\nfile = \"one.pro\"\nindex = 5000\n\
             [[tile_remap]]\nmap = \"one.map\"\nfile = \"maps/one.tlx\"\n",
        );
        let two = manifest(
            "Two",
            "[[art]]\ncategory = \"scenery\"\nfile = \"two.frm\"\nindex = 5001\n\
             [[art]]\ncategory = \"items\"\nfile = \"two.frm\"\nindex = 5000\n\
             [[protos]]\ncategory = \"scenery\"\nfile = \"two.pro\"\nindex = 5000\n\
             [[tile_remap]]\nmap = \"two.map\"\nfile = \"maps/two.tlx\"\n",
        );
        let registry = ModRegistry::build([&one, &two]).unwrap();
        assert!(!registry.is_empty());
        assert_eq!(
            registry
                .art()
                .map(|row| (row.category, row.index, row.file.as_str()))
                .collect::<Vec<_>>(),
            [
                (0, 4100, "one.frm"),
                (0, 5000, "two.frm"),
                (2, 5000, "one.frm"),
                (2, 5001, "two.frm")
            ]
        );
        assert_eq!(
            registry
                .art_rows(2)
                .map(|row| row.index)
                .collect::<Vec<_>>(),
            [5000, 5001]
        );
        assert_eq!(
            registry
                .protos()
                .map(|row| (row.category, row.index))
                .collect::<Vec<_>>(),
            [(0, 5000), (2, 5000)]
        );
        assert_eq!(
            registry.tile_remap("ONE.MAP").map(|row| row.file.as_str()),
            Some("maps/one.tlx")
        );
        assert_eq!(registry.tile_remap("three.map"), None);
        // Vector D: two layers both registering scenery 5000.
        for (text, needle) in [
            (
                "[[art]]\ncategory = \"scenery\"\nfile = \"x.frm\"\nindex = 5000",
                "scenery art row 5000 is registered by both",
            ),
            (
                "[[protos]]\ncategory = \"items\"\nfile = \"x.pro\"\nindex = 5000",
                "items prototype 5000 is registered by both",
            ),
            (
                "[[tile_remap]]\nmap = \"one.map\"\nfile = \"maps/x.tlx\"",
                "tile remap of map one.map is registered by both",
            ),
        ] {
            let three = manifest("Three", text);
            let error = ModRegistry::build([&one, &three]).unwrap_err();
            assert!(
                error.contains(needle) && error.contains("\"One\" and \"Three\""),
                "{error}"
            );
        }
        // Each kind alone makes the registry non-empty.
        for text in [
            "[[art]]\ncategory = \"misc\"\nfile = \"x\"\nindex = 1",
            "[[protos]]\ncategory = \"misc\"\nfile = \"x.pro\"\nindex = 1",
            "[[tile_remap]]\nmap = \"x.map\"\nfile = \"x.tlx\"",
        ] {
            let only = manifest("Only", text);
            assert!(!ModRegistry::build([&only]).unwrap().is_empty(), "{text}");
        }
        assert!(
            ModRegistry::build([&manifest("None", "")])
                .unwrap()
                .is_empty()
        );
    }

    /// SPEC-025 vector M1's row: map 700's north side leads to map 701.
    const EDGE: &str = "from_map = 700\nfrom_elevation = 0\nside = \"north\"\nto_map = 701\n\
                        to_elevation = 0\n";

    fn edge_manifest(rows: &[&str]) -> String {
        let mut text = String::from("name = \"Overland\"\n");
        for row in rows {
            text += "\n[[seamless_edges]]\n";
            text += row;
        }
        text
    }

    /// SPEC-025 vectors M1 and M2: the required keys, the defaults of the
    /// optional ones, every value written back, and only the optional keys
    /// that are not their defaults.
    #[test]
    fn spec025_seamless_edges_parse_default_and_write_back() {
        let manifest = ModManifest::parse(&edge_manifest(&[EDGE])).unwrap();
        assert_eq!(
            manifest.seamless_edges,
            [SeamlessEdge {
                from_map: 700,
                from_elevation: 0,
                side: EdgeSide::North,
                to_map: 701,
                to_elevation: 0,
                axis_offset: 0,
                arrival_inset: 2,
                preload_margin: 18,
                skirt_hexes: 12,
            }]
        );
        assert_eq!(
            manifest.to_toml().unwrap(),
            "# A Vault Engine mod layer's manifest (see README.txt).\nname = \"Overland\"\n\
             \n[[seamless_edges]]\nfrom_map = 700\nfrom_elevation = 0\nside = \"north\"\n\
             to_map = 701\nto_elevation = 0\n"
        );
        let full = "from_map = 0\nfrom_elevation = 2\nside = \"west\"\nto_map = 65535\n\
                    to_elevation = 1\naxis_offset = -200\narrival_inset = 20\n\
                    preload_margin = 100\nskirt_hexes = 0\n";
        let other = "side = \"east\"\nto_elevation = 2\nto_map = 66\nfrom_elevation = 2\n\
                     from_map = 0\naxis_offset = 200\narrival_inset = 0\npreload_margin = 0\n\
                     skirt_hexes = 40\n";
        let south = "from_map = 700\nfrom_elevation = 0\nside = \"south\"\nto_map = 700\n\
                     to_elevation = 1\nskirt_hexes = 12\naxis_offset = 0\n";
        let manifest = ModManifest::parse(&edge_manifest(&[full, other, south])).unwrap();
        let [west, east, south] = manifest.seamless_edges.clone().try_into().unwrap();
        assert_eq!(
            (west.side, west.from_map, west.to_map, west.from_elevation),
            (EdgeSide::West, 0, 65535, 2)
        );
        assert_eq!(
            (
                west.axis_offset,
                west.arrival_inset,
                west.preload_margin,
                west.skirt_hexes
            ),
            (-200, 20, 100, 0)
        );
        assert_eq!(
            (
                east.side,
                east.axis_offset,
                east.arrival_inset,
                east.preload_margin,
                east.skirt_hexes
            ),
            (EdgeSide::East, 200, 0, 0, 40)
        );
        // Another elevation of the same map is not a self-loop.
        assert_eq!(
            (south.side, south.to_map, south.to_elevation),
            (EdgeSide::South, 700, 1)
        );
        let text = manifest.to_toml().unwrap();
        assert!(
            text.ends_with(
                "\n[[seamless_edges]]\nfrom_map = 0\nfrom_elevation = 2\nside = \"west\"\n\
                 to_map = 65535\nto_elevation = 1\naxis_offset = -200\narrival_inset = 20\n\
                 preload_margin = 100\nskirt_hexes = 0\n\
                 \n[[seamless_edges]]\nfrom_map = 0\nfrom_elevation = 2\nside = \"east\"\n\
                 to_map = 66\nto_elevation = 2\naxis_offset = 200\narrival_inset = 0\n\
                 preload_margin = 0\nskirt_hexes = 40\n\
                 \n[[seamless_edges]]\nfrom_map = 700\nfrom_elevation = 0\nside = \"south\"\n\
                 to_map = 700\nto_elevation = 1\n"
            ),
            "{text}"
        );
        assert_eq!(ModManifest::parse(&text).unwrap(), manifest);
        let readme = manifest.readme(&[]);
        assert!(
            readme.contains(
                "  seamless edge: map 0 elevation 2 west side to map 65535 elevation 1\n"
            ),
            "{readme}"
        );
        // Every side by name, and back.
        for (name, side) in EDGE_SIDES.iter().zip(EdgeSide::ALL) {
            assert_eq!(EdgeSide::from_name(name), Some(side));
            assert_eq!(side.name(), *name);
            assert_eq!(side.opposite().opposite(), side);
            assert_ne!(side.opposite(), side);
        }
        assert_eq!(EdgeSide::from_name("North"), None);
    }

    /// SPEC-025 vector M3: each refusal names its line, as the other rows'
    /// do.
    #[test]
    fn spec025_seamless_edges_refuse_malformed_rows_naming_the_line() {
        let row = |extra: &str| format!("name = \"a\"\n[[seamless_edges]]\n{EDGE}{extra}");
        let missing = |key: &str| {
            let body: String = EDGE
                .lines()
                .filter(|line| !line.starts_with(&format!("{key} ")))
                .map(|line| format!("{line}\n"))
                .collect();
            format!("name = \"a\"\n[[seamless_edges]]\n{body}")
        };
        let mut cases: Vec<(String, usize, String)> = Vec::new();
        for key in [
            "from_map",
            "from_elevation",
            "side",
            "to_map",
            "to_elevation",
        ] {
            cases.push((
                missing(key),
                2,
                format!("`[[seamless_edges]]` needs `{key}`"),
            ));
        }
        let replaced = |key: &str, value: &str| {
            let body: String = EDGE
                .lines()
                .map(|line| {
                    if line.starts_with(&format!("{key} ")) {
                        format!("{key} = {value}\n")
                    } else {
                        format!("{line}\n")
                    }
                })
                .collect();
            format!("name = \"a\"\n[[seamless_edges]]\n{body}")
        };
        let line_of = |key: &str| 3 + EDGE.lines().position(|line| line.starts_with(key)).unwrap();
        for (key, value, needle) in [
            (
                "side",
                "\"up\"",
                "`side` is one of \"north\", \"south\", \"east\", \"west\"",
            ),
            ("side", "\"North\"", "`side` is one of"),
            ("side", "1", "`side` expects a string"),
            (
                "from_map",
                "65536",
                "`from_map` is a whole number from 0 to 65535",
            ),
            ("to_map", "-1", "`to_map` is a whole number from 0 to 65535"),
            ("to_map", "701.5", "`to_map` is a decimal integer"),
            (
                "from_elevation",
                "3",
                "`from_elevation` is a whole number from 0 to 2",
            ),
            (
                "to_elevation",
                "\"0\"",
                "`to_elevation` is a whole number from 0 to 2",
            ),
        ] {
            cases.push((replaced(key, value), line_of(key), needle.to_owned()));
        }
        let extra_line = 3 + EDGE.lines().count();
        for (extra, needle) in [
            (
                "axis_offset = 201",
                "`axis_offset` is a decimal integer from -200 to 200",
            ),
            (
                "axis_offset = -201",
                "`axis_offset` is a decimal integer from -200 to 200",
            ),
            ("axis_offset = 1.0", "`axis_offset` is a decimal integer"),
            ("axis_offset = \"1\"", "`axis_offset` is a decimal integer"),
            (
                "arrival_inset = 21",
                "`arrival_inset` is a whole number from 0 to 20",
            ),
            (
                "preload_margin = 101",
                "`preload_margin` is a whole number from 0 to 100",
            ),
            (
                "skirt_hexes = 41",
                "`skirt_hexes` is a whole number from 0 to 40",
            ),
            (
                "skirt_hexes = -1",
                "`skirt_hexes` is a whole number from 0 to 40",
            ),
            ("other = 1", "unknown key `other` in `[[seamless_edges]]`"),
            ("side = \"south\"", "duplicate key `side`"),
        ] {
            cases.push((row(&format!("{extra}\n")), extra_line, needle.to_owned()));
        }
        // A self-loop, at the row's line.
        cases.push((
            replaced("to_map", "700"),
            2,
            "leads map 700 elevation 0 to itself".to_owned(),
        ));
        // A second row with the same map, elevation and side, at its line.
        cases.push((
            format!(
                "{}\n[[seamless_edges]]\n{}",
                row(""),
                EDGE.replace("701", "702")
            ),
            9,
            "two `[[seamless_edges]]` leave map 700 elevation 0 by its north side".to_owned(),
        ));
        // A table name spelt otherwise is an unknown table.
        cases.push((
            "name = \"a\"\n[[seamless_edge]]\n".to_owned(),
            2,
            "unknown table `[[seamless_edge]]`".to_owned(),
        ));
        for (text, line, needle) in cases {
            let error = ModManifest::parse(&text).unwrap_err();
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.message.contains(&needle), "{text}: {error}");
        }
        // The same side of another elevation, and of another map, are
        // separate rows.
        let other_elevation = EDGE.replace("from_elevation = 0", "from_elevation = 1");
        let other_map = EDGE.replace("from_map = 700", "from_map = 702");
        let manifest = ModManifest::parse(&edge_manifest(&[EDGE, &other_elevation, &other_map]));
        assert_eq!(manifest.unwrap().seamless_edges.len(), 3);
    }

    /// SPEC-025 vector M4: across layers a higher layer's row replaces a
    /// lower layer's row with the same key, in either order, and rows with
    /// other keys merge; the other rows still conflict.
    #[test]
    fn spec025_a_higher_layer_replaces_a_lower_layers_edge() {
        let lower = ModManifest::parse(&edge_manifest(&[
            EDGE,
            "from_map = 701\nfrom_elevation = 0\nside = \"south\"\nto_map = 700\n\
             to_elevation = 0\n",
        ]))
        .unwrap();
        let upper = ModManifest::parse(&edge_manifest(&[&format!(
            "{}axis_offset = 4\n",
            EDGE.replace("to_map = 701", "to_map = 705")
        )]))
        .unwrap();
        let key = (700, 0, EdgeSide::North);
        let registry = ModRegistry::build([&lower, &upper]).unwrap();
        assert_eq!(registry.seamless_edges.len(), 2);
        assert_eq!(
            (
                registry.seamless_edges[&key].to_map,
                registry.seamless_edges[&key].axis_offset
            ),
            (705, 4)
        );
        let registry = ModRegistry::build([&upper, &lower]).unwrap();
        assert_eq!(
            (
                registry.seamless_edges[&key].to_map,
                registry.seamless_edges[&key].axis_offset
            ),
            (701, 0)
        );
        assert!(!registry.is_empty());
        assert_eq!(
            registry
                .edges_from(701, 0)
                .map(|edge| (edge.side, edge.to_map))
                .collect::<Vec<_>>(),
            [(EdgeSide::South, 700)]
        );
        assert_eq!(registry.edges_from(701, 1).count(), 0);
        assert_eq!(registry.edges_from(699, 0).count(), 0);
        // Edges in key order: by map, elevation, then north, south, east,
        // west.
        let sides = ModManifest::parse(&edge_manifest(&[
            &EDGE.replace("north", "west"),
            &EDGE.replace("north", "east"),
            EDGE,
            &EDGE.replace("north", "south"),
        ]))
        .unwrap();
        let registry = ModRegistry::build([&sides]).unwrap();
        assert_eq!(
            registry
                .edges_from(700, 0)
                .map(|edge| edge.side)
                .collect::<Vec<_>>(),
            EdgeSide::ALL
        );
    }

    /// SPEC-025 §2.3: a manifest without `[[seamless_edges]]` rows reads
    /// and writes back as it did before the rows existed.
    #[test]
    fn spec025_manifests_without_edges_keep_their_bytes() {
        let scripted = ModManifest::parse(
            "name = \"s\"\nid = \"s\"\napi = 1\n[[hooks]]\npoint = \"HOOK_CALCAPCOST\"\n\
             file = \"gl_s.int\"\n[[maps]]\nfile = \"m.map\"\nnumber = 66\n",
        )
        .unwrap();
        for manifest in [scripted.clone(), ModManifest::parse(ROWS).unwrap()] {
            assert!(manifest.seamless_edges.is_empty());
            let text = manifest.to_toml().unwrap();
            assert!(!text.contains("seamless"), "{text}");
            let again = ModManifest::parse(&text).unwrap();
            assert_eq!(again.to_toml().unwrap(), text);
            assert!(!manifest.readme(&[]).contains("seamless"));
        }
        let empty = ModRegistry::build([&scripted]).unwrap();
        assert!(empty.seamless_edges.is_empty());
    }

    /// SPEC-018 Revision 7 vector 8.7.1: one `[[quest_log]]` row.
    const QUEST_ROW: &str = "quest = 2\nglobal = 7\nmin = -3\nmsg = \"TC_Log.msg\"\nline = 1200\n";

    #[test]
    fn spec018_quest_log_rows_parse_in_order_and_write_back() {
        let text = format!(
            "name = \"q\"\n[[quest_log]]\n{QUEST_ROW}\n[[quest_log]] # second\n\
             quest = 0\nglobal = 0\nmin = 2147483647\nmsg = 'b.msg'\nline = 0\n"
        );
        let manifest = ModManifest::parse(&text).unwrap();
        assert_eq!(
            manifest.quest_log,
            [
                QuestLogRow {
                    quest: 2,
                    global: 7,
                    min: -3,
                    msg: "TC_Log.msg".into(),
                    line: 1200,
                },
                QuestLogRow {
                    quest: 0,
                    global: 0,
                    min: i32::MAX,
                    msg: "b.msg".into(),
                    line: 0,
                },
            ]
        );
        // Display data: no `id` or `api` needed, and not scripted.
        assert!(!manifest.scripted());
        let written = manifest.to_toml().unwrap();
        assert_eq!(ModManifest::parse(&written).unwrap(), manifest);
        assert!(
            manifest
                .readme(&[])
                .contains("quest 2 log line: TC_Log.msg message 1200 from global 7 at -3")
        );
        let registry = ModRegistry::build([&manifest]).unwrap();
        assert!(!registry.is_empty());
        assert_eq!(registry.quest_log, manifest.quest_log);
        assert_eq!(registry.quest_log_rows(2).count(), 1);
        assert_eq!(registry.quest_log_rows(1).count(), 0);
    }

    #[test]
    fn spec018_quest_log_refuses_malformed_rows_naming_the_line() {
        let row = |body: String| format!("name = \"a\"\n[[quest_log]]\n{body}");
        let replaced = |key: &str, value: &str| {
            row(QUEST_ROW
                .lines()
                .map(|line| {
                    if line.starts_with(&format!("{key} ")) {
                        format!("{key} = {value}\n")
                    } else {
                        format!("{line}\n")
                    }
                })
                .collect())
        };
        let mut cases: Vec<(String, usize, String)> = Vec::new();
        for key in ["quest", "global", "min", "msg", "line"] {
            let body = QUEST_ROW
                .lines()
                .filter(|line| !line.starts_with(&format!("{key} ")))
                .map(|line| format!("{line}\n"))
                .collect();
            cases.push((row(body), 2, format!("`[[quest_log]]` needs `{key}`")));
        }
        for (key, value, message) in [
            ("quest", "-1", "`quest` is a whole number from 0 to 65535"),
            (
                "quest",
                "65536",
                "`quest` is a whole number from 0 to 65535",
            ),
            ("quest", "1.5", "`quest` is a decimal integer"),
            ("quest", "\"2\"", "`quest` is a whole number"),
            (
                "global",
                "16777216",
                "`global` is a whole number from 0 to 16777215",
            ),
            (
                "min",
                "2147483648",
                "`min` is a decimal integer from -2147483648",
            ),
            ("min", "1e2", "`min` is a decimal integer"),
            ("min", "true", "`min` is a decimal integer"),
            (
                "msg",
                "\"text/a.msg\"",
                "`msg` is one file name ending .msg",
            ),
            ("msg", "\"a.txt\"", "`msg` is one file name ending .msg"),
            ("msg", "3", "`msg` expects a string"),
            (
                "line",
                "-1",
                "`line` is a whole number from 0 to 2147483647",
            ),
        ] {
            let line = 3 + QUEST_ROW
                .lines()
                .position(|line| line.starts_with(&format!("{key} ")))
                .unwrap();
            cases.push((replaced(key, value), line, message.into()));
        }
        cases.push((
            row(format!("{QUEST_ROW}text = \"x\"\n")),
            8,
            "unknown key `text` in `[[quest_log]]`".into(),
        ));
        cases.push((
            row(format!("{QUEST_ROW}quest = 3\n")),
            8,
            "duplicate key `quest`".into(),
        ));
        for (text, line, message) in cases {
            let error = ModManifest::parse(&text).unwrap_err();
            assert_eq!(error.line, line, "{text}: {error}");
            assert!(error.message.contains(&message), "{text}: {error}");
        }
    }

    #[test]
    fn spec018_quest_log_rows_of_several_mods_add_lowest_layer_first() {
        let low = ModManifest::parse(&format!(
            "name = \"low\"\n[[quest_log]]\n{QUEST_ROW}[[quest_log]]\nquest = 1\nglobal = 1\n\
             min = 1\nmsg = \"l.msg\"\nline = 5\n"
        ))
        .unwrap();
        let high =
            ModManifest::parse(&format!("name = \"high\"\n[[quest_log]]\n{QUEST_ROW}")).unwrap();
        // Identical rows of two mods do not conflict: both stay.
        let registry = ModRegistry::build([&low, &high]).unwrap();
        let mut expected = low.quest_log.clone();
        expected.extend(high.quest_log.iter().cloned());
        assert_eq!(registry.quest_log, expected);
        let rows: Vec<_> = registry.quest_log_rows(2).collect();
        assert_eq!(rows, [&low.quest_log[0], &high.quest_log[0]]);
        let swapped = ModRegistry::build([&high, &low]).unwrap();
        assert_eq!(swapped.quest_log[0], high.quest_log[0]);
        assert_eq!(swapped.quest_log[1], low.quest_log[0]);
    }

    #[test]
    fn a_manifest_names_the_worlds_money_item() {
        let parse = |text: &str| ModManifest::parse(text);
        let one = parse("name = \"a\"\nmoney_item = 5120\n").unwrap();
        assert_eq!(one.money_item, Some(5120));
        assert_eq!(parse(&one.to_toml().unwrap()).unwrap(), one);
        let plain = parse("name = \"b\"\n").unwrap();
        assert!(!plain.to_toml().unwrap().contains("money_item"));
        for bad in ["0", "16777216", "4.5", "\"caps\"", "-1"] {
            let error = parse(&format!("name = \"a\"\nmoney_item = {bad}\n")).unwrap_err();
            assert_eq!(error.line, 2, "{bad}");
        }
        // One world, one money item; two layers may agree on it.
        let registry = ModRegistry::build([&plain, &one, &one]).unwrap();
        assert_eq!(registry.money_item, Some(5120));
        assert!(!registry.is_empty());
        assert_eq!(ModRegistry::build([&plain]).unwrap().money_item, None);
        let other = parse("name = \"c\"\nmoney_item = 77\n").unwrap();
        let error = ModRegistry::build([&one, &other]).unwrap_err();
        assert!(
            error.contains("\"a\"") && error.contains("\"c\""),
            "{error}"
        );
    }

    /// §5.10: a manifest without `[[quest_log]]` reads and writes back as
    /// before the table existed.
    #[test]
    fn spec018_manifests_without_quest_log_keep_their_bytes() {
        let manifest = ModManifest::parse(ROWS).unwrap();
        assert!(manifest.quest_log.is_empty());
        let text = manifest.to_toml().unwrap();
        assert!(!text.contains("quest_log"), "{text}");
        assert!(!manifest.readme(&[]).contains("log line"));
        assert!(
            ModRegistry::build([&manifest])
                .unwrap()
                .quest_log
                .is_empty()
        );
    }
}
