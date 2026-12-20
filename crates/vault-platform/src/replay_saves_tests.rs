//! SPEC-021 §3.14: the replay's `save` and `load` records, on the synthetic
//! campaign's first map.
use super::*;
use crate::{
    autoplay_runner::start_world,
    map_preview::test_support::synthetic_corpus,
    preview::PreviewArgs,
    storage::{FsStorage, StorageBackend},
};
use saves::slot_folder;
use std::{path::Path, sync::Arc};
use vault_core::GameProfile;
use vault_fixtures::campaign::{self, Edition};

/// The campaign variable the logs set.
const GVAR: usize = 0;

struct Fixture {
    corpus: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let corpus = synthetic_corpus();
        campaign::write_campaign(corpus.path(), Edition::Fallout1);
        Self { corpus }
    }
    /// The session's arguments; `saves` is the `--replay-saves` root.
    fn args(&self, saves: Option<&Path>) -> PreviewArgs {
        PreviewArgs {
            corpus_dir: Some(self.corpus.path().to_owned()),
            game_profile: GameProfile::Fallout1,
            preview_map: Some(campaign::start(Edition::Fallout1)),
            player_gcd: Some("premade/synthetic.gcd".into()),
            seed: Some(42),
            storage: saves
                .map(|dir| Arc::new(FsStorage::at_save_root(dir)) as Arc<dyn StorageBackend>),
            ..Default::default()
        }
    }
    fn replay(&self, saves: Option<&Path>, options: CheckpointOptions) -> Replay {
        let session = start_world(&self.args(saves)).unwrap();
        let mut replay = Replay::with_checkpoints(session, options).unwrap();
        replay.set_saves_dir(saves.map(Path::to_owned));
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

fn save(slot: &str) -> String {
    format!(r#"{{"kind":"save","slot":"{slot}"}}"#)
}
fn load(slot: &str) -> String {
    format!(r#"{{"kind":"load","slot":"{slot}"}}"#)
}
/// A debug record setting [`GVAR`] to `value`.
fn set(value: i32) -> String {
    format!(
        r#"{{"kind":"debug","command":{{"op":"set_global_var","index":{GVAR},"value":{value}}}}}"#
    )
}
/// `count` records that only run their frames.
fn idle(count: usize) -> Vec<String> {
    vec![r#"{"kind":"focus","focused":true}"#.to_owned(); count]
}

fn gvar(replay: &mut Replay) -> i32 {
    replay.world().unwrap().host.world.gvars.as_ref().unwrap()[GVAR]
}

/// Run `records` and return the replay (not yet finished).
fn ran(mut replay: Replay, records: &[String]) -> Replay {
    replay.run(log(records).as_bytes()).unwrap();
    replay
}

fn failure(mut replay: Replay, records: &[String]) -> String {
    replay
        .run(log(records).as_bytes())
        .expect_err("the run fails")
        .to_string()
}

#[test]
fn slot_names_map_to_upper_case_folders() {
    assert_eq!(slot_folder("slot01").as_deref(), Some("SLOT01"));
    assert_eq!(slot_folder("SLOT10").as_deref(), Some("SLOT10"));
    assert_eq!(slot_folder("quicksav").as_deref(), Some("QUICKSAV"));
    assert_eq!(
        slot_folder("act-1_after_Fight").as_deref(),
        Some("ACT-1_AFTER_FIGHT")
    );
    assert_eq!(slot_folder(&"a".repeat(32)), Some("A".repeat(32)));
    for bad in ["", "a b", "../x", "a/b", "a.b", "é", &"a".repeat(33)] {
        assert_eq!(slot_folder(bad), None, "{bad:?}");
    }
}

/// A change, a save, another change, then a load of the save: the world is
/// as it was at the save, and the report lists both records.
#[test]
fn a_load_in_the_same_log_restores_the_saved_world() {
    let fixture = Fixture::new();
    let records = [
        [set(11), save("branch"), set(22)].as_slice(),
        &idle(59),
        &[load("branch")],
    ]
    .concat();
    let mut changed = ran(
        fixture.replay(None, CheckpointOptions::default()),
        &records[..records.len() - 1],
    );
    assert_eq!(gvar(&mut changed), 22);
    let mut replay = ran(fixture.replay(None, CheckpointOptions::default()), &records);
    assert_eq!(gvar(&mut replay), 11);
    let report = replay.finish(None).unwrap();
    assert_eq!(
        report.saves,
        [
            SaveReport {
                command_id: 2,
                kind: SlotKind::Save,
                slot: "branch".into()
            },
            SaveReport {
                command_id: 63,
                kind: SlotKind::Load,
                slot: "branch".into()
            },
        ]
    );
    let json = serde_json::to_string(&report).unwrap();
    assert!(
        json.ends_with(
            r#","saves":[{"command_id":2,"kind":"save","slot":"branch"},{"command_id":63,"kind":"load","slot":"branch"}]}"#
        ),
        "{json}"
    );
    // Every record counts and has its frame.
    assert_eq!(report.commands, 63);
    assert_eq!(report.elapsed_ms, 63 * FRAME_MS);
}

/// A log with no slot record prints no `saves` key, and its report is
/// what it was.
#[test]
fn a_log_without_slot_records_prints_no_saves_key() {
    let fixture = Fixture::new();
    let records = [[set(5)].as_slice(), &idle(5)].concat();
    let report = ran(fixture.replay(None, CheckpointOptions::default()), &records)
        .finish(None)
        .unwrap();
    assert!(report.saves.is_empty());
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("saves"), "{json}");
    assert!(json.ends_with(&format!(r#""state_sha256":"{}"}}"#, report.state_sha256)));
}

/// Log A saves into the `--replay-saves` root; log B, a later run, starts
/// with a load of it and goes on from the saved world.
#[test]
fn a_saves_dir_carries_a_branch_point_to_a_later_run() {
    let fixture = Fixture::new();
    let saves = tempfile::tempdir().unwrap();
    let a = [[set(33)].as_slice(), &idle(10), &[save("act1"), set(44)]].concat();
    let first = ran(fixture.replay(Some(saves.path()), Default::default()), &a);
    first.finish(None).unwrap();
    let file = saves.path().join("SAVEGAME/ACT1/SAVE.DAT");
    assert!(file.is_file(), "{}", file.display());

    let mut fresh = fixture.replay(Some(saves.path()), Default::default());
    assert_ne!(gvar(&mut fresh), 33);
    let b = [[load("act1")].as_slice(), &idle(3)].concat();
    let mut second = ran(fixture.replay(Some(saves.path()), Default::default()), &b);
    assert_eq!(gvar(&mut second), 33);
    let report = second.finish(None).unwrap();
    assert_eq!(report.saves.len(), 1);
    assert_eq!(report.saves[0].kind, SlotKind::Load);

    // The same slot from the in-memory store of a run that never saved it
    // is missing; and the in-game numbered slots share the root.
    let b = [load("slot01")];
    let message = failure(fixture.replay(Some(saves.path()), Default::default()), &b);
    assert!(
        message.contains("replay command 1: load slot \"slot01\""),
        "{message}"
    );
    assert!(message.contains("no such slot in"), "{message}");
}

/// A bad name, a missing slot and a save with no world fail the run,
/// naming the command.
#[test]
fn bad_names_and_missing_slots_fail_naming_the_command() {
    let fixture = Fixture::new();
    let message = failure(
        fixture.replay(None, Default::default()),
        &[idle(1)[0].clone(), save("a b")],
    );
    assert!(
        message.contains("replay command 2: save slot \"a b\""),
        "{message}"
    );
    assert!(message.contains("1 to 32 characters"), "{message}");

    let message = failure(
        fixture.replay(None, Default::default()),
        &[idle(2), vec![load("never")]].concat(),
    );
    assert!(
        message.contains("replay command 3: load slot \"never\""),
        "{message}"
    );
    assert!(message.contains("without --replay-saves"), "{message}");

    // A malformed slot record is a line error, as any other.
    let message = failure(
        fixture.replay(None, Default::default()),
        &[r#"{"kind":"load"}"#.to_owned()],
    );
    assert!(message.starts_with("replay line 1:"), "{message}");
}

/// Two runs of a log that saves, changes, loads and goes on give the same
/// report and the same checkpoint stream.
#[test]
fn a_branching_log_replays_the_same_twice() {
    let fixture = Fixture::new();
    let records = [
        [set(1)].as_slice(),
        &idle(10),
        &[save("b1"), set(2)],
        &idle(20),
        &[load("b1"), set(3)],
        &idle(10),
    ]
    .concat();
    let run = || {
        let dir = tempfile::tempdir().unwrap();
        let options = CheckpointOptions {
            out: Some(dir.path().join("stream.tsv")),
            expected: None,
        };
        let report = ran(fixture.replay(None, options), &records)
            .finish(None)
            .unwrap();
        let stream = std::fs::read_to_string(dir.path().join("stream.tsv")).unwrap();
        (report, stream)
    };
    let (first, first_stream) = run();
    let (second, second_stream) = run();
    assert_eq!(first, second);
    assert_eq!(first_stream, second_stream);
    // An untimed log: row 0 and one row per record, after its frame.
    assert_eq!(first_stream.lines().count(), 2 + 1 + records.len());
}

/// In a timed log the records have no frame of their own: the stream keeps
/// one row per logged `tick`, and the load's state shows in the next one.
#[test]
fn a_timed_log_with_a_load_keeps_one_row_per_tick() {
    let fixture = Fixture::new();
    let tick = |ms: u64| format!(r#"{{"kind":"tick","now_ms":{ms}}}"#);
    let mut records = vec![
        r#"{"kind":"surface","width":960,"height":640}"#.to_owned(),
        tick(16),
        set(7),
        save("t"),
        set(8),
    ];
    let mut ms = 16;
    for _ in 0..40 {
        ms += 16;
        records.push(tick(ms));
    }
    records.push(load("t"));
    for _ in 0..3 {
        ms += 16;
        records.push(tick(ms));
    }
    let ticks = records
        .iter()
        .filter(|record| record.contains("tick"))
        .count();
    let dir = tempfile::tempdir().unwrap();
    let options = CheckpointOptions {
        out: Some(dir.path().join("stream.tsv")),
        expected: None,
    };
    let mut replay = ran(fixture.replay(None, options), &records);
    assert_eq!(gvar(&mut replay), 7);
    let report = replay.finish(None).unwrap();
    assert_eq!(report.elapsed_ms, ms);
    let stream = std::fs::read_to_string(dir.path().join("stream.tsv")).unwrap();
    assert_eq!(stream.lines().count(), 2 + 1 + ticks);
}

/// The generator is not part of a save (a load keeps the loading run's), so
/// a run from a branch point matches the unbroken run only while both have
/// drawn the same numbers. On this map nothing draws: the later run's world
/// hashes as the unbroken run's at the same point, and so does a run that
/// saves and loads at once.
#[test]
fn a_later_run_matches_the_unbroken_run_when_the_generators_agree() {
    let fixture = Fixture::new();
    let saves = tempfile::tempdir().unwrap();
    let state = |replay: &mut Replay| {
        let world = &replay.world().unwrap().host.world;
        (world.state_hash(), format!("{:?}", world.rng))
    };
    let a = [[set(33)].as_slice(), &idle(10), &[save("act1")], &idle(3)].concat();
    let mut unbroken = ran(fixture.replay(Some(saves.path()), Default::default()), &a);
    let b = [[load("act1")].as_slice(), &idle(3)].concat();
    let mut later = ran(fixture.replay(Some(saves.path()), Default::default()), &b);
    let c = [
        [set(33)].as_slice(),
        &idle(10),
        &[save("x"), load("x")],
        &idle(2),
    ]
    .concat();
    let mut at_once = ran(fixture.replay(None, Default::default()), &c);
    let unbroken = state(&mut unbroken);
    assert_eq!(state(&mut later), unbroken);
    assert_eq!(state(&mut at_once), unbroken);
}

/// Without `--replay-saves` a replay's slots stay in memory, even with a
/// `--save-dir`: a save and its load work, and no folder is written.
#[test]
fn a_replay_without_a_saves_dir_writes_no_save_folder() {
    let fixture = Fixture::new();
    let folder = tempfile::tempdir().unwrap();
    let args = PreviewArgs {
        save_dir: Some(folder.path().to_owned()),
        ..fixture.args(None)
    };
    let session = start_world(&args).unwrap();
    let records = [set(9), save("slot01"), set(10), load("SLOT01")];
    let mut replay = ran(Replay::new(session).unwrap(), &records);
    assert_eq!(gvar(&mut replay), 9);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}
