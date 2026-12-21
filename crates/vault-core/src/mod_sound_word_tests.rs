//! SPEC-010 Revision 3 §7 and SPEC-024a Revision 10: headless dialogue
//! speech from mod layers, `mod_speak`, `mod_play_sfx_at` and
//! `mod_add_karma`, through synthetic messages and programs.
use crate::{
    CharacterSheet, GameProfile, ObjectRef, WorldEffect, WorldHost, WorldState,
    dialogue::{HeadDefinition, HeadIdle, Mood, TalkingHead},
    fixture_world as fixture,
    spec024_tests::{
        Op::{self, I, S, W},
        diagnostics, run_as,
    },
    test_support::TestAssets,
};
use std::sync::Arc;
use vault_formats::{MsgCatalog, Prototype};
use vault_vm::{RunOutcome, WordSet};

const SPEAK: u16 = 0x830c;
const SFX_AT: u16 = 0x830d;
const KARMA: u16 = 0x830e;
const LINE: &str = "sound/speech/fnv/goodsprings/0012ab_1.ogg";

/// One mod layer holding [`LINE`] and `sound/speech/bark.acm`; list 5 with
/// a voiced line, a base-only line, bad names and a silent line; and a
/// critter `abel` as the dialogue target.
fn layered(layers: usize) -> (WorldHost<TestAssets>, ObjectRef) {
    let mut assets = TestAssets {
        layers,
        ..TestAssets::default()
    };
    if layers > 0 {
        assets.layer_audio.insert(LINE.to_owned());
        assets
            .layer_audio
            .insert("sound/speech/bark.acm".to_owned());
        assets
            .layer_audio
            .insert("sound/sfx/fnv/door.ogg".to_owned());
    }
    assets.catalogs.insert(
        5,
        MsgCatalog::parse(
            b"{200}{fnv/goodsprings/0012ab_1}{Voiced}\n{201}{basegame}{Base only}\n\
              {202}{../escape}{Bad}\n{203}{a\\b}{Bad}\n{204}{}{Silent}\n{205}{a b}{Bad}",
        )
        .unwrap(),
    );
    let mut host = WorldHost::new(
        WorldState::new(CharacterSheet::default(), 1).unwrap(),
        assets,
    );
    let abel = host
        .world
        .spawn(
            Arc::new(Prototype::parse(&fixture::prototype(1, 0)).unwrap()),
            20100,
            0,
        )
        .unwrap();
    host.world.dialogue.target = abel;
    host.world.effects.clear();
    (host, abel)
}
/// A talk session with no talking head.
fn headless(host: &mut WorldHost<TestAssets>) {
    let target = host.world.dialogue.target;
    host.world.dialogue.talking = true;
    host.world.dialogue.start(target, 1, 0, None).unwrap();
    host.world.effects.clear();
}
fn sounds(host: &mut WorldHost<TestAssets>) -> Vec<WorldEffect> {
    host.world
        .effects
        .drain(..)
        .filter(|effect| !matches!(effect, WorldEffect::Diagnostic(_)))
        .collect()
}
fn run(host: &mut WorldHost<TestAssets>, ops: &[Op]) -> crate::spec024_tests::Run {
    run_as(host, ops, &WordSet::FALLOUT2.with_mods(true), 60)
}

#[test]
fn spec010_rev3_headless_reply_plays_from_a_layer() {
    let (mut host, _) = layered(1);
    headless(&mut host);
    let hash = host.world.state_hash();
    let rng = host.world.rng.clone();
    assert_eq!(host.spoken_message(5, 200).unwrap().text, b"Voiced");
    assert_eq!(
        host.world.effects.drain(..).collect::<Vec<_>>(),
        [WorldEffect::HeadlessSpeech(
            "sound/speech/fnv/goodsprings/0012ab_1.acm".into()
        )]
    );
    // Presentation only: no speech or lip-sync state, no draw, same hash.
    assert!(host.world.dialogue.speech.is_none());
    assert!(host.world.dialogue.lip_sync.is_none());
    assert_eq!(host.world.rng, rng);
    assert_eq!(host.world.state_hash(), hash);
    // A choice stops it, as it stops any speech.
    host.world.dialogue.waiting = true;
    let _ = host.choose_dialogue(None);
    assert!(sounds(&mut host).contains(&WorldEffect::StopSpeech));
}

