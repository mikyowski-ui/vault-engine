//! Owner brief `docs/ogg-audio-streaming.md` on the desktop: a mod layer's
//! Ogg effects, library sounds and talking-head speech (with its `.lip`),
//! through the world's requests, against the base game's ACM behaviour.
//! Audio is mixed by hand at the mixer rate, so the speech clock the head
//! reads is deterministic (as in `tests.rs`'s talk tests).
use super::test_support::{interactive, synthetic_corpus};
use super::*;
use crate::{config::ModList, preview::PreviewArgs};
use std::path::Path;
use vault_core::ui::cursor::Mode;
use vault_fixtures::mp3 as mp3_fixture;
use vault_fixtures::vorbis as ogg;
use vault_formats::{ByteSource, LocalDirProvider, MemoryDir, MemoryMount, mp3, vorbis};

/// Write `(path, bytes)` files under `root`.
fn write(root: &Path, files: &[(&str, Vec<u8>)]) {
    for (path, bytes) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
}

/// Every file under `root`, by its path relative to `root`.
fn tree(root: &Path) -> MemoryDir {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            found.push((
                relative,
                ByteSource::new(std::fs::read(&path).unwrap()).unwrap(),
            ));
        }
    }
    MemoryDir::new(found).unwrap()
}

/// The corpus at `base` with the layer at `layer`: a folder layer mounted
/// from a path list, as the desktop mounts it, or an in-memory layer
/// (SPEC-023 §3.4).
fn mount(base: &Path, layer: &Path, memory: bool) -> Arc<dyn Vfs> {
    if memory {
        Arc::new(
            MemoryMount {
                loose: Some(tree(base)),
                layers: vec![("mods/voices".into(), tree(layer))],
                ..Default::default()
            }
            .mount()
            .unwrap(),
        )
    } else {
        let vfs: Arc<dyn Vfs> = Arc::new(LocalDirProvider::mount(base).unwrap());
        PreviewArgs::mount_mods(vfs, &ModList::Paths(vec![layer.to_path_buf()])).unwrap()
    }
}

/// The synthetic map over `vfs` with a detached mixer.
fn session(vfs: Arc<dyn Vfs>) -> (MapPreview, Arc<std::sync::Mutex<crate::audio::Mixer>>) {
    let mut preview = MapPreview::load(
        vfs,
        "maps/synthetic.map",
        "english",
        Some("premade/synthetic.gcd"),
        1,
    )
    .unwrap();
    let (audio, mixer) = AudioHandle::detached();
    preview.audio = audio;
    preview.image().unwrap();
    (preview, mixer)
}

fn effect(name: &[u8]) -> WorldEffect {
    WorldEffect::SoundEffect {
        name: name.to_vec(),
        owner: None,
    }
}

/// What `channel` plays over the next `frames` mono output frames.
fn heard(mixer: &std::sync::Mutex<crate::audio::Mixer>, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames];
    mixer.lock().unwrap().fill(&mut out, 1, acm::MIXER_RATE);
    out
}

/// What a decoded mono voice of `samples` plays at `level` on `channel`
/// under `preview`'s master volume.
fn reference(
    preview: &MapPreview,
    samples: Vec<i16>,
    level: i32,
    channel: Channel,
    frames: usize,
) -> Vec<f32> {
    let mut mixer = crate::audio::Mixer::default();
    mixer.set_master(preview.volumes.master);
    assert!(mixer.play(samples.into(), level, channel, false));
    let mut out = vec![0.0; frames];
    mixer.fill(&mut out, 1, acm::MIXER_RATE);
    out
}

