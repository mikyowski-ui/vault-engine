//! MPEG-1 and MPEG-2 Layer III ("MP3") decoding for mod layers (SPEC-010
//! section 8; owner brief "chained Ogg clips and MP3 music in mods",
//! section 3).
//!
//! A portable decoder written from the public description of ISO/IEC
//! 11172-3 (MPEG-1 Layer III) and ISO/IEC 13818-3 (its lower sampling
//! frequencies). It reads a byte slice, touches no file, clock or thread,
//! and never panics on damaged input.
//!
//! **Accepted.** Layer III frames of MPEG-1 (32, 44.1 and 48 kHz) and
//! MPEG-2 (16, 22.05 and 24 kHz): mono, stereo, joint stereo (mid/side and
//! intensity) and dual channel, constant or variable bitrate, with or
//! without CRC. MPEG-2.5, free-format bitrates and Layers I and II are not
//! frames to this decoder. ID3v2 tags at the start, and ID3v1 and APE tags
//! at the end, are skipped. A Xing, Info or VBRI frame is not played; a
//! LAME tag in it trims the encoder delay and padding.
//!
//! **Damage.** The stream's format is that of its first frame. A frame
//! whose header is valid but whose contents cannot be decoded (a CRC
//! mismatch, a bit-reservoir underflow, a Huffman overrun, a bad side
//! information field) plays as one frame of all-zero spectral lines, so
//! the timeline keeps its length; bytes with no frame header are skipped
//! until the next frame. A file with no frame is [`Mp3Error::NoFrames`].
//!
//! **Determinism.** `f32` arithmetic in a fixed order with no fused
//! multiply-add, from tables built without platform maths routines (see
//! `tables`); the mixer conversion is the integer resampler Ogg Vorbis
//! uses.
use crate::acm::MAX_SAMPLES;
use crate::vorbis::{MixerResampler, mixer_frames};

mod bits;
mod frames;
mod huffman;
mod layer3;
mod side;
mod synth;
mod tables;

use frames::Layout;
use layer3::Decoder;

/// Why an MP3 file was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Mp3Error {
    #[error("no MPEG-1 or MPEG-2 Layer III frame")]
    NoFrames,
    #[error("stream exceeds the {0}-sample limit")]
    TooLong(u64),
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
}

/// What the frame index says about a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mp3Info {
    pub channels: u8,
    pub rate: u32,
    /// 1 for MPEG-1, 2 for MPEG-2.
    pub version: u8,
    /// Audio frames, not counting a Xing, Info or VBRI frame.
    pub mpeg_frames: u64,
    /// Output frames after the LAME-tag trim.
    pub total_frames: u64,
    /// Output frames trimmed from the start and the end.
    pub start_trim: u64,
    pub end_trim: u64,
    /// The first frame was a Xing, Info or VBRI frame.
    pub info_frame: bool,
}

/// A pull decoder over a byte slice.
pub struct Mp3Reader<'a> {
    bytes: &'a [u8],
    layout: Layout,
    info: Mp3Info,
    decoder: Box<Decoder>,
    /// The next frame of the index to decode.
    next: usize,
    /// One frame's samples, and the first not yet handed out.
    pending: Vec<i16>,
    taken: usize,
    /// Output frames decoded so far, before trimming.
    decoded: u64,
    /// Decoded frames before this one are dropped: the start trim plus the
    /// target of a seek.
    first: u64,
    /// The decoded-frame count output ends at.
    stop: u64,
    /// Frames played as silence because they could not be decoded.
    skipped: u64,
}

