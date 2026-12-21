//! Streamed audio (owner brief `docs/ogg-audio-streaming.md` sections
//! 3.3-3.5 and 4): a worker thread pulls mixer-format frames from a
//! [`FrameSource`], applies the loop plan, and pushes them into a bounded
//! single-producer, single-consumer [`Ring`] that the device callback
//! drains without ever blocking.
//!
//! The ring holds [`RING_SECONDS`] seconds of mixer-rate frames (88,200
//! samples for a stereo track). The worker waits while the ring is full and
//! checks for a stop before every chunk it decodes, so a stopped or
//! replaced voice ends its worker at the next packet. An underrun plays
//! silence for the missing frames, its clock held, and the worker logs it
//! once per track. A source that fails partway ends the stream at the last
//! good frame, with one diagnostic, and a looping track then stops.
//!
//! The Ogg decoder's [`MixerStream`] (mixer-format frames, exactly those of
//! `decode_to_mixer`) is one [`FrameSource`], the MP3 decoder's (SPEC-010
//! Revision 4 section 8.8) another; tests drive the same ring, loop,
//! underrun and stop logic with synthetic sources.
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, AtomicI16, AtomicU64, Ordering},
    time::Duration,
};
use vault_formats::{
    acm::MIXER_RATE,
    mp3::{self, Mp3Error, Mp3Reader},
    vorbis::{LoopPoints, MixerStream, OggError, VorbisInfo, VorbisReader},
};

/// Owner brief section 3.4 item 1: the ring holds 2 seconds of frames.
pub(crate) const RING_SECONDS: usize = 2;
/// Frames the worker decodes between stop checks.
const CHUNK_FRAMES: usize = 1024;
/// How long a worker facing a full ring waits before it looks again.
const FULL_WAIT: Duration = Duration::from_millis(5);

