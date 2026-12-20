//! SPEC-024a Revision 11 §7.8: sleeping critters, their words, and what
//! sleeping changes in SPEC-007 (to-hit, the lying pose), SPEC-009
//! (perception, combat start and joining, waking), SPEC-013 (a click on a
//! sleeper) and SPEC-021 (the optional `SLEP` part of the world stream).
use crate::{
    CharacterSheet, ObjectAction, ObjectRef, ScriptEvent, WorldHost, WorldState,
    combat_state::{CombatRequest, NoAi},
    critical::{effect, location},
    host_choreography::Playback,
    motion_tests::labels,
    routing::step,
    sleep::{BACK_UP, FALL_BACK, MOD_IS_SLEEPING, MOD_SET_SLEEPING, WAKE_DISTANCE},
    spec024_tests::{
        Op::{self, I, S, W},
        diagnostics, run_as,
    },
    state_hash::{Handle, SLEEP_TAG},
    test_support::{ArtPolicy, TestAssets as Assets, count, patched, program, request},
};
use std::sync::Arc;
use vault_formats::{Fid, FrmArchive, HexGrid, pro::BasicFlags};
use vault_vm::WordSet;

/// An FRM of `frames` still frames per direction.
fn frm(frames: u16) -> Arc<FrmArchive> {
    let mut bytes = Vec::new();
    bytes.extend(4_u32.to_be_bytes());
    bytes.extend(10_u16.to_be_bytes());
    bytes.extend(0_u16.to_be_bytes());
    bytes.extend(frames.to_be_bytes());
    bytes.extend([0; 24]);
    let direction = u32::from(frames) * 13;
    for index in 0..6 {
        bytes.extend((index * direction).to_be_bytes());
    }
    bytes.extend((6 * direction).to_be_bytes());
    for _ in 0..6 * frames {
        bytes.extend(1_u16.to_be_bytes());
        bytes.extend(1_u16.to_be_bytes());
        bytes.extend(1_u32.to_be_bytes());
        bytes.extend([0; 4]);
        bytes.push(1);
    }
    Arc::new(FrmArchive::parse(&bytes).unwrap())
}

/// The player at 20100, outside combat, with instant playback; critter art
/// exists but for the `missing` animations, and the fall back has four
/// frames.
fn host() -> WorldHost<Assets> {
    let world = WorldState::new(CharacterSheet::default(), 1).unwrap();
    let assets = Assets {
        art_policy: ArtPolicy::Critters,
        ..Assets::default()
    };
    let mut host = WorldHost::new(world, assets);
    host.assets.tokens.insert((1, 0), b"hmjmps".to_vec());
    host.assets
        .art
        .insert(Fid::new(1, 0, FALL_BACK, 0, 0).0, frm(4));
    host.playback = Playback::Instant;
    host.world.gvars = Some(vec![0; 8]);
    host.world.effects.clear();
    host
}
/// `count` hexes from `from` in `direction`.
fn hexes(from: i32, direction: u8, count: usize) -> i32 {
    (0..count).fold(from, |hex, _| step(hex, direction))
}
/// A living critter at `hex`.
fn npc(host: &mut WorldHost<Assets>, hex: i32) -> ObjectRef {
    let critter = host.world.spawn(patched(1, 0, &[], &[]), hex, 0).unwrap();
    host.world.get_mut(critter).unwrap().raw.flags = BasicFlags(0);
    host.world.set_hit_points(critter, 10);
    critter
}
/// A blocking piece of scenery (a bed) at `hex`.
fn bed(host: &mut WorldHost<Assets>, hex: i32) -> ObjectRef {
    let bed = host.world.spawn(patched(2, 0, &[], &[]), hex, 0).unwrap();
    host.world.get_mut(bed).unwrap().raw.flags = BasicFlags(0);
    bed
}
fn words(host: &mut WorldHost<Assets>, ops: &[Op]) -> Vec<i32> {
    run_as(host, ops, &WordSet::FALLOUT2.with_mods(true), 60).ints()
}
fn set(host: &mut WorldHost<Assets>, critter: ObjectRef, on: i32) -> i32 {
    words(host, &[I(critter as i32), I(on), W(MOD_SET_SLEEPING)])[0]
}
fn is(host: &mut WorldHost<Assets>, critter: ObjectRef) -> i32 {
    words(host, &[I(critter as i32), W(MOD_IS_SLEEPING)])[0]
}
fn animation(host: &WorldHost<Assets>, critter: ObjectRef) -> u8 {
    Fid(host.world.get(critter).unwrap().raw.art_id).animation()
}
fn hex(host: &WorldHost<Assets>, object: ObjectRef) -> i32 {
    host.world.get(object).unwrap().raw.hex.unwrap()
}

