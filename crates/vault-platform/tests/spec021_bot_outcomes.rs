//! SPEC-021 Revision 11 §3.16 through the binary: the lines a
//! `--replay-inputs` run writes to stderr about its `bot` records.
use serde_json::{Value, json};
use std::{path::Path, process::Command};
use vault_fixtures::{
    campaign::{self, Edition},
    state,
};

/// The `fields` of the run's `bot ...` lines, and the report on stdout.
fn run(corpus: &Path, log: &Path, level: &str) -> (Vec<Value>, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_vault-platform"))
        .env("RUST_LOG", level)
        .arg("--corpus-dir")
        .arg(corpus)
        .args(["--preview-map", &campaign::start(Edition::Fallout1)])
        .args(["--seed", "1", "--replay-inputs"])
        .arg(log)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let lines = String::from_utf8(output.stderr)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .map(|line| line["fields"].clone())
        .filter(|fields| {
            let message = fields["message"].as_str();
            message.is_some_and(|message| message.starts_with("bot "))
        })
        .collect();
    (lines, serde_json::from_slice(&output.stdout).unwrap())
}

#[test]
fn the_binary_logs_every_bot_record_and_reports_what_it_did_before() {
    let corpus = tempfile::tempdir().unwrap();
    state::write_corpus(corpus.path());
    campaign::write_campaign(corpus.path(), Edition::Fallout1);
    let goal = campaign::ENTRY - 3 * 200;
    let mut records = vec![
        json!({"kind": "surface", "width": 960, "height": 640}),
        json!({"kind": "bot", "action": {"op": "walk", "hex": goal, "run": false}}),
    ];
    records.extend((1..=200).map(|tick| json!({"kind": "tick", "now_ms": tick * 16})));
    records.push(json!({"kind": "bot",
        "action": {"op": "interact", "target": 9999, "verb": "talk"}}));
    let text: String = records
        .iter_mut()
        .enumerate()
        .map(|(index, record)| {
            record["command_id"] = json!(index + 1);
            format!("{record}\n")
        })
        .collect();
    let log = corpus.path().join("log.jsonl");
    std::fs::write(&log, text).unwrap();
    let (lines, report) = run(corpus.path(), &log, "info");
    assert_eq!(
        lines,
        [
            json!({"message": "bot outcome", "command_id": 2, "op": "walk",
                "outcome": "done"}),
            json!({"message": "bot approach ended", "command_id": 2, "op": "walk",
                "goal": goal, "result": "arrived", "hex": goal, "elevation": 0,
                "map": "CAMPA.SAV"}),
            json!({"message": "bot outcome", "command_id": 203, "op": "interact",
                "verb": "talk", "outcome": "refused",
                "reason": "object 9999 is gone"}),
        ]
    );
    // The report holds what it always held, with the lines or without.
    let keys: Vec<&String> = report.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["commands", "elapsed_ms", "state_sha256"]);
    let (quiet, same) = run(corpus.path(), &log, "warn");
    assert!(quiet.is_empty());
    assert_eq!(same, report);
}