/// A bounded lock-free ring of interleaved samples between one producer
/// (the worker) and one consumer (the device callback). Pushes and pops
/// move whole frames, so a reader never sees half a frame.
pub(crate) struct Ring {
    slots: Box<[AtomicI16]>,
    channels: usize,
    /// Samples ever pushed and ever popped; their difference is queued.
    written: AtomicU64,
    read: AtomicU64,
    /// The producer pushed its last sample.
    finished: AtomicBool,
    /// The consumer is gone: the producer stops at its next chunk.
    stopped: AtomicBool,
    /// The consumer ran dry after the stream started.
    underrun: AtomicBool,
}
impl Ring {
    /// A ring of [`RING_SECONDS`] of `channels`-wide mixer-rate frames.
    pub(crate) fn new(channels: usize) -> Self {
        Self::with_frames(channels, RING_SECONDS * MIXER_RATE as usize)
    }
    pub(crate) fn with_frames(channels: usize, frames: usize) -> Self {
        let channels = channels.clamp(1, 2);
        Self {
            slots: (0..frames.max(1) * channels)
                .map(|_| AtomicI16::new(0))
                .collect(),
            channels,
            written: AtomicU64::new(0),
            read: AtomicU64::new(0),
            finished: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            underrun: AtomicBool::new(false),
        }
    }
    pub(crate) fn channels(&self) -> usize {
        self.channels
    }
    /// Its size in samples.
    pub(crate) fn capacity(&self) -> usize {
        self.slots.len()
    }
    /// Samples queued now.
    pub(crate) fn queued(&self) -> usize {
        let written = self.written.load(Ordering::Acquire);
        (written - self.read.load(Ordering::Acquire)) as usize
    }
    /// Producer: push the whole frames of `samples` that fit; returns the
    /// samples taken.
    pub(crate) fn push(&self, samples: &[i16]) -> usize {
        let written = self.written.load(Ordering::Relaxed);
        let free = self.capacity() - (written - self.read.load(Ordering::Acquire)) as usize;
        let count = samples.len().min(free) / self.channels * self.channels;
        for (offset, sample) in samples[..count].iter().enumerate() {
            let slot = (written + offset as u64) % self.capacity() as u64;
            self.slots[slot as usize].store(*sample, Ordering::Relaxed);
        }
        self.written
            .store(written + count as u64, Ordering::Release);
        count
    }
    /// Consumer: move up to `max` queued samples (whole frames) to `out`;
    /// returns how many moved. Never blocks.
    pub(crate) fn pop_into(&self, out: &mut VecDeque<i16>, max: usize) -> usize {
        let read = self.read.load(Ordering::Relaxed);
        let queued = (self.written.load(Ordering::Acquire) - read) as usize;
        let count = queued.min(max) / self.channels * self.channels;
        out.extend((0..count).map(|offset| {
            let slot = (read + offset as u64) % self.capacity() as u64;
            self.slots[slot as usize].load(Ordering::Relaxed)
        }));
        self.read.store(read + count as u64, Ordering::Release);
        count
    }
    pub(crate) fn finish(&self) {
        self.finished.store(true, Ordering::Release);
    }
    pub(crate) fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    pub(crate) fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    pub(crate) fn note_underrun(&self) {
        self.underrun.store(true, Ordering::Release);
    }
    fn take_underrun(&self) -> bool {
        self.underrun.swap(false, Ordering::AcqRel)
    }
    /// Wait until the ring is full, finished or stopped (tests drive the
    /// mixer by hand once the worker has caught up).
    #[cfg(test)]
    pub(crate) fn wait_ready(&self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while self.queued() < self.capacity() && !self.finished() && !self.stopped() {
            assert!(
                std::time::Instant::now() < deadline,
                "the worker filled the ring"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Mixer-format frames for a stream: interleaved, 1 or 2 channels, at the
/// mixer rate.
pub(crate) trait FrameSource {
    fn channels(&self) -> usize;
    /// Fill `out` with whole frames; returns the samples written, 0 at the
    /// end of the stream.
    fn read(&mut self, out: &mut [i16]) -> Result<usize, String>;
    /// Continue from mixer frame `frame`, exactly.
    fn seek(&mut self, frame: u64) -> Result<(), String>;
}

/// Owner brief section 3.5: where a looping stream repeats, in mixer
/// frames. The first pass plays the whole stream (vector D: frames 0 to
/// the end play the stream); every later pass repeats `[start, end)`, or
/// `[start, end of stream)` without an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoopPlan {
    pub start: u64,
    pub end: Option<u64>,
}
impl LoopPlan {
    /// No loop comments: loop the whole stream from frame 0, as ACM music
    /// does.
    pub(crate) const WHOLE: Self = Self {
        start: 0,
        end: None,
    };
}

/// Owner brief section 3.5 items 2-3: the loop plan of a looping request
/// from the decoder's checked loop points (already in mixer frames,
/// `floor(x x 22050 / rate)`). Without loop comments the whole stream loops
/// from frame 0; comments it cannot honour give the same, with the one
/// diagnostic to report.
pub(crate) fn loop_plan(points: Result<Option<LoopPoints>, &str>) -> (LoopPlan, Option<String>) {
    match points {
        Ok(None) => (LoopPlan::WHOLE, None),
        Ok(Some(LoopPoints { start, end })) => (
            LoopPlan {
                start,
                end: Some(end),
            },
            None,
        ),
        Err(reason) => (
            LoopPlan::WHOLE,
            Some(format!("loop points ignored: {reason}")),
        ),
    }
}

/// Applies a loop plan to a source: at the end of a pass it seeks back to
/// the loop start. A pass that yields no frame ends the stream, so a broken
/// seek or an empty stream never spins.
pub(crate) struct Looper {
    plan: Option<LoopPlan>,
    /// The mixer frame the next sample read belongs to.
    position: u64,
    first_pass: bool,
    pass_frames: u64,
    diagnostic: Option<String>,
}
impl Looper {
    pub(crate) fn new(plan: Option<LoopPlan>) -> Self {
        Self {
            plan,
            position: 0,
            first_pass: true,
            pass_frames: 0,
            diagnostic: None,
        }
    }
    fn restart(&mut self, source: &mut dyn FrameSource, start: u64) -> Result<(), String> {
        source.seek(start)?;
        self.position = start;
        self.first_pass = false;
        self.pass_frames = 0;
        Ok(())
    }
    /// The next samples of the looped stream; 0 at its end.
    pub(crate) fn read(
        &mut self,
        source: &mut dyn FrameSource,
        out: &mut [i16],
    ) -> Result<usize, String> {
        let channels = source.channels().max(1);
        loop {
            let mut limit = out.len() / channels;
            if let Some(LoopPlan {
                start,
                end: Some(end),
            }) = self.plan.filter(|_| !self.first_pass)
            {
                if self.position >= end {
                    self.restart(source, start)?;
                    continue;
                }
                limit = limit.min((end - self.position) as usize);
            }
            let read = source.read(&mut out[..limit * channels])?;
            if read > 0 {
                let frames = (read / channels) as u64;
                self.position += frames;
                self.pass_frames += frames;
                return Ok(read);
            }
            let Some(plan) = self.plan else {
                return Ok(0);
            };
            if self.pass_frames == 0 {
                if plan.start == 0 {
                    // An empty stream, or nothing after a seek to 0.
                    return Ok(0);
                }
                // A loop start the stream never reached: section 3.5 item 3.
                self.diagnostic =
                    Some("loop points ignored: LOOPSTART is past the end of the stream".into());
                self.plan = Some(LoopPlan::WHOLE);
                self.restart(source, 0)?;
                continue;
            }
            self.restart(source, plan.start)?;
        }
    }
    fn take_diagnostic(&mut self) -> Option<String> {
        self.diagnostic.take()
    }
}

/// Why a worker stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PumpEnd {
    /// The stream ended (a non-looping one, or an empty one).
    Ended,
    /// Its voice was stopped or replaced.
    Stopped,
    /// The source failed; the ring holds the frames before the failure.
    Failed(String),
}

/// The worker loop: decode chunk by chunk through the loop plan into the
/// ring until the stream ends, fails, or its voice stops. `label` names the
/// track in diagnostics.
pub(crate) fn pump(
    source: &mut dyn FrameSource,
    ring: &Ring,
    plan: Option<LoopPlan>,
    label: &str,
) -> PumpEnd {
    let channels = source.channels().max(1);
    let mut looper = Looper::new(plan);
    let mut chunk = vec![0_i16; CHUNK_FRAMES * channels];
    let mut underrun_logged = false;
    loop {
        if ring.stopped() {
            return PumpEnd::Stopped;
        }
        let read = match looper.read(source, &mut chunk) {
            Ok(read) => read,
            Err(error) => {
                // Owner brief section 4 item 7.
                tracing::warn!(track = label, %error, "audio stream failed; it stops at the last good frame");
                ring.finish();
                return PumpEnd::Failed(error);
            }
        };
        if let Some(diagnostic) = looper.take_diagnostic() {
            tracing::warn!(track = label, %diagnostic, "audio stream loop");
        }
        if read == 0 {
            ring.finish();
            return PumpEnd::Ended;
        }
        let mut offset = 0;
        while offset < read {
            if ring.stopped() {
                return PumpEnd::Stopped;
            }
            offset += ring.push(&chunk[offset..read]);
            if offset < read {
                std::thread::park_timeout(FULL_WAIT);
            }
        }
        if ring.take_underrun() && !underrun_logged {
            underrun_logged = true;
            tracing::warn!(
                track = label,
                "audio stream underrun: silence for the missing frames"
            );
        }
    }
}

/// The decoder's mixer-format stream as a frame source.
struct OggFrames<'a> {
    stream: MixerStream<'a>,
    channels: usize,
}
impl FrameSource for OggFrames<'_> {
    fn channels(&self) -> usize {
        self.channels
    }
    fn read(&mut self, out: &mut [i16]) -> Result<usize, String> {
        let frames = self.stream.read(out).map_err(|error| error.to_string())?;
        Ok(frames * self.channels)
    }
    fn seek(&mut self, frame: u64) -> Result<(), String> {
        self.stream.seek(frame).map_err(|error| error.to_string())
    }
}