/// Sections 3.1, 3.3 and 3.7: a layer's Ogg effect decodes whole to mono at
/// the mixer rate and plays on the effect channel at the ACM effect's
/// level; the four-effect limit counts it; a §3.9 alias stem found only as
/// a layer's `.ogg` resolves.
#[test]
fn layer_ogg_effects_play_as_mono_effects_at_the_acm_level() {
    let corpus = synthetic_corpus();
    write(
        corpus.path(),
        &[("sound/sfx/IB1P1XX1.ACM", sound_fixture::acm('A'))],
    );
    // The base game's ACM effect, for its level.
    let (mut plain, plain_mixer) =
        session(Arc::new(LocalDirProvider::mount(corpus.path()).unwrap()));
    plain.host.world.effects.push_back(effect(b"IB1P1XX1"));
    plain.image().unwrap();
    let acm_level = plain_mixer.lock().unwrap().level(Channel::Effect);
    assert!(acm_level.is_some());
    for memory in [false, true] {
        let layer = tempfile::tempdir().unwrap();
        write(
            layer.path(),
            &[
                // Stereo, left a tone: mixed to mono.
                ("sound/sfx/ib1p1xx1.ogg", ogg::tone_stereo_left()),
                // 44,100 Hz: resampled.
                ("sound/sfx/mamtntan.ogg", ogg::tone_mono_44100()),
            ],
        );
        let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), memory));
        preview.host.world.effects.push_back(effect(b"IB1P1XX1"));
        preview.image().unwrap();
        assert_eq!(mixer.lock().unwrap().level(Channel::Effect), acm_level);
        let samples = vorbis::decode_to_mixer(&ogg::tone_stereo_left(), 1).unwrap();
        assert_eq!(samples.len(), 2205);
        let level = acm_level.unwrap();
        assert_eq!(
            heard(&mixer, 2300),
            reference(&preview, samples, level, Channel::Effect, 2300),
            "memory {memory}"
        );
        assert!(!mixer.lock().unwrap().playing(Channel::Effect));
        // MALIEUAN aliases to MAMTNTAN, which only the layer's Ogg holds.
        preview.host.world.effects.push_back(effect(b"MALIEUAN"));
        preview.image().unwrap();
        let samples = vorbis::decode_to_mixer(&ogg::tone_mono_44100(), 1).unwrap();
        assert_eq!(samples.len(), 2205, "ceil(4410 x 22050 / 44100)");
        assert_eq!(
            heard(&mixer, 2300),
            reference(&preview, samples, level, Channel::Effect, 2300)
        );
        // At most four effects, Ogg ones included.
        for _ in 0..5 {
            preview.host.world.effects.push_back(effect(b"IB1P1XX1"));
        }
        preview.image().unwrap();
        assert_eq!(mixer.lock().unwrap().voices(), crate::audio::EFFECT_VOICES);
    }
}

/// Section 4 item 6: a layer's `.ogg` that cannot decode plays nothing and
/// is reported once; the base `.acm` below it is not used.
#[test]
fn a_layers_broken_ogg_effect_never_falls_back_to_the_base_acm() {
    let corpus = synthetic_corpus();
    write(
        corpus.path(),
        &[("sound/sfx/IB1P1XX1.ACM", sound_fixture::acm('A'))],
    );
    let layer = tempfile::tempdir().unwrap();
    write(
        layer.path(),
        &[("sound/sfx/ib1p1xx1.ogg", b"OggS".to_vec())],
    );
    let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), false));
    for _ in 0..2 {
        preview.host.world.effects.push_back(effect(b"IB1P1XX1"));
        preview.image().unwrap();
        assert!(!mixer.lock().unwrap().playing(Channel::Effect));
    }
    assert!(preview.sounds.failed("sound/sfx/IB1P1XX1.ACM"));
}

/// Sections 3.4-3.5: a looping library sound served by a layer's Ogg
/// streams on its slot at the library level until the slot stops; a
/// library name ending `.ogg` is read as named, from the layer.
#[test]
fn looping_library_ogg_streams_until_its_slot_stops() {
    let corpus = synthetic_corpus();
    let layer = tempfile::tempdir().unwrap();
    write(layer.path(), &[("sound/sfx/loop.ogg", ogg::loop_stream())]);
    let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), false));
    let library = |filename: &[u8], mode| WorldEffect::LibrarySound {
        slot: 2,
        filename: filename.to_vec(),
        mode,
    };
    preview
        .host
        .world
        .effects
        .push_back(library(b"sound\\sfx\\loop.acm", 1));
    preview.image().unwrap();
    assert!(mixer.lock().unwrap().playing(Channel::Library(2)));
    assert_eq!(
        mixer.lock().unwrap().level(Channel::Library(2)),
        Some(sfx::LIBRARY_LEVEL)
    );
    // The world never registered the slot, so the next tick frees it.
    preview.tick(10).unwrap();
    assert!(!mixer.lock().unwrap().playing(Channel::Library(2)));
    // Played once, the `.ogg` name decodes whole and ends with its frames.
    preview
        .host
        .world
        .effects
        .push_back(library(b"SOUND\\SFX\\LOOP.OGG", 0));
    preview.image().unwrap();
    let samples = vorbis::decode_to_mixer(&ogg::loop_stream(), 1).unwrap();
    assert_eq!(
        heard(&mixer, samples.len() + 4),
        reference(
            &preview,
            samples.clone(),
            sfx::LIBRARY_LEVEL,
            Channel::Library(2),
            samples.len() + 4,
        )
    );
}