#[test]
fn spec010_rev3_headless_speech_never_reads_the_base_data() {
    // A sound field only the base data could serve plays nothing.
    let (mut host, _) = layered(1);
    headless(&mut host);
    host.spoken_message(5, 201);
    assert!(host.world.effects.is_empty());
    // With no mod layer nothing happens at all, not even a diagnostic for
    // a name the rule would refuse: the base games are unchanged.
    let (mut host, _) = layered(0);
    headless(&mut host);
    for id in [200, 201, 202, 203, 204] {
        host.spoken_message(5, id);
    }
    assert!(host.world.effects.is_empty());
}

#[test]
fn spec010_rev3_headless_speech_refuses_bad_names_once() {
    let (mut host, _) = layered(1);
    headless(&mut host);
    for id in [202, 203, 205] {
        host.spoken_message(5, id);
        let lines = diagnostics(&mut host);
        assert_eq!(lines.len(), 1, "{id}: {lines:?}");
        assert!(lines[0].starts_with("headless speech"), "{lines:?}");
    }
    // An empty field requests nothing and says nothing.
    host.spoken_message(5, 204);
    assert!(host.world.effects.is_empty());
}

#[test]
fn spec010_rev3_a_talking_head_keeps_the_head_path() {
    let (mut host, _) = layered(1);
    let head = TalkingHead::without_fidget(
        HeadDefinition {
            index: 3,
            stem: "harry".into(),
            counts: [0; 3],
        },
        Mood::Neutral,
        HeadIdle::default(),
    );
    let target = host.world.dialogue.target;
    host.world.dialogue.talking = true;
    host.world.dialogue.start(target, 1, 0, Some(head)).unwrap();
    host.world.effects.clear();
    host.spoken_message(5, 200);
    let effects = sounds(&mut host);
    assert_eq!(
        effects,
        [WorldEffect::Speech(b"fnv/goodsprings/0012ab_1".to_vec())]
    );
}

#[test]
fn spec024a_rev10_mod_speak_issues_a_bark_at_the_object() {
    let (mut host, abel) = layered(1);
    let hash = host.world.state_hash();
    let issued = run(&mut host, &[I(abel as i32), S(b"bark"), W(SPEAK)]);
    assert_eq!(issued.result, Ok(RunOutcome::FragmentEnd));
    assert_eq!(issued.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/speech/bark.acm".into(),
            object: abel
        }]
    );
    assert_eq!(host.world.state_hash(), hash);
    // Subfolders and an Ogg-backed stem.
    let ogg = run(
        &mut host,
        &[I(abel as i32), S(b"fnv/goodsprings/0012ab_1"), W(SPEAK)],
    );
    assert_eq!(ogg.ints(), [1]);
    assert!(diagnostics(&mut host).is_empty());
}

#[test]
fn spec024a_rev10_mod_speak_refusals_push_0_with_one_diagnostic() {
    let (mut host, abel) = layered(1);
    let object = abel as i32;
    for (case, ops) in [
        vec![I(0), S(b"bark"), W(SPEAK)],
        vec![I(object), S(b""), W(SPEAK)],
        vec![I(object), S(b"../bark"), W(SPEAK)],
        vec![I(object), S(b"a\\bark"), W(SPEAK)],
        vec![I(object), S(b"/bark"), W(SPEAK)],
        // Only the base data could hold it.
        vec![I(object), S(b"basegame"), W(SPEAK)],
    ]
    .into_iter()
    .enumerate()
    {
        let refused = run(&mut host, &ops);
        assert_eq!(refused.ints(), [0], "{case}");
        let effects: Vec<_> = host.world.effects.drain(..).collect();
        assert_eq!(effects.len(), 1, "{case}: {effects:?}");
        assert!(
            matches!(&effects[0], WorldEffect::Diagnostic(line) if line.starts_with("mod_speak")),
            "{effects:?}"
        );
    }
    // A text where the object goes fails the operand check (§7.2): 0.
    let failed = run(&mut host, &[S(b"abel"), S(b"bark"), W(SPEAK)]);
    assert_eq!(failed.ints(), [0]);
    assert!(sounds(&mut host).is_empty());
}

