//! SPEC-010 Revision 4 section 8 on the desktop's music player: a mod
//! layer's `.mp3` beside a music `.acm` name streams on the music voice
//! exactly as a decoded voice of the decoder's frames would play, loops as
//! a whole, loses to a same-stem `.ogg`, and a broken one plays nothing.
use super::stream::{self, LoopPlan, PumpEnd, Ring};
use super::*;
use std::path::Path;
use vault_fixtures::mp3 as fixtures;
use vault_fixtures::vorbis as ogg;
use vault_formats::{LayeredVfs, LocalDirProvider, ModLayer, mp3, vorbis};

/// A base folder and one folder layer, each holding `(path, bytes)` files,
/// mounted as the desktop mounts mods.
fn mount(root: &Path, base: &[(&str, Vec<u8>)], layer: &[(&str, Vec<u8>)]) -> Arc<dyn Vfs> {
    for (folder, files) in [("base", base), ("layer", layer)] {
        for (path, bytes) in files {
            let file = root.join(folder).join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        }
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let base = Arc::new(LocalDirProvider::mount(root.join("base")).unwrap());
    let layer = ModLayer::new(
        "mods/music",
        Some(LocalDirProvider::mount(root.join("layer")).unwrap()),
        None,
        None,
    );
    Arc::new(LayeredVfs::new(base, vec![layer]))
}

/// What the music voice plays over `frames` stereo frames, each chunk
/// filled once the worker has caught up.
fn heard(mixer: &Mutex<Mixer>, ring: &Ring, frames: usize) -> Vec<f32> {
    let mut out = Vec::new();
    while out.len() < frames * 2 {
        ring.wait_ready();
        let mut chunk = vec![0.0; 2205 * 2];
        lock(mixer).fill(&mut chunk, 2, MIXER_RATE);
        out.extend(chunk);
    }
    out.truncate(frames * 2);
    out
}

/// The ring feeding the music voice.
fn music_ring(mixer: &Mutex<Mixer>) -> Arc<Ring> {
    let mixer = lock(mixer);
    let voice = mixer
        .voices
        .iter()
        .find(|voice| voice.channel == Channel::Music)
        .expect("a voice plays");
    match &voice.source {
        Source::Ring(feed) => feed.ring.clone(),
        Source::Pcm(_) => panic!("a streamed voice"),
    }
}

/// What a decoded voice of `samples` plays at `level`.
fn reference(samples: Vec<i16>, level: i32, frames: usize) -> Vec<f32> {
    let mut mixer = Mixer::default();
    mixer.play_frames(samples.into(), 2, level, Channel::Music, false);
    let mut out = vec![0.0; frames * 2];
    mixer.fill(&mut out, 2, MIXER_RATE);
    out
}

/// Sections 8.5 and 8.8: a layer's `.mp3` over the base `.acm` streams on
/// the music voice, stereo at the mixer rate, at the music level and the
/// ACM music's gain, without the decoded-music cache.
#[test]
fn spec010_rev4_mp3_music_beside_an_acm_name_streams() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[
            ("sound/music/one.acm", sound_fixture::acm('B')),
            ("sound/music/two.acm", sound_fixture::acm('D')),
        ],
        &[("sound/music/one.mp3", fixtures::joint_44100())],
    );
    let (audio, mixer) = AudioHandle::detached();
    audio.request_music(vfs.clone(), MusicRequest::track("one", false));
    audio.wait_music();
    let worker = audio.take_music_stream().expect("a stream worker");
    let level = sfx::music_level(Volumes::default().music);
    assert_eq!(lock(&mixer).level(Channel::Music), Some(level));
    let ring = music_ring(&mixer);
    assert_eq!(ring.channels(), 2);
    assert_eq!(worker.join().unwrap(), PumpEnd::Ended);
    let expected = mp3::decode_to_mixer(&fixtures::joint_44100(), 2).unwrap();
    assert_eq!(expected.len(), 2205 * 2, "4,410 frames at 44,100 Hz");
    let frames = 2205 + 10;
    let mut out = vec![0.0; frames * 2];
    lock(&mixer).fill(&mut out, 2, MIXER_RATE);
    assert_eq!(out, reference(expected, level, frames));
    assert!(
        !lock(&mixer).playing(Channel::Music),
        "it ends with its frames"
    );
    assert!(
        lock(&audio.music).decoded.is_empty(),
        "no decoded-music cache"
    );
    audio.request_music(vfs.clone(), MusicRequest::track("two", false));
    audio.wait_music();
    let acm = lock(&mixer).gain(Channel::Music);
    audio.request_music(vfs, MusicRequest::track("one", true));
    audio.wait_music();
    assert_eq!(lock(&mixer).gain(Channel::Music), acm);
    audio.stop_music();
    assert_eq!(
        audio.take_music_stream().unwrap().join().unwrap(),
        PumpEnd::Stopped
    );
}