impl<'a> Mp3Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, Mp3Error> {
        let layout = frames::index(bytes);
        let Some(first) = layout.frames.first() else {
            return Err(Mp3Error::NoFrames);
        };
        let header = first.header;
        let per_frame = header.samples() as u64;
        let decoded = layout.frames.len() as u64 * per_frame;
        let start_trim = layout.start_trim.min(decoded);
        let stop = decoded.saturating_sub(layout.end_trim).max(start_trim);
        let info = Mp3Info {
            channels: header.channels() as u8,
            rate: header.rate,
            version: if header.mpeg1() { 1 } else { 2 },
            mpeg_frames: layout.frames.len() as u64,
            total_frames: stop - start_trim,
            start_trim,
            end_trim: decoded - stop,
            info_frame: layout.info_frame,
        };
        Ok(Self {
            bytes,
            info,
            decoder: Box::new(Decoder::new()),
            next: 0,
            pending: Vec::new(),
            taken: 0,
            decoded: 0,
            first: start_trim,
            stop,
            skipped: 0,
            layout,
        })
    }

    pub fn info(&self) -> &Mp3Info {
        &self.info
    }

    /// The byte offset of every indexed audio frame (tests).
    #[cfg(test)]
    pub(crate) fn frame_offsets(&self) -> Vec<usize> {
        self.layout
            .frames
            .iter()
            .map(|frame| frame.offset)
            .collect()
    }

    /// Frames read so far that could not be decoded and played as silence.
    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    /// Up to `out.len() / channels` frames of interleaved samples; 0 at the
    /// end.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        let channels = usize::from(self.info.channels);
        let wanted = out.len() / channels * channels;
        let mut written = 0;
        while written < wanted {
            if self.taken == self.pending.len() && !self.fill() {
                break;
            }
            let count = (wanted - written).min(self.pending.len() - self.taken);
            out[written..written + count]
                .copy_from_slice(&self.pending[self.taken..self.taken + count]);
            written += count;
            self.taken += count;
        }
        written / channels
    }

    /// Restart at output frame `frame`; exact. The reader decodes again
    /// from the first frame and drops what comes before the target.
    pub fn seek(&mut self, frame: u64) {
        self.decoder.reset();
        self.next = 0;
        self.pending.clear();
        self.taken = 0;
        self.decoded = 0;
        self.first = self.info.start_trim.saturating_add(frame);
    }

    /// Decodes frames until one leaves samples in `pending`; `false` at
    /// the end.
    fn fill(&mut self) -> bool {
        let channels = usize::from(self.info.channels);
        loop {
            self.pending.clear();
            self.taken = 0;
            if self.decoded >= self.stop {
                return false;
            }
            let Some(frame) = self.layout.frames.get(self.next).copied() else {
                return false;
            };
            self.next += 1;
            let end = (frame.offset + frame.header.frame_bytes()).min(self.bytes.len());
            let bytes = &self.bytes[frame.offset..end];
            if !self
                .decoder
                .frame(bytes, &frame.header, frame.after_gap, &mut self.pending)
            {
                self.skipped += 1;
            }
            let start = self.decoded;
            self.decoded += frame.header.samples() as u64;
            let keep = self.stop.clamp(start, self.decoded);
            self.pending.truncate(((keep - start) as usize) * channels);
            self.taken = (self.first.saturating_sub(start).min(keep - start)) as usize * channels;
            if self.taken < self.pending.len() {
                return true;
            }
        }
    }
}

/// A whole file decoded at its own rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mp3Decoded {
    pub info: Mp3Info,
    /// Interleaved samples.
    pub samples: Vec<i16>,
    /// Frames played as silence because they could not be decoded.
    pub skipped: u64,
}

/// Whole-file decode at the file's own rate and channel count.
pub fn decode(bytes: &[u8]) -> Result<Mp3Decoded, Mp3Error> {
    const LIMIT: u64 = MAX_SAMPLES as u64;
    let mut reader = Mp3Reader::new(bytes)?;
    let info = reader.info().clone();
    if info.total_frames.saturating_mul(u64::from(info.channels)) > LIMIT {
        return Err(Mp3Error::TooLong(LIMIT));
    }
    let mut samples = Vec::with_capacity((info.total_frames * u64::from(info.channels)) as usize);
    let mut chunk = [0i16; 4096];
    loop {
        let frames = reader.read(&mut chunk);
        if frames == 0 {
            break;
        }
        samples.extend_from_slice(&chunk[..frames * usize::from(info.channels)]);
    }
    Ok(Mp3Decoded {
        info,
        samples,
        skipped: reader.skipped(),
    })
}

