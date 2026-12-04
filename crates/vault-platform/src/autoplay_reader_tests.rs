//! The headless bot over a scripted reader (SPEC-020 §2.10, SPEC-024a §2.6):
//! the synthetic Fallout 1 campaign with a mod layer whose `[[readers]]`
//! rows register the brief's terminal and document, the scripted door's
//! `use_p_proc` opening a terminal with `mod_reader_open`, and (in one run)
//! the friendly critter's `talk_p_proc` opening the document. The bot must
//! read each, leave it through logged inputs, use the door only once and
//! play on, and the bundle must replay. Every byte is synthetic
//! (`vault_fixtures::reader`, `vault_fixtures::campaign`).
use super::*;
use crate::{config::ModList, map_preview::test_support::synthetic_corpus};
use vault_core::{
    autoplay::BotVerb,
    ui::reader::{ReaderKind, ReaderPhase},
};
use vault_fixtures::{
    campaign::{self, Edition},
    reader as fixture,
    state::{instruction, literal, program, push, returning},
};

/// SPEC-005 `self_obj` and `set_global_var`.
const SELF_OBJ: u16 = 0x80bc;
const SET_GLOBAL_VAR: u16 = 0x80c6;
/// The campaign global each opener stores its reader's result in.
const RESULT_GVAR: i32 = 1;
/// The locked-out terminal's attempts global.
const ATTEMPTS_GVAR: i32 = 2;
/// The seed of the document and lockout runs.
const SEED: i32 = 42;
/// The terminal runs' seeds: between them the bot chooses both entries,
/// and neither run meets a rules refusal (some seeds do: the tactician's
/// request to end a fight on the second map, which the rules may refuse,
/// "an opponent fights on"; that is no reader's doing).
const TERMINAL_SEEDS: [i32; 2] = [1, 6];