/// Section 5 item 5: with layers but no `.ogg`, and with no layers, the
/// session plays exactly what it did: the same effect through the alias
/// chain, the same samples at the same level.
#[test]
fn sessions_without_a_layer_ogg_play_what_they_did() {
    let corpus = synthetic_corpus();
    write(
        corpus.path(),
        &[
            ("sound/sfx/MAMTNTAN.ACM", sound_fixture::acm('B')),
            ("sound/sfx/IB1P1XX1.ACM", sound_fixture::acm('A')),
        ],
    );
    let layer = tempfile::tempdir().unwrap();
    write(
        layer.path(),
        &[
            ("sound/sfx/other.acm", sound_fixture::acm('C')),
            ("text/english/readme.txt", b"unrelated".to_vec()),
        ],
    );
    let plain: Arc<dyn Vfs> = Arc::new(LocalDirProvider::mount(corpus.path()).unwrap());
    let mut outputs = Vec::new();
    for vfs in [
        plain,
        mount(corpus.path(), layer.path(), false),
        mount(corpus.path(), layer.path(), true),
    ] {
        let (mut preview, mixer) = session(vfs);
        let mut heard_all = Vec::new();
        for name in [&b"MALIEUAN"[..], b"IB1P1XX1", b"MISSING1"] {
            preview.host.world.effects.push_back(effect(name));
            preview.image().unwrap();
            heard_all.extend(heard(&mixer, 16));
        }
        outputs.push(heard_all);
    }
    assert!(outputs[0].iter().any(|sample| *sample != 0.0));
    assert_eq!(outputs[0], outputs[1]);
    assert_eq!(outputs[0], outputs[2]);
}

/// The head registered by the layer.
const HEAD: i32 = 1;
const HEAD_STEM: &str = "modhd";
/// The reply's phonemes and their speech frames (SPEC-006 §3.11 table).
const PHONEMES: [u8; 4] = [0, 9, 17, 23];

/// How the layer adds its head to the heads list.
#[derive(Clone, Copy, Debug)]
enum HeadRow {
    /// A SPEC-024a `[[art]]` row of category `heads` at row 1, without
    /// fidget counts.
    Registered,
    /// The same row with SPEC-024a Revision 8's `neutral_fidgets = 1`.
    RegisteredFidgets,
    /// Its own `art/heads/heads.lst`, the base row plus row 1.
    ListFile,
}

/// The speech codec the layer ships.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Speech {
    Acm,
    Ogg,
    /// SPEC-010 Revision 4 §8.5.
    Mp3,
    /// SPEC-010 Revision 4 §6.14: two speech clips joined byte for byte.
    OggChain,
}

/// `talk_p_proc`: `start_gdialog` with message list 1 (the base
/// `scripts.lst` row 0), the script's own object, mood 0, head `HEAD`,
/// background 0; the reply message 100 (its sound field `hello`) and the
/// option 101, which ends the conversation.
fn talk_program() -> Vec<u8> {
    use state_fixture::{instruction, program, push, returning};
    let talk = [
        push(1),
        instruction(0x80bc),
        push(0),
        push(HEAD),
        push(0),
        instruction(0x80de),
        instruction(0x811c),
        push(1),
        push(100),
        instruction(0x811e),
        push(1),
        push(101),
        push(0),
        push(50),
        instruction(0x811f),
        instruction(0x811d),
        instruction(0x80df),
    ]
    .concat();
    program(
        &[],
        &[
            (b"start", returning(Vec::new())),
            (b"talk_p_proc", returning(talk)),
        ],
    )
}

