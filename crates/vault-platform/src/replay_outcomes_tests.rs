//! SPEC-021 Revision 11 §3.16: the lines a replay logs about its `bot`
//! records, and the refusal of a hidden target, on the synthetic campaign's
//! first map.
use super::outcomes::BotLine;
use super::*;
use crate::{
    autoplay_runner::start_world, map_preview::test_support::synthetic_corpus, preview::PreviewArgs,
};
use vault_core::{
    GameProfile, ObjectRef,
    autoplay::{BotAction, BotVerb},
    host_choreography::Playback,
    world::WorldState,
};
use vault_fixtures::campaign::{self, Edition};
use vault_formats::pro::BasicFlags;

/// A replay fed one piece of a timed log after another.
struct Run {
    _corpus: tempfile::TempDir,
    replay: Replay,
    command: u64,
    now: u64,
}

impl Run {
    fn new() -> Self {
        let corpus = synthetic_corpus();
        campaign::write_campaign(corpus.path(), Edition::Fallout1);
        let args = PreviewArgs {
            corpus_dir: Some(corpus.path().to_owned()),
            game_profile: GameProfile::Fallout1,
            preview_map: Some(campaign::start(Edition::Fallout1)),
            player_gcd: Some("premade/synthetic.gcd".into()),
            seed: Some(42),
            ..Default::default()
        };
        let options = CheckpointOptions::default();
        let replay = Replay::with_checkpoints(start_world(&args).unwrap(), options).unwrap();
        let mut run = Self {
            _corpus: corpus,
            replay,
            command: 0,
            now: 0,
        };
        // As `--replay-inputs` plays: a walk takes its time.
        run.replay.world().unwrap().host.playback = Playback::RealTime;
        run.record(r#""kind":"surface","width":960,"height":640"#);
        run
    }
    /// Apply one record, and return its command id.
    fn record(&mut self, fields: &str) -> u64 {
        self.command += 1;
        let line = format!("{{\"command_id\":{},{fields}}}\n", self.command);
        self.replay.run(line.as_bytes()).unwrap();
        self.command
    }
    fn bot(&mut self, action: &BotAction) -> u64 {
        let action = serde_json::to_string(action).unwrap();
        self.record(&format!(r#""kind":"bot","action":{action}"#))
    }
    fn walk(&mut self, hex: i32) -> u64 {
        self.bot(&BotAction::Walk { hex, run: false })
    }
    fn talk(&mut self, target: u32) -> u64 {
        self.bot(&BotAction::Interact {
            target,
            verb: BotVerb::Talk,
        })
    }
    fn ticks(&mut self, count: u32) {
        for _ in 0..count {
            self.now += 16;
            self.record(&format!(r#""kind":"tick","now_ms":{}"#, self.now));
        }
    }
    fn world(&mut self) -> &mut WorldState {
        &mut self.replay.world().unwrap().host.world
    }
    fn object(&mut self, id: u32) -> ObjectRef {
        self.world().reference_for_id(id).unwrap()
    }
    fn hex(&mut self) -> i32 {
        let world = self.world();
        world.get(world.player).unwrap().raw.hex.unwrap()
    }
    /// Put the object `id` on `hex` of the player's elevation.
    fn put(&mut self, id: u32, hex: i32) {
        let object = self.object(id);
        self.world().move_object(object, hex, 0, false).unwrap();
    }
    /// The lines about command `id`, as (result, player's hex).
    fn lines(&self, id: u64) -> Vec<(&'static str, Option<i32>)> {
        self.about(id).map(|line| (line.result, line.hex)).collect()
    }
    fn about(&self, id: u64) -> impl Iterator<Item = &BotLine> {
        self.replay
            .bot_lines
            .iter()
            .filter(move |line| line.command_id == id)
    }
}

#[test]
fn a_walk_logs_its_outcome_and_where_it_ended() {
    let mut run = Run::new();
    let start = run.hex();
    let goal = start - 3 * 200;
    let walk = run.walk(goal);
    assert_eq!(run.lines(walk), [("done", None)]);
    run.ticks(200);
    assert_eq!(
        run.lines(walk),
        [("done", None), ("arrived", Some(goal))],
        "the walk ends once"
    );
    // The hex the player stands on: accepted, and over at once.
    let still = run.walk(goal);
    assert_eq!(run.lines(still), [("done", None), ("arrived", Some(goal))]);
    // A walk onto a critter's hex is accepted, and stops short of it.
    let blocked = goal - 6 * 200;
    run.put(campaign::FOE, blocked);
    let short = run.walk(blocked);
    run.ticks(400);
    let ended = run.hex();
    assert_ne!(ended, blocked);
    assert_eq!(run.lines(short), [("done", None), ("stopped", Some(ended))]);
    // A hex off the map is refused, with its reason and no second line.
    let off = run.walk(40000);
    let line = run.about(off).cloned().collect::<Vec<_>>();
    assert_eq!(line.len(), 1);
    assert_eq!(line[0].result, "refused");
    assert_eq!(line[0].reason.as_deref(), Some("hex 40000 is off the map"));
}

#[test]
fn a_walk_cut_short_says_so_and_the_log_end_closes_the_last_one() {
    let mut run = Run::new();
    let start = run.hex();
    let first = run.walk(start - 8 * 200);
    run.ticks(20);
    let second = run.walk(start);
    let between = run.hex();
    assert_eq!(
        run.lines(first),
        [("done", None), ("interrupted", Some(between))]
    );
    run.ticks(1);
    assert_eq!(run.lines(second), [("done", None)]);
    run.replay.abandon_approach();
    let here = run.hex();
    assert_eq!(
        run.lines(second),
        [("done", None), ("unfinished", Some(here))]
    );
}

#[test]
fn a_walk_onto_an_exit_grid_says_the_player_left_the_map() {
    let mut run = Run::new();
    run.put(campaign::EXIT_GRID, campaign::EXIT_HEX);
    let player = run.world().player;
    run.world()
        .move_object(player, campaign::EXIT_HEX - 3 * 200, 0, false)
        .unwrap();
    let walk = run.walk(campaign::EXIT_HEX);
    run.ticks(200);
    let map = run.world().current_map_name();
    assert_eq!(map.as_deref(), Some("CAMPB.SAV"));
    let here = run.hex();
    assert_eq!(run.lines(walk), [("done", None), ("left_map", Some(here))]);
}

#[test]
fn a_talk_logs_how_it_ended() {
    // Near: it ends within its own record.
    let mut run = Run::new();
    let start = run.hex();
    run.put(campaign::FRIEND, start + 2 * 200);
    let near = run.talk(campaign::FRIEND);
    let lines = run.lines(near);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0].0, "done");
    assert!(["dialogue", "no_dialogue"].contains(&lines[1].0));

    // Far: the player runs there first.
    let mut run = Run::new();
    let start = run.hex();
    run.put(campaign::FRIEND, start - 15 * 200);
    let far = run.talk(campaign::FRIEND);
    assert_eq!(run.lines(far), [("done", None)]);
    run.ticks(400);
    let ended = run.lines(far);
    assert_eq!(ended.len(), 2, "{ended:?}");
    assert_eq!(ended[1].0, lines[1].0);
    assert_ne!(ended[1].1, Some(start));

    // The critter moves off on the way: "You cannot get there."
    let mut run = Run::new();
    let start = run.hex();
    run.put(campaign::FRIEND, start - 12 * 200);
    let lost = run.talk(campaign::FRIEND);
    run.ticks(10);
    run.put(campaign::FRIEND, start + 40 * 200);
    run.ticks(600);
    let ended = run.lines(lost);
    assert_eq!(ended.len(), 2, "{ended:?}");
    assert_eq!(ended[1].0, "cannot_get_there");
    assert_eq!(ended[1].1, Some(run.hex()));

    // Another command cuts the approach off before the talk.
    let mut run = Run::new();
    let start = run.hex();
    run.put(campaign::FRIEND, start - 15 * 200);
    let cut = run.talk(campaign::FRIEND);
    run.ticks(5);
    let back = run.walk(start);
    assert_eq!(run.lines(cut).last().unwrap().0, "interrupted");
    run.ticks(200);
    assert_eq!(run.lines(back).last().unwrap(), &("arrived", Some(start)));
}

/// §3.16: what no click reaches, no `bot` record reaches.
#[test]
fn a_hidden_target_is_refused_and_nothing_changes() {
    let mut run = Run::new();
    let start = run.hex();
    run.put(campaign::FRIEND, start + 200);
    run.put(campaign::PLASTIC, start);
    let (friend, item) = (campaign::FRIEND, campaign::PLASTIC);
    let (critter, carried) = (run.object(friend), run.object(item));
    let world = run.world();
    let player = world.player;
    world.add_item(player, carried, 1, false).unwrap();
    world.get_mut(critter).unwrap().raw.flags.0 |= BasicFlags::HIDDEN.0;
    let before = run.world().state_hash();
    let interact = |verb| BotAction::Interact {
        target: friend,
        verb,
    };
    let actions = [
        interact(BotVerb::Talk),
        interact(BotVerb::Use),
        interact(BotVerb::Look),
        interact(BotVerb::Pickup),
        BotAction::Attack {
            target: friend,
            hit_mode: vault_core::critical::hit_mode::PUNCH,
            location: None,
        },
        BotAction::UseSkill {
            skill: 6,
            target: friend,
        },
        BotAction::UseItemOn {
            item,
            target: friend,
        },
    ];
    for action in &actions {
        let id = run.bot(action);
        let lines: Vec<_> = run.about(id).cloned().collect();
        assert_eq!(lines.len(), 1, "{action:?}: {lines:?}");
        assert_eq!(lines[0].result, "refused", "{action:?}");
        let reason = format!("object {friend} is hidden");
        assert_eq!(lines[0].reason.as_ref(), Some(&reason), "{action:?}");
    }
    assert_eq!(run.world().state_hash(), before);
    assert!(!run.world().dialogue.open && !run.world().combat);
    // Shown again, the same talk goes through.
    run.world().get_mut(critter).unwrap().raw.flags.0 &= !BasicFlags::HIDDEN.0;
    let shown = run.talk(friend);
    assert_eq!(run.lines(shown)[0].0, "done");
}

#[test]
fn every_bot_record_has_one_outcome_line_a_fight_and_a_screen_action_too() {
    let mut run = Run::new();
    let ids = [
        run.record(r#""kind":"bot","action":{"op":"fight","wait_for_combat":2}"#),
        run.bot(&BotAction::EnterHere),
        run.bot(&BotAction::Reload { weapon: 9999 }),
        run.bot(&BotAction::EndTurn),
    ];
    let results: Vec<_> = ids.iter().map(|id| run.lines(*id)).collect();
    assert_eq!(
        results,
        [
            [("done", None)],
            [("refused", None)],
            [("refused", None)],
            [("refused", None)]
        ]
    );
}
