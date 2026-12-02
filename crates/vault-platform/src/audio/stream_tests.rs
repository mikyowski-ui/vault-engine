//! Owner brief `docs/ogg-audio-streaming.md` sections 3.3-3.5 and 4 on
//! synthetic sources: the ring, loop plans (vector D's shape), failure,
//! stop and the ring voice against a decoded voice, with no decoder.
use super::*;
use crate::audio::{AudioHandle, Channel, Mixer, Volumes};
use std::sync::Arc;
use vault_formats::sfx;

/// Mixer-format frames from memory; it fails at frame `fail_at`, after
/// giving every frame before it.
struct Synthetic {
    samples: Vec<i16>,
    channels: usize,
    at: usize,
    fail_at: Option<usize>,
    seeks: Vec<u64>,
}
impl Synthetic {
    fn new(samples: Vec<i16>, channels: usize) -> Self {
        Self {
            samples,
            channels,
            at: 0,
            fail_at: None,
            seeks: Vec::new(),
        }
    }
    fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }
}
impl FrameSource for Synthetic {
    fn channels(&self) -> usize {
        self.channels
    }
    fn read(&mut self, out: &mut [i16]) -> Result<usize, String> {
        let end = self.fail_at.unwrap_or(usize::MAX).min(self.frames());
        if self.fail_at == Some(self.at) {
            return Err(format!("bad packet at frame {}", self.at));
        }
        let frames = (out.len() / self.channels).min(end - self.at.min(end));
        let start = self.at * self.channels;
        out[..frames * self.channels]
            .copy_from_slice(&self.samples[start..start + frames * self.channels]);
        self.at += frames;
        Ok(frames * self.channels)
    }
    fn seek(&mut self, frame: u64) -> Result<(), String> {
        self.seeks.push(frame);
        self.at = (frame as usize).min(self.frames());
        Ok(())
    }
}

/// A distinct value per frame.
fn ramp(frames: usize) -> Vec<i16> {
    (0..frames).map(|frame| (frame % 30000) as i16).collect()
}

/// `frames` frames of the looped stream.
fn looped(source: &mut Synthetic, plan: Option<LoopPlan>, frames: usize) -> Vec<i16> {
    let mut looper = Looper::new(plan);
    let mut out = Vec::new();
    let mut chunk = vec![0; 700 * source.channels];
    while out.len() < frames * source.channels {
        let read = looper.read(source, &mut chunk).unwrap();
        if read == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read]);
    }
    out.truncate(frames * source.channels);
    out
}

#[test]
fn the_ring_moves_whole_frames_wraps_and_never_blocks() {
    assert_eq!(Ring::new(2).capacity(), 88_200, "2 seconds of stereo");
    assert_eq!(Ring::new(1).capacity(), 44_100, "2 seconds of mono");
    let ring = Ring::with_frames(2, 4);
    assert_eq!(
        ring.push(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        8,
        "4 frames fit"
    );
    assert_eq!(ring.push(&[11, 12]), 0, "full: nothing waits");
    let mut out = VecDeque::new();
    assert_eq!(ring.pop_into(&mut out, 3), 2, "whole frames only");
    assert_eq!(out, [1, 2]);
    assert_eq!(ring.push(&[11, 12, 13]), 2, "half a frame stays out");
    assert_eq!(ring.pop_into(&mut out, 100), 8);
    assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8, 11, 12]);
    assert_eq!(ring.pop_into(&mut out, 100), 0, "empty: nothing waits");
    assert!(!ring.finished() && !ring.stopped());
    ring.finish();
    ring.stop();
    assert!(ring.finished() && ring.stopped());
}

/// Vector D's shape: a 1-second stream with `LOOPSTART=11025` and
/// `LOOPLENGTH=5512` played looping for 2 seconds of mixer frames: frames
/// 0-22049 are the stream, then source frames 11025-16536 repeat.
#[test]
fn vector_d_plays_the_stream_then_repeats_the_loop() {
    // The decoder's points for those comments at 22,050 Hz.
    let points = LoopPoints {
        start: 11025,
        end: 16537,
    };
    let (plan, diagnostic) = loop_plan(Ok(Some(points)));
    assert_eq!(diagnostic, None);
    assert_eq!(
        plan,
        LoopPlan {
            start: 11025,
            end: Some(16537)
        }
    );
    for channels in [1, 2] {
        let stream: Vec<i16> = ramp(22050)
            .into_iter()
            .flat_map(|sample| vec![sample; channels])
            .collect();
        let mut source = Synthetic::new(stream.clone(), channels);
        let out = looped(&mut source, Some(plan), 44100);
        assert_eq!(out.len(), 44100 * channels);
        assert_eq!(out[..22050 * channels], stream[..], "the stream first");
        for (frame, samples) in out[22050 * channels..].chunks(channels).enumerate() {
            let source_frame = 11025 + frame % 5512;
            assert_eq!(
                samples,
                &stream[source_frame * channels..(source_frame + 1) * channels],
                "output frame {}",
                22050 + frame
            );
        }
    }
}

