//! The replay's `fight` command (owner brief `engine-brief-replay-combat.md`
//! §5), on the synthetic campaign's first map: the player, a friend and one
//! foe on another team.
use super::*;
use crate::{
    autoplay_runner::start_world, map_preview::test_support::synthetic_corpus, preview::PreviewArgs,
};
use vault_core::{
    GameProfile, ObjectRef,
    autoplay::{BotAction, BotOutcome, hostile_to_player},
    critical::hit_mode,
    world::WorldState,
};
use vault_fixtures::campaign::{self, Edition};

/// A hex beside the foe.
const FOE_SIDE: i32 = 20901;

struct Fixture {
    corpus: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let corpus = synthetic_corpus();
        campaign::write_campaign(corpus.path(), Edition::Fallout1);
        Self { corpus }
    }
    fn args(&self) -> PreviewArgs {
        PreviewArgs {
            corpus_dir: Some(self.corpus.path().to_owned()),
            game_profile: GameProfile::Fallout1,
            preview_map: Some(campaign::start(Edition::Fallout1)),
            player_gcd: Some("premade/synthetic.gcd".into()),
            seed: Some(42),
            ..Default::default()
        }
    }
    /// A replay whose player stands beside the foe, who has `foe_hp`.
    fn replay(&self, foe_hp: i32) -> Replay {
        self.replay_with(foe_hp, CheckpointOptions::default())
    }
    /// [`Self::replay`] writing its checkpoint stream as `options` asks (row
    /// 0 is the world before the player is placed).
    fn replay_with(&self, foe_hp: i32, options: CheckpointOptions) -> Replay {
        let session = start_world(&self.args()).unwrap();
        let mut replay = Replay::with_checkpoints(session, options).unwrap();
        let world = &mut replay.world().unwrap().host.world;
        let foe = world.reference_for_id(campaign::FOE).unwrap();
        world.critter_state_mut(foe).unwrap().hp = foe_hp;
        world.move_object(world.player, FOE_SIDE, 0, false).unwrap();
        replay
    }
}

/// The log's lines, numbered from 1.
fn log(records: &[String]) -> String {
    records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let record = record.trim_start_matches('{');
            format!("{{\"command_id\":{},{record}\n", index + 1)
        })
        .collect()
}

fn bot(action: &BotAction) -> String {
    format!(
        r#"{{"kind":"bot","action":{}}}"#,
        serde_json::to_string(action).unwrap()
    )
}

/// A punch at the foe: out of combat, it starts combat.
fn punch() -> String {
    bot(&BotAction::Attack {
        target: campaign::FOE,
        hit_mode: hit_mode::PUNCH,
        location: None,
    })
}