/// What an Ogg stream's headers say: its info and its checked loop points.
pub(crate) type Probe = (VorbisInfo, Result<Option<LoopPoints>, &'static str>);

/// An Ogg stream's header check, before anything plays.
pub(crate) fn probe_ogg(bytes: &[u8]) -> Result<Probe, OggError> {
    let reader = VorbisReader::new(bytes)?;
    Ok((reader.info().clone(), reader.loop_points()))
}

/// The loop plan of a request (with the diagnostic to report once):
/// section 3.5 item 4, a non-looping request ignores loop comments.
pub(crate) fn plan_for(
    looping: bool,
    points: Result<Option<LoopPoints>, &str>,
) -> (Option<LoopPlan>, Option<String>) {
    if !looping {
        return (None, None);
    }
    let (plan, diagnostic) = loop_plan(points);
    (Some(plan), diagnostic)
}

/// The worker body of an Ogg stream: decode `bytes` to `channels`-wide
/// mixer frames through `plan` into `ring`.
pub(crate) fn pump_ogg(
    bytes: &[u8],
    channels: usize,
    ring: &Ring,
    plan: Option<LoopPlan>,
    label: &str,
) -> PumpEnd {
    let channels = channels.clamp(1, 2);
    match MixerStream::new(bytes, channels as u8) {
        Ok(stream) => pump(&mut OggFrames { stream, channels }, ring, plan, label),
        Err(error) => {
            ring.finish();
            PumpEnd::Failed(error.to_string())
        }
    }
}

/// The MP3 decoder's mixer-format stream as a frame source. Frames it
/// could not decode play as silence (SPEC-010 section 8.6); the first
/// time a pass ends having met any, one diagnostic is logged.
struct Mp3Frames<'a> {
    stream: mp3::MixerStream<'a>,
    channels: usize,
    label: &'a str,
    reported: bool,
}
impl FrameSource for Mp3Frames<'_> {
    fn channels(&self) -> usize {
        self.channels
    }
    fn read(&mut self, out: &mut [i16]) -> Result<usize, String> {
        let frames = self.stream.read(out);
        let skipped = self.stream.reader().skipped();
        if frames == 0 && skipped > 0 && !self.reported {
            self.reported = true;
            tracing::warn!(
                track = self.label,
                skipped,
                "MP3 frames that could not be decoded played as silence"
            );
        }
        Ok(frames * self.channels)
    }
    fn seek(&mut self, frame: u64) -> Result<(), String> {
        self.stream.seek(frame);
        Ok(())
    }
}

/// An MP3 file's check before anything plays (SPEC-010 Revision 4 section
/// 8.8): its length in source frames. An MP3 carries no loop comments, so
/// a looping request repeats the whole file, as an Ogg stream without
/// them does.
pub(crate) fn probe_mp3(bytes: &[u8]) -> Result<u64, Mp3Error> {
    Mp3Reader::new(bytes).map(|reader| reader.info().total_frames)
}

/// The worker body of an MP3 stream: decode `bytes` to `channels`-wide
/// mixer frames through `plan` into `ring`.
pub(crate) fn pump_mp3(
    bytes: &[u8],
    channels: usize,
    ring: &Ring,
    plan: Option<LoopPlan>,
    label: &str,
) -> PumpEnd {
    let channels = channels.clamp(1, 2);
    match mp3::MixerStream::new(bytes, channels as u8) {
        Ok(stream) => {
            let mut source = Mp3Frames {
                stream,
                channels,
                label,
                reported: false,
            };
            pump(&mut source, ring, plan, label)
        }
        Err(error) => {
            ring.finish();
            PumpEnd::Failed(error.to_string())
        }
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