#[test]
fn loop_points_become_plans_and_unusable_ones_loop_the_whole_stream() {
    assert_eq!(loop_plan(Ok(None)), (LoopPlan::WHOLE, None));
    let (plan, diagnostic) = loop_plan(Err("a loop point is past the end of the stream"));
    assert_eq!(plan, LoopPlan::WHOLE);
    assert_eq!(
        diagnostic.as_deref(),
        Some("loop points ignored: a loop point is past the end of the stream")
    );
    // Section 3.5 item 4: a non-looping request ignores the comments, even
    // ones it could not honour.
    assert_eq!(plan_for(false, Err("bad")), (None, None));
    let points = Ok(Some(LoopPoints { start: 5, end: 9 }));
    assert_eq!(
        plan_for(true, points),
        (
            Some(LoopPlan {
                start: 5,
                end: Some(9)
            }),
            None
        )
    );
}

#[test]
fn looping_without_comments_restarts_at_frame_0_and_a_plain_request_ends() {
    let stream = ramp(1000);
    let mut source = Synthetic::new(stream.clone(), 1);
    let out = looped(&mut source, Some(LoopPlan::WHOLE), 2500);
    assert_eq!(out[..1000], stream[..]);
    assert_eq!(out[1000..2000], stream[..]);
    assert_eq!(out[2000..], stream[..500]);
    assert_eq!(source.seeks, [0, 0]);
    // Section 3.5 item 4: without the looping bit the stream just ends.
    let mut source = Synthetic::new(stream.clone(), 1);
    assert_eq!(looped(&mut source, None, 5000), stream);
    // `LOOPSTART` alone repeats from it to the end.
    let mut source = Synthetic::new(stream.clone(), 1);
    let plan = LoopPlan {
        start: 900,
        end: None,
    };
    let out = looped(&mut source, Some(plan), 1250);
    assert_eq!(out[1000..1100], stream[900..]);
    assert_eq!(out[1100..1200], stream[900..]);
}

#[test]
fn an_empty_stream_finishes_at_once_even_looping() {
    for plan in [None, Some(LoopPlan::WHOLE)] {
        let mut source = Synthetic::new(Vec::new(), 2);
        assert!(looped(&mut source, plan, 100).is_empty());
        let ring = Ring::new(2);
        let mut source = Synthetic::new(Vec::new(), 2);
        assert_eq!(pump(&mut source, &ring, plan, "empty"), PumpEnd::Ended);
        assert!(ring.finished() && ring.queued() == 0);
    }
}

#[test]
fn a_loop_start_the_stream_never_reaches_loops_the_whole_stream() {
    let stream = ramp(100);
    let mut source = Synthetic::new(stream.clone(), 1);
    let plan = LoopPlan {
        start: 500,
        end: Some(600),
    };
    let mut looper = Looper::new(Some(plan));
    let mut out = vec![0; 250];
    let mut heard = Vec::new();
    while heard.len() < 250 {
        let read = looper.read(&mut source, &mut out).unwrap();
        heard.extend_from_slice(&out[..read]);
    }
    assert!(looper.take_diagnostic().is_some(), "one diagnostic");
    assert_eq!(heard[..100], stream[..]);
    assert_eq!(heard[100..200], stream[..]);
    assert_eq!(looper.take_diagnostic(), None);
}

/// Section 4 item 7: a stream failing partway stops at the last good frame
/// with one diagnostic, and a looping track then stops.
#[test]
fn a_failing_stream_stops_at_its_last_good_frame() {
    let stream = ramp(5000);
    let mut source = Synthetic::new(stream.clone(), 1);
    source.fail_at = Some(3000);
    let ring = Ring::new(1);
    let end = pump(&mut source, &ring, Some(LoopPlan::WHOLE), "broken");
    assert!(matches!(end, PumpEnd::Failed(_)), "{end:?}");
    assert!(ring.finished());
    let mut heard = VecDeque::new();
    ring.pop_into(&mut heard, usize::MAX);
    assert_eq!(heard, &stream[..3000], "every good frame, then nothing");
    assert!(source.seeks.is_empty(), "never restarted");
}

/// Section 6: a slot stopped while its worker decodes stops the worker at
/// the next packet; a stopped voice stops its worker.
#[test]
fn a_stopped_voice_stops_its_worker() {
    let ring = Arc::new(Ring::with_frames(1, 256));
    let worker_ring = ring.clone();
    let worker = std::thread::spawn(move || {
        let mut source = Synthetic::new(ramp(10_000), 1);
        pump(&mut source, &worker_ring, Some(LoopPlan::WHOLE), "endless")
    });
    ring.wait_ready();
    let mut mixer = Mixer::default();
    assert!(mixer.play_ring(ring.clone(), sfx::LIBRARY_LEVEL, Channel::Library(1)));
    assert!(mixer.playing(Channel::Library(1)));
    mixer.stop(Channel::Library(1));
    assert!(ring.stopped());
    assert_eq!(worker.join().unwrap(), PumpEnd::Stopped);
    // A replaced voice stops its worker too.
    let first = Arc::new(Ring::new(2));
    mixer.play_ring(first.clone(), 100, Channel::Music);
    mixer.play_ring(Arc::new(Ring::new(2)), 100, Channel::Music);
    assert!(first.stopped());
}