/// A version 2 `.lip` (SPEC-010 §2.6) for audio stem `hello` of `samples`
/// samples: `PHONEMES` from byte markers `markers`, the last past the end.
fn lip(samples: usize, markers: [i32; 5]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let words = [2, 0x5800, 0, 0, 2 * samples as i32 + 1, 4, 0, 5];
    for word in words {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    bytes.extend_from_slice(b"hello\0\0\0VOC\0");
    bytes.extend_from_slice(&PHONEMES);
    for position in markers {
        bytes.extend_from_slice(&1_i32.to_be_bytes());
        bytes.extend_from_slice(&position.to_be_bytes());
    }
    bytes
}

/// The talking-head layer: the talk script, its dialogue file, the head's
/// art in every selector, its row, the `.lip` and the speech. Returns the
/// speech's converted sample count.
fn write_layer(root: &Path, row: HeadRow, speech: Speech) -> usize {
    let (audio, samples) = match speech {
        Speech::Acm => {
            let bytes = sound_fixture::acm('B');
            let samples = acm::decode(&bytes).unwrap().samples.len();
            (("sound/speech/modhd/hello.acm", bytes), samples)
        }
        Speech::Ogg => {
            let bytes = ogg::speech_tone();
            let samples = vorbis::decode_to_mixer(&bytes, 1).unwrap().len();
            (("sound/speech/modhd/hello.ogg", bytes), samples)
        }
        Speech::OggChain => {
            let bytes = ogg::chain(&[ogg::speech_tone(), ogg::speech_tone()]);
            let samples = vorbis::decode_to_mixer(&bytes, 1).unwrap().len();
            assert_eq!(samples, 2 * 11025);
            (("sound/speech/modhd/hello.ogg", bytes), samples)
        }
        Speech::Mp3 => {
            let bytes = mp3_fixture::mono_22050();
            let samples = mp3::decode_to_mixer(&bytes, 1).unwrap().len();
            (("sound/speech/modhd/hello.mp3", bytes), samples)
        }
    };
    let quarter = (samples / 4) as i32;
    let markers = [
        0,
        2 * quarter,
        4 * quarter,
        6 * quarter,
        2 * samples as i32 + 1000,
    ];
    let mut files = vec![
        ("scripts/synthetic.int".to_owned(), talk_program()),
        (
            "text/english/dialog/synthetic.msg".to_owned(),
            b"{100}{hello}{Line one.}\n{101}{}{Line two.}\n".to_vec(),
        ),
        (
            "sound/speech/modhd/hello.lip".to_owned(),
            lip(samples, markers),
        ),
        (audio.0.to_owned(), audio.1),
    ];
    let manifest = match row {
        HeadRow::Registered => format!(
            "name = \"Voices\"\n\n[[art]]\ncategory = \"heads\"\nfile = \"{HEAD_STEM}\"\nindex = {HEAD}\n"
        ),
        HeadRow::RegisteredFidgets => {
            vault_fixtures::art::head_manifest("Voices", &[(HEAD_STEM, HEAD as u32, [0, 1, 0])])
        }
        HeadRow::ListFile => {
            files.push((
                "art/heads/heads.lst".to_owned(),
                format!("synth,3,2,1\n{HEAD_STEM},1,1,1\n").into_bytes(),
            ));
            "name = \"Voices\"\n".to_owned()
        }
    };
    files.push(("vault-mod.toml".to_owned(), manifest.into_bytes()));
    for suffix in ["gf1", "nf1", "bf1", "gv", "gn", "ng", "nb", "bn", "bv"] {
        files.push((
            format!("art/heads/{HEAD_STEM}{suffix}.frm"),
            state_fixture::animated_frame(96, 160, &[200, 201]),
        ));
    }
    for suffix in ["gp", "np", "bp"] {
        files.push((
            format!("art/heads/{HEAD_STEM}{suffix}.frm"),
            state_fixture::animated_frame(96, 160, &[210, 211, 212, 213, 214, 215, 216, 217, 218]),
        ));
    }
    let files: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.clone()))
        .collect();
    write(root, &files);
    samples
}

/// No diagnostic about the head's art, the speech or its lip file.
fn assert_quiet(preview: &MapPreview, at: &str) {
    let status = String::from_utf8_lossy(&preview.status).to_ascii_lowercase();
    for word in ["head", "speech", "lip", "art", "sound", "unavailable"] {
        assert!(!status.contains(word), "{at}: {status}");
    }
    for path in [
        "sound/speech/modhd/hello.ACM",
        "sound/speech/modhd/HELLO.ACM",
    ] {
        assert!(!preview.sounds.failed(path), "{at}: {path} failed");
    }
}

/// The speech frame the head shows: (selector, frame).
fn shown(preview: &MapPreview) -> Option<(u8, usize)> {
    let head = preview.host.world.dialogue.head.as_ref()?;
    head.shown.map(|shown| (shown.animation, shown.frame))
}