fn fight(fields: &str) -> String {
    format!(r#"{{"kind":"bot","action":{{"op":"fight"{fields}}}}}"#)
}

fn finished(mut replay: Replay, records: &[String]) -> ReplayReport {
    replay.run(log(records).as_bytes()).unwrap();
    replay.finish(None).unwrap()
}

#[test]
fn the_fight_command_reads_with_and_without_its_fields() {
    let read = |text: &str| serde_json::from_str::<BotAction>(text).unwrap();
    assert_eq!(
        read(r#"{"op":"fight"}"#),
        BotAction::Fight {
            max_ticks: None,
            wait_for_combat: None
        }
    );
    let full = BotAction::Fight {
        max_ticks: Some(10),
        wait_for_combat: Some(2),
    };
    assert_eq!(
        read(r#"{"op":"fight","max_ticks":10,"wait_for_combat":2}"#),
        full
    );
    assert_eq!(
        serde_json::to_string(&full).unwrap(),
        r#"{"op":"fight","max_ticks":10,"wait_for_combat":2}"#
    );
}

/// §5 test 1: the weak foe dies, the fight is won, and two runs agree.
#[test]
fn a_fight_with_a_weak_foe_is_won_and_replays_the_same() {
    let fixture = Fixture::new();
    let records = [punch(), fight(""), r#"{"kind":"quit"}"#.to_owned()];
    let first = finished(fixture.replay(2), &records);
    let [row] = first.fights.as_slice() else {
        panic!("one row: {:?}", first.fights);
    };
    assert_eq!(row.command_id, 2);
    assert_eq!(row.result, FightResult::Won, "{row:?}");
    assert_eq!(row.killed, [campaign::FOE]);
    assert!(row.ticks > 0 && row.ticks < BotAction::FIGHT_MAX_TICKS);
    assert!(row.rounds >= 1);
    assert!(row.player_hp > 0);
    let second = finished(fixture.replay(2), &records);
    assert_eq!(first, second);
    let json = serde_json::to_string(&first).unwrap();
    assert!(
        json.contains(r#""fights":[{"command_id":2,"result":"won","#),
        "{json}"
    );
}

/// §5 test 2: with nobody fighting, the command waits, then gives up.
#[test]
fn a_fight_with_no_combat_ends_after_its_wait() {
    let fixture = Fixture::new();
    let report = finished(fixture.replay(30), &[fight(r#","wait_for_combat":25"#)]);
    let row = &report.fights[0];
    assert_eq!(
        (row.result, row.ticks, row.rounds),
        (FightResult::NoCombat, 25, 0)
    );
    assert!(row.killed.is_empty());
    // The command's own frame, then its 25.
    assert_eq!(report.elapsed_ms, 26 * FRAME_MS);
}

/// §5 test 3: a foe the player cannot finish runs the command out.
#[test]
fn a_fight_that_cannot_be_won_times_out() {
    let fixture = Fixture::new();
    let records = [punch(), fight(r#","max_ticks":400"#)];
    let report = finished(fixture.replay(1_000_000), &records);
    let row = &report.fights[0];
    assert!(
        matches!(row.result, FightResult::Timeout | FightResult::Died),
        "{row:?}"
    );
    if row.result == FightResult::Timeout {
        assert_eq!(row.ticks, 400);
    }
    assert!(row.killed.is_empty());
}

/// §5 test 4: a dialogue open when the command starts is waited out; once
/// it closes, the fight goes on.
#[test]
fn a_fight_waits_for_an_open_dialogue_to_close() {
    fn hook(world: &mut MapPreview, tick: u64) {
        if tick == 20 {
            world.host.world.dialogue.open = false;
            let attack = BotAction::Attack {
                target: campaign::FOE,
                hit_mode: hit_mode::PUNCH,
                location: None,
            };
            assert_eq!(world.apply_bot(&attack).unwrap(), BotOutcome::Done);
        }
        if tick < 20 {
            assert!(!world.host.world.combat, "nothing acts while it waits");
        }
    }
    let fixture = Fixture::new();
    let mut replay = fixture.replay(2);
    replay.world().unwrap().host.world.dialogue.open = true;
    replay.fight_hook = Some(hook);
    let report = finished(replay, &[fight("")]);
    let row = &report.fights[0];
    assert_eq!(row.result, FightResult::Won, "{row:?}");
    assert!(row.ticks > 20);
}

/// The world map, or no map: at once, with no frame run.
#[test]
fn a_fight_with_no_map_ends_at_once() {
    let fixture = Fixture::new();
    let mut replay = fixture.replay(2);
    replay.world().unwrap().host.world.unloaded = true;
    let report = finished(replay, &[fight("")]);
    let row = &report.fights[0];
    assert_eq!((row.result, row.ticks), (FightResult::NoCombat, 0));
}

/// A timed log's later ticks come after the fight: each is moved on by the
/// fight's time, and the checkpoint stream keeps one row per tick.
#[test]
fn a_timed_log_goes_on_after_the_fight() {
    let fixture = Fixture::new();
    let records = [
        r#"{"kind":"surface","width":960,"height":640}"#.to_owned(),
        r#"{"kind":"tick","now_ms":16}"#.to_owned(),
        punch(),
        fight(""),
        r#"{"kind":"tick","now_ms":32}"#.to_owned(),
        r#"{"kind":"tick","now_ms":48}"#.to_owned(),
    ];
    let folder = tempfile::tempdir().unwrap();
    let run = |name: &str| {
        let out = folder.path().join(name);
        let options = CheckpointOptions {
            out: Some(out.clone()),
            expected: None,
        };
        let report = finished(fixture.replay_with(2, options), &records);
        (report, std::fs::read_to_string(out).unwrap())
    };
    let (first, stream) = run("first.txt");
    let row = &first.fights[0];
    assert_eq!(row.result, FightResult::Won, "{row:?}");
    assert_eq!(first.elapsed_ms, 48 + row.ticks * FRAME_MS);
    // Two header lines, row 0, and one row per `tick` record.
    assert_eq!(stream.lines().count(), 2 + 1 + 3, "{stream}");
    assert_eq!((first, stream), run("second.txt"));
}

/// A team neither the player's (0) nor the foe's (1).
const NEUTRAL_TEAM: i32 = 2;

/// Put `id` on the neutral team.
fn make_neutral(world: &mut MapPreview, id: u32) -> ObjectRef {
    let world = &mut world.host.world;
    let critter = world.reference_for_id(id).unwrap();
    world.critter_state_mut(critter).unwrap().team = NEUTRAL_TEAM;
    critter
}

/// Move the friend, once waiting in combat, into the active order, as one
/// joining does.
fn join_friend(world: &mut MapPreview, _tick: u64) {
    let state = &mut world.host.world;
    let friend = state.reference_for_id(campaign::FRIEND).unwrap();
    let combat = &mut state.combat_state;
    if let Some(at) = combat.list[combat.active..]
        .iter()
        .position(|c| *c == friend)
    {
        let active = combat.active;
        combat.list.swap(active, active + at);
        combat.active += 1;
        assert!(!hostile_to_player(state, friend));
    }
}

/// Start combat the way a script's request between non-players does, with
/// `critter` as both of the pair: nobody goes for the player.
fn script_combat(world: &mut MapPreview, critter: ObjectRef) {
    world.host.start_combat(critter, critter).unwrap();
}

/// A run of `records`, with what `look` reads of the world after them.
fn ran<R>(
    mut replay: Replay,
    records: &[String],
    look: impl FnOnce(&WorldState) -> R,
) -> (ReplayReport, R) {
    replay.run(log(records).as_bytes()).unwrap();
    let seen = look(&replay.world().unwrap().host.world);
    (replay.finish(None).unwrap(), seen)
}

/// Addendum 1 test 1: with the foe and a neutral in combat, the foe dies,
/// the fight is won, and the neutral stands unhurt; two runs agree.
#[test]
fn a_fight_leaves_a_neutral_in_combat_alone() {
    let fixture = Fixture::new();
    let run = || {
        let mut replay = fixture.replay(2);
        let world = replay.world().unwrap();
        let friend = make_neutral(world, campaign::FRIEND);
        let hp = world.host.world.hit_points(friend);
        replay.fight_hook = Some(join_friend);
        let (report, after) = ran(replay, &[punch(), fight("")], |world| {
            let active = &world.combat_state.list[..world.combat_state.active];
            assert!(!world.combat || active.contains(&friend));
            (world.is_dead(friend), world.hit_points(friend))
        });
        assert_eq!(after, (false, hp), "the neutral was hit");
        report
    };
    let first = run();
    let row = &first.fights[0];
    assert_eq!(row.result, FightResult::Won, "{row:?}");
    assert_eq!(row.killed, [campaign::FOE]);
    assert_eq!(first, run(), "replays the same");
}

/// Addendum 1 test 2: combat a script starts with only a neutral in it ends
/// at once, with no attack on the neutral.
#[test]
fn a_fight_with_only_a_neutral_ends_without_an_attack() {
    let fixture = Fixture::new();
    let mut replay = fixture.replay(30);
    let world = replay.world().unwrap();
    let foe = make_neutral(world, campaign::FOE);
    script_combat(world, foe);
    assert!(world.host.world.combat);
    assert!(!hostile_to_player(&world.host.world, foe));
    let (report, after) = ran(replay, &[fight(r#","max_ticks":600"#)], |world| {
        (world.hit_points(foe), world.combat)
    });
    let row = &report.fights[0];
    assert!(
        matches!(row.result, FightResult::Won | FightResult::Ended),
        "{row:?}"
    );
    assert!(row.ticks < 600, "{row:?}");
    assert!(row.killed.is_empty());
    assert_eq!(after, (Some(30), false), "the neutral was hit");
}

/// Addendum 1 test 3: a neutral that turns on the player is fought.
#[test]
fn a_neutral_that_attacks_the_player_is_fought() {
    fn hook(world: &mut MapPreview, _tick: u64) {
        let state = &mut world.host.world;
        let foe = state.reference_for_id(campaign::FOE).unwrap();
        let player = state.player;
        if state.combat
            && state.combat_state.player_turn
            && let Some(object) = state.get_mut(foe)
            && object.opponent != player
        {
            object.opponent = player;
        }
    }
    let fixture = Fixture::new();
    let mut replay = fixture.replay(2);
    let world = replay.world().unwrap();
    let foe = make_neutral(world, campaign::FOE);
    script_combat(world, foe);
    replay.fight_hook = Some(hook);
    let report = finished(replay, &[fight("")]);
    let row = &report.fights[0];
    assert_eq!(row.result, FightResult::Won, "{row:?}");
    assert_eq!(row.killed, [campaign::FOE]);
}

/// §5 test 5: a log without the command reports no row and prints as it
/// always did.
#[test]
fn a_log_without_a_fight_prints_no_fights() {
    let fixture = Fixture::new();
    let report = finished(fixture.replay(30), &[punch()]);
    assert!(report.fights.is_empty());
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("fights"), "{json}");
}

/// A copy of the foe placed at `hex` on `team`, alive with `hp`.
fn spawn_foe_copy(world: &mut WorldState, hex: i32, team: i32, hp: i32) -> ObjectRef {
    let foe = world.reference_for_id(campaign::FOE).unwrap();
    let prototype = world.get(foe).unwrap().prototype.clone().unwrap();
    let critter = world.spawn(prototype, hex, 0).unwrap();
    let state = world.critter_state_mut(critter).unwrap();
    state.team = team;
    state.hp = hp;
    critter
}

/// Revision 10: the team clause reads the player only. A neutral that goes
/// for one of the player's allies is hostile itself, but its teammates are
/// not until one of them goes for the player.
#[test]
fn an_allys_quarrel_makes_one_neutral_hostile_not_its_team() {
    let fixture = Fixture::new();
    let mut replay = fixture.replay(30);
    let world = &mut replay.world().unwrap().host.world;
    let ally = spawn_foe_copy(world, 20300, 0, 30);
    let first = spawn_foe_copy(world, 20500, NEUTRAL_TEAM, 30);
    let second = spawn_foe_copy(world, 20504, NEUTRAL_TEAM, 30);
    let combat = &mut world.combat_state;
    combat.list = vec![world.player, ally, first, second];
    combat.active = 4;
    world.get_mut(first).unwrap().opponent = ally;
    assert!(
        hostile_to_player(world, first),
        "it fights the player's side"
    );
    assert!(
        !hostile_to_player(world, second),
        "its teammate fights only an ally"
    );
    let player = world.player;
    world.get_mut(first).unwrap().opponent = player;
    assert!(
        hostile_to_player(world, second),
        "a teammate goes for the player"
    );
}

/// Revision 10: `won` needs every member of a team that went for the player
/// dead, joined or not; one left standing outside the combat gives `ended`.
#[test]
fn a_foe_that_never_joined_leaves_the_fight_ended() {
    let fixture = Fixture::new();
    let mut replay = fixture.replay(2);
    let world = &mut replay.world().unwrap().host.world;
    // On the foe's team, far off and facing away: it never notices.
    let far = spawn_foe_copy(world, 100, 1, 30);
    let far_id = world.get(far).unwrap().raw.id;
    let (report, standing) = ran(replay, &[punch(), fight("")], |world| {
        !world.is_dead(far)
            && !world
                .combat_state
                .list
                .iter()
                .take(world.combat_state.active)
                .any(|c| *c == far)
    });
    let row = &report.fights[0];
    assert!(standing, "the far foe stayed out of it");
    assert_eq!(row.result, FightResult::Ended, "{row:?}");
    assert_eq!(row.killed, [campaign::FOE]);
    assert_ne!(far_id, campaign::FOE);
}

#[path = "replay_fight_scale_tests.rs"]
mod scale;