#[test]
fn spec024a_rev11_set_and_is_push_the_change_and_the_state() {
    let mut host = host();
    let guard = npc(&mut host, hexes(20100, 1, 3));
    assert_eq!(is(&mut host, guard), 0);
    assert_eq!(set(&mut host, guard, 1), 1);
    assert_eq!(is(&mut host, guard), 1);
    // Already so: 0, with no diagnostic.
    assert_eq!(set(&mut host, guard, 5), 0);
    assert_eq!(set(&mut host, guard, 0), 1);
    assert_eq!(set(&mut host, guard, 0), 0);
    assert_eq!(is(&mut host, guard), 0);
    assert!(diagnostics(&mut host).is_empty());
}

#[test]
fn spec024a_rev11_set_refuses_what_cannot_sleep_with_one_diagnostic() {
    let mut host = host();
    let player = host.world.player;
    let bed = bed(&mut host, hexes(20100, 2, 3));
    let dead = npc(&mut host, hexes(20100, 3, 3));
    host.world.critter_state_mut(dead).unwrap().results.0 |= effect::DEAD;
    for target in [0, bed, player, dead] {
        for on in [1, 0] {
            assert_eq!(set(&mut host, target, on), 0, "{target} {on}");
            let lines = diagnostics(&mut host);
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(lines[0].starts_with("mod_set_sleeping"), "{lines:?}");
        }
        assert_eq!(is(&mut host, target), 0);
    }
    // A gone object reads as null (SPEC-024b §4.1's diagnostic), then is
    // refused.
    assert_eq!(set(&mut host, 0x7fff_0000, 1), 0);
    assert_eq!(diagnostics(&mut host).len(), 2);
    // A failed operand: every operand popped, 0 pushed.
    assert_eq!(
        words(&mut host, &[S(b"guard"), I(1), W(MOD_SET_SLEEPING)]),
        [0]
    );
    assert_eq!(diagnostics(&mut host).len(), 1);
    // In combat it cannot fall asleep, but a sleeper can be woken.
    let guard = npc(&mut host, hexes(20100, 1, 3));
    assert_eq!(set(&mut host, guard, 1), 1);
    let other = npc(&mut host, hexes(20100, 4, 3));
    host.world.combat = true;
    host.world.combat_state.list = vec![player, other, guard];
    assert_eq!(set(&mut host, other, 1), 0);
    let lines = diagnostics(&mut host);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(set(&mut host, guard, 0), 1);
    assert!(host.world.sleepers.is_empty());
}

#[test]
fn spec024a_rev11_death_clears_the_state() {
    let mut host = host();
    let killed = npc(&mut host, hexes(20100, 1, 3));
    host.fall_asleep(killed);
    host.kill_critter(killed, 20).unwrap();
    assert!(!host.world.is_sleeping(killed));
    assert!(host.world.sleepers.is_empty());
    // Lethal damage clears it too, with no stand-up.
    host.playback = Playback::RealTime;
    let shot = npc(&mut host, hexes(20100, 2, 3));
    host.fall_asleep(shot);
    host.motions.clear();
    host.damage_critter(shot, None, 50, 0).unwrap();
    assert!(host.world.sleepers.is_empty());
    assert!(host.motions.is_empty());
    assert_eq!(is(&mut host, shot), 0);
}

#[test]
fn spec024a_rev11_falling_asleep_holds_the_fall_back_and_waking_stands_up() {
    let mut host = host();
    let guard = npc(&mut host, hexes(20100, 1, 3));
    host.playback = Playback::RealTime;
    host.fall_asleep(guard);
    assert_eq!(
        labels(&host.motions[0]),
        [(0, format!("animate {FALL_BACK}"))]
    );
    host.motions.clear();
    // Played to its end, the fall holds its last frame, as a knocked-out
    // critter lies; the sequence's end does not stand it up.
    host.playback = Playback::Instant;
    host.wake(guard);
    host.world.get_mut(guard).unwrap().raw.art_id = Fid::new(1, 0, 0, 0, 0).0;
    host.fall_asleep(guard);
    assert_eq!(animation(&host, guard), FALL_BACK);
    assert_eq!(host.world.get(guard).unwrap().raw.frame, 3);
    assert!(host.world.is_prone(guard));
    host.playback = Playback::RealTime;
    host.wake(guard);
    assert_eq!(
        labels(&host.motions[0]),
        [(0, format!("play {BACK_UP} Forward"))]
    );
}