/// A ring voice plays exactly what a decoded voice of the same frames
/// plays, at any device rate and width, and ends with it.
#[test]
fn a_ring_voice_plays_as_a_decoded_voice_of_its_frames() {
    for (width, rate, outputs) in [
        (1, MIXER_RATE, 1),
        (2, MIXER_RATE, 2),
        (2, 44100, 2),
        (1, 48000, 2),
        (2, 48000, 1),
    ] {
        let frames: Vec<i16> = (0..3000 * width)
            .map(|index| ((index * 37) % 20000) as i16 - 10000)
            .collect();
        let ring = Arc::new(Ring::new(width));
        assert_eq!(ring.push(&frames), frames.len());
        ring.finish();
        let mut streamed = Mixer::default();
        streamed.play_ring(ring, 20000, Channel::Music);
        let mut decoded = Mixer::default();
        decoded.play_frames(frames.into(), width, 20000, Channel::Music, false);
        let mut chunk = 0;
        loop {
            // Uneven device buffers.
            let mut a = vec![0.0; (97 + chunk % 5) * outputs];
            let mut b = a.clone();
            streamed.fill(&mut a, outputs, rate);
            decoded.fill(&mut b, outputs, rate);
            assert_eq!(a, b, "width {width} rate {rate} chunk {chunk}");
            assert_eq!(
                streamed.position(Channel::Music),
                decoded.position(Channel::Music)
            );
            assert_eq!(
                streamed.playing(Channel::Music),
                decoded.playing(Channel::Music)
            );
            if !decoded.playing(Channel::Music) {
                break;
            }
            chunk += 1;
        }
    }
}

/// Section 3.4 item 3: an underrun plays silence for the missing frames,
/// with the clock held, and never blocks; the late frames play in order.
#[test]
fn an_underrun_is_silent_and_the_late_frames_play_in_order() {
    let ring = Arc::new(Ring::new(1));
    let mut mixer = Mixer::default();
    mixer.play_ring(ring.clone(), sfx::FULL_VOLUME, Channel::Library(0));
    // Before the first frame: silence, no underrun yet.
    let mut out = [1.0; 4];
    mixer.fill(&mut out, 1, MIXER_RATE);
    assert_eq!(out, [0.0; 4]);
    assert!(!ring.take_underrun(), "the start is not an underrun");
    ring.push(&[16384, 8192]);
    let mut out = [0.0; 4];
    mixer.fill(&mut out, 1, MIXER_RATE);
    assert_eq!(out, [0.5, 0.25, 0.0, 0.0]);
    assert!(ring.take_underrun());
    assert!(mixer.playing(Channel::Library(0)), "it waits for more");
    ring.push(&[-16384, -8192]);
    ring.finish();
    let mut out = [0.0; 4];
    mixer.fill(&mut out, 1, MIXER_RATE);
    assert_eq!(out, [-0.5, -0.25, 0.0, 0.0], "nothing skipped");
    assert!(!mixer.playing(Channel::Library(0)), "finished and drained");
}

/// Section 3.7: a streamed voice plays on its channel at that channel's
/// level, as a decoded one would; pause, master and the music level apply.
#[test]
fn streamed_music_takes_the_music_level_pause_and_stop() {
    let (audio, mixer) = AudioHandle::detached();
    let level = sfx::music_level(Volumes::default().music);
    let (ring, worker) = audio
        .play_stream_with(level, Channel::Music, 2, |ring| {
            let mut source = Synthetic::new(ramp(20_000), 2);
            pump(&mut source, ring, Some(LoopPlan::WHOLE), "music")
        })
        .unwrap();
    ring.wait_ready();
    let mut decoded = Mixer::default();
    decoded.play_frames(Arc::from([0_i16, 0]), 2, level, Channel::Music, false);
    {
        let mixer = mixer.lock().unwrap();
        assert_eq!(mixer.level(Channel::Music), Some(level));
        assert_eq!(mixer.gain(Channel::Music), decoded.gain(Channel::Music));
    }
    audio.apply_volumes(Volumes {
        music: 16383,
        ..Volumes::default()
    });
    assert_eq!(mixer.lock().unwrap().level(Channel::Music), Some(15400));
    audio.pause_music(true);
    assert!(mixer.lock().unwrap().paused(Channel::Music));
    audio.pause_music(false);
    audio.stop_music();
    assert!(!mixer.lock().unwrap().playing(Channel::Music));
    assert_eq!(worker.join().unwrap(), PumpEnd::Stopped);
}
