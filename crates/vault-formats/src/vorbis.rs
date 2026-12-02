//! Ogg Vorbis decoding for mod layers (SPEC-010 section 6; owner brief
//! `docs/ogg-audio-streaming.md`).
//!
//! A portable decoder written from the public format documents only: the
//! Ogg encapsulation (RFC 3533) and the Xiph.Org Vorbis I specification. It
//! reads a byte slice, touches no file, clock or thread, and never panics on
//! damaged input: every refusal is an [`OggError`].
//!
//! **Accepted.** One logical Vorbis I stream of 1 or 2 channels at 8,000 to
//! 192,000 Hz, with floor type 1 and residue types 0, 1 and 2. Floor type 0,
//! which no current encoder writes, is refused as `Unsupported`, as are
//! chained and multiplexed streams and other codecs.
//!
//! **Determinism.** One file decodes to the same samples on every target.
//! The synthesis is `f32` arithmetic done one operation at a time in a fixed
//! order, with no fused multiply-add. No platform maths routine is called:
//! the floor amplitude table is 256 constants, and the window and transform
//! tables come from a fixed `f64` polynomial for sine and cosine that uses
//! only additions, multiplications and divisions, rounded once to `f32`.
//! The conversion to 16 bits and the resampler are integer arithmetic.
//!
//! **Bounds.** Working memory is the setup tables plus a few vectors of one
//! long block (at most 8,192 samples) per channel; codebooks are limited to
//! 2^20 entries in total, and every table is sized from bytes actually
//! present in the header packet.
use crate::acm::MAX_SAMPLES;

mod bits;
mod ogg;
mod resample;
mod setup;
mod synth;
mod tables;

pub use ogg::page_checksum;
pub use resample::{MixerResampler, mixer_frame_floor, mixer_frames, resample_to_mixer};

use ogg::{Cursor, PacketMeta, Pages};
use synth::Synth;

/// Why an Ogg Vorbis stream was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OggError {
    #[error("Ogg page at byte {offset}: {reason}")]
    Page { offset: u64, reason: &'static str },
    #[error("Vorbis header: {0}")]
    Header(&'static str),
    #[error("Vorbis packet {packet}: {reason}")]
    Packet { packet: u64, reason: &'static str },
    #[error("stream exceeds the {0}-sample limit")]
    TooLong(u64),
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
}

/// What the headers of a stream say. Loop values are source frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VorbisInfo {
    pub channels: u8,
    pub rate: u32,
    /// The stream's length, when every page and packet header could be
    /// walked; `None` when the walk met damage, which `read` then reports
    /// on reaching it.
    pub total_frames: Option<u64>,
    /// `LOOPSTART`, when the loop comments are valid.
    pub loop_start: Option<u64>,
    /// `LOOPLENGTH`, or `LOOPEND - LOOPSTART`, when valid and present.
    pub loop_length: Option<u64>,
}

/// A loop in mixer frames: after the first pass, frames `start..end` repeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopPoints {
    pub start: u64,
    pub end: u64,
}

/// A pull decoder over a byte slice.
pub struct VorbisReader<'a> {
    pages: Pages<'a>,
    /// Where the first audio packet starts.
    audio: Cursor,
    info: VorbisInfo,
    comments: Vec<String>,
    looping: Result<Option<LoopPoints>, &'static str>,
    synth: Synth,
    packet: Vec<u8>,
    /// One packet's frames, and the first sample not yet handed out.
    pending: Vec<i16>,
    taken: usize,
    /// Frames decoded so far, counted from the first audio packet.
    decoded: u64,
    /// Decoded frames before this one are dropped: the stream's own start
    /// trim, plus the target of a seek.
    first: u64,
    /// The granule position of decoded frame 0.
    base: i64,
    /// Decoded frames the stream trims from its start.
    trim: u64,
    /// The decoded-frame count the stream ends at, when the walk of its
    /// packet headers reached the end.
    stop: Option<u64>,
    failed: Option<OggError>,
}

