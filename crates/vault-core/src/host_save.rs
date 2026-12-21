//! SPEC-008 §2.4/§2.5/§3.3 save slots: `SAVE.DAT` with its companion
//! `<map>.SAV` files and `AUTOMAP.SAV`, and the restore order (current map
//! before later components). SPEC-023 §3.11: a save produces a [`SlotImage`]
//! and a load consumes a [`SlotReader`], so this code opens no file; where
//! the slot lives is the caller's, and `folder` keeps one in a directory.
use crate::{
    ObjectRef, Perk, WorldError, WorldState,
    assets::WorldAssets,
    combat_state::CombatState,
    critical::state,
    host::WorldHost,
    library::LibraryState,
    queue::{EventKind, TimedEvent, TimedQueue},
    worldmap::WorldMap,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use vault_formats::{
    AutomapDb, ParseError,
    map::{MapObject, ObjectState},
    savegame::{
        CombatSave, CritterStats, QueuePayload, QueueRecord, SaveGame, SaveHeader, THUMBNAIL_LEN,
    },
};
use vault_vm::{BasicHost, Vm};

#[cfg(feature = "host-fs")]
mod folder;
#[cfg(feature = "host-fs")]
pub use folder::{quick_slot_directory, slot_directory, write_slot};

pub const CENTRAL_FILE: &str = "SAVE.DAT";
pub const AUTOMAP_FILE: &str = "AUTOMAP.SAV";
/// The `enhanced` preset's quick-save slot, beside the ten numbered slots.
/// The SPEC-014 §3.14 screen lists `SLOT01`-`SLOT10` only, so it never shows
/// this slot and a quick save never touches a numbered one. It holds the
/// same files as any slot (SPEC-008 §3.3), the enhanced sidecar included.
pub const QUICK_SLOT: &str = "QUICKSAV";

/// Presentation fields supplied by the platform (host clock and capture).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveInfo {
    /// At most 30 bytes are stored.
    pub description: Vec<u8>,
    /// Day, month, year, in the writer's raw order.
    pub host_date: [u16; 3],
    /// Hour plus minute (not HHMM), as the recovered writer stores it.
    pub host_time: u32,
    /// 224 x 133 palette indices scaled from the game view; zeros if absent.
    pub thumbnail: Option<Vec<u8>>,
}

/// The folder name of numbered slot `slot`, 01-10.
pub fn slot_name(slot: u8) -> Result<String, WorldError> {
    if !(1..=10).contains(&slot) {
        return Err(WorldError::Invalid(format!(
            "save slot {slot} outside 1-10"
        )));
    }
    Ok(format!("SLOT{slot:02}"))
}

/// SPEC-023 §3.11: every file a save writes, as (name, bytes), with no
/// opinion on where they go. `vault_platform::session` commits it to a
/// `StorageBackend`; [`write_slot`] commits it to a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotImage {
    files: Vec<(String, Vec<u8>)>,
    /// A save with sfall mode off: the commit names `VAULTSFL.DAT` for
    /// deletion (SPEC-024b §5.8, D-29). The `.SAV` sweep never touches it.
    drops_sfall: bool,
}

impl SlotImage {
    /// An image holding `files`, as a save would produce it.
    pub fn new(files: Vec<(String, Vec<u8>)>) -> Self {
        Self {
            files,
            drops_sfall: false,
        }
    }
    /// Whether a save of this image removes an old `VAULTSFL.DAT`.
    pub fn drops_sfall(&self) -> bool {
        self.drops_sfall
    }
    pub fn files(&self) -> &[(String, Vec<u8>)] {
        &self.files
    }
    /// Whether a save of this image keeps an enhanced sidecar. An image
    /// without one removes an old one, so that an overwritten slot never
    /// carries stale settings.
    pub fn has_sidecar(&self) -> bool {
        self.files
            .iter()
            .any(|(name, _)| name == crate::companion::SIDECAR)
    }
    /// SPEC-023 §3.11 rule 2: whether a save of this image deletes the slot
    /// file `name`: a `.SAV` by name alone, after case folding, that no file
    /// of the image replaces. Anything else in the slot stays, whatever its
    /// name, `VAULTSFL.DAT` among them.
    pub fn stale(&self, name: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".sav")
            && !self
                .files
                .iter()
                .any(|(file, _)| file.eq_ignore_ascii_case(name))
    }
}

/// Where a load reads a slot's files from: `read_file` gives a file's bytes,
/// or `None` when the slot does not hold it. Names are [`CENTRAL_FILE`],
/// [`AUTOMAP_FILE`], the sidecar, or a [`valid_companion_name`].
pub trait SlotReader {
    fn read_file(&mut self, name: &str) -> Result<Option<Vec<u8>>, WorldError>;
}

impl SlotReader for SlotImage {
    fn read_file(&mut self, name: &str) -> Result<Option<Vec<u8>>, WorldError> {
        Ok(self
            .files
            .iter()
            .find(|(file, _)| file.eq_ignore_ascii_case(name))
            .map(|(_, bytes)| bytes.clone()))
    }
}

/// A file the slot must hold.
fn required(files: &mut dyn SlotReader, name: &str) -> Result<Vec<u8>, WorldError> {
    files
        .read_file(name)?
        .ok_or_else(|| WorldError::Invalid(format!("{name}: missing save companion")))
}

/// SPEC-014 §3.1 step 8 sets the clock to tick 264600, 07:21 on 5 December
/// 2161, so tick 0 is midnight on 5 December 2161, day 338 of the fixed
/// non-leap calendar (SPEC-005 §3.5); the SPEC-008 save fixture's tick
/// 864000 is 6 December 2161.
pub const CALENDAR_YEAR: u16 = 2161;
pub const CALENDAR_DAY: u64 = 338;
/// Month, day, year of a game tick on the fixed non-leap calendar.
pub fn game_date(ticks: u64) -> [u16; 3] {
    calendar_date(ticks, CALENDAR_YEAR, CALENDAR_DAY)
}
/// Month, day, year of a game tick on the fixed non-leap calendar whose
/// tick 0 is day `start_day` (from 0) of `start_year`.
pub fn calendar_date(ticks: u64, start_year: u16, start_day: u64) -> [u16; 3] {
    let days = ticks / 864000 + start_day;
    let mut day = days % 365;
    let year = (u64::from(start_year) + days / 365).min(u64::from(u16::MAX)) as u16;
    let mut month = 1;
    for days in [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if day < days {
            break;
        }
        day -= days;
        month += 1;
    }
    [month, day as u16 + 1, year]
}

