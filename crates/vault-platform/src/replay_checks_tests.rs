//! SPEC-021 Revision 8 §3.15: the replay's `check` record, which reads
//! whether a critter sleeps (SPEC-024a Revision 11 §7.8), on the synthetic
//! campaign's first map.
use super::*;
use crate::{
    autoplay_runner::start_world, map_preview::test_support::synthetic_corpus, preview::PreviewArgs,
};
use vault_core::GameProfile;
use vault_fixtures::campaign::{self, Edition};

fn replay(corpus: &tempfile::TempDir) -> Replay {
    let args = PreviewArgs {
        corpus_dir: Some(corpus.path().to_owned()),
        game_profile: GameProfile::Fallout1,
        preview_map: Some(campaign::start(Edition::Fallout1)),
        player_gcd: Some("premade/synthetic.gcd".into()),
        seed: Some(42),
        ..Default::default()
    };
    Replay::with_checkpoints(start_world(&args).unwrap(), CheckpointOptions::default()).unwrap()
}

/// The log's lines, numbered from `first`.
fn log(first: usize, records: &[String]) -> String {
    records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let record = record.trim_start_matches('{');
            format!("{{\"command_id\":{},{record}\n", first + index)
        })
        .collect()
}

fn check(id: u32, expect: Option<bool>) -> String {
    match expect {
        Some(value) => format!(r#"{{"kind":"check","sleeping":{id},"expect":{value}}}"#),
        None => format!(r#"{{"kind":"check","sleeping":{id}}}"#),
    }
}

/// The first non-player critter of the map: its reference and object id.
fn sleeper(replay: &mut Replay) -> (vault_core::ObjectRef, u32) {
    let world = &replay.world().unwrap().host.world;
    world
        .iter()
        .find(|(reference, _)| {
            *reference != world.player && world.critter_state(*reference).is_some()
        })
        .map(|(reference, object)| (reference, object.raw.id))
        .expect("a critter on the first map")
}

#[test]
fn a_check_record_reports_and_asserts_a_sleeper() {
    let corpus = synthetic_corpus();
    campaign::write_campaign(corpus.path(), Edition::Fallout1);
    let mut replay = replay(&corpus);
    let (critter, id) = sleeper(&mut replay);
    replay
        .run(log(1, &[check(id, None), check(id, Some(false))]).as_bytes())
        .unwrap();
    // The guard goes to sleep: the next checks see it, through a save and
    // a load of the slot too.
    replay.world().unwrap().host.fall_asleep(critter);
    let records = [
        check(id, Some(true)),
        r#"{"kind":"save","slot":"night"}"#.to_owned(),
        r#"{"kind":"load","slot":"night"}"#.to_owned(),
        check(id, Some(true)),
    ];
    replay.run(log(3, &records).as_bytes()).unwrap();
    let critter = replay
        .world()
        .unwrap()
        .host
        .world
        .reference_for_id(id)
        .unwrap();
    replay.world().unwrap().host.wake(critter);
    replay
        .run(log(7, &[check(id, Some(false))]).as_bytes())
        .unwrap();
    let report = replay.finish(None).unwrap();
    let rows: Vec<(u64, u32, bool)> = report
        .checks
        .iter()
        .map(|row| (row.command_id, row.object, row.sleeping))
        .collect();
    assert_eq!(
        rows,
        [
            (1, id, false),
            (2, id, false),
            (3, id, true),
            (6, id, true),
            (7, id, false)
        ]
    );
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["checks"][2]["sleeping"], true);
}

#[test]
fn a_failed_expectation_or_a_missing_critter_fails_the_replay() {
    let corpus = synthetic_corpus();
    campaign::write_campaign(corpus.path(), Edition::Fallout1);
    let mut replay_a = replay(&corpus);
    let (_, id) = sleeper(&mut replay_a);
    let error = replay_a
        .run(log(1, &[check(id, Some(true))]).as_bytes())
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        format!("replay command 1: check: critter {id} is not sleeping")
    );
    let mut replay_b = replay(&corpus);
    let error = replay_b
        .run(log(1, &[check(999_999, None)]).as_bytes())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("no critter with object id 999999"),
        "{error}"
    );
    // A log without the record keeps its report: no `checks` key.
    let replay_c = replay(&corpus);
    let json = serde_json::to_value(replay_c.finish(None).unwrap()).unwrap();
    assert!(json.get("checks").is_none());
}
