//! SPEC-024a Revision 11 §7.8: sleeping critters. A manifest mod puts a
//! non-player critter to sleep with `mod_set_sleeping` and reads the state
//! with `mod_is_sleeping`. A sleeper lies on the fall-back animation's last
//! frame, perceives nothing, starts and joins no combat (SPEC-009
//! R1-rev5), gives the attacker the knocked-out to-hit bonus (SPEC-007 R1-rev12),
//! gives the thief the knocked-down steal bonus and is never looted by a
//! click (SPEC-013 R1-rev11), and wakes when damaged, when combat starts
//! within [`WAKE_DISTANCE`] hexes of a combatant, or when a script wakes
//! it. Death clears the state.
//!
//! The state is a set of stable keys (the map's working `.SAV` name, the
//! object identifier and the PID, as [`crate::doors::DoorKey`]), so it
//! survives map changes and is saved as the `[sleeping]` table of the
//! slot's `VAULTENG.TOML` sidecar; `SAVE.DAT` and the working `.SAV` files
//! never change. It reaches `state_hash` as SPEC-021 Revision 8's optional
//! `SLEP` part, written only when a critter on the loaded map sleeps.
use crate::{
    ObjectRef, WorldHost, WorldState,
    assets::WorldAssets,
    choreography::Frames,
    critical::effect,
    doors::DoorKey,
    host_sfall::SfallValue,
    motion::{Motion, MotionSequence, Play},
    world::{ScriptEvent, WorldObject},
};
use std::collections::BTreeSet;
use vault_formats::{Fid, HexGrid, pro::Category};

/// SPEC-024a Revision 11: `mod_set_sleeping(critter, on)`.
pub const MOD_SET_SLEEPING: u16 = 0x830f;
/// SPEC-024a Revision 11: `mod_is_sleeping(critter)`.
pub const MOD_IS_SLEEPING: u16 = 0x8310;
/// SPEC-009 R1-rev5: a sleeper within this many hexes of a combatant
/// wakes when combat starts.
pub const WAKE_DISTANCE: i32 = 8;
/// The sidecar table of the sleepers.
pub const TABLE: &str = "sleeping";
/// SPEC-007 §2.2: the fall back (`ba`), which a sleeper lies on.
pub const FALL_BACK: u8 = 20;
/// SPEC-007 §2.2: back to standing (`cj`), the stand-up after a fall back.
pub const BACK_UP: u8 = 37;
const STAND: u8 = 0;

/// The sleepers of this game, by stable key.
pub type Sleepers = BTreeSet<DoorKey>;

/// The sidecar's `[sleeping]` table, one `"<map>:<object id>" = <PID>`
/// line per sleeper; nothing when there are none.
pub fn write_table(sleepers: &Sleepers) -> String {
    crate::doors::write_keys(TABLE, sleepers)
}
/// The sleepers a sidecar's `[sleeping]` table records.
pub fn parse_table(text: &str) -> Result<Sleepers, String> {
    crate::doors::parse_keys(TABLE, text)
}