fn fixed<const N: usize>(text: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    let count = text.len().min(N);
    out[..count].copy_from_slice(&text[..count]);
    out
}
fn text(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())]
}
/// SPEC-008 §3.10: a game load opens the `SAVE.DAT` field at `0x73`
/// uppercased again (`VAULTENT.sav` opens `VAULTENT.SAV`).
fn save_map_file(save: &SaveGame) -> String {
    String::from_utf8_lossy(text(&save.header.map_file)).to_ascii_uppercase()
}
/// A companion name the slot accepts: exactly what
/// [`saved_map_name`](crate::persistence::saved_map_name) gives back for it,
/// so a plain uppercase stem of letters, digits, `_` or `-` plus `.SAV`,
/// with no `/` or `\` separator, no `..` component, and no `C:` drive
/// prefix. Manifest names are untrusted SAVE.DAT bytes; anything else would
/// let a crafted slot read or write files outside its directory.
pub fn valid_companion_name(name: &str) -> bool {
    let plain = name.strip_suffix(".SAV").is_some_and(|stem| {
        stem.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    });
    plain && crate::persistence::saved_map_name(name.as_bytes()).as_deref() == Some(name)
}
fn checked_companion(name: &str) -> Result<&str, WorldError> {
    if valid_companion_name(name) {
        Ok(name)
    } else {
        Err(WorldError::Invalid(format!(
            "save manifest name {name:?} is not a plain map name"
        )))
    }
}
fn queue_record(world: &WorldState, event: &TimedEvent) -> Result<QueueRecord, WorldError> {
    let payload = match event.kind {
        EventKind::Drug { stats, modifiers } => QueuePayload::Drug { stats, modifiers },
        EventKind::Withdrawal(values) => QueuePayload::Withdrawal(values),
        EventKind::Script { script, parameter } => QueuePayload::Script {
            script: script as i32,
            parameter,
        },
        EventKind::Radiation { level, healing } => QueuePayload::Radiation { level, healing },
        EventKind::Knockout | EventKind::Midnight | EventKind::Poison | EventKind::MapUpdate => {
            QueuePayload::None
        }
        EventKind::Other(kind) if (7..=11).contains(&kind) => QueuePayload::None,
        EventKind::Other(kind) => {
            return Err(WorldError::Invalid(format!(
                "timed event type {kind} has no save representation"
            )));
        }
    };
    let owner = match event.object {
        0 => -2,
        object => world.get(object).map_or(-2, |o| o.raw.id as i32),
    };
    Ok(QueueRecord {
        due: u32::try_from(event.due).map_err(|_| WorldError::Arithmetic)?,
        kind: event.kind.type_number(),
        owner,
        payload,
    })
}
fn event_kind(record: &QueueRecord) -> Result<EventKind, WorldError> {
    Ok(match (record.kind, record.payload) {
        (0, QueuePayload::Drug { stats, modifiers }) => EventKind::Drug { stats, modifiers },
        (1, QueuePayload::None) => EventKind::Knockout,
        (2, QueuePayload::Withdrawal(values)) => EventKind::Withdrawal(values),
        (3, QueuePayload::Script { script, parameter }) => EventKind::Script {
            script: script as u32,
            parameter,
        },
        (4, QueuePayload::None) => EventKind::Midnight,
        (5, QueuePayload::None) => EventKind::Poison,
        (6, QueuePayload::Radiation { level, healing }) => EventKind::Radiation { level, healing },
        (kind @ 7..=11, QueuePayload::None) => EventKind::Other(kind as u32),
        (12, QueuePayload::None) => EventKind::MapUpdate,
        (kind, _) => {
            return Err(WorldError::Invalid(format!(
                "timed event type {kind} has a mismatched payload"
            )));
        }
    })
}

/// Copy every public field of `from` to `to`. `LibraryState` has no `Clone`,
/// and its private window counter stays as it is in `to`.
fn copy_library(from: &LibraryState, to: &mut LibraryState) {
    to.clone_from(from);
}
/// The host fields a load's reset or its scripts can change, copied before
/// the reset and put back by a failed load.
macro_rules! host_fields {
    ($($field:ident: $kind:ty,)*) => {
        struct HostFields { $($field: $kind,)* }
        impl<A: WorldAssets> WorldHost<A> {
            fn host_fields(&self) -> HostFields {
                HostFields { $($field: self.$field.clone(),)* }
            }
            fn restore_host_fields(&mut self, kept: HostFields) {
                $(self.$field = kept.$field;)*
            }
        }
    };
}
host_fields! {
    callbacks: VecDeque<(u32, u32)>,
    active: BTreeSet<u32>,
    building_animation: Option<crate::host::AnimationSequence>,
    building_program: Option<u32>,
    floating_style: i32,
    motions: Vec<crate::motion::MotionSequence>,
    running_motions: Vec<crate::host_motion::Running>,
    next_motion: u64,
    combat_lock: crate::clicks::CombatLock,
    motion_time: u64,
    paused: crate::host_motion::Paused,
    countdown_movie: bool,
    fidget: Option<crate::host_fidget::Fidget>,
    unnamed_words: BTreeSet<u32>,
    transition_world_map: bool,
    arriving: bool,
    script_action: bool,
    last_push: Option<crate::host_fallout2_party::Push2>,
    pending_dialogue: Option<ObjectRef>,
    presentation_rng: crate::ParkMiller,
    debug_paused: bool,
    debug_vm: Option<Vm>,
    last_music: Option<String>,
    script_messages: crate::dialogue::ScriptMessages,
    host_busy: Vec<u32>,
    departed: BTreeMap<u32, (bool, i32)>,
    first_view: Option<[i32; 2]>,
    program_scripts: BTreeMap<u32, u32>,
    next_program: u32,
    dialogue_waiters: Vec<u32>,
    dialogue_callbacks: Vec<u32>,
    presentation: Option<crate::host::PresentationState>,
}
/// The highest object id in `raw` and everything it carries.
fn highest_id(raw: &MapObject) -> u32 {
    raw.inventory
        .iter()
        .map(|entry| highest_id(&entry.object))
        .fold(raw.id, u32::max)
}

/// The session a load replaces, kept until the restore has succeeded. The
/// reset builds a new world and frees the programs anyway, so the world, the
/// programs and the registry move here and nothing of theirs is copied.
///
/// [`WorldHost::with_rollback`] says what this cannot give back.
struct LiveSession {
    world: WorldState,
    programs: BTreeMap<u32, Vm>,
    registry: BasicHost,
    library: LibraryState,
    /// `calls` only grows during a load.
    calls: usize,
    /// `set_scr_name`'s own names, which the map teardown spends.
    sfall_names: Option<BTreeMap<ObjectRef, Vec<u8>>>,
    fields: HostFields,
}