#[test]
fn spec024a_rev10_mod_play_sfx_at_reads_effect_names() {
    let (mut host, abel) = layered(1);
    let object = abel as i32;
    let mut assets_effects = std::collections::BTreeSet::new();
    assets_effects.insert(b"WAE1XXX1".to_vec());
    host.assets.effects = Some(assets_effects);
    // A base effect name, through the §3.9 chain with no owner.
    let issued = run(&mut host, &[I(object), S(b"WAE1XXX1"), W(SFX_AT)]);
    assert_eq!(issued.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/sfx/WAE1XXX1.ACM".into(),
            object: abel
        }]
    );
    // An `.ogg` name is read as named, from the layers only.
    let ogg = run(&mut host, &[I(object), S(b"fnv/door.ogg"), W(SFX_AT)]);
    assert_eq!(ogg.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/sfx/fnv/door.ogg".into(),
            object: abel
        }]
    );
    for (case, ops) in [
        vec![I(0), S(b"WAE1XXX1"), W(SFX_AT)],
        vec![I(object), S(b"MISSING"), W(SFX_AT)],
        vec![I(object), S(b"gone.ogg"), W(SFX_AT)],
        vec![I(object), S(b"..\\x"), W(SFX_AT)],
    ]
    .into_iter()
    .enumerate()
    {
        let refused = run(&mut host, &ops);
        assert_eq!(refused.ints(), [0], "{case}");
        let lines = diagnostics(&mut host);
        assert_eq!(lines.len(), 1, "{case}: {lines:?}");
        assert!(lines[0].starts_with("mod_play_sfx_at"), "{lines:?}");
    }
}

#[test]
fn spec024a_rev10_sound_words_are_refused_without_manifest_scripting() {
    let load = |word: u16, set: &WordSet| {
        let mut bytes =
            crate::fixture_state::program(&[], &[(b"body", word.to_be_bytes().to_vec())]);
        bytes.extend(0x8000u16.to_be_bytes());
        vault_vm::IntProgram::parse_in(&bytes, set, false).is_ok()
    };
    for word in [SPEAK, SFX_AT, KARMA] {
        for set in [
            WordSet::FALLOUT1,
            WordSet::FALLOUT2,
            WordSet::FALLOUT2_SFALL,
        ] {
            assert!(!load(word, &set), "{word:#x}");
            assert!(load(word, &set.with_mods(true)), "{word:#x}");
        }
    }
    assert!(!load(0x8315, &WordSet::FALLOUT2.with_mods(true)));
}

#[test]
fn spec024a_rev10_mod_add_karma_fallout2_sheet_without_a_floor() {
    let (mut host, _) = layered(1);
    host.assets.profile = GameProfile::Fallout2;
    host.world.player_sheet_mut().unwrap().karma = 5;
    // The sheet's karma is ordinary saved state, written as any sheet
    // write is.
    assert_eq!(run(&mut host, &[I(20), W(KARMA)]).ints(), [25]);
    assert_eq!(host.world.player_sheet().unwrap().karma, 25);
    // Below zero, with no floor.
    assert_eq!(run(&mut host, &[I(-40), W(KARMA)]).ints(), [-15]);
    assert_eq!(host.world.player_sheet().unwrap().karma, -15);
    // Saturating within i32.
    assert_eq!(run(&mut host, &[I(i32::MIN), W(KARMA)]).ints(), [i32::MIN]);
    assert!(diagnostics(&mut host).is_empty());
}