/// Owner brief §3.6 and §5.3 end to end: talk to the critter, whose script
/// opens the talking head the layer adds and speaks the reply; the mouth
/// follows the `.lip` phonemes at the speech clock's positions, the speech
/// ends at its exact converted sample count, and the conversation closes.
fn talking_head(row: HeadRow, speech: Speech, memory: bool) {
    let corpus = synthetic_corpus();
    let layer = tempfile::tempdir().unwrap();
    let samples = write_layer(layer.path(), row, speech);
    let at = format!("{row:?} {speech:?} memory {memory}");
    let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), memory));
    preview.hud.mode = Mode::Arrow;
    assert!(preview.tap([336, 170]), "{at}");
    preview.image().unwrap();
    let dialogue = &preview.host.world.dialogue;
    assert!(dialogue.open, "{at}: the conversation opens");
    let head = dialogue.head.as_ref().expect("a talking head");
    assert_eq!(head.definition.stem, HEAD_STEM, "{at}");
    assert_eq!(head.missing_art, None, "{at}");
    let speech_art = head.mood.speech();
    if let HeadRow::Registered = row {
        // Without counts the head opens waiting on its speech art.
        assert_eq!(
            (head.phase, head.animation, head.definition.counts),
            (vault_core::dialogue::HeadPhase::Waiting, speech_art, [0; 3]),
            "{at}"
        );
    }
    if let HeadRow::RegisteredFidgets = row {
        // SPEC-006 §3.11 session start: the neutral mood's count of 1
        // chose variant 1 of its fidget, with no diagnostic, and the
        // speech that started at once keeps it unshown.
        assert_eq!(head.definition.counts, [0, 1, 0], "{at}");
        assert_eq!(head.mood, vault_core::dialogue::Mood::Neutral, "{at}");
        assert_eq!(
            (
                head.phase,
                head.animation,
                head.variant,
                head.diagnostic.as_deref()
            ),
            (vault_core::dialogue::HeadPhase::Fidget, 4, 1, None),
            "{at}"
        );
        assert!(
            head.shown.is_none_or(|shown| shown.animation == speech_art),
            "{at}: no fidget frame while the speech plays"
        );
    }
    assert_eq!(dialogue.speech.as_deref(), Some(&b"hello"[..]), "{at}");
    assert!(preview.speaking, "{at}: the speech plays");
    assert_eq!(
        mixer.lock().unwrap().level(Channel::Speech),
        Some(sfx::speech_level(preview.volumes.speech)),
        "{at}: trunc(0.69 x V)"
    );
    assert_quiet(&preview, &at);
    // Mix the speech to frame `to` and run a head tick.
    let mut played = 0;
    let mut now = 1000;
    let mut advance = |preview: &mut MapPreview, to: usize| {
        heard(&mixer, to - played);
        played = to;
        now += 50;
        preview.tick(now).unwrap();
    };
    let quarter = samples / 4;
    // SPEC-010 §3.12: phoneme j shows while pos(j) < p <= pos(j + 1), with
    // p the speech position in bytes, two per converted sample.
    for (step, to) in [1, quarter + 1, 2 * quarter + 1, 3 * quarter + 1]
        .into_iter()
        .enumerate()
    {
        advance(&mut preview, to);
        let frame = usize::from(vault_core::dialogue::PHONEMES[usize::from(PHONEMES[step])]);
        assert_eq!(
            shown(&preview),
            Some((speech_art, frame)),
            "{at}: phoneme {step}"
        );
        assert_eq!(preview.audio.speech_position(), Some(2 * to as u64), "{at}");
    }
    // The speech lasts exactly its converted sample count.
    advance(&mut preview, samples - 1);
    assert!(preview.host.world.dialogue.speech.is_some(), "{at}");
    assert_eq!(
        preview.audio.speech_position(),
        Some(2 * (samples as u64 - 1)),
        "{at}"
    );
    advance(&mut preview, samples);
    assert_eq!(preview.audio.speech_position(), None, "{at}");
    assert!(
        preview.host.world.dialogue.speech.is_none(),
        "{at}: it ended"
    );
    assert_eq!(
        shown(&preview),
        Some((speech_art, 0)),
        "{at}: speech frame 0"
    );
    assert!(!preview.speaking, "{at}");
    assert_quiet(&preview, &at);
    // The first idle tick reports what the session-start fidget choice
    // found. A registered row has no fidgets (SPEC-024a §2.4 rows carry no
    // counts; the SPEC-006 §3.11 safe rule): its one diagnostic, and the
    // head keeps speech frame 0. The listed head has its fidget art.
    advance(&mut preview, samples);
    let head = preview.host.world.dialogue.head.as_ref().unwrap();
    assert_eq!(head.missing_art, None, "{at}: no art is missing");
    match row {
        HeadRow::Registered => {
            assert_eq!(
                String::from_utf8_lossy(&preview.status),
                format!("head {HEAD} has no fidget art to select"),
                "{at}"
            );
            assert_eq!(shown(&preview), Some((speech_art, 0)), "{at}");
            preview.status.clear();
        }
        HeadRow::ListFile => assert_quiet(&preview, &at),
        HeadRow::RegisteredFidgets => {
            // Revision 8: the registered head idles as a listed head with
            // a neutral count of 1 does. The wait runs from the retained
            // timestamp; at the 10-second threshold it draws the next
            // threshold and the fidget, then shows `modhdnf1.frm` frame 0,
            // plays its second frame and returns to frame 0, waiting.
            assert_quiet(&preview, &at);
            assert_eq!(shown(&preview), Some((speech_art, 0)), "{at}");
            let speaking = preview.image().unwrap().pixels().to_vec();
            let mut idle_frames = Vec::new();
            // 50 ms a tick: the threshold is reached within 200 ticks.
            for _ in 0..400 {
                if idle_frames.len() == 3 {
                    break;
                }
                advance(&mut preview, samples);
                let head = preview.host.world.dialogue.head.as_ref().unwrap();
                if let Some(frame) = head.shown.filter(|shown| shown.animation == 4)
                    && idle_frames.last() != Some(&(frame.variant, frame.frame, head.phase))
                {
                    idle_frames.push((frame.variant, frame.frame, head.phase));
                }
                assert_quiet(&preview, &at);
            }
            use vault_core::dialogue::HeadPhase::{Fidget, Waiting};
            assert_eq!(
                idle_frames,
                [(1, 0, Fidget), (1, 1, Fidget), (1, 0, Waiting)],
                "{at}"
            );
            let head = preview.host.world.dialogue.head.as_ref().unwrap();
            assert_eq!(
                head.shown_path().as_deref(),
                Some("art/heads/modhdnf1.frm"),
                "{at}"
            );
            assert_eq!(
                (head.missing_art.as_ref(), head.diagnostic.as_ref()),
                (None, None),
                "{at}"
            );
            // The idle portrait is what the dialogue view draws now.
            assert_ne!(preview.image().unwrap().pixels(), &speaking[..], "{at}");
            assert!(preview.status.is_empty(), "{at}: zero diagnostics");
        }
    }
    // The option ends the conversation.
    preview.host.choose_dialogue(Some(0)).unwrap();
    preview.image().unwrap();
    assert!(!preview.host.world.dialogue.open, "{at}: it closes");
    assert!(!mixer.lock().unwrap().playing(Channel::Speech), "{at}");
    assert_quiet(&preview, &at);
}