impl<A: WorldAssets> WorldHost<A> {
    fn prototype_info(&self, pid: u32) -> Result<vault_formats::pro::PrototypeInfo, ParseError> {
        self.assets
            .prototype(pid)
            .map(|prototype| prototype.info())
            .map_err(|error| ParseError {
                format: "PRO",
                offset: 0,
                message: error.to_string(),
            })
    }
    /// The 27 ordered components from live state. The current map (with its
    /// party members) first joins the working saved-map set without being
    /// left: marked saved with the current time as its last visit, and
    /// written even when it is an excluded map (SPEC-014 §3.35).
    pub fn build_save(&mut self, info: &SaveInfo) -> Result<SaveGame, WorldError> {
        // The stepped procedure lives outside the world, so a save could not
        // hold it.
        if self.debug_vm.is_some() {
            return Err(WorldError::Invalid(
                "saving is refused while a procedure is being stepped".into(),
            ));
        }
        // A slot names its current map, which restore loads first
        // (SPEC-014 §3.35): with no map loaded the slot could never load. An
        // unnumbered map still has its working name (SPEC-008 §3.10).
        if self.world.unloaded || self.world.current_map_name().is_none() {
            return Err(WorldError::Invalid("saving requires a loaded map".into()));
        }
        self.world.map.header.flags.0 |= 1;
        self.world.map.header.last_visit = self.world.clock.ticks as u32;
        // SPEC-006 §3.5: the party records are written with the map's
        // other scripts, their marks cleared for the save and set again.
        self.world.set_party_marks(false);
        let persisted = self.world.persist_current_map(true);
        self.world.set_party_marks(true);
        if !persisted {
            return Err(WorldError::Invalid(
                "the current map could not be written to the working map set".into(),
            ));
        }
        let world = &self.world;
        let player = world
            .get(world.player)
            .ok_or_else(|| WorldError::Invalid("save requires a player object".into()))?;
        let sheet = player
            .character
            .as_ref()
            .ok_or_else(|| WorldError::Invalid("save requires a player sheet".into()))?;
        let thumbnail = info
            .thumbnail
            .clone()
            .unwrap_or_else(|| vec![0; THUMBNAIL_LEN]);
        if thumbnail.len() != THUMBNAIL_LEN {
            return Err(WorldError::Invalid(
                "thumbnail must be 224 x 133 bytes".into(),
            ));
        }
        // SPEC-008 §3.10: the working name's stem and a lower-case `.sav`.
        let map_file = world
            .current_map_name()
            .map(|name| crate::persistence::save_dat_map_file(&name))
            .unwrap_or_default();
        let header = SaveHeader {
            name: fixed(&sheet.name),
            description: fixed(&info.description),
            host_date: info.host_date,
            host_time: info.host_time,
            game_date: world.game_date(),
            game_ticks: u32::try_from(world.clock.ticks).map_err(|_| WorldError::Arithmetic)?,
            elevation: u16::from(world.elevation),
            // The number as its 16-bit truncation (-1 on an unnumbered map).
            map: world.map.header.map_number as u16,
            map_file: fixed(map_file.as_bytes()),
            thumbnail,
            ..SaveHeader::default()
        };
        let combat_id =
            |reference: &ObjectRef| world.get(*reference).map_or(-1, |o| o.raw.combat_id);
        let combat = &world.combat_state;
        let combat = if world.combat && combat.flags & state::ACTIVE != 0 {
            CombatSave {
                state: combat.flags,
                turn_running: i32::from(combat.player_turn),
                free_movement: world.free_movement,
                experience: world.combat_experience,
                combatants: combat.active as i32,
                noncombatants: combat.list.len().saturating_sub(combat.active) as i32,
                player_id: combat_id(&world.player),
                list: combat.list.iter().map(combat_id).collect(),
            }
        } else {
            CombatSave {
                state: combat.flags & !state::ACTIVE,
                turn_running: 0,
                free_movement: 0,
                experience: 0,
                combatants: 0,
                noncombatants: 0,
                player_id: -1,
                list: Vec::new(),
            }
        };
        let carried = &world.persistence;
        // SPEC-011 §2.5: selected ranks only, by perk index.
        let perks = std::array::from_fn(|index| sheet.rank(Perk::ALL[index]) as i32);
        let mut preferences = carried.preferences;
        preferences[0] = world.difficulty as u32;
        if let Some(combat) = world.combat_difficulty {
            preferences[1] = combat as u32;
        }
        if let Some(violence) = world.violence {
            preferences[2] = violence as u32;
        }
        preferences[4] = world.running_burning as u32;
        if let Some(taunts) = world.ai.combat_taunts {
            preferences[6] = taunts as u32;
        }
        if let Some(filter) = world.ai.language_filter {
            preferences[7] = filter as u32;
        }
        let queue = world
            .queue
            .events()
            .map(|event| queue_record(world, event))
            .collect::<Result<_, _>>()?;
        let party: Vec<i32> = world
            .party
            .iter()
            .filter(|member| **member != world.player)
            .filter_map(|member| world.get(*member))
            .map(|object| object.raw.id as i32)
            .collect();
        let campaign = world.gvars.clone().unwrap_or_default();
        let fallout2 = world.fallout2.as_deref().map(|state| {
            // SPEC-018 §7.5: each member's control record (one created as
            // joining creates it when none is stored), and the retained
            // records.
            let records = world
                .party
                .iter()
                .filter(|member| **member != world.player)
                .filter_map(|member| world.get(*member))
                .map(|object| {
                    state
                        .control
                        .get(&object.raw.id)
                        .copied()
                        .unwrap_or_else(|| state.joining_record(object.raw.pid))
                })
                .collect();
            Box::new(vault_formats::savegame::Fallout2Payload {
                kills: state.kills,
                world_map: state.save(),
                movies: state.movies,
                records,
                retained: state
                    .retained
                    .iter()
                    .map(|(id, record)| (*id as i32, *record))
                    .collect(),
            })
        });
        let mut header = header;
        if fallout2.is_some() {
            // SPEC-018 §7.2: version 1.2, the layout tag, G and the gated
            // mark.
            header.set_fallout2(campaign.len() as u32, self.scripts_gated());
        }
        let world = &self.world;
        let carried = &world.persistence;
        let campaign_status = if fallout2.is_some() {
            0
        } else {
            carried.campaign_status
        };
        Ok(SaveGame {
            header,
            player_combat_id: player.raw.combat_id,
            campaign: campaign.clone(),
            campaign_status,
            maps: carried
                .maps
                .keys()
                .map(|name| name.as_bytes().to_vec())
                .collect(),
            automap_length: carried.automap.bytes().len() as i32,
            campaign_b: campaign,
            campaign_b_status: campaign_status,
            player: world
                .object_tree(world.player)
                .ok_or_else(|| WorldError::Invalid("player tree exceeds depth limit".into()))?,
            viewport: world.camera_hex,
            sneak_working: i32::from(world.sneak_working),
            stats: CritterStats {
                flags: sheet.flags,
                base: sheet.base,
                bonus: sheet.bonus,
                skills: sheet.invested,
                body: sheet.body,
                experience: sheet.experience_reward,
                kill_category: sheet.kill_category,
            },
            kills: world.kills,
            tags: sheet.tags,
            perks,
            combat,
            progression: [
                sheet.unspent_skills,
                sheet.level,
                sheet.experience,
                sheet.reputation,
                sheet.karma,
            ],
            queue,
            traits: sheet.traits,
            automap_flags: carried.automap_flags,
            preferences,
            reconciled_level: sheet.reconciled_level,
            pending_perk: u8::from(sheet.pending_perk),
            world_map: world.world_map.saved.clone(),
            movies: carried.movies,
            skill_uses: carried.skill_uses,
            party_count: party.len() as i32 + 1,
            next_item_id: world.next_object_id() as i32,
            party,
            interface: [
                i32::from(!world.ui_disabled),
                carried.interface[1],
                world.active_hand,
                carried.interface[3],
            ],
            fallout2,
        })
    }
    /// The slot image of the current game ([`SlotImage`]): what a save
    /// writes, built before anything is written, so a failure here touches
    /// no slot.
    pub fn slot_image(&mut self, info: &SaveInfo) -> Result<SlotImage, WorldError> {
        let save = self.build_save(info)?;
        let mut files = vec![(CENTRAL_FILE.to_string(), save.write()?)];
        for (name, bytes) in &self.world.persistence.maps {
            files.push((checked_companion(name)?.to_string(), bytes.clone()));
        }
        files.push((
            AUTOMAP_FILE.to_string(),
            self.world.persistence.automap.bytes().to_vec(),
        ));
        // The `enhanced` state sits beside the slot's files, never in them
        // (`SAVE.DAT` keeps SPEC-008's layout). Only an enhanced save with
        // settings to keep writes it; any other save removes an old one, so
        // an overwritten slot never carries stale settings.
        // SPEC-024a Revision 11 §7.8: the sleepers' table is written under
        // any preset, and only when some critter sleeps, so a game with no
        // sleeper saves exactly as before.
        let enhanced = self.preset() == crate::EnginePreset::Enhanced
            && !(self.world.companion_distance.is_empty() && self.world.enhanced.is_empty());
        let sleepers = !self.world.sleepers.is_empty();
        // SPEC-024a Revision 12 §7.9: so is the markers' table, only when a
        // marker is set.
        let markers = !self.world.markers.is_empty();
        if enhanced || sleepers || markers {
            let mut text = if enhanced {
                crate::companion::write_sidecar(&self.world.companion_distance)
                    + &crate::doors::write_table(&self.world.enhanced.opened_doors)
            } else {
                String::from("# Vault Engine state (SAVE.DAT is unchanged).\n")
            };
            text += &crate::sleep::write_table(&self.world.sleepers);
            text += &crate::markers::write_table(&self.world.markers);
            files.push((crate::companion::SIDECAR.to_string(), text.into_bytes()));
        }
        // SPEC-024b §5.8: under sfall mode the sidecar is always written,
        // even empty; without it, an old one goes.
        if let Some(state) = self.world.sfall.as_deref() {
            files.push((crate::sfall::SIDECAR.to_string(), state.sidecar()));
        }
        Ok(SlotImage {
            files,
            drops_sfall: !self.sfall_mode(),
        })
    }
    /// SPEC-024b §5.8: the slot's sidecar, parsed whole before any state
    /// changes. With the mode on, a slot without one is an empty state, so a
    /// vanilla save can start using sfall. With it off, a slot holding one
    /// is refused: its programs were written for other word meanings.
    fn read_sfall_sidecar(
        &mut self,
        files: &mut dyn SlotReader,
    ) -> Result<Option<Box<crate::sfall::SfallWorld>>, WorldError> {
        let name = crate::sfall::SIDECAR;
        let bytes = files.read_file(name)?;
        if !self.sfall_mode() {
            return match bytes {
                Some(_) => Err(WorldError::Invalid(format!(
                    "this slot holds {name}: it was saved under sfall mode, whose scripts mean \
                     other words; turn sfall mode on to load it"
                ))),
                None => Ok(None),
            };
        }
        let state = match bytes {
            Some(bytes) => crate::sfall::SfallWorld::from_sidecar(&bytes)
                .map_err(|error| WorldError::Invalid(format!("{name}: {error}")))?,
            None => Default::default(),
        };
        Ok(Some(Box::new(state)))
    }
    /// Read and validate a whole slot (header, every payload, the listed
    /// companions, and the automap byte length) before changing any state,
    /// then restore it. SPEC-023 §3.11: `files` is where the slot lives.
    pub fn load_slot(&mut self, files: &mut dyn SlotReader) -> Result<(), WorldError> {
        let central = required(files, CENTRAL_FILE)?;
        // SPEC-018 §2.3, §7.2: slots belong to one game; a Fallout 2 game
        // reads only the Fallout 2 layout.
        let fallout2 = self.world.fallout2.is_some();
        let header = SaveHeader::parse_for(
            &central,
            if fallout2 {
                crate::GameProfile::Fallout2
            } else {
                crate::GameProfile::Fallout1
            },
        )?;
        // G comes from the installed campaign initializer.
        let initial = self
            .assets
            .gam("data/vault13.gam", vault_formats::GamSection::Campaign)?
            .ok_or_else(|| WorldError::Invalid("campaign initializer did not open".into()))?;
        let lookup = |pid| self.prototype_info(pid);
        // SPEC-018 §3.5, §7.8: the tables are parsed again for the load, and
        // the whole central stream is validated against them before any
        // working file changes.
        let tables = if fallout2 {
            header.check_fallout2(initial.values.len(), self.scripts_gated())?;
            Some(
                self.load_fallout2_tables()
                    .map_err(|error| WorldError::Invalid(error.to_string()))?,
            )
        } else {
            None
        };
        let save = match &tables {
            Some(tables) => SaveGame::parse_fallout2(
                &central,
                initial.values.len(),
                &lookup,
                &crate::fallout2::Fallout2World::shape(tables),
            )?,
            None => SaveGame::parse(&central, initial.values.len(), &lookup)?,
        };
        let mut maps = BTreeMap::new();
        for name in &save.maps {
            let name = std::str::from_utf8(name)
                .map_err(|_| WorldError::Invalid("save manifest name is not ASCII".into()))?;
            // Validated before any path is formed, so a crafted manifest
            // (`../../X.SAV`, `C:X.SAV`, ...) never reads outside the slot
            // and never enters the working saved-map set.
            let name = checked_companion(name)?.to_string();
            let bytes = required(files, &name)?;
            // SPEC-008 §3.3 safe rule: every companion map is validated
            // before any working state changes.
            vault_formats::MapFile::parse_for(&bytes, &lookup, self.assets.game_profile())?;
            maps.insert(name, bytes);
        }
        let automap = required(files, AUTOMAP_FILE)?;
        if i64::try_from(automap.len()).ok() != Some(i64::from(save.automap_length)) {
            return Err(WorldError::Invalid(
                "AUTOMAP.SAV length differs from the recorded length".into(),
            ));
        }
        let automap = if tables.is_some() {
            AutomapDb::parse_fallout2(automap)?
        } else {
            AutomapDb::parse(automap)?
        };
        // Restore loads the slot's current map first (SPEC-014 §3.35): its
        // name must be usable and its stream present before any state is
        // reset. SPEC-008 §3.10: the name is uppercased and opened like any
        // map name, a `.MAP` name through its saved copy first.
        let map_file = save_map_file(&save);
        let probe = crate::persistence::saved_probe(&map_file).unwrap_or_else(|| map_file.clone());
        let present = maps.contains_key(&probe)
            || self.assets.available(format!("maps/{map_file}").as_bytes());
        if map_file.is_empty() || map_file.contains(['/', '\\']) || !present {
            return Err(WorldError::Invalid(format!(
                "save names no loadable map ({map_file:?})"
            )));
        }
        let sfall = self.read_sfall_sidecar(files)?;
        // The `enhanced` sidecar, read (and validated) under Enhanced only;
        // a slot without one has no companion settings or opened doors.
        // Its `[sleeping]` table (SPEC-024a Revision 11 §7.8) is read under
        // any preset.
        let sidecar = match files.read_file(crate::companion::SIDECAR)? {
            Some(bytes) => Some(String::from_utf8(bytes).map_err(|_| {
                WorldError::Invalid(format!("{} is not text", crate::companion::SIDECAR))
            })?),
            None => None,
        };
        let (distances, enhanced) = match &sidecar {
            Some(text) if self.preset() == crate::EnginePreset::Enhanced => (
                crate::companion::parse_sidecar(text).map_err(WorldError::Invalid)?,
                crate::doors::EnhancedState {
                    opened_doors: crate::doors::parse_table(text).map_err(WorldError::Invalid)?,
                },
            ),
            _ => Default::default(),
        };
        let sleepers = match &sidecar {
            Some(text) => crate::sleep::parse_table(text).map_err(WorldError::Invalid)?,
            None => Default::default(),
        };
        // SPEC-024a Revision 12 §7.9: the `[objective_markers]` table, read
        // under any preset.
        let markers = match &sidecar {
            Some(text) => crate::markers::parse_table(text).map_err(WorldError::Invalid)?,
            None => Default::default(),
        };
        self.install_sfall = sfall;
        let applied = match tables {
            Some(tables) => self.apply_fallout2_save(save, maps, automap, tables),
            None => self.apply_save(save, maps, automap),
        };
        self.install_sfall = None;
        applied?;
        self.sfall_restored();
        self.world.companion_distance = distances;
        self.world.enhanced = enhanced;
        self.world.sleepers = sleepers;
        self.world.restamp_sleepers();
        self.world.markers = markers;
        Ok(())
    }
    /// SPEC-018 §7: restore a validated Fallout 2 slot: its world state is
    /// installed before the current map loads (whose number and flags it
    /// drives), then the saved position, the kill types 15-18 and the party
    /// records; the gate notice follows a successful load.
    pub fn apply_fallout2_save(
        &mut self,
        mut save: SaveGame,
        maps: BTreeMap<String, Vec<u8>>,
        automap: AutomapDb,
        tables: std::sync::Arc<crate::fallout2::Fallout2Tables>,
    ) -> Result<(), WorldError> {
        let payload = save
            .fallout2
            .take()
            .ok_or_else(|| WorldError::Invalid("not a Fallout 2 save".into()))?;
        let mut notes = Vec::new();
        let state = crate::fallout2::Fallout2World::restore(
            tables,
            &payload.world_map,
            payload.movies,
            &mut notes,
        );
        let position = state.position;
        // The member records follow the saved identifiers, in order.
        let party: Vec<u32> = save.party.iter().map(|id| *id as u32).collect();
        self.install_fallout2 = Some(Box::new(state));
        let result = self.apply_save(save, maps, automap);
        self.install_fallout2 = None;
        result?;
        let state = self
            .world
            .fallout2
            .as_deref_mut()
            .ok_or_else(|| WorldError::Invalid("Fallout 2 state was not installed".into()))?;
        state.position = position;
        state.kills = payload.kills;
        state.control.clear();
        for (id, record) in party.iter().zip(&payload.records) {
            let record = crate::fallout2::Fallout2World::sanitize(*record, &mut notes);
            if record.record != -1 {
                state.control.insert(*id, record);
            }
        }
        state.retained = payload
            .retained
            .iter()
            .map(|(id, record)| {
                (
                    *id as u32,
                    crate::fallout2::Fallout2World::sanitize(*record, &mut notes),
                )
            })
            .collect();
        for note in notes {
            self.world.diagnostic(note);
        }
        self.fallout2_notice();
        Ok(())
    }
    /// Reset like a new game, keeping rules and generator state (the random
    /// component has no bytes and is not restored, so the fresh world's
    /// startup diagnostic draws are skipped). Returns the session it
    /// replaced.
    fn reset_game(&mut self) -> Result<LiveSession, WorldError> {
        let sheet = self.world.player_sheet().cloned().unwrap_or_default();
        let mut world = WorldState::fresh(sheet, 1)?;
        world.rules = self.world.rules.clone();
        world.rng = self.world.rng.clone();
        // The head updater's idle state lasts the whole program run.
        world.dialogue.idle = self.world.dialogue.idle;
        // The SPEC-009 §3.1 packet table and taunt catalog come from game
        // initialization, not from the game, so they outlive a reset (the
        // catalog with its language-filter state).
        let ai = &self.world.ai;
        world.ai.packets = ai.packets.clone();
        world.ai.messages = ai.messages.clone();
        world.ai.filtered = ai.filtered;
        world.ai.filter_state = ai.filter_state;
        // The `fallout.cfg` preferences the world reads belong to the
        // program run as well: a load restores only the save's own words.
        world.combat_speed = self.world.combat_speed;
        world.player_speedup = self.world.player_speedup;
        world.target_highlight = self.world.target_highlight;
        world.verbose_combat_messages = self.world.verbose_combat_messages;
        // SPEC-018 §7: a Fallout 2 load installs its restored state here,
        // before the current map loads.
        world.fallout2 = self.install_fallout2.take();
        // SPEC-024b §5.3: a load replaces the store whole, and a reset that
        // is not a load keeps it.
        world.sfall = self
            .install_sfall
            .take()
            .or_else(|| self.world.sfall.clone());
        let mut library = LibraryState::default();
        copy_library(&self.library, &mut library);
        let fields = self.host_fields();
        let sfall_names = self.promoted().map(|promoted| promoted.names.clone());
        for program in self.programs.keys() {
            self.library.cleanup(*program);
        }
        // SPEC-005 §2.2: a full game reset clears the whole exported-variable
        // registry, all owners.
        let milliseconds = self.registry.milliseconds;
        let registry = std::mem::take(&mut self.registry);
        self.registry.milliseconds = milliseconds;
        let programs = std::mem::take(&mut self.programs);
        self.clear_program_bindings();
        self.motions.clear();
        self.building_animation = None;
        self.pending_dialogue = None;
        Ok(LiveSession {
            world: std::mem::replace(&mut self.world, world),
            programs,
            registry,
            library,
            calls: self.calls.len(),
            sfall_names,
            fields,
        })
    }
    /// Put `live` back after a failed restore.
    fn roll_back(&mut self, live: LiveSession) {
        self.clear_program_bindings();
        self.world = live.world;
        self.programs = live.programs;
        self.registry = live.registry;
        copy_library(&live.library, &mut self.library);
        self.calls.truncate(live.calls);
        self.restore_host_fields(live.fields);
        if let (Some(promoted), Some(names)) = (self.promoted(), live.sfall_names) {
            promoted.names = names;
        }
    }
    /// Reset the game and run `restore`. When it fails, the session from
    /// before the reset comes back whole, so a failed load changes nothing:
    /// the world (generator, effects and trace included), the programs, the
    /// registry, the library and the host's own fields.
    ///
    /// This is what makes a load safe, not [`Self::check_restorable`]. Map
    /// scripts run inside the restore and can trip any limit, so no check
    /// before the reset could cover it all, and moving the old session aside
    /// costs nothing the reset was not already doing.
    ///
    /// Not given back: what the restore's scripts did to the assets
    /// (prototypes, virtual files), told an observer or wrote to a combat
    /// trace; the sfall hook programs and the host's other sfall state (only
    /// `set_scr_name`'s names return); and the program and window IDs spent.
    /// The dialogue resume lists and saved presentation are private to
    /// `host`, so a dialogue open at a failed load does not resume.
    fn with_rollback(
        &mut self,
        restore: impl FnOnce(&mut Self) -> Result<(), WorldError>,
    ) -> Result<(), WorldError> {
        let live = self.reset_game()?;
        let restored = restore(self);
        if restored.is_err() {
            self.roll_back(live);
        }
        restored
    }
    /// SPEC-008 §3.3 safe rule: what would fail the restore once the reset
    /// has replaced the world, checked while nothing has changed yet, so that
    /// a bad slot runs no script. The saved events go through a queue of
    /// their own, which refuses what the restored one would. The map is read
    /// as [`load_map`](Self::load_map) will read it after the reset, from the
    /// save's own working set and not the live one, and its entry hex must
    /// pass SPEC-014 §3.29.
    fn check_restorable(
        &self,
        save: &SaveGame,
        maps: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), WorldError> {
        let mut queue = TimedQueue::default();
        for record in &save.queue {
            queue.insert(u64::from(record.due), 0, 0, event_kind(record)?)?;
        }
        let path = format!("maps/{}", save_map_file(save));
        let (map, ..) = self.read_map_in(maps, &path)?;
        let entry = map.header.entry_hex;
        if !crate::ui::cursor::inside_border(entry) {
            return Err(crate::host::entry_outside_border(entry));
        }
        Ok(())
    }
    /// Restore in the reference order: reset and install the game tick,
    /// campaign snapshot A, the companion working set, then the current area
    /// map **before** the player, queue, world-map, and later components.
    /// Snapshot B is consumed but ignored. Finalization restores the header's
    /// player name and requests combat continuation when it was active. A
    /// failed restore leaves the live session ([`Self::with_rollback`]).
    pub fn apply_save(
        &mut self,
        save: SaveGame,
        maps: BTreeMap<String, Vec<u8>>,
        automap: AutomapDb,
    ) -> Result<(), WorldError> {
        self.check_restorable(&save, &maps)?;
        self.with_rollback(|host| host.restore_save(save, maps, automap))
    }
    /// Everything [`Self::apply_save`] does after the reset.
    fn restore_save(
        &mut self,
        save: SaveGame,
        maps: BTreeMap<String, Vec<u8>>,
        automap: AutomapDb,
    ) -> Result<(), WorldError> {
        self.world.clock.set(u64::from(save.header.game_ticks));
        self.world.gvars = Some(save.campaign.clone());
        self.world.persistence.campaign_status = save.campaign_status;
        self.world.persistence.maps = maps;
        self.world.persistence.automap = automap;
        // Installed before the map load as well, so temporary objects created
        // during map entry cannot take saved inventory identities.
        // The saved counter can sit at or below an item the player holds, which
        // comes back later than the map's own objects: keep its id free.
        let reserved = highest_id(&save.player).saturating_add(1);
        self.world
            .set_next_object_id((save.next_item_id.max(1) as u32).max(reserved));
        let map_file = save_map_file(&save);
        self.load_map(&format!("maps/{map_file}"))?;
        self.restore_player(&save)?;
        // SPEC-018 §6.5 (Revision 3): a Fallout 2 player record's locals.
        let player_locals = self
            .world
            .fallout2
            .is_some()
            .then(|| self.assets.local_count(crate::world::PLAYER_SCRIPT_FILE));
        let world = &mut self.world;
        // SPEC-014 §3.44 / §3.36: the restored player record is a placement
        // on its hex: it is reinserted there, and the roof tracking moves
        // from the entrance square to the player's square.
        let player = world.player;
        world.reinsert(player);
        // SPEC-006 §3.5: the player record sets the last attacker again.
        world.resolve_last_attacker(player);
        if let Some(hex) = save.player.hex {
            world.place_player_roof(hex, save.player.elevation);
        }
        world.set_view_center(save.viewport);
        world.elevation = save.player.elevation;
        world.sneak_working = save.sneak_working != 0;
        world.kills = save.kills;
        world.persistence.automap_flags = save.automap_flags;
        world.persistence.preferences = save.preferences;
        world.difficulty = save.preferences[0] as i32;
        world.combat_difficulty = Some(save.preferences[1] as i32);
        world.violence = Some(save.preferences[2] as i32);
        world.running_burning = save.preferences[4] as i32;
        world.ai.combat_taunts = Some(save.preferences[6] as i32);
        world.ai.language_filter = Some(save.preferences[7] as i32);
        world.world_map = WorldMap::from_saved(save.world_map.clone());
        world.persistence.movies = save.movies;
        world.persistence.skill_uses = save.skill_uses;
        world.persistence.interface = save.interface;
        world.ui_disabled = save.interface[0] == 0;
        world.active_hand = save.interface[2];
        world.set_next_object_id(save.next_item_id.max(1) as u32);
        world.queue = Default::default();
        // SPEC-008 §2.6: an identifier that matches no object leaves the
        // event without an owner.
        for record in &save.queue {
            let kind = event_kind(record)?;
            let object = match record.owner {
                -2 => 0,
                id => world.reference_for_id(id as u32).unwrap_or_else(|| {
                    world.diagnostic(format!(
                        "timed event owner {id} is not on the restored map; restored without an owner"
                    ));
                    0
                }),
            };
            world.queue.insert(u64::from(record.due), 0, object, kind)?;
        }
        world.party.clear();
        for id in &save.party {
            match world.reference_for_id(*id as u32) {
                Some(member) => {
                    world.party.insert(member);
                }
                None => world.diagnostic(format!("party member {id} is not on the restored map")),
            }
        }
        // SPEC-006 §3.5: the saved player record (with its action code) is
        // not restored; the player gets a newly created one, and the saved
        // party list's records get both marks again.
        let saved_script = save.player.script_id;
        world.replace_player_script(saved_script, player_locals)?;
        world.set_party_marks(true);
        // No AI state refers to objects from before the load.
        self.world.ai.snapshot.clear();
        self.world.ai.callbacks.clear();
        self.world.ai.requested = None;
        if save.combat.state & state::ACTIVE != 0 {
            self.resume_combat(&save.combat);
        }
        if let Err(error) = self.reevaluate_language_filter() {
            self.world.diagnostic(format!("language filter: {error}"));
        }
        if let Some(sheet) = self.world.player_sheet_mut() {
            sheet.name = text(&save.header.name).to_vec();
        }
        let name = text(&save.header.name).to_vec();
        if let Some(player) = self.world.get_mut(self.world.player) {
            player.name = name;
        }
        self.world.rebuild_lighting();
        // SPEC-005 §3.8: the gender update ends the load.
        self.update_player_gender();
        Ok(())
    }
    /// Components 1, 5, 6, 8, 10, 13, 16, 19: the player object tree and
    /// inventory, combat identity, statistics, and progression.
    fn restore_player(&mut self, save: &SaveGame) -> Result<(), WorldError> {
        let player = self.world.player;
        let held: Vec<_> = self
            .world
            .get(player)
            .map(|o| o.inventory.iter().map(|(child, _)| *child).collect())
            .unwrap_or_default();
        for child in held {
            self.world.erase(child);
        }
        let mut tree = save.player.clone();
        let inventory = std::mem::take(&mut tree.inventory);
        let (hp, poison, radiation) = match &tree.state {
            ObjectState::Critter(state) => (state.hp, state.poison, state.radiation),
            ObjectState::Other { .. } => (0, 0, 0),
        };
        let object = self
            .world
            .get_mut(player)
            .ok_or_else(|| WorldError::Invalid("restore requires a player object".into()))?;
        object.raw = MapObject {
            combat_id: save.player_combat_id,
            owner: None,
            ..tree
        };
        object.inventory.clear();
        let sheet = object
            .character
            .as_mut()
            .ok_or_else(|| WorldError::Invalid("restore requires a player sheet".into()))?;
        let stats = &save.stats;
        sheet.flags = stats.flags;
        sheet.base = stats.base;
        sheet.bonus = stats.bonus;
        sheet.invested = stats.skills;
        sheet.body = stats.body;
        sheet.experience_reward = stats.experience;
        sheet.kill_category = stats.kill_category;
        sheet.tags = save.tags;
        sheet.traits = save.traits;
        // Ranks only: stored bonus words already include perk effects.
        sheet.perks.clear();
        for (perk, rank) in Perk::ALL.into_iter().zip(save.perks) {
            if rank > 0 {
                sheet.perks.insert(perk, rank as u32);
            }
        }
        [
            sheet.unspent_skills,
            sheet.level,
            sheet.experience,
            sheet.reputation,
            sheet.karma,
        ] = save.progression;
        sheet.reconciled_level = save.reconciled_level;
        sheet.pending_perk = save.pending_perk != 0;
        sheet.current_hp = hp;
        sheet.poison = poison;
        sheet.radiation = radiation;
        for entry in inventory {
            let child = self
                .world
                .import_object(entry.object, Some(player), &self.assets)?;
            if let Some(object) = self.world.get_mut(player) {
                object.inventory.push((child, entry.quantity as i32));
            }
        }
        Ok(())
    }
    /// Finalization's combat continuation: the saved list resolves through
    /// combat identities on the restored map, and the player's turn resumes
    /// without an AP refill.
    fn resume_combat(&mut self, saved: &CombatSave) {
        let world = &mut self.world;
        let mut list = Vec::new();
        for id in &saved.list {
            let found = world
                .iter()
                .find(|(_, o)| o.owner.is_none() && o.raw.hex.is_some() && o.raw.combat_id == *id)
                .map(|(reference, _)| reference);
            match found {
                Some(reference) => list.push(reference),
                None => world.diagnostic(format!("combatant {id} is not on the restored map")),
            }
        }
        let active = usize::try_from(saved.combatants)
            .unwrap_or(0)
            .min(list.len());
        let cursor = list.iter().position(|r| *r == world.player).unwrap_or(0);
        let elevation = world
            .get(world.player)
            .map_or(world.elevation, |o| o.raw.elevation);
        world.combat_state = CombatState {
            flags: saved.state,
            list,
            active,
            elevation,
            round: 1,
            cursor,
            resumed: true,
            highlight: world.target_highlight,
            ..CombatState::default()
        };
        // SPEC-009 §3.2 (improved): rebuild the snapshot from the restored
        // list, in its restored order.
        world.ai.snapshot = world.combat_state.list.clone();
        world.combat = true;
        world.free_movement = saved.free_movement;
        world.combat_experience = saved.experience;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CharacterSheet,
        assets::VfsWorldAssets,
        fixture_state as fixture,
        test_support::dir_assets,
        world::{ScriptEvent, ScriptRequest},
    };
    use std::path::Path;
    use vault_formats::{
        MapFile,
        map::{InventoryEntry, MapScript, ScriptBlock},
        pro::Category,
    };
    use vault_vm::{ExternalValue, VmHost};