impl<'a> VorbisReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, OggError> {
        let mut pages = Pages::new(bytes);
        let mut packet = Vec::new();
        if pages.next_packet(&mut packet, usize::MAX)?.is_none() {
            return Err(OggError::Header("missing identification header"));
        }
        let ident = setup::parse_ident(&packet)?;
        if pages.next_packet(&mut packet, usize::MAX)?.is_none() {
            return Err(OggError::Header("missing comment header"));
        }
        let comments = setup::parse_comments(&packet)?;
        if pages.next_packet(&mut packet, usize::MAX)?.is_none() {
            return Err(OggError::Header("missing setup header"));
        }
        let tables = setup::parse_setup(&packet, ident.channels)?;
        let synth = Synth::new(ident, tables);
        let audio = pages.cursor;

        // Walk every packet header once for the start trim and the length.
        let (base, stop) = measure(&mut pages, &synth, &mut packet);
        pages.cursor = audio;
        let stop = match stop {
            Ok(stop) => Some(stop),
            Err(error @ OggError::Unsupported(_)) => return Err(error),
            Err(_) => None,
        };
        let trim = base.min(0).unsigned_abs();
        let total_frames = stop.map(|stop| stop.saturating_sub(trim));
        let (loop_start, loop_length, looping) = loop_comments(&comments, total_frames, ident.rate);
        Ok(Self {
            pages,
            audio,
            info: VorbisInfo {
                channels: ident.channels as u8,
                rate: ident.rate,
                total_frames,
                loop_start,
                loop_length,
            },
            comments,
            looping,
            synth,
            packet,
            pending: Vec::new(),
            taken: 0,
            decoded: 0,
            first: trim,
            base,
            trim,
            stop,
            failed: None,
        })
    }

    pub fn info(&self) -> &VorbisInfo {
        &self.info
    }

    /// The stream's user comments, each `NAME=value`, in stream order.
    pub fn comments(&self) -> &[String] {
        &self.comments
    }

    /// The loop the comments ask for, in mixer frames. `Ok(None)`: no loop
    /// comment, so a looping request repeats the whole stream. `Err`: loop
    /// comments are present but cannot be honoured, with the reason; the
    /// caller reports it once and loops the whole stream.
    pub fn loop_points(&self) -> Result<Option<LoopPoints>, &'static str> {
        self.looping
    }

    /// Up to `out.len() / channels` frames of interleaved samples; 0 at the end.
    ///
    /// A stream that fails partway first returns the frames before the
    /// damage, then the error on the next call.
    pub fn read(&mut self, out: &mut [i16]) -> Result<usize, OggError> {
        let channels = usize::from(self.info.channels);
        let wanted = out.len() / channels * channels;
        let mut written = 0;
        while written < wanted {
            if self.taken == self.pending.len() {
                if let Some(error) = &self.failed {
                    if written == 0 {
                        return Err(error.clone());
                    }
                    break;
                }
                match self.fill() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(error) => {
                        self.pending.clear();
                        self.taken = 0;
                        self.failed = Some(error);
                    }
                }
                continue;
            }
            let count = (wanted - written).min(self.pending.len() - self.taken);
            out[written..written + count]
                .copy_from_slice(&self.pending[self.taken..self.taken + count]);
            written += count;
            self.taken += count;
        }
        Ok(written / channels)
    }

    /// Restart at source frame `frame`; exact. A frame at or past the end
    /// leaves the reader at the end.
    ///
    /// The reader walks the packet headers from the first audio packet to
    /// the packet that holds the frame, and decodes from the packet before
    /// it, whose only use is to prime the overlap.
    pub fn seek(&mut self, frame: u64) -> Result<(), OggError> {
        self.failed = None;
        let outcome = self.seek_inner(frame);
        if let Err(error) = &outcome {
            self.failed = Some(error.clone());
        }
        outcome
    }

    fn seek_inner(&mut self, frame: u64) -> Result<(), OggError> {
        self.pending.clear();
        self.taken = 0;
        self.pages.cursor = self.audio;
        self.synth.restart();
        let target = self.trim.saturating_add(frame);
        self.first = target;
        self.decoded = 0;
        // The cursor and frame count before the last audio packet walked.
        let mut primer = None;
        let mut previous = None;
        loop {
            let before = self.pages.cursor;
            let Some(meta) = self.pages.next_packet(&mut self.packet, HEAD_BYTES)? else {
                // Past the end: stay there.
                return Ok(());
            };
            let Some(size) = self.block_size(&meta)? else {
                continue;
            };
            let after = self.decoded + Synth::advance(previous, size) as u64;
            if after > target {
                // Decoding the primer alone yields nothing, and leaves the
                // count where this packet starts.
                self.pages.cursor = primer.unwrap_or(before);
                return Ok(());
            }
            primer = Some(before);
            previous = Some(size);
            self.decoded = after;
        }
    }

    fn block_size(&self, meta: &PacketMeta) -> Result<Option<usize>, OggError> {
        self.synth
            .block_size(&self.packet)
            .map_err(|reason| OggError::Packet {
                packet: meta.index,
                reason,
            })
    }

    /// Decodes packets until one leaves frames in `pending`. `false` at the
    /// end of the stream.
    fn fill(&mut self) -> Result<bool, OggError> {
        let channels = usize::from(self.info.channels);
        loop {
            self.pending.clear();
            self.taken = 0;
            let Some(meta) = self.pages.next_packet(&mut self.packet, usize::MAX)? else {
                return Ok(false);
            };
            let frames = self
                .synth
                .decode(&self.packet, &mut self.pending)
                .map_err(|reason| OggError::Packet {
                    packet: meta.index,
                    reason,
                })? as u64;
            let start = self.decoded;
            self.decoded += frames;
            let stop = self.stop.or_else(|| stream_end(&meta, self.base));
            let end = stop.map_or(self.decoded, |stop| stop.clamp(start, self.decoded));
            self.pending.truncate((end - start) as usize * channels);
            self.taken = (self.first.saturating_sub(start).min(end - start)) as usize * channels;
            if self.taken < self.pending.len() {
                return Ok(true);
            }
        }
    }
}