#[test]
fn an_ogg_talking_head_lip_syncs_from_a_layer_heads_list() {
    for memory in [false, true] {
        talking_head(HeadRow::ListFile, Speech::Ogg, memory);
    }
}

#[test]
fn an_acm_talking_head_from_a_layer_heads_list_behaves_as_before() {
    for memory in [false, true] {
        talking_head(HeadRow::ListFile, Speech::Acm, memory);
    }
}

#[test]
fn an_ogg_talking_head_lip_syncs_with_registered_head_art() {
    for memory in [false, true] {
        talking_head(HeadRow::Registered, Speech::Ogg, memory);
    }
}

#[test]
fn an_acm_talking_head_with_registered_head_art_behaves_as_before() {
    for memory in [false, true] {
        talking_head(HeadRow::Registered, Speech::Acm, memory);
    }
}

/// SPEC-024a Revision 8: a registered `heads` row with `neutral_fidgets =
/// 1` and its fidget art in the layer shows its idle fidget after `.ogg`
/// speech, with the mouth following the `.lip` track during it and no
/// diagnostic.
#[test]
fn an_ogg_talking_head_with_registered_fidget_counts_idles_after_speech() {
    for memory in [false, true] {
        talking_head(HeadRow::RegisteredFidgets, Speech::Ogg, memory);
    }
}

/// The ACM twin of the test above.
#[test]
fn an_acm_talking_head_with_registered_fidget_counts_idles_after_speech() {
    for memory in [false, true] {
        talking_head(HeadRow::RegisteredFidgets, Speech::Acm, memory);
    }
}

/// The plain base game: the synthetic corpus's own head and ACM speech,
/// with no layer, still lip-syncs as `tests.rs` expects.
#[test]
fn the_base_games_talking_head_is_untouched() {
    let corpus = synthetic_corpus();
    let preview = interactive(corpus.path());
    assert_eq!(preview.host.assets.vfs.mod_layers(), 0);
    assert!(!sfx::layer_ogg(
        &*preview.host.assets.vfs,
        "sound/speech/synth/hello.acm"
    ));
}

/// SPEC-010 Revision 3 §7.3: a headless reply's speech, found by the world
/// in a layer, plays on the speech channel at the speech level with no
/// lip-sync; the next speech replaces it and a stop silences it.
#[test]
fn headless_speech_plays_a_layer_file_on_the_speech_channel() {
    let corpus = synthetic_corpus();
    for memory in [false, true] {
        let layer = tempfile::tempdir().unwrap();
        write(
            layer.path(),
            &[("sound/speech/fnv/gs/0012ab_1.ogg", ogg::tone_mono_44100())],
        );
        let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), memory));
        let hash = preview.host.world.state_hash();
        let path = "sound/speech/fnv/gs/0012ab_1.acm".to_owned();
        preview
            .host
            .world
            .effects
            .push_back(WorldEffect::HeadlessSpeech(path.clone()));
        preview.image().unwrap();
        let level = vault_formats::lip::speech_volume(preview.volumes.speech);
        assert_eq!(mixer.lock().unwrap().level(Channel::Speech), Some(level));
        assert!(preview.host.world.dialogue.lip_sync.is_none());
        let samples = vorbis::decode_to_mixer(&ogg::tone_mono_44100(), 1).unwrap();
        assert_eq!(
            heard(&mixer, 2300),
            reference(&preview, samples, level, Channel::Speech, 2300),
            "memory {memory}"
        );
        // Again, then stopped as a choice or the dialogue's end stops it.
        preview
            .host
            .world
            .effects
            .push_back(WorldEffect::HeadlessSpeech(path));
        preview.image().unwrap();
        assert!(mixer.lock().unwrap().playing(Channel::Speech));
        preview
            .host
            .world
            .effects
            .push_back(WorldEffect::StopSpeech);
        preview.image().unwrap();
        assert!(!mixer.lock().unwrap().playing(Channel::Speech));
        assert_eq!(preview.host.world.state_hash(), hash);
    }
}