    type Host = WorldHost<VfsWorldAssets>;

    /// A host on the synthetic map with a save of that moment, then moved
    /// on, so that a load which touched anything would show.
    fn saved_host(dir: &Path) -> (Host, SaveGame) {
        fixture::write_corpus(dir);
        // Miscellaneous PID 4, what a revisit turns a corpse into.
        std::fs::write(
            dir.join("proto/misc/misc.lst"),
            b"synthetic.pro\nsynthetic.pro\nsynthetic.pro\nremains.pro\n",
        )
        .unwrap();
        let mut remains = fixture::world::prototype(5, 0);
        fixture::world::word(&mut remains, 0, 0x0500_0004);
        std::fs::write(dir.join("proto/misc/remains.pro"), remains).unwrap();
        let map = fixture::interactive_map();
        std::fs::write(dir.join("maps/synth.map"), &map).unwrap();
        std::fs::write(dir.join("maps/broken.map"), &map[..map.len() / 2]).unwrap();
        let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
        let mut host = WorldHost::new(world, dir_assets(dir));
        host.load_campaign().unwrap();
        host.load_map("maps/synth.map").unwrap();
        let save = host.build_save(&SaveInfo::default()).unwrap();
        host.world.clock.set(save_tick(&save) + 77);
        host.world.gvars.as_mut().unwrap()[0] += 1;
        host.world.diagnostic("live");
        assert!(
            !host.programs.is_empty(),
            "the session has programs to lose"
        );
        host.world
            .queue
            .insert(save_tick(&save), 5, 0, EventKind::Poison)
            .unwrap();
        host.library.font = 3;
        host.library.keys.insert(65, (1, 2));
        host.callbacks.push_back((1, 2));
        host.registry.milliseconds = 11;
        host.last_music = Some("live".into());
        (host, save)
    }
    fn save_tick(save: &SaveGame) -> u64 {
        u64::from(save.header.game_ticks)
    }
    /// What a reset or a partial restore would change.
    fn fingerprint(host: &Host) -> impl PartialEq + std::fmt::Debug + use<> {
        let world = &host.world;
        (
            world.state_hash(),
            world.clock.ticks,
            world.gvars.clone(),
            world.player,
            world.current_map_name(),
            world.persistence.maps.clone(),
            world.persistence.automap.clone(),
            world.effects.len(),
            world.trace.len(),
            host.programs.keys().copied().collect::<Vec<_>>(),
            world.queue.events().cloned().collect::<Vec<_>>(),
        )
    }
    /// What lives on the host, beside the world.
    fn host_parts(host: &Host) -> impl PartialEq + std::fmt::Debug + use<> {
        let library = &host.library;
        (
            (library.font, library.keys.clone(), host.callbacks.clone()),
            host.registry.milliseconds,
            host.calls.len(),
            host.last_music.clone(),
            // Each program still answers for its script.
            host.programs
                .values()
                .map(|vm| (vm.id, host.sid(vm)))
                .collect::<Vec<_>>(),
        )
    }
    fn assert_refused(host: &mut Host, save: SaveGame, maps: BTreeMap<String, Vec<u8>>) -> String {
        let before = (fingerprint(host), host_parts(host));
        let automap = host.world.persistence.automap.clone();
        let error = host.apply_save(save, maps, automap).unwrap_err();
        assert_eq!(
            (fingerprint(host), host_parts(host)),
            before,
            "after {error}"
        );
        error.to_string()
    }
    /// `save` with its current map rewritten by `edit`: the set a load gets.
    fn edited_maps(
        host: &Host,
        save: &SaveGame,
        edit: impl FnOnce(&mut MapFile),
    ) -> BTreeMap<String, Vec<u8>> {
        let mut maps = host.world.persistence.maps.clone();
        let name = save_map_file(save);
        let lookup = |pid| host.prototype_info(pid);
        let game = host.assets.game_profile();
        let mut map = MapFile::parse_for(&maps[&name], &lookup, game).unwrap();
        edit(&mut map);
        maps.insert(name, map.write().unwrap());
        maps
    }
    /// A root object of `map` of `category`, without its script.
    fn plain_object(map: &MapFile, category: Category) -> MapObject {
        let mut object = map.objects.elevations[0]
            .iter()
            .find(|object| Category::from_pid(object.pid).ok() == Some(category))
            .unwrap()
            .clone();
        object.script_id = -1;
        object
    }
    /// Fills `map` so that loading it, the player included, makes `objects`.
    fn crowd(map: &mut MapFile, objects: usize) {
        let item = plain_object(map, Category::Item);
        let room = objects - 1 - map.objects.total;
        map.objects.elevations[0].extend(std::iter::repeat_n(item, room));
        for (id, object) in map.objects.elevations[0].iter_mut().enumerate() {
            object.id = 1000 + id as u32;
        }
        map.objects.total = objects - 1;
    }
    /// `damage` runs in a reset game and fails: nothing of it may stay.
    fn assert_rolled_back(
        host: &mut Host,
        damage: impl FnOnce(&mut Host) -> Result<(), WorldError>,
    ) -> String {
        let before = (fingerprint(host), host_parts(host));
        let error = host.with_rollback(damage).unwrap_err().to_string();
        assert_eq!(
            (fingerprint(host), host_parts(host)),
            before,
            "after {error}"
        );
        error
    }