/// Enough of a packet to read its mode number and window flags.
const HEAD_BYTES: usize = 2;

/// The decoded-frame count the stream ends at, if `meta` is its last packet
/// and its page carries a granule position.
fn stream_end(meta: &PacketMeta, base: i64) -> Option<u64> {
    (meta.last && meta.granule >= 0).then(|| meta.granule.saturating_sub(base).max(0) as u64)
}

/// Walks the audio packets' headers from the cursor to the end. Returns the
/// granule position of decoded frame 0 and the decoded-frame count the
/// stream ends at, or the first damage met.
///
/// The first audio page's granule position places the stream: when it is
/// below the frames that page's packets decode to, the difference is
/// trimmed from the start. On the last page a granule position below the
/// decoded count trims the end instead; a one-page stream is trimmed at its
/// end only.
fn measure(pages: &mut Pages, synth: &Synth, packet: &mut Vec<u8>) -> (i64, Result<u64, OggError>) {
    let mut decoded = 0u64;
    let mut previous = None;
    let mut base = None;
    let mut end = None;
    loop {
        let meta = match pages.next_packet(packet, HEAD_BYTES) {
            Ok(Some(meta)) => meta,
            Ok(None) => break,
            Err(error) => return (base.unwrap_or(0), Err(error)),
        };
        match synth.block_size(packet) {
            Ok(Some(size)) => {
                decoded += Synth::advance(previous, size) as u64;
                previous = Some(size);
            }
            Ok(None) => {}
            Err(reason) => {
                let error = OggError::Packet {
                    packet: meta.index,
                    reason,
                };
                return (base.unwrap_or(0), Err(error));
            }
        }
        if base.is_none() && previous.is_some() && meta.last_on_page {
            let placed = !meta.last && meta.granule >= 0;
            base = Some(if placed {
                meta.granule.saturating_sub(decoded as i64)
            } else {
                0
            });
        }
        if let Some(limit) = stream_end(&meta, base.unwrap_or(0)) {
            end = Some(limit);
        }
    }
    (
        base.unwrap_or(0),
        Ok(end.map_or(decoded, |end| end.min(decoded))),
    )
}

/// The value of the first comment named `name` (ASCII case-insensitive).
fn comment<'c>(comments: &'c [String], name: &str) -> Option<&'c str> {
    comments.iter().find_map(|comment| {
        let (key, value) = comment.split_once('=')?;
        key.eq_ignore_ascii_case(name).then_some(value)
    })
}

/// A decimal number: ASCII digits only, at least one, within 64 bits.
fn decimal(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Reads `LOOPSTART`, `LOOPLENGTH` and `LOOPEND`. Returns the source-frame
/// start and length for [`VorbisInfo`], and the loop in mixer frames.
#[allow(clippy::type_complexity)]
pub(crate) fn loop_comments(
    comments: &[String],
    total: Option<u64>,
    rate: u32,
) -> (
    Option<u64>,
    Option<u64>,
    Result<Option<LoopPoints>, &'static str>,
) {
    let start = comment(comments, "LOOPSTART");
    let length = comment(comments, "LOOPLENGTH");
    let end = comment(comments, "LOOPEND");
    if start.is_none() && length.is_none() && end.is_none() {
        return (None, None, Ok(None));
    }
    let checked = || -> Result<(u64, Option<u64>, LoopPoints), &'static str> {
        const NUMBER: &str = "a loop comment is not a decimal number of frames";
        let Some(start) = start else {
            return Err("a loop length or end without LOOPSTART");
        };
        let start = decimal(start).ok_or(NUMBER)?;
        let Some(total) = total else {
            return Err("the stream's length is unknown");
        };
        // LOOPLENGTH is read before LOOPEND when a stream carries both.
        let stated = match (length, end) {
            (Some(length), _) => Some(
                start
                    .checked_add(decimal(length).ok_or(NUMBER)?)
                    .ok_or(NUMBER)?,
            ),
            (None, Some(end)) => Some(decimal(end).ok_or(NUMBER)?),
            (None, None) => None,
        };
        let end = stated.unwrap_or(total);
        if end <= start {
            return Err("the loop ends at or before its start");
        }
        if end > total {
            return Err("a loop point is past the end of the stream");
        }
        let points = LoopPoints {
            start: mixer_frame_floor(start, rate),
            end: match stated {
                Some(end) => mixer_frame_floor(end, rate),
                None => mixer_frames(total, rate),
            },
        };
        if points.end <= points.start {
            return Err("the loop is shorter than one mixer frame");
        }
        Ok((start, stated.map(|end| end - start), points))
    };
    match checked() {
        Ok((start, length, points)) => (Some(start), length, Ok(Some(points))),
        Err(reason) => (None, None, Err(reason)),
    }
}