/// SPEC-010 Revision 3 §7.4-7.5: `mod_speak` and `mod_play_sfx_at` sounds
/// play on the effect channel at the level an effect owned by the same
/// object gets (§3.11 with its on-screen test), near and far, and count
/// toward the four-effect limit without touching speech.
#[test]
fn object_sounds_play_at_the_objects_effect_volume() {
    let corpus = synthetic_corpus();
    write(
        corpus.path(),
        &[("sound/sfx/IB1P1XX1.ACM", sound_fixture::acm('A'))],
    );
    let layer = tempfile::tempdir().unwrap();
    write(
        layer.path(),
        &[
            ("sound/speech/bark.ogg", ogg::tone_mono_44100()),
            ("sound/sfx/fnv/door.ogg", ogg::tone_stereo_left()),
        ],
    );
    let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), false));
    let npc = super::test_support::npc(&preview);
    let near = preview.host.world.get(npc).unwrap().raw.hex;
    let mut levels = Vec::new();
    for hex in [near, Some(0)] {
        preview.host.world.get_mut(npc).unwrap().raw.hex = hex;
        // The level of an ordinary effect the object owns.
        preview
            .host
            .world
            .effects
            .push_back(WorldEffect::SoundEffect {
                name: b"IB1P1XX1".to_vec(),
                owner: Some(npc),
            });
        preview.image().unwrap();
        let owned = mixer.lock().unwrap().level(Channel::Effect);
        assert!(owned.is_some());
        heard(&mixer, 4000);
        for path in ["sound/speech/bark.acm", "sound/sfx/fnv/door.ogg"] {
            preview
                .host
                .world
                .effects
                .push_back(WorldEffect::ObjectSound {
                    path: path.into(),
                    object: npc,
                });
            preview.image().unwrap();
            assert_eq!(
                mixer.lock().unwrap().level(Channel::Effect),
                owned,
                "{path}"
            );
            assert!(!mixer.lock().unwrap().playing(Channel::Speech));
            heard(&mixer, 4000);
        }
        levels.push(owned.unwrap());
    }
    assert!(
        levels[1] < levels[0],
        "the far object is quieter: {levels:?}"
    );
    // A fifth sound fails quietly.
    for _ in 0..5 {
        preview
            .host
            .world
            .effects
            .push_back(WorldEffect::ObjectSound {
                path: "sound/speech/bark.acm".into(),
                object: npc,
            });
    }
    preview.image().unwrap();
    assert_eq!(mixer.lock().unwrap().voices(), crate::audio::EFFECT_VOICES);
}

/// SPEC-010 Revision 4 §6.14: a chained Ogg speech plays as one sound, and
/// the mouth follows the `.lip` track over the whole chain's length.
#[test]
fn spec010_rev4_chained_ogg_speech_lip_syncs_for_its_whole_length() {
    for memory in [false, true] {
        talking_head(HeadRow::ListFile, Speech::OggChain, memory);
    }
}

/// SPEC-010 Revision 4 §8.5 and §8.8: a layer's `.mp3` speech beside the
/// reply's `.acm` name plays, the mouth follows the `.lip` track, and the
/// speech lasts exactly the MP3's decoded length at the mixer rate.
#[test]
fn spec010_rev4_an_mp3_talking_head_lip_syncs_for_its_decoded_length() {
    let samples = mp3::decode_to_mixer(&mp3_fixture::mono_22050(), 1)
        .unwrap()
        .len();
    assert_eq!(samples, 5760, "10 MPEG-2 frames at 22,050 Hz, untrimmed");
    for memory in [false, true] {
        talking_head(HeadRow::ListFile, Speech::Mp3, memory);
        talking_head(HeadRow::Registered, Speech::Mp3, memory);
    }
}