#[test]
fn spec024a_rev11_missing_fall_art_keeps_the_standing_frame() {
    let mut host = host();
    host.assets.missing.insert(FALL_BACK);
    host.playback = Playback::RealTime;
    let guard = npc(&mut host, hexes(20100, 1, 3));
    let art = host.world.get(guard).unwrap().raw.art_id;
    assert_eq!(set(&mut host, guard, 1), 1);
    assert!(host.motions.is_empty());
    assert_eq!(host.world.get(guard).unwrap().raw.art_id, art);
    assert_eq!(is(&mut host, guard), 1);
    // Waking plays no stand-up from a standing frame.
    assert_eq!(set(&mut host, guard, 0), 1);
    assert!(host.motions.is_empty());
    assert_eq!(host.world.get(guard).unwrap().raw.art_id, art);
}

#[test]
fn spec024a_rev11_a_sleeper_on_a_bed_draws_after_it_and_steps_off_on_waking() {
    let mut host = host();
    let bed_hex = hexes(20100, 1, 4);
    let guard = npc(&mut host, hexes(20100, 2, 2));
    let bed = bed(&mut host, bed_hex);
    // `move_to` places a critter on blocking scenery's hex (SPEC-005
    // 0x80B6 never tests blockers).
    assert_eq!(
        words(&mut host, &[I(guard as i32), I(bed_hex), I(0), W(0x80b6)]),
        [0]
    );
    assert_eq!(hex(&host, guard), bed_hex);
    assert_eq!(set(&mut host, guard, 1), 1);
    assert_eq!(host.world.objects_on_hex(bed_hex, 0), [bed, guard]);
    // A fresh import of the map restamps it after the bed too.
    host.world.reinsert(bed);
    host.world.restamp_sleepers();
    assert_eq!(host.world.objects_on_hex(bed_hex, 0), [bed, guard]);
    // Waking: the bed's hex is blocked, so it steps to the first free
    // neighbour in direction order, then gets up.
    host.playback = Playback::RealTime;
    assert_eq!(set(&mut host, guard, 0), 1);
    let first_free = HexGrid::neighbor(bed_hex, 0).unwrap().unwrap();
    assert_eq!(hex(&host, guard), first_free);
    assert_eq!(
        labels(&host.motions[0]),
        [(0, format!("play {BACK_UP} Forward"))]
    );
    // A sleeper on a free hex stays where it is.
    host.motions.clear();
    let other = npc(&mut host, hexes(20100, 5, 3));
    host.fall_asleep(other);
    host.wake(other);
    assert_eq!(hex(&host, other), hexes(20100, 5, 3));
}

#[test]
fn spec009_rev5_a_sleeper_perceives_nothing_and_starts_or_joins_no_combat() {
    let mut host = host();
    let player = host.world.player;
    let guard = npc(&mut host, hexes(20100, 1, 1));
    host.world.get_mut(guard).unwrap().raw.orientation = 4;
    assert!(host.world.can_perceive(guard, player));
    host.fall_asleep(guard);
    assert!(!host.world.can_perceive(guard, player));
    assert!(!host.world.can_see(guard, player));
    // Its script's `attack_setup` starts nothing.
    words(&mut host, &[I(guard as i32), I(player as i32), W(0x8143)]);
    assert!(host.world.pending_combat.is_none());
    assert!(
        diagnostics(&mut host)
            .iter()
            .any(|line| line.contains("sleeping"))
    );
    // Recent damage admits a waiter; a sleeper never joins.
    host.world.critter_state_mut(guard).unwrap().damage = 3;
    assert!(!host.wants_to_join(guard, &mut NoAi, false));
    host.world.clear_sleeping(guard);
    assert!(host.wants_to_join(guard, &mut NoAi, false));
}