impl WorldState {
    /// The stable key of a placed critter on the current map.
    fn sleep_key_of(&self, object: &WorldObject) -> DoorKey {
        DoorKey {
            map: self.current_map_name().unwrap_or_default(),
            id: object.raw.id,
            pid: object.raw.pid,
        }
    }
    /// The stable key a sleeper of the loaded map is kept under.
    pub fn sleep_key(&self, critter: ObjectRef) -> Option<DoorKey> {
        let object = self.get(critter)?;
        Some(self.sleep_key_of(object))
    }
    /// Whether `critter` is sleeping. Free when nothing sleeps.
    pub fn is_sleeping(&self, critter: ObjectRef) -> bool {
        !self.sleepers.is_empty()
            && self
                .sleep_key(critter)
                .is_some_and(|key| self.sleepers.contains(&key))
            && !self.is_dead(critter)
    }
    /// Whether `critter`'s key is in the set, dead or not: the raw mark
    /// death clears.
    pub(crate) fn sleep_marked(&self, critter: ObjectRef) -> bool {
        !self.sleepers.is_empty()
            && self
                .sleep_key(critter)
                .is_some_and(|key| self.sleepers.contains(&key))
    }
    /// [`Self::is_sleeping`] for an object already in hand.
    pub(crate) fn object_sleeping(&self, object: &WorldObject) -> bool {
        !self.sleepers.is_empty() && self.sleepers.contains(&self.sleep_key_of(object))
    }
    /// Death clears the state at once, with no animation (§7.8 item 4).
    pub(crate) fn clear_sleeping(&mut self, critter: ObjectRef) {
        if let Some(key) = self
            .sleep_key(critter)
            .filter(|_| !self.sleepers.is_empty())
        {
            self.sleepers.remove(&key);
        }
    }
    /// The live sleepers of the loaded map, in object order.
    pub fn sleeping_critters(&self) -> Vec<ObjectRef> {
        if self.sleepers.is_empty() {
            return Vec::new();
        }
        self.iter()
            .filter(|(_, object)| self.object_sleeping(object))
            .map(|(reference, _)| reference)
            .collect()
    }
    /// SPEC-014 §3.44: each sleeper of a freshly imported map is inserted
    /// again, so it draws after the scenery (its bed) on its hex.
    pub(crate) fn restamp_sleepers(&mut self) {
        for critter in self.sleeping_critters() {
            self.reinsert(critter);
        }
    }
    /// SPEC-013 §3.9.3 step 3's prone victim: knocked out or down, or
    /// (Revision 9) sleeping, which gives the knocked-down bonus.
    pub(crate) fn steal_victim_prone(&self, victim: ObjectRef) -> bool {
        self.critter_state(victim).is_some_and(|state| {
            state.results.0 & (effect::KNOCKED_OUT | effect::KNOCKED_DOWN) != 0
        }) || self.is_sleeping(victim)
    }
    /// The first free hex for a waking sleeper whose own hex is blocked: a
    /// breadth-first search from its hex through neighbours in direction
    /// order 0 to 5, up to [`WAKE_DISTANCE`] steps; the first hex with no
    /// movement blocker (the sleeper aside) wins. `None` when none is free.
    pub(crate) fn free_hex_near(&self, critter: ObjectRef) -> Option<i32> {
        let object = self.get(critter)?;
        let (start, elevation) = (object.raw.hex?, object.raw.elevation);
        // Only a blocked hex is left.
        self.movement_blocker(start, elevation, critter)?;
        let mut seen = BTreeSet::from([start]);
        let mut ring = vec![start];
        for _ in 0..WAKE_DISTANCE {
            let mut next = Vec::new();
            for hex in ring {
                for direction in 0..6 {
                    let Ok(Some(neighbour)) = HexGrid::neighbor(hex, direction) else {
                        continue;
                    };
                    if !seen.insert(neighbour) {
                        continue;
                    }
                    if self
                        .movement_blocker(neighbour, elevation, critter)
                        .is_none()
                    {
                        return Some(neighbour);
                    }
                    next.push(neighbour);
                }
            }
            ring = next;
        }
        None
    }
}