/// SPEC-010 Revision 4 §8.5: a layer's `.mp3` effect beside an `.acm`
/// name decodes whole to mono at the mixer rate and plays on the effect
/// channel at the ACM effect's level; a §3.9 alias stem found only as a
/// layer's `.mp3` resolves; a same-stem `.ogg` in the layer wins.
#[test]
fn spec010_rev4_layer_mp3_effects_play_and_ogg_wins() {
    let corpus = synthetic_corpus();
    write(
        corpus.path(),
        &[("sound/sfx/IB1P1XX1.ACM", sound_fixture::acm('A'))],
    );
    let (mut plain, plain_mixer) =
        session(Arc::new(LocalDirProvider::mount(corpus.path()).unwrap()));
    plain.host.world.effects.push_back(effect(b"IB1P1XX1"));
    plain.image().unwrap();
    let level = plain_mixer.lock().unwrap().level(Channel::Effect).unwrap();
    for memory in [false, true] {
        let layer = tempfile::tempdir().unwrap();
        write(
            layer.path(),
            &[
                // Joint stereo at 44,100 Hz: mixed to mono and resampled.
                ("sound/sfx/ib1p1xx1.mp3", mp3_fixture::joint_44100()),
                ("sound/sfx/mamtntan.mp3", mp3_fixture::mono_48000_crc()),
                ("sound/sfx/both.mp3", mp3_fixture::joint_44100()),
                ("sound/sfx/both.ogg", ogg::tone_mono_22050()),
            ],
        );
        let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), memory));
        for (name, samples) in [
            (
                &b"IB1P1XX1"[..],
                mp3::decode_to_mixer(&mp3_fixture::joint_44100(), 1).unwrap(),
            ),
            (
                b"MALIEUAN",
                mp3::decode_to_mixer(&mp3_fixture::mono_48000_crc(), 1).unwrap(),
            ),
            (
                b"BOTH",
                vorbis::decode_to_mixer(&ogg::tone_mono_22050(), 1).unwrap(),
            ),
        ] {
            preview.host.world.effects.push_back(effect(name));
            preview.image().unwrap();
            let at = format!("{} memory {memory}", String::from_utf8_lossy(name));
            assert_eq!(
                mixer.lock().unwrap().level(Channel::Effect),
                Some(level),
                "{at}"
            );
            let frames = samples.len() + 100;
            assert_eq!(
                heard(&mixer, frames),
                reference(&preview, samples, level, Channel::Effect, frames),
                "{at}"
            );
        }
    }
}

/// SPEC-010 Revision 4 §8.6: a layer's `.mp3` with no frame plays nothing
/// and is reported once; the base `.acm` below it is not used.
#[test]
fn spec010_rev4_a_layers_broken_mp3_effect_plays_nothing() {
    let corpus = synthetic_corpus();
    write(
        corpus.path(),
        &[("sound/sfx/IB1P1XX1.ACM", sound_fixture::acm('A'))],
    );
    let layer = tempfile::tempdir().unwrap();
    write(
        layer.path(),
        &[("sound/sfx/ib1p1xx1.mp3", vec![0x55; 3000])],
    );
    let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), false));
    for _ in 0..2 {
        preview.host.world.effects.push_back(effect(b"IB1P1XX1"));
        preview.image().unwrap();
        assert!(!mixer.lock().unwrap().playing(Channel::Effect));
    }
    assert!(preview.sounds.failed("sound/sfx/IB1P1XX1.ACM"));
}

/// SPEC-010 Revision 4 §8.8: a looping library sound served by a layer's
/// `.mp3` streams on its slot; a library name ending `.mp3` is read as
/// named from the layer and, played once, decodes whole.
#[test]
fn spec010_rev4_looping_library_mp3_streams() {
    let corpus = synthetic_corpus();
    let layer = tempfile::tempdir().unwrap();
    write(
        layer.path(),
        &[("sound/sfx/loop.mp3", mp3_fixture::mono_22050())],
    );
    let (mut preview, mixer) = session(mount(corpus.path(), layer.path(), false));
    let library = |filename: &[u8], mode| WorldEffect::LibrarySound {
        slot: 1,
        filename: filename.to_vec(),
        mode,
    };
    preview
        .host
        .world
        .effects
        .push_back(library(b"sound\\sfx\\loop.acm", 1));
    preview.image().unwrap();
    assert!(mixer.lock().unwrap().playing(Channel::Library(1)));
    preview.tick(10).unwrap();
    assert!(!mixer.lock().unwrap().playing(Channel::Library(1)));
    preview
        .host
        .world
        .effects
        .push_back(library(b"SOUND\\SFX\\LOOP.MP3", 0));
    preview.image().unwrap();
    let samples = mp3::decode_to_mixer(&mp3_fixture::mono_22050(), 1).unwrap();
    assert_eq!(
        heard(&mixer, samples.len() + 4),
        reference(
            &preview,
            samples.clone(),
            sfx::LIBRARY_LEVEL,
            Channel::Library(1),
            samples.len() + 4,
        )
    );
}