    #[test]
    fn spec008_a_load_that_cannot_open_its_map_leaves_the_live_world() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, save) = saved_host(dir.path());
        let maps = host.world.persistence.maps.clone();
        let name = save_map_file(&save);
        assert!(maps.contains_key(&name), "{name} in {:?}", maps.keys());

        // A truncated saved copy.
        let mut cut = maps.clone();
        let bytes = cut.get_mut(&name).unwrap();
        bytes.truncate(bytes.len() - 4);
        assert_refused(&mut host, save.clone(), cut);

        // No saved copy in the save's own set: the live set still has one,
        // which must not stand in for it.
        let mut without = maps.clone();
        without.remove(&name);
        assert_refused(&mut host, save.clone(), without);

        // A base map that exists but does not parse, and one that is absent.
        for base in [b"BROKEN.MAP".as_slice(), b"ABSENT.MAP"] {
            let mut other = save.clone();
            other.header.map_file = fixed(base);
            assert_refused(&mut host, other, maps.clone());
        }

        // SPEC-014 §3.29: a parsed map whose entry fails the load.
        let mut outside = maps.clone();
        fixture::world::word(outside.get_mut(&name).unwrap(), 0x14, 30 * 200 + 100);
        assert_refused(&mut host, save.clone(), outside);

        // The load still works, and it is the reset that replaces the world.
        let automap = host.world.persistence.automap.clone();
        let tick = save_tick(&save);
        host.apply_save(save, maps, automap).unwrap();
        assert_eq!(host.world.clock.ticks, tick);
    }
    #[test]
    fn spec008_a_timed_event_without_its_payload_is_refused_before_the_reset() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, mut save) = saved_host(dir.path());
        save.queue.push(QueueRecord {
            due: 0,
            kind: 3,
            owner: -2,
            payload: QueuePayload::None,
        });
        let maps = host.world.persistence.maps.clone();
        assert_refused(&mut host, save, maps);
    }
    #[test]
    fn spec008_a_queue_past_its_limit_is_refused_before_the_reset() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, mut save) = saved_host(dir.path());
        let maps = host.world.persistence.maps.clone();
        let event = QueueRecord {
            due: 0,
            kind: 1,
            owner: -2,
            payload: QueuePayload::None,
        };
        save.queue = vec![event; 100_001];
        let error = assert_refused(&mut host, save.clone(), maps.clone());
        assert!(error.contains("queue limit"), "{error}");

        // The queue's own limit, to the event.
        save.queue.pop();
        let automap = host.world.persistence.automap.clone();
        host.apply_save(save, maps, automap).unwrap();
        assert_eq!(host.world.queue.events().count(), 100_000);
    }
    /// The parser caps a map and a player tree at 100,000 objects each, so
    /// only the two together reach the world's limit.
    #[test]
    fn spec008_a_failure_past_the_object_limit_rolls_back() {
        const MAP_LIMIT: usize = 100_000;
        let dir = tempfile::tempdir().unwrap();
        let (mut host, mut save) = saved_host(dir.path());
        let mut item = None;
        let maps = edited_maps(&host, &save, |map| {
            item = Some(plain_object(map, Category::Item));
            crowd(map, MAP_LIMIT + 1);
        });
        let entry = InventoryEntry {
            quantity: 1,
            object: item.unwrap(),
        };
        save.player.inventory = vec![entry; MAP_LIMIT];
        let error = assert_refused(&mut host, save, maps);
        assert!(error.contains("object limit"), "{error}");
    }
    /// SPEC-014 §3.35: a saved corpse holding an entry of no units parses,
    /// and the revisit that drops its inventory cannot remove that entry.
    #[test]
    fn spec008_a_failure_in_the_revisit_rules_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, mut save) = saved_host(dir.path());
        let maps = edited_maps(&host, &save, |map| {
            let mut corpse = plain_object(map, Category::Critter);
            if let ObjectState::Critter(state) = &mut corpse.state {
                state.hp = 0;
            }
            corpse.id = 900;
            corpse.inventory_capacity = 1;
            corpse.inventory.push(InventoryEntry {
                quantity: 0,
                object: plain_object(map, Category::Item),
            });
            map.objects.elevations[0].push(corpse);
            map.objects.total += 2;
        });
        save.header.game_ticks += 145 * 36_000;
        let error = assert_refused(&mut host, save, maps);
        assert!(error.contains("nonpositive removal"), "{error}");
    }
    /// A map's update broadcast asks every record, so 10,000 records and the
    /// player's pass the request limit inside `map_update`.
    #[test]
    fn spec008_a_failure_past_the_request_limit_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, save) = saved_host(dir.path());
        let maps = edited_maps(&host, &save, |map| {
            let mut record = map.scripts[4].active().next().unwrap().clone();
            record.file_index = 9999;
            record.object_id = -1;
            record.local_base = -1;
            record.local_count = 0;
            record.stored_local_count = 0;
            let slots: Vec<_> = (2..10_002)
                .map(|number| MapScript {
                    id: (4 << 24) | number,
                    ..record.clone()
                })
                .collect();
            map.scripts[4].declared_count += slots.len();
            map.scripts[4].blocks.push(ScriptBlock {
                active: slots.len(),
                slots,
            });
        });
        let error = assert_refused(&mut host, save, maps);
        assert!(error.contains("request limit"), "{error}");
    }
    /// A stage that no map's data reaches fails here by a limit filled in by
    /// hand, inside a restore that has run to the end.
    #[test]
    fn spec008_every_later_restore_stage_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, save) = saved_host(dir.path());
        let maps = host.world.persistence.maps.clone();
        let automap = host.world.persistence.automap.clone();
        let restored = |host: &mut Host| {
            host.restore_save(save.clone(), maps.clone(), automap.clone())?;
            assert_eq!(host.world.clock.ticks, save_tick(&save));
            assert!(host.library.keys.is_empty(), "the reset cleaned it up");
            host.library.font = 9;
            host.callbacks.push_back((9, 9));
            host.registry.milliseconds = 99;
            host.last_music = Some("failed".into());
            Ok::<_, WorldError>(())
        };

        let error = assert_rolled_back(&mut host, |host| {
            restored(host)?;
            let record = host.world.scripts.values().next().unwrap().clone();
            for number in 1..=100_000 {
                let id = (1 << 24) | number;
                let copy = crate::world::ScriptInstance {
                    id,
                    ..record.clone()
                };
                host.world.scripts.insert(id, copy);
            }
            host.world.replace_player_script(-1, None).map(|_| ())
        });
        assert!(error.contains("script limit"), "{error}");

        let error = assert_rolled_back(&mut host, |host| {
            restored(host)?;
            for _ in host.world.queue.events().count()..100_000 {
                host.world.queue.insert(0, 0, 0, EventKind::Poison)?;
            }
            host.world.enqueue_map_timers()
        });
        assert!(error.contains("queue limit"), "{error}");

        let error = assert_rolled_back(&mut host, |host| {
            restored(host)?;
            let prototype = host.assets.prototype(0x0100_0001)?;
            let member = host.world.spawn(prototype, 20500, 0)?;
            host.world.party.insert(member);
            let player = host.world.player;
            host.world.get_mut(player).unwrap().raw.elevation = 3;
            host.world.place_party()
        });
        assert!(error.contains("movement destination"), "{error}");

        let error = assert_rolled_back(&mut host, |host| {
            restored(host)?;
            let script = host.world.script_ids()[0];
            for _ in 0..10_001 {
                host.world.requests.push_back(ScriptRequest {
                    script,
                    event: ScriptEvent::MapUpdate,
                    source: 0,
                    target: 0,
                    fixed: 0,
                    action: -1,
                    only_present: true,
                });
            }
            host.drain_requests()
        });
        assert!(error.contains("request limit"), "{error}");

        let error = assert_rolled_back(&mut host, |host| {
            restored(host)?;
            host.load_map("maps/absent.map")
        });
        assert!(error.contains("absent"), "{error}");
    }
    #[test]
    fn spec008_a_rolled_back_session_goes_on_as_if_nothing_was_tried() {
        let dir = tempfile::tempdir().unwrap();
        let (mut host, save) = saved_host(dir.path());
        let owner = host.programs.keys().copied().next().unwrap();
        host.registry.register_program(owner, b"live.int");
        host.registry.export_variable(owner, b"kept").unwrap();
        let maps = host.world.persistence.maps.clone();
        let automap = host.world.persistence.automap.clone();

        assert_rolled_back(&mut host, |host| {
            host.restore_save(save.clone(), maps.clone(), automap.clone())?;
            host.registry.export_variable(1, b"failed").unwrap();
            Err(WorldError::Arithmetic)
        });

        // The exports came back, and the failed load's went with it.
        assert!(matches!(
            host.registry.fetch_variable(b"kept"),
            Ok(ExternalValue::Value(_))
        ));
        assert!(host.registry.fetch_variable(b"failed").is_err());
        // The programs still run: nothing asks for a first request again.
        let bound = host.programs.len();
        host.map_update().unwrap();
        assert_eq!(host.programs.len(), bound);

        // A later good load is the load it would have been, and it clears
        // the registry as ever while keeping the host's clock.
        let expected = {
            let dir = tempfile::tempdir().unwrap();
            let (mut other, save) = saved_host(dir.path());
            let (maps, automap) = (
                other.world.persistence.maps.clone(),
                other.world.persistence.automap.clone(),
            );
            other.map_update().unwrap();
            other.apply_save(save, maps, automap).unwrap();
            other.world.state_hash()
        };
        host.apply_save(save, maps, automap).unwrap();
        assert_eq!(host.world.state_hash(), expected);
        assert_eq!(host.registry.milliseconds, 11);
        assert!(host.registry.fetch_variable(b"kept").is_err());
    }
    #[test]
    fn spec024b_a_rolled_back_load_keeps_the_sfall_store_and_names() {
        use vault_vm::sfall_arrays::{ArrayStore, Storage};
        fn store<A: WorldAssets>(host: &mut WorldHost<A>) -> &mut ArrayStore {
            &mut host.world.sfall.as_deref_mut().unwrap().arrays
        }
        let (mut host, me) = crate::spec024_tests::sfall_host();
        let kept = store(&mut host).create(3, 0, Storage::Permanent);
        host.promoted().unwrap().names.insert(me, b"own".to_vec());

        // A load: the slot's own store is what the restore sees.
        host.install_sfall = Some(Box::default());
        host.with_rollback(|host| {
            assert!(store(host).is_empty());
            store(host).create(5, 0, Storage::Permanent);
            Err(WorldError::Arithmetic)
        })
        .unwrap_err();
        assert_eq!(store(&mut host).len(kept), 3);
        assert_eq!(store(&mut host).total_elements(), 3);
        assert!(host.install_sfall.is_none());
        assert_eq!(host.promoted().unwrap().names[&me], b"own");

        // A reset that is no load keeps the store for the restore, a copy.
        host.with_rollback(|host| {
            store(host).free(kept);
            Err(WorldError::Arithmetic)
        })
        .unwrap_err();
        assert_eq!(store(&mut host).len(kept), 3);
    }
}