/// A pull decoder that yields mixer-format frames: the reader, the channel
/// conversion and the resampler Ogg Vorbis uses. Reading it in any chunk
/// sizes gives exactly the samples of [`decode_to_mixer`].
pub struct MixerStream<'a> {
    reader: Mp3Reader<'a>,
    resampler: MixerResampler,
    source: Vec<i16>,
    ready: Vec<i16>,
    taken: usize,
    finished: bool,
    channels: usize,
}

impl<'a> MixerStream<'a> {
    /// Opens `bytes` for output in `channels_out` (1 or 2) channels.
    pub fn new(bytes: &'a [u8], channels_out: u8) -> Result<Self, Mp3Error> {
        if !(1..=2).contains(&channels_out) {
            return Err(Mp3Error::Unsupported(
                "mixer output of other than 1 or 2 channels",
            ));
        }
        let reader = Mp3Reader::new(bytes)?;
        let info = reader.info();
        Ok(Self {
            resampler: MixerResampler::new(info.rate, info.channels, channels_out),
            source: vec![0; 2048 * usize::from(info.channels)],
            reader,
            ready: Vec::new(),
            taken: 0,
            finished: false,
            channels: usize::from(channels_out),
        })
    }

    pub fn reader(&self) -> &Mp3Reader<'a> {
        &self.reader
    }

    /// The stream's length in mixer frames.
    pub fn total_frames(&self) -> u64 {
        let info = self.reader.info();
        mixer_frames(info.total_frames, info.rate)
    }

    /// Up to `out.len() / channels_out` mixer frames, interleaved; 0 at the
    /// end.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        let wanted = out.len() / self.channels * self.channels;
        let mut written = 0;
        while written < wanted {
            if self.taken == self.ready.len() {
                self.ready.clear();
                self.taken = 0;
                if self.finished {
                    break;
                }
                let frames = self.reader.read(&mut self.source);
                if frames == 0 {
                    self.resampler.finish(&mut self.ready);
                    self.finished = true;
                } else {
                    let samples = frames * usize::from(self.reader.info.channels);
                    self.resampler
                        .push(&self.source[..samples], &mut self.ready);
                }
                continue;
            }
            let count = (wanted - written).min(self.ready.len() - self.taken);
            out[written..written + count]
                .copy_from_slice(&self.ready[self.taken..self.taken + count]);
            written += count;
            self.taken += count;
        }
        written / self.channels
    }

    /// Restart at mixer frame `frame`; exact.
    pub fn seek(&mut self, frame: u64) {
        self.ready.clear();
        self.taken = 0;
        self.finished = false;
        let source = self.resampler.seek(frame);
        self.reader.seek(source);
    }
}

/// Whole-file decode to `channels_out` (1 or 2) channels at the mixer
/// rate, with the count of frames played as silence.
pub fn decode_to_mixer_counted(
    bytes: &[u8],
    channels_out: u8,
) -> Result<(Vec<i16>, u64), Mp3Error> {
    const LIMIT: u64 = MAX_SAMPLES as u64;
    let mut stream = MixerStream::new(bytes, channels_out)?;
    if stream
        .total_frames()
        .saturating_mul(u64::from(channels_out))
        > LIMIT
    {
        return Err(Mp3Error::TooLong(LIMIT));
    }
    let mut out = Vec::new();
    let mut chunk = [0i16; 4096];
    loop {
        let frames = stream.read(&mut chunk);
        if frames == 0 {
            return Ok((out, stream.reader().skipped()));
        }
        out.extend_from_slice(&chunk[..frames * usize::from(channels_out)]);
    }
}

/// Whole-file decode to `channels_out` (1 or 2) channels at the mixer rate.
pub fn decode_to_mixer(bytes: &[u8], channels_out: u8) -> Result<Vec<i16>, Mp3Error> {
    decode_to_mixer_counted(bytes, channels_out).map(|(samples, _)| samples)
}
