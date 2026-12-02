//! Owner brief `docs/ogg-audio-streaming.md` on real Ogg Vorbis bytes (the
//! decoder's synthetic fixtures, `vault_fixtures::vorbis`): streamed music
//! through `request_music`, vector D against the decoder's own output, the
//! failure rules, and levels equal to ACM music's.
use super::stream::{self, LoopPlan, PumpEnd, Ring};
use super::*;
use std::path::Path;
use vault_fixtures::vorbis as ogg;
use vault_formats::{LayeredVfs, LocalDirProvider, ModLayer, vorbis};

/// A base folder and one folder layer, each holding `(path, bytes)` files,
/// mounted as the desktop mounts mods (layers outermost).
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
        "mods/voices",
        Some(LocalDirProvider::mount(root.join("layer")).unwrap()),
        None,
        None,
    );
    Arc::new(LayeredVfs::new(base, vec![layer]))
}

/// The ring feeding the voice on `channel`.
fn ring_of(mixer: &Mutex<Mixer>, channel: Channel) -> Arc<Ring> {
    let mixer = lock(mixer);
    let voice = mixer
        .voices
        .iter()
        .find(|voice| voice.channel == channel)
        .expect("a voice plays");
    match &voice.source {
        Source::Ring(feed) => feed.ring.clone(),
        Source::Pcm(_) => panic!("a streamed voice"),
    }
}

/// `frames` stereo output frames at the mixer rate, each chunk filled once
/// the worker has caught up (so no underrun can intervene).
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

/// What a decoded voice of `samples` plays at `level` (the reference).
fn reference(samples: Vec<i16>, level: i32, frames: usize) -> Vec<f32> {
    let mut mixer = Mixer::default();
    mixer.play_frames(samples.into(), 2, level, Channel::Music, false);
    let mut out = vec![0.0; frames * 2];
    mixer.fill(&mut out, 2, MIXER_RATE);
    out
}

/// Vector D, exact against the decoder's own non-looped output: 2 seconds
/// of mixer frames, frames 0-22049 the stream, then source frames
/// 11025-16536 repeating.
#[test]
fn vector_d_streams_the_decoders_frames_and_repeats_the_loop() {
    let bytes = ogg::loop_stream();
    let whole = vorbis::decode_to_mixer(&bytes, 2).unwrap();
    assert_eq!(whole.len(), 22050 * 2, "a 1-second stream");
    let (_, points) = stream::probe_ogg(&bytes).unwrap();
    let (plan, diagnostic) = stream::plan_for(true, points);
    assert_eq!(diagnostic, None);
    assert_eq!(
        plan,
        Some(LoopPlan {
            start: 11025,
            end: Some(16537)
        })
    );
    let ring = Arc::new(Ring::new(2));
    let worker_ring = ring.clone();
    let worker = std::thread::spawn(move || stream::pump_ogg(&bytes, 2, &worker_ring, plan, "D"));
    ring.wait_ready();
    assert_eq!(ring.queued(), 44100 * 2, "the ring holds 2 seconds");
    let mut out = VecDeque::new();
    ring.pop_into(&mut out, usize::MAX);
    ring.stop();
    assert_eq!(worker.join().unwrap(), PumpEnd::Stopped);
    let out: Vec<i16> = out.into();
    assert_eq!(out[..22050 * 2], whole[..]);
    for (frame, samples) in out[22050 * 2..].chunks(2).enumerate() {
        let source = 11025 + frame % 5512;
        assert_eq!(
            samples,
            &whole[source * 2..source * 2 + 2],
            "frame {}",
            22050 + frame
        );
    }
    // A non-looping request ignores the comments: the stream, then the end.
    let ring = Ring::new(2);
    let end = stream::pump_ogg(&ogg::loop_stream(), 2, &ring, None, "D");
    assert_eq!(end, PumpEnd::Ended);
    let mut out = VecDeque::new();
    ring.pop_into(&mut out, usize::MAX);
    assert_eq!(Vec::from(out), whole);
}