/// A program whose procedure `procedure` runs `preset` (each a global and
/// its value) and then `set_global_var(RESULT_GVAR, mod_reader_open(id,
/// self_obj))`. It has no `damage_p_proc`: the scripted door it replaces
/// the campaign's script on is then no longer destructible, so the chaos
/// audit's bombs go elsewhere and the door stays for the goal spine.
fn opener(id: &str, procedure: &[u8], preset: &[(i32, i32)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (global, value) in preset {
        body.extend([push(*global), push(*value), instruction(SET_GLOBAL_VAR)].concat());
    }
    body.extend(
        [
            push(RESULT_GVAR),
            literal(6),
            instruction(SELF_OBJ),
            instruction(fixture::MOD_READER_OPEN),
            instruction(SET_GLOBAL_VAR),
        ]
        .concat(),
    );
    program(
        &[id.as_bytes()],
        &[
            (b"start", returning(Vec::new())),
            (procedure, returning(body)),
        ],
    )
}

/// Vector A's terminal (a menu of a page and an unlock).
fn terminal() -> String {
    fixture::TERMINAL_TOML.to_owned()
}
/// Vector A's terminal with its failed attempts counted in
/// [`ATTEMPTS_GVAR`]: at 3 it opens locked out.
fn lockout() -> String {
    fixture::TERMINAL_TOML.replace(
        "attempts_gvar = -1",
        &format!("attempts_gvar = {ATTEMPTS_GVAR}"),
    )
}

/// A campaign corpus with the door's (and maybe the friend's) script
/// replaced, a mod layer registering `readers`, and an output folder.
struct Folders {
    corpus: tempfile::TempDir,
    layer: tempfile::TempDir,
    output: tempfile::TempDir,
}

impl Folders {
    /// `door` replaces the scripted door's program, `friend` the friendly
    /// critter's (`synthetic.int`, the corpus's script row 0).
    fn new(readers: &[(&str, String)], door: Option<Vec<u8>>, friend: Option<Vec<u8>>) -> Self {
        let corpus = synthetic_corpus();
        campaign::write_campaign(corpus.path(), Edition::Fallout1);
        let scripts = corpus.path().join("scripts");
        if let Some(door) = door {
            std::fs::write(scripts.join("campdoor.int"), door).unwrap();
        }
        if let Some(friend) = friend {
            std::fs::write(scripts.join("synthetic.int"), friend).unwrap();
        }
        let layer = tempfile::tempdir().unwrap();
        let rows: Vec<(String, String)> = readers
            .iter()
            .map(|(id, _)| ((*id).to_owned(), format!("data/readers/{id}.toml")))
            .collect();
        let rows: Vec<(&str, &str)> = rows
            .iter()
            .map(|(id, file)| (id.as_str(), file.as_str()))
            .collect();
        let mut files = vec![
            (
                "vault-mod.toml".to_owned(),
                fixture::manifest("Cell Block", "cell-block", &rows).into_bytes(),
            ),
            (
                "text/english/game/tc_term.msg".to_owned(),
                fixture::TC_TERM_MSG.to_vec(),
            ),
            (
                "text/english/game/tc_docs.msg".to_owned(),
                fixture::TC_DOCS_MSG.to_vec(),
            ),
        ];
        for (id, text) in readers {
            files.push((format!("data/readers/{id}.toml"), text.clone().into_bytes()));
        }
        for (path, bytes) in files {
            let path = layer.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        Self {
            corpus,
            layer,
            output: tempfile::tempdir().unwrap(),
        }
    }
    fn options(&self, seed: i32, chaos: bool) -> AutoplayOptions {
        let map = campaign::start(Edition::Fallout1);
        let mut options = AutoplayOptions::new(
            self.corpus.path(),
            GameProfile::Fallout1,
            map,
            self.output.path(),
        );
        options.session.player_gcd = Some("premade/synthetic.gcd".into());
        options.session.mods = Some(ModList::Paths(vec![self.layer.path().to_path_buf()]));
        options.ticks = 50_000;
        options.seed = seed;
        options.chaos = chaos;
        options
    }
    /// The bot actions of the run's log, in order.
    fn actions(&self) -> Vec<BotAction> {
        let text = std::fs::read_to_string(self.output.path().join(INPUTS_FILE)).unwrap();
        text.lines()
            .filter_map(|line| {
                let record: serde_json::Value = serde_json::from_str(line).unwrap();
                (record["kind"] == "bot")
                    .then(|| serde_json::from_value(record["action"].clone()).unwrap())
            })
            .collect()
    }
}

/// What a run showed of its readers, tick by tick: each opening's kind and
/// first phase, and the longest an opening stayed in front.
#[derive(Default)]
struct Watcher {
    openings: Vec<(String, ReaderKind, ReaderPhase)>,
    open_for: u64,
    longest: u64,
}

impl Faults for Watcher {
    fn after_tick(&mut self, world: &mut MapPreview, _tick: u64) {
        match world.host.open_reader() {
            Some(reader) => {
                if self.open_for == 0 {
                    self.openings
                        .push((reader.id.clone(), reader.kind, reader.phase));
                }
                self.open_for += 1;
                self.longest = self.longest.max(self.open_for);
            }
            None => self.open_for = 0,
        }
    }
}

/// What a run did: its report, its readers, and the agent's own record.
struct Run {
    report: AutoplayReport,
    watcher: Watcher,
    probe: Probe,
}

/// A run of the real agent over `folders`, watched.
fn run(folders: &Folders, seed: i32, chaos: bool) -> Run {
    let options = folders.options(seed, chaos);
    let mut probe = Probe {
        agent: AutoplayAgent::new(options.seed, chaos).unwrap(),
        last: None,
        refused: Vec::new(),
        after_reader: None,
    };
    let mut watcher = Watcher::default();
    let report = run_with(options, &mut probe, &mut watcher).unwrap();
    Run {
        report,
        watcher,
        probe,
    }
}

/// The agent, keeping what the rules refused it (for the failure message)
/// and how many actions it took since a reader was last in front.
struct Probe {
    agent: AutoplayAgent,
    last: Option<BotAction>,
    refused: Vec<(BotAction, String)>,
    /// `None` until a reader is seen; 0 while one is in front.
    after_reader: Option<usize>,
}

impl Decider for &mut Probe {
    fn decide(&mut self, host: &WorldHost<VfsWorldAssets>, view: &BotView) -> Option<BotAction> {
        self.last = self.agent.decide(host, view);
        if host.open_reader().is_some() {
            self.after_reader = Some(0);
        } else if let Some(count) = self.after_reader.as_mut() {
            *count += usize::from(self.last.is_some());
        }
        self.last.clone()
    }
    fn note_outcome(&mut self, outcome: &BotOutcome) {
        if let (BotOutcome::Refused(why), Some(action)) = (outcome, &self.last) {
            self.refused.push((action.clone(), why.clone()));
        }
        self.agent.note_outcome(outcome);
    }
    fn status(&self) -> &BotStatus {
        self.agent.status()
    }
}

impl Faults for &mut Watcher {
    fn after_tick(&mut self, world: &mut MapPreview, tick: u64) {
        (**self).after_tick(world, tick);
    }
}

/// The door's uses in the log.
fn door_uses(actions: &[BotAction]) -> usize {
    actions
        .iter()
        .filter(|action| {
            matches!(action, BotAction::Interact { target, verb: BotVerb::Use }
                if *target == campaign::SCRIPTED_DOOR)
        })
        .count()
}

/// The menu choices in the log.
fn entries(actions: &[BotAction]) -> usize {
    actions
        .iter()
        .filter(|action| matches!(action, BotAction::ReaderEntry { .. }))
        .count()
}

/// The run's common verdict: no failure and no refusal, the bot played the
/// campaign out (a map transition audited clean on the way), every opening
/// was left within a few ticks with Esc in the log, the bot acted again
/// after the last reader closed, and the bundle replays to its own
/// checkpoints.
fn clean(folders: &Folders, run: &Run, what: &str) {
    let Run {
        report,
        watcher,
        probe,
    } = run;
    assert_eq!(report.failure, None, "{what}");
    assert!(
        probe.refused.is_empty(),
        "{what}: refused {:?}",
        probe.refused
    );
    assert_eq!(report.refusals, 0, "{what}");
    assert!(
        matches!(report.ended, RunEnd::Finished | RunEnd::PlayerDead),
        "{what}: {:?} at tick {}",
        report.ended,
        report.ticks
    );
    assert!(
        report
            .tally
            .audits
            .get("map transition")
            .copied()
            .unwrap_or(0)
            >= 1,
        "{what}: {:?}",
        report.tally
    );
    assert!(!watcher.openings.is_empty(), "{what}: no reader opened");
    assert!(
        watcher.longest <= 8,
        "{what}: open {} ticks",
        watcher.longest
    );
    assert_eq!(watcher.open_for, 0, "{what}: a reader is still open");
    assert!(
        folders.actions().contains(&BotAction::CloseScreen),
        "{what}: no Esc in the log"
    );
    assert!(
        probe.after_reader.is_some_and(|count| count > 0),
        "{what}: the bot stopped at the reader"
    );
    replay_bundle(folders.output.path()).unwrap();
}

/// The openings a run saw, as (id, kind, first phase).
fn openings(watcher: &Watcher) -> Vec<(&str, ReaderKind, ReaderPhase)> {
    watcher
        .openings
        .iter()
        .map(|(id, kind, phase)| (id.as_str(), *kind, *phase))
        .collect()
}

/// The chaos audit swings the scripted door twice, and each swing's
/// `use_p_proc` opens vector A's terminal on its menu. Each opening gets
/// one entry by its number key (over the seeds, both: the page, left by Esc
/// back to the menu and Esc again, and the unlock, which closes it) and is
/// left; the door counts as used, so the goal spine never uses it again;
/// and the bot plays the campaign out.
#[test]
fn autoplay_reads_a_scripted_terminal_and_plays_on() {
    let mut chosen = std::collections::BTreeSet::new();
    for seed in TERMINAL_SEEDS {
        let folders = Folders::new(
            &[("cell_console", terminal())],
            Some(opener("cell_console", b"use_p_proc", &[])),
            None,
        );
        let run = run(&folders, seed, true);
        let what = format!("terminal, seed {seed}");
        clean(&folders, &run, &what);
        assert_eq!(
            openings(&run.watcher),
            [("cell_console", ReaderKind::Terminal, ReaderPhase::Menu); 2],
            "{what}"
        );
        let actions = folders.actions();
        assert_eq!(entries(&actions), 2, "{what}: one entry per opening");
        for action in &actions {
            if let BotAction::ReaderEntry { index } = action {
                assert!(*index < 2, "{what}: {action:?}");
                chosen.insert(*index);
            }
        }
        assert_eq!(
            door_uses(&actions),
            2,
            "{what}: the audit's two swings, no more"
        );
    }
    assert_eq!(chosen, [0, 1].into(), "both entries over the seeds");
}

/// The friend's `talk_p_proc` opens vector B's document: the goal spine's
/// talk opens it, one Esc leaves it with no entry chosen, and the bot plays
/// on.
#[test]
fn autoplay_reads_a_scripted_document_and_plays_on() {
    let folders = Folders::new(
        &[("duty_log", fixture::DOCUMENT_TOML.to_owned())],
        None,
        Some(opener("duty_log", b"talk_p_proc", &[])),
    );
    let run = run(&folders, SEED, false);
    clean(&folders, &run, "document");
    assert_eq!(
        openings(&run.watcher),
        [("duty_log", ReaderKind::Document, ReaderPhase::Page)]
    );
    assert_eq!(entries(&folders.actions()), 0);
}

/// A terminal that opens locked out is closed by one Esc each time: no
/// entry, and the door used only by the audit's two swings.
#[test]
fn autoplay_leaves_a_locked_out_terminal() {
    let folders = Folders::new(
        &[("cell_console", lockout())],
        Some(opener("cell_console", b"use_p_proc", &[(ATTEMPTS_GVAR, 3)])),
        None,
    );
    let run = run(&folders, SEED, true);
    clean(&folders, &run, "lockout");
    assert_eq!(
        openings(&run.watcher),
        [("cell_console", ReaderKind::Terminal, ReaderPhase::LockedOut); 2]
    );
    let actions = folders.actions();
    assert_eq!(entries(&actions), 0);
    assert_eq!(door_uses(&actions), 2);
}
