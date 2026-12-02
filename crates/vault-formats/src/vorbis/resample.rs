//! Conversion of decoded frames to the mixer's format: channel count first,
//! then the integer linear resampler to the mixer rate.
use crate::acm::MIXER_RATE;

const MIXER: u64 = MIXER_RATE as u64;

/// The mixer frames a source of `source_frames` frames at `rate` gives:
/// `ceil(source_frames x 22050 / rate)`.
pub fn mixer_frames(source_frames: u64, rate: u32) -> u64 {
    let scaled = u128::from(source_frames) * u128::from(MIXER);
    scaled.div_ceil(u128::from(rate.max(1))) as u64
}

/// The mixer frame of source frame `source_frame`, rounded down:
/// `floor(source_frame x 22050 / rate)`.
pub fn mixer_frame_floor(source_frame: u64, rate: u32) -> u64 {
    (u128::from(source_frame) * u128::from(MIXER) / u128::from(rate.max(1))) as u64
}

/// An incremental converter from interleaved source frames to interleaved
/// mixer frames. Feeding a stream in any number of pieces gives exactly the
/// samples of feeding it whole.
///
/// Output frame `n` reads source position `p = n x rate / 22050`: with
/// `i = floor(p)` and `f = floor(frac(p) x 2^32)`, it is
/// `s[i] + trunc((s[i + 1] - s[i]) x f / 2^32)`, where `s[i + 1]` past the
/// end is `s[i]`. A stereo source for a mono output is first mixed as
/// `trunc((left + right) / 2)`; a mono source for a stereo output is
/// duplicated.
#[derive(Debug, Clone)]
pub struct MixerResampler {
    rate: u64,
    channels_in: usize,
    channels_out: usize,
    /// The next output frame.
    next: u64,
    /// The source frame `held` starts at.
    origin: u64,
    /// Source frames not yet passed, already in the output channel count.
    held: Vec<i16>,
}

impl MixerResampler {
    /// A converter from `channels_in` channels at `rate` Hz to
    /// `channels_out` channels at the mixer rate. Channel counts other
    /// than 1 are taken as 2; a rate of 0 as 1.
    pub fn new(rate: u32, channels_in: u8, channels_out: u8) -> Self {
        Self {
            rate: u64::from(rate.max(1)),
            channels_in: if channels_in == 1 { 1 } else { 2 },
            channels_out: if channels_out == 1 { 1 } else { 2 },
            next: 0,
            origin: 0,
            held: Vec::new(),
        }
    }

    /// The next output frame's index in the whole converted stream.
    pub fn position(&self) -> u64 {
        self.next
    }

    /// Restarts at output frame `frame`, and returns the source frame the
    /// next `push` must begin with.
    pub fn seek(&mut self, frame: u64) -> u64 {
        self.next = frame;
        self.origin = (u128::from(frame) * u128::from(self.rate) / u128::from(MIXER)) as u64;
        self.held.clear();
        self.origin
    }

    /// Takes the next interleaved source frames and appends to `out` every
    /// output frame they complete. A trailing partial frame is ignored.
    pub fn push(&mut self, source: &[i16], out: &mut Vec<i16>) {
        for frame in source.chunks_exact(self.channels_in) {
            match (self.channels_in, self.channels_out) {
                (2, 1) => self
                    .held
                    .push(((i32::from(frame[0]) + i32::from(frame[1])) / 2) as i16),
                (1, 2) => self.held.extend_from_slice(&[frame[0], frame[0]]),
                _ => self.held.extend_from_slice(frame),
            }
        }
        self.emit(out, false);
    }

    /// Appends the last output frames, those whose following source frame
    /// is past the end of the stream.
    pub fn finish(&mut self, out: &mut Vec<i16>) {
        self.emit(out, true);
        self.origin += (self.held.len() / self.channels_out) as u64;
        self.held.clear();
    }

    fn emit(&mut self, out: &mut Vec<i16>, at_end: bool) {
        let channels = self.channels_out;
        let frames = (self.held.len() / channels) as u64;
        let mut index;
        loop {
            let position = u128::from(self.next) * u128::from(self.rate);
            index = (position / u128::from(MIXER)) as u64;
            let fraction = (((position % u128::from(MIXER)) as u64) << 32) / MIXER;
            // Frame `index`, and the one after it unless the stream ends.
            let Some(first) = index
                .checked_sub(self.origin)
                .filter(|&first| first < frames)
            else {
                break;
            };
            let second = if first + 1 < frames {
                first + 1
            } else if at_end {
                first
            } else {
                break;
            };
            for channel in 0..channels {
                let from = i64::from(self.held[first as usize * channels + channel]);
                let to = i64::from(self.held[second as usize * channels + channel]);
                out.push((from + (to - from) * fraction as i64 / (1 << 32)) as i16);
            }
            self.next += 1;
        }
        // Frames before the next one read are no longer needed.
        let passed = index.saturating_sub(self.origin).min(frames);
        self.held.drain(..passed as usize * channels);
        self.origin += passed;
    }
}

/// Converts a whole interleaved buffer of `channels_in` channels at `rate`
/// Hz to `channels_out` channels at the mixer rate.
pub fn resample_to_mixer(source: &[i16], channels_in: u8, rate: u32, channels_out: u8) -> Vec<i16> {
    let mut resampler = MixerResampler::new(rate, channels_in, channels_out);
    let mut out = Vec::new();
    resampler.push(source, &mut out);
    resampler.finish(&mut out);
    out
}