/// Sections 3.1, 3.3, 3.4 and 3.7: a layer's `.ogg` over the base `.acm`
/// streams on the music voice, stereo (a mono track duplicated), at the
/// music level, as a decoded voice of the decoder's frames would play,
/// without the decoded-music cache.
#[test]
fn layer_ogg_music_streams_at_the_music_level() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[
            ("sound/music/one.acm", sound_fixture::acm('B')),
            ("sound/music/two.acm", sound_fixture::acm('D')),
        ],
        &[("sound/music/one.ogg", ogg::tone_mono_22050())],
    );
    let (audio, mixer) = AudioHandle::detached();
    audio.request_music(vfs.clone(), MusicRequest::track("one", false));
    audio.wait_music();
    let worker = audio.take_music_stream().expect("a stream worker");
    let level = sfx::music_level(Volumes::default().music);
    assert_eq!(lock(&mixer).level(Channel::Music), Some(level));
    let ring = ring_of(&mixer, Channel::Music);
    assert_eq!(ring.channels(), 2, "mono duplicated to stereo");
    assert_eq!(worker.join().unwrap(), PumpEnd::Ended, "2,205 frames fit");
    let expected = vorbis::decode_to_mixer(&ogg::tone_mono_22050(), 2).unwrap();
    assert_eq!(expected.len(), 2205 * 2);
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
    // Section 3.7: the same gain as the base game's ACM music.
    audio.request_music(vfs.clone(), MusicRequest::track("two", false));
    audio.wait_music();
    let acm = lock(&mixer).gain(Channel::Music);
    audio.request_music(vfs, MusicRequest::track("one", true));
    audio.wait_music();
    assert_eq!(lock(&mixer).gain(Channel::Music), acm);
    assert!(lock(&mixer).playing(Channel::Music));
    audio.stop_music();
    assert_eq!(
        audio.take_music_stream().unwrap().join().unwrap(),
        PumpEnd::Stopped
    );
}

/// Section 3.5 through `request_music`: a looping request plays the stream
/// once, then repeats its `LOOPSTART`/`LOOPLENGTH` loop.
#[test]
fn looping_ogg_music_repeats_its_loop() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[],
        &[("sound/music/theme.ogg", ogg::loop_stream())],
    );
    let (audio, mixer) = AudioHandle::detached();
    audio.request_music(vfs, MusicRequest::track("theme", true));
    audio.wait_music();
    let ring = ring_of(&mixer, Channel::Music);
    let whole = vorbis::decode_to_mixer(&ogg::loop_stream(), 2).unwrap();
    let mut looped = whole.clone();
    while looped.len() < 44100 * 2 {
        looped.extend_from_slice(&whole[11025 * 2..16537 * 2]);
    }
    looped.truncate(44100 * 2);
    let level = sfx::music_level(Volumes::default().music);
    assert_eq!(heard(&mixer, &ring, 44100), reference(looped, level, 44100));
    audio.stop_music();
    assert_eq!(
        audio.take_music_stream().unwrap().join().unwrap(),
        PumpEnd::Stopped
    );
}

/// Section 4 item 6: a layer's `.ogg` that cannot decode plays nothing, is
/// reported once, and never falls back to the base `.acm`.
#[test]
fn a_layers_broken_ogg_music_plays_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vfs = mount(
        dir.path(),
        &[("sound/music/one.acm", sound_fixture::acm('B'))],
        &[("sound/music/one.ogg", b"OggS".to_vec())],
    );
    let (audio, mixer) = AudioHandle::detached();
    audio.request_music(vfs.clone(), MusicRequest::track("one", true));
    audio.wait_music();
    assert!(!lock(&mixer).playing(Channel::Music));
    assert!(lock(&audio.music).failed.contains("sound/music/one.acm"));
    assert!(audio.take_music_stream().is_none());
}

/// Section 4 item 7: a stream that fails partway stops at its last good
/// frame with one diagnostic; a looping track then stops.
#[test]
fn a_stream_failing_partway_stops_at_its_last_good_frame() {
    let bytes = ogg::loop_stream();
    let whole = vorbis::decode_to_mixer(&bytes, 1).unwrap();
    // Cut inside the last page.
    let cut = &bytes[..bytes.len() - 40];
    let ring = Ring::new(1);
    let end = stream::pump_ogg(cut, 1, &ring, Some(LoopPlan::WHOLE), "cut");
    assert!(matches!(end, PumpEnd::Failed(_)), "{end:?}");
    assert!(ring.finished());
    let mut out = VecDeque::new();
    ring.pop_into(&mut out, usize::MAX);
    let out: Vec<i16> = out.into();
    assert!(!out.is_empty() && out.len() < whole.len(), "{}", out.len());
    assert_eq!(out, whole[..out.len()], "the good frames, unchanged");
}