/// A pull decoder that yields mixer-format frames: the reader, the channel
/// conversion and the resampler together. Reading it in any chunk sizes
/// gives exactly the samples of [`decode_to_mixer`].
pub struct MixerStream<'a> {
    reader: VorbisReader<'a>,
    resampler: MixerResampler,
    source: Vec<i16>,
    /// Converted samples, and the first not yet handed out.
    ready: Vec<i16>,
    taken: usize,
    finished: bool,
    channels: usize,
}

impl<'a> MixerStream<'a> {
    /// Opens `bytes` for output in `channels_out` (1 or 2) channels.
    pub fn new(bytes: &'a [u8], channels_out: u8) -> Result<Self, OggError> {
        if !(1..=2).contains(&channels_out) {
            return Err(OggError::Unsupported(
                "mixer output of other than 1 or 2 channels",
            ));
        }
        let reader = VorbisReader::new(bytes)?;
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

    pub fn reader(&self) -> &VorbisReader<'a> {
        &self.reader
    }

    /// The stream's length in mixer frames, when the source length is known.
    pub fn total_frames(&self) -> Option<u64> {
        let info = self.reader.info();
        info.total_frames
            .map(|frames| mixer_frames(frames, info.rate))
    }

    /// Up to `out.len() / channels_out` mixer frames, interleaved; 0 at the
    /// end. Errors as [`VorbisReader::read`] does.
    pub fn read(&mut self, out: &mut [i16]) -> Result<usize, OggError> {
        let wanted = out.len() / self.channels * self.channels;
        let mut written = 0;
        while written < wanted {
            if self.taken == self.ready.len() {
                self.ready.clear();
                self.taken = 0;
                if self.finished {
                    break;
                }
                match self.reader.read(&mut self.source) {
                    Ok(0) => {
                        self.resampler.finish(&mut self.ready);
                        self.finished = true;
                    }
                    Ok(frames) => {
                        let samples = frames * usize::from(self.reader.info.channels);
                        self.resampler
                            .push(&self.source[..samples], &mut self.ready);
                    }
                    Err(error) if written == 0 => return Err(error),
                    Err(_) => break,
                }
                continue;
            }
            let count = (wanted - written).min(self.ready.len() - self.taken);
            out[written..written + count]
                .copy_from_slice(&self.ready[self.taken..self.taken + count]);
            written += count;
            self.taken += count;
        }
        Ok(written / self.channels)
    }

    /// Restart at mixer frame `frame`; exact: the frames read next are those
    /// a read from the start gives from `frame` on.
    pub fn seek(&mut self, frame: u64) -> Result<(), OggError> {
        self.ready.clear();
        self.taken = 0;
        self.finished = false;
        let source = self.resampler.seek(frame);
        self.reader.seek(source)
    }
}

/// Whole-file decode to `channels_out` (1 or 2) channels at the mixer rate.
pub fn decode_to_mixer(bytes: &[u8], channels_out: u8) -> Result<Vec<i16>, OggError> {
    const LIMIT: u64 = MAX_SAMPLES as u64;
    let mut stream = MixerStream::new(bytes, channels_out)?;
    let channels = u64::from(channels_out);
    if stream
        .total_frames()
        .is_some_and(|frames| frames.saturating_mul(channels) > LIMIT)
    {
        return Err(OggError::TooLong(LIMIT));
    }
    let mut out = Vec::new();
    let mut chunk = [0i16; 4096];
    loop {
        let frames = stream.read(&mut chunk)?;
        if frames == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&chunk[..frames * usize::from(channels_out)]);
        if out.len() as u64 > LIMIT {
            return Err(OggError::TooLong(LIMIT));
        }
    }
}