#[test]
fn spec009_rev5_combat_start_wakes_sleepers_within_eight_hexes() {
    assert_eq!(WAKE_DISTANCE, 8);
    let mut host = host();
    let player = host.world.player;
    let defender = npc(&mut host, hexes(20100, 4, 1));
    let near = npc(&mut host, hexes(20100, 1, 8));
    let far = npc(&mut host, hexes(20100, 1, 9));
    assert_eq!(host.world.distance(player, near), 8);
    assert_eq!(host.world.distance(player, far), 9);
    assert_eq!(host.world.distance(defender, far), 10);
    host.fall_asleep(near);
    host.fall_asleep(far);
    let rng = host.world.rng.clone();
    host.world.pending_combat = Some(CombatRequest {
        attacker: player,
        defender,
        accuracy: 0,
        damage: [0, i32::MAX],
        flags: None,
    });
    assert!(host.service_combat_request().unwrap());
    assert!(!host.world.is_sleeping(near));
    assert!(host.world.combat_state.list.contains(&near));
    // At 9 hexes it sleeps on and is no candidate.
    assert!(host.world.is_sleeping(far));
    assert!(!host.world.combat_state.list.contains(&far));
    // Nothing was drawn.
    assert_eq!(host.world.rng, rng);
}

/// SPEC-009 R1-rev5 D-3: the opening attack's defender is attacked
/// unaware. Combat start spares it, the attack gets the +40, and it is
/// awake once the attack completes; a sleeper 5 hexes away wakes at the
/// start, one 9 hexes from every combatant does not.
#[test]
fn spec009_rev5_the_opening_attack_hits_a_sleeper_unaware_then_it_wakes() {
    let mut host = host();
    let player = host.world.player;
    let mode = crate::critical::hit_mode::RIGHT_PRIMARY;
    let guard = npc(&mut host, hexes(20100, 1, 1));
    let near = npc(&mut host, hexes(20100, 4, 5));
    let far = npc(&mut host, hexes(20100, 1, 10));
    assert_eq!(host.world.distance(guard, far), 9);
    assert_eq!(host.world.distance(player, far), 10);
    let awake = host
        .world
        .attack_profile(player, guard, mode, location::EYES, true)
        .unwrap()
        .hit_chance(false)
        .unwrap();
    for critter in [guard, near, far] {
        host.fall_asleep(critter);
    }
    host.world.pending_combat = Some(CombatRequest {
        attacker: player,
        defender: guard,
        accuracy: 0,
        damage: [0, i32::MAX],
        flags: None,
    });
    assert!(host.service_combat_request().unwrap());
    // The defender sleeps on, and is in combat; the near one woke.
    assert!(host.world.is_sleeping(guard));
    assert!(host.world.combat_state.list.contains(&guard));
    assert!(!host.world.is_sleeping(near));
    assert!(host.world.is_sleeping(far));
    assert!(!host.world.combat_state.list.contains(&far));
    let attack = host
        .world
        .attack_profile(player, guard, mode, location::EYES, true)
        .unwrap();
    assert!(attack.defender_prone);
    assert_eq!(attack.hit_chance(false).unwrap() - awake, 40);
    // The opening attack misses (a roll of 100; no kick art, so no kick
    // draw); afterwards
    // the defender is awake and unhurt.
    host.world.critter_state_mut(player).unwrap().ap = 10;
    host.world.rng.script(&[100]);
    let resolution = host
        .perform_attack(player, guard, mode, location::EYES, true)
        .unwrap()
        .unwrap();
    assert_eq!(resolution.defender_flags & effect::HIT, 0, "{resolution:?}");
    assert_eq!(resolution.damage, 0);
    assert!(!host.world.is_sleeping(guard));
    assert!(host.world.is_sleeping(far));
}

#[test]
fn spec009_rev5_damage_wakes_a_sleeper_and_none_does_not() {
    let mut host = host();
    let guard = npc(&mut host, hexes(20100, 1, 3));
    host.fall_asleep(guard);
    host.damage_critter(guard, None, 0, 0).unwrap();
    assert!(host.world.is_sleeping(guard));
    host.playback = Playback::RealTime;
    host.damage_critter(guard, None, 2, 0).unwrap();
    assert!(!host.world.is_sleeping(guard));
    assert_eq!(
        labels(&host.motions[0]),
        [(0, format!("play {BACK_UP} Forward"))]
    );
    // It may now join as any damaged critter.
    assert!(host.wants_to_join(guard, &mut NoAi, false));
}