impl<A: WorldAssets> WorldHost<A> {
    /// §7.8 the two words. `args` are in script order.
    pub(crate) fn mod_sleep_word(&mut self, word: u16, args: &[SfallValue]) -> SfallValue {
        let critter = args.first().map_or(0, |value| value.int() as u32);
        if word == MOD_IS_SLEEPING {
            return SfallValue::Int(i32::from(self.world.is_sleeping(critter)));
        }
        let on = args.get(1).is_some_and(|value| value.int() != 0);
        match self.sleep_refusal(critter, on) {
            Some(why) => {
                self.world
                    .diagnostic(format!("mod_set_sleeping: object {critter}: {why}; 0"));
                SfallValue::Int(0)
            }
            None if on == self.world.is_sleeping(critter) => SfallValue::Int(0),
            None if on => {
                self.fall_asleep(critter);
                SfallValue::Int(1)
            }
            None => {
                self.wake(critter);
                SfallValue::Int(1)
            }
        }
    }
    /// Why `critter` cannot take the state, if it cannot.
    fn sleep_refusal(&self, critter: ObjectRef, on: bool) -> Option<&'static str> {
        let object = self.world.get(critter).filter(|_| critter != 0);
        let Some(object) = object else {
            return Some("null or gone");
        };
        if object.category() != Category::Critter
            || !matches!(
                object.raw.state,
                vault_formats::map::ObjectState::Critter(_)
            )
        {
            return Some("not a critter");
        }
        if critter == self.world.player {
            return Some("the player");
        }
        if self.world.is_dead(critter) {
            return Some("dead");
        }
        if on && self.world.combat && self.world.combat_state.list.contains(&critter) {
            return Some("in combat");
        }
        None
    }
    /// Going to sleep: the fall back, held on its last frame; a critter
    /// whose art lacks it keeps its standing frame (§7.8 item 5).
    pub fn fall_asleep(&mut self, critter: ObjectRef) {
        let Some(key) = self.world.sleep_key(critter) else {
            return;
        };
        self.world.sleepers.insert(key);
        let art = self.critter_fid(critter, FALL_BACK, None, self.facing(critter));
        if self.world.critter_art(critter) && self.assets.art_exists(art) {
            self.cancel_motions(critter);
            let mut sequence = MotionSequence::new();
            let fall = Motion::Animate {
                animation: FALL_BACK,
                weapon: None,
                art,
                frames: Frames::default(),
            };
            let registered =
                sequence.push(critter, 0, fall).is_ok() && self.register_motion(sequence);
            if !registered {
                self.lie_down(critter, art);
            }
        }
        // SPEC-014 §3.44: inserted again, so it draws after its bed.
        self.world.reinsert(critter);
    }
    /// The fall back's last frame at once.
    fn lie_down(&mut self, critter: ObjectRef, art: u32) {
        let last = self
            .assets
            .object_art(art)
            .map_or(0, |frm| frm.frame_count().max(1) - 1);
        if let Some(object) = self.world.get_mut(critter) {
            object.raw.art_id = art;
            object.raw.frame = last;
        }
        self.world.set_offset(critter, [0; 2]);
    }
    /// Waking: the state clears; a sleeper whose hex is blocked (a bed)
    /// steps to [`WorldState::free_hex_near`]; one lying on the fall back
    /// gets up with the back-to-standing animation, or stands at once when
    /// that art is missing or cannot be registered now.
    pub fn wake(&mut self, critter: ObjectRef) {
        let Some(key) = self.world.sleep_key(critter) else {
            return;
        };
        if !self.world.sleepers.remove(&key) {
            return;
        }
        if let Some(hex) = self.world.free_hex_near(critter) {
            let elevation = self.world.get(critter).map_or(0, |o| o.raw.elevation);
            if self
                .world
                .move_object(critter, hex, elevation, false)
                .is_err()
            {
                self.world.diagnostic(format!(
                    "waking critter {critter}: could not step to hex {hex}"
                ));
            }
        }
        let lying = self
            .world
            .get(critter)
            .is_some_and(|object| Fid(object.raw.art_id).animation() == FALL_BACK);
        if !lying || !self.world.critter_art(critter) {
            return;
        }
        let facing = self.facing(critter);
        let up = self.critter_fid(critter, BACK_UP, None, facing);
        if self.assets.art_exists(up) {
            self.cancel_motions(critter);
            let mut sequence = MotionSequence::new();
            let play = Motion::Play {
                animation: BACK_UP,
                play: Play::Forward,
                art: up,
                frames: Frames::default(),
            };
            if sequence.push(critter, 0, play).is_ok() && self.register_motion(sequence) {
                return;
            }
        }
        let standing = self.critter_fid(critter, STAND, None, facing);
        if let Some(object) = self.world.get_mut(critter) {
            object.raw.art_id = standing;
            object.raw.frame = 0;
        }
        self.world.set_offset(critter, [0; 2]);
    }
    /// SPEC-009 R1-rev5: when combat starts, every sleeper on the
    /// combat's elevation within [`WAKE_DISTANCE`] hexes of a combatant
    /// (the request's attacker and defender, and the player) wakes, in
    /// object order. A combatant's own sleep does not count for itself.
    pub(crate) fn wake_near_combat(&mut self, combatants: &[ObjectRef], spared: ObjectRef) {
        for sleeper in self.world.sleeping_critters() {
            if sleeper == spared {
                continue;
            }
            let near = combatants.iter().any(|combatant| {
                *combatant != 0
                    && *combatant != sleeper
                    && self.world.distance(*combatant, sleeper) <= WAKE_DISTANCE
            });
            if near {
                self.wake(sleeper);
            }
        }
    }
    /// SPEC-013 R1-rev11: a sleeper the player clicks keeps sleeping when
    /// its script handles the talk: no script, or a loaded program without
    /// `talk_p_proc`, wakes it instead. A script whose program is not
    /// loaded yet takes the talk, which loads it.
    pub(crate) fn sleeper_takes_talk(&self, critter: ObjectRef) -> bool {
        match self.world.script_for(critter) {
            None => false,
            Some(script) => {
                let loaded = self
                    .world
                    .scripts
                    .get(&script)
                    .is_some_and(|instance| instance.initialized);
                !loaded || self.has_procedure(script, ScriptEvent::Talk)
            }
        }
    }
    /// A party member leaving with the player wakes at once, standing: the
    /// state is a map's (§7.8 item 6).
    pub(crate) fn wake_departing_party(&mut self) {
        if self.world.sleepers.is_empty() {
            return;
        }
        let party: Vec<ObjectRef> = self.world.party.iter().copied().collect();
        for member in party {
            if self.world.is_sleeping(member) {
                self.world.clear_sleeping(member);
                let standing = self.critter_fid(member, STAND, None, self.facing(member));
                if self.world.critter_art(member)
                    && let Some(object) = self.world.get_mut(member)
                {
                    object.raw.art_id = standing;
                    object.raw.frame = 0;
                }
            }
        }
    }
}