/// Section 8.8: an MP3 has no loop comments; a looping request repeats the
/// whole file, exactly.
#[test]
fn spec010_rev4_mp3_music_loops_as_a_whole() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[],
        &[("sound/music/theme.mp3", fixtures::mono_22050())],
    );
    let (audio, mixer) = AudioHandle::detached();
    audio.request_music(vfs, MusicRequest::track("theme", true));
    audio.wait_music();
    let ring = music_ring(&mixer);
    let whole = mp3::decode_to_mixer(&fixtures::mono_22050(), 2).unwrap();
    assert_eq!(whole.len(), 5760 * 2);
    let looped: Vec<i16> = whole.iter().copied().cycle().take(20000 * 2).collect();
    let level = sfx::music_level(Volumes::default().music);
    assert_eq!(heard(&mixer, &ring, 20000), reference(looped, level, 20000));
    audio.stop_music();
    assert_eq!(
        audio.take_music_stream().unwrap().join().unwrap(),
        PumpEnd::Stopped
    );
    // The pump on its own: the plan of a looping MP3 is the whole file.
    assert_eq!(
        stream::plan_for(true, Ok(None)),
        (Some(LoopPlan::WHOLE), None)
    );
    let ring = Ring::new(2);
    let end = stream::pump_mp3(&fixtures::mono_22050(), 2, &ring, None, "M3");
    assert_eq!(end, PumpEnd::Ended);
    let mut out = VecDeque::new();
    ring.pop_into(&mut out, usize::MAX);
    assert_eq!(Vec::from(out), whole);
}

/// Section 8.5: where a layer holds both, the `.ogg` wins; where it holds
/// neither, the base `.acm` plays as before.
#[test]
fn spec010_rev4_ogg_wins_over_mp3_and_neither_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[("sound/music/one.acm", sound_fixture::acm('B'))],
        &[
            ("sound/music/one.ogg", ogg::tone_mono_22050()),
            ("sound/music/one.mp3", fixtures::joint_44100()),
            ("sound/music/other.mp3", fixtures::joint_44100()),
        ],
    );
    let (audio, mixer) = AudioHandle::detached();
    audio.request_music(vfs.clone(), MusicRequest::track("one", false));
    audio.wait_music();
    let worker = audio.take_music_stream().expect("a stream worker");
    assert_eq!(worker.join().unwrap(), PumpEnd::Ended);
    let level = sfx::music_level(Volumes::default().music);
    let expected = vorbis::decode_to_mixer(&ogg::tone_mono_22050(), 2).unwrap();
    let frames = expected.len() / 2 + 10;
    let mut out = vec![0.0; frames * 2];
    lock(&mixer).fill(&mut out, 2, MIXER_RATE);
    assert_eq!(out, reference(expected, level, frames));
    // A layer without the name's `.ogg` or `.mp3`: the base ACM, decoded
    // whole and cached as before.
    let plain_dir = tempfile::tempdir().unwrap();
    let plain = mount(
        plain_dir.path(),
        &[("sound/music/one.acm", sound_fixture::acm('B'))],
        &[],
    );
    audio.request_music(plain, MusicRequest::track("one", false));
    audio.wait_music();
    assert!(audio.take_music_stream().is_none());
    assert!(
        lock(&audio.music)
            .decoded
            .contains_key("sound/music/one.acm")
    );
}

/// Section 8.6: a layer's `.mp3` with no frame plays nothing, is reported
/// once, and never falls back to the base `.acm`.
#[test]
fn spec010_rev4_a_layers_broken_mp3_music_plays_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[("sound/music/one.acm", sound_fixture::acm('B'))],
        &[("sound/music/one.mp3", b"ID3 not really".to_vec())],
    );
    let (audio, mixer) = AudioHandle::detached();
    for _ in 0..2 {
        audio.request_music(vfs.clone(), MusicRequest::track("one", true));
        audio.wait_music();
        assert!(!lock(&mixer).playing(Channel::Music));
    }
    assert!(lock(&audio.music).failed.contains("sound/music/one.acm"));
    assert!(audio.take_music_stream().is_none());
}