#[test]
fn spec024a_rev10_mod_add_karma_fallout1_campaign_variable_155() {
    let (mut host, _) = layered(1);
    host.assets.profile = GameProfile::Fallout1;
    let mut gvars = vec![0; 200];
    gvars[155] = 3;
    host.world.gvars = Some(gvars);
    let sheet_karma = host.world.player_sheet().unwrap().karma;
    assert_eq!(run(&mut host, &[I(-10), W(KARMA)]).ints(), [-7]);
    assert_eq!(host.world.gvars.as_ref().unwrap()[155], -7);
    assert_eq!(host.world.player_sheet().unwrap().karma, sheet_karma);
    host.world.gvars.as_mut().unwrap()[155] = i32::MAX - 1;
    assert_eq!(run(&mut host, &[I(5), W(KARMA)]).ints(), [i32::MAX]);
    assert!(diagnostics(&mut host).is_empty());
}

#[test]
fn spec024a_rev10_mod_add_karma_refuses_with_nowhere_to_add() {
    // Fallout 1 with no campaign variables, or too few.
    let (mut host, _) = layered(1);
    host.assets.profile = GameProfile::Fallout1;
    host.world.gvars = None;
    let hash = host.world.state_hash();
    assert_eq!(run(&mut host, &[I(10), W(KARMA)]).ints(), [0]);
    assert_eq!(diagnostics(&mut host).len(), 1);
    host.world.gvars = Some(vec![0; 155]);
    assert_eq!(run(&mut host, &[I(10), W(KARMA)]).ints(), [0]);
    assert_eq!(diagnostics(&mut host).len(), 1);
    host.world.gvars = None;
    assert_eq!(host.world.state_hash(), hash);
    // Fallout 2 with no player sheet.
    host.assets.profile = GameProfile::Fallout2;
    let player = host.world.player;
    host.world.get_mut(player).unwrap().character = None;
    assert_eq!(run(&mut host, &[I(10), W(KARMA)]).ints(), [0]);
    let lines = diagnostics(&mut host);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("mod_add_karma"), "{lines:?}");
}

/// SPEC-010 Revision 4 §8.5: an `.mp3` beside an `.acm` name counts as the
/// layer's audio for `mod_speak` and for the effect chain of
/// `mod_play_sfx_at`; a name ending `.mp3` is read as named, from the
/// layers only.
#[test]
fn spec010_rev4_mod_sound_words_find_mp3_files() {
    let (mut host, abel) = layered(1);
    let object = abel as i32;
    for path in [
        "sound/speech/fnv/radio.mp3",
        "sound/sfx/fnv/gate.mp3",
        "sound/sfx/mp3only.mp3",
    ] {
        host.assets.layer_audio.insert(path.to_owned());
    }
    // A stem backed only by an `.mp3`.
    let spoken = run(&mut host, &[I(object), S(b"fnv/radio"), W(SPEAK)]);
    assert_eq!(spoken.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/speech/fnv/radio.acm".into(),
            object: abel
        }]
    );
    // Named directly.
    let named = run(&mut host, &[I(object), S(b"fnv/radio.mp3"), W(SPEAK)]);
    assert_eq!(named.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/speech/fnv/radio.mp3".into(),
            object: abel
        }]
    );
    let gate = run(&mut host, &[I(object), S(b"fnv/gate.mp3"), W(SFX_AT)]);
    assert_eq!(gate.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/sfx/fnv/gate.mp3".into(),
            object: abel
        }]
    );
    // An effect stem whose only file is the layer's `.mp3`.
    let stem = run(&mut host, &[I(object), S(b"MP3ONLY"), W(SFX_AT)]);
    assert_eq!(stem.ints(), [1]);
    assert_eq!(
        sounds(&mut host),
        [WorldEffect::ObjectSound {
            path: "sound/sfx/MP3ONLY.ACM".into(),
            object: abel
        }]
    );
    // An `.mp3` no layer holds is refused with one diagnostic.
    let gone = run(&mut host, &[I(object), S(b"gone.mp3"), W(SFX_AT)]);
    assert_eq!(gone.ints(), [0]);
    assert_eq!(diagnostics(&mut host).len(), 1);
}