#[test]
fn spec007_rev12_a_sleeping_defender_gives_the_knocked_out_bonus() {
    let mut host = host();
    let player = host.world.player;
    let guard = npc(&mut host, hexes(20100, 1, 1));
    let mode = crate::critical::hit_mode::RIGHT_PRIMARY;
    let chance = |host: &WorldHost<Assets>| {
        let attack = host
            .world
            .attack_profile(player, guard, mode, location::EYES, true)
            .unwrap();
        (attack.defender_prone, attack.hit_chance(false).unwrap())
    };
    let (prone, awake) = chance(&host);
    assert!(!prone);
    host.fall_asleep(guard);
    let (prone, asleep) = chance(&host);
    assert!(prone);
    assert_eq!(asleep - awake, 40);
}

/// Script file 0 `talker.int` counts gvar 1 in its `talk_p_proc`; file 1
/// `mute.int` has none.
fn talkers(host: &mut WorldHost<Assets>) -> (ObjectRef, ObjectRef, ObjectRef) {
    host.assets.programs.push((
        "talker.int".into(),
        program(&[(b"start", Vec::new()), (b"talk_p_proc", count(1))]),
    ));
    host.assets
        .programs
        .push(("mute.int".into(), program(&[(b"start", Vec::new())])));
    let talker = npc(host, hexes(20100, 1, 1));
    let mute = npc(host, hexes(20100, 2, 1));
    let plain = npc(host, hexes(20100, 3, 1));
    for (critter, file) in [(talker, 0), (mute, 1)] {
        let script = host.world.add_script(critter, file, 4, 0).unwrap();
        host.dispatch(request(script, ScriptEvent::MapEnter))
            .unwrap();
    }
    for critter in [talker, mute, plain] {
        host.fall_asleep(critter);
    }
    (talker, mute, plain)
}

#[test]
fn spec013_rev11_a_click_talks_to_a_sleeper_without_waking_it() {
    let mut host = host();
    let player = host.world.player;
    let (talker, _, _) = talkers(&mut host);
    host.action(player, talker, ObjectAction::Talk).unwrap();
    assert_eq!(host.world.gvars.as_ref().unwrap()[1], 1);
    assert!(host.world.is_sleeping(talker));
    // A use click talks too: a sleeper is never looted by a click.
    host.action(player, talker, ObjectAction::Use).unwrap();
    assert_eq!(host.world.gvars.as_ref().unwrap()[1], 2);
    assert!(host.world.is_sleeping(talker));
    assert!(host.world.pending_loot.is_none());
    assert!(host.motions.is_empty());
    // In combat a use of a sleeper is refused.
    host.world.combat = true;
    assert!(host.action(player, talker, ObjectAction::Use).is_err());
    assert!(host.world.pending_loot.is_none());
}

#[test]
fn spec013_rev11_a_sleeper_with_no_talk_procedure_wakes_on_the_click() {
    let mut host = host();
    let player = host.world.player;
    let (_, mute, plain) = talkers(&mut host);
    host.action(player, mute, ObjectAction::Talk).unwrap();
    assert!(!host.world.is_sleeping(mute));
    host.action(player, plain, ObjectAction::Use).unwrap();
    assert!(!host.world.is_sleeping(plain));
    assert!(host.world.pending_loot.is_none());
    assert_eq!(host.world.gvars.as_ref().unwrap()[1], 0);
}

#[test]
fn spec021_rev8_the_sleepers_part_is_written_only_when_one_sleeps() {
    let mut host = host();
    let guard = npc(&mut host, hexes(20100, 1, 3));
    let hash = host.world.state_hash();
    let combat = host.world.combat_hash();
    let bytes = host.world.state_snapshot().canonical_bytes();
    assert!(host.world.state_snapshot().sleepers.is_empty());
    host.fall_asleep(guard);
    let snapshot = host.world.state_snapshot();
    let handle = Handle::of(host.world.entity_key(guard).unwrap());
    assert_eq!(snapshot.sleepers, [handle]);
    let mut expected = bytes.clone();
    expected.extend(SLEEP_TAG);
    expected.extend(1_u32.to_le_bytes());
    expected.extend(handle.index.to_le_bytes());
    expected.extend(handle.generation.to_le_bytes());
    assert_eq!(snapshot.canonical_bytes(), expected);
    assert_ne!(host.world.state_hash(), hash);
    assert_eq!(host.world.combat_hash(), combat);
    host.wake(guard);
    assert_eq!(host.world.state_hash(), hash);
    assert_eq!(host.world.state_snapshot().canonical_bytes(), bytes);
}
