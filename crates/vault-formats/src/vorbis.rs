//! Ogg Vorbis decoding for mod layers (SPEC-010 section 6; owner brief
//! `docs/ogg-audio-streaming.md`).
//!
//! A portable decoder written from the public format documents only: the
//! Ogg encapsulation (RFC 3533) and the Xiph.Org Vorbis I specification. It
//! reads a byte slice, touches no file, clock or thread, and never panics on
//! damaged input: every refusal is an [`OggError`].
//!
//! **Accepted.** One logical Vorbis I stream of 1 or 2 channels at 8,000 to
//! 192,000 Hz, with floor type 1 and residue types 0, 1 and 2, or a chain of
//! such streams one after another that all have the first one's channel
//! count and rate (SPEC-010 Revision 4). Floor type 0, which no current
//! encoder writes, is refused as `Unsupported`, as are multiplexed streams,
//! a chain that changes format, and other codecs.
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
    /// The stream's length (a chain's: the sum of its streams' lengths),
    /// when every page and packet header could be walked; `None` when the
    /// walk met damage, which `read` then reports on reaching it.
    pub total_frames: Option<u64>,
    /// `LOOPSTART`, when the loop comments are valid. A chain's loop
    /// comments are the first stream's, read as frames of the whole chain.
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

/// A pull decoder over a byte slice: one logical stream, or a chain of them
/// (RFC 3533 section 4) read as one signal.
///
/// Every stream of a chain has its own headers, setup, serial, page
/// sequence and granule positions, and its own start and end trims. Their
/// frames follow one another with no gap and no overlap: each stream's first
/// audio packet only primes its own overlap, exactly as when it is read
/// alone. Every stream must have the first stream's channel count and rate.
pub struct VorbisReader<'a> {
    bytes: &'a [u8],
    /// The streams of the chain the walk at open reached, in file order.
    plans: Vec<LinkPlan>,
    /// The stream being read: its index in `plans`, and its reader.
    index: usize,
    link: Link<'a>,
    info: VorbisInfo,
    comments: Vec<String>,
    looping: Result<Option<LoopPoints>, &'static str>,
    packet: Vec<u8>,
    /// One packet's frames, and the first sample not yet handed out.
    pending: Vec<i16>,
    taken: usize,
    failed: Option<OggError>,
}

/// One stream of a chain as the walk at open found it.
#[derive(Debug, Clone, Copy)]
struct LinkPlan {
    /// The offset of its first page.
    start: usize,
    /// The granule position of its decoded frame 0.
    base: i64,
    /// Decoded frames it trims from its start.
    trim: u64,
    /// The decoded-frame count it ends at, when the walk reached its end.
    stop: Option<u64>,
}

impl LinkPlan {
    /// Its frames after both trims, when the walk reached its end.
    fn frames(&self) -> Option<u64> {
        self.stop.map(|stop| stop.saturating_sub(self.trim))
    }
}

/// One stream of a chain, open for reading.
struct Link<'a> {
    pages: Pages<'a>,
    /// Where its first audio packet starts.
    audio: Cursor,
    synth: Synth,
    plan: LinkPlan,
    /// Frames decoded so far, counted from its first audio packet.
    decoded: u64,
    /// Decoded frames before this one are dropped: the stream's own start
    /// trim, plus the target of a seek.
    first: u64,
}

/// The three headers of the stream whose first page is at `start`: its
/// pages positioned at the first audio packet, its decoder, its comments and
/// its channel count. With `format`, the channel count and rate the stream
/// must have (a later stream of a chain), checked before the other headers.
fn open_headers<'a>(
    bytes: &'a [u8],
    start: usize,
    format: Option<(usize, u32)>,
    packet: &mut Vec<u8>,
) -> Result<(Pages<'a>, Synth, Vec<String>, setup::Ident), OggError> {
    let mut pages = Pages::new(bytes, start);
    if pages.next_packet(packet, usize::MAX)?.is_none() {
        return Err(OggError::Header("missing identification header"));
    }
    let ident = setup::parse_ident(packet)?;
    if format.is_some_and(|format| format != (ident.channels, ident.rate)) {
        return Err(OggError::Unsupported("chain changes format"));
    }
    if pages.next_packet(packet, usize::MAX)?.is_none() {
        return Err(OggError::Header("missing comment header"));
    }
    let comments = setup::parse_comments(packet)?;
    if pages.next_packet(packet, usize::MAX)?.is_none() {
        return Err(OggError::Header("missing setup header"));
    }
    let tables = setup::parse_setup(packet, ident.channels)?;
    Ok((pages, Synth::new(ident, tables), comments, ident))
}

/// What the walk at open found about one stream.
struct Walked<'a> {
    link: Link<'a>,
    comments: Vec<String>,
    ident: setup::Ident,
    /// The damage the walk met, if any.
    damage: Option<OggError>,
    /// Where the next stream of the chain starts, if one follows.
    following: Option<usize>,
}

impl<'a> Link<'a> {
    /// Opens the stream at `start` and walks every packet header once for
    /// its start trim and length. An `Unsupported` refusal met anywhere
    /// refuses the stream.
    fn walk(
        bytes: &'a [u8],
        start: usize,
        format: Option<(usize, u32)>,
        packet: &mut Vec<u8>,
    ) -> Result<Walked<'a>, OggError> {
        let (mut pages, synth, comments, ident) = open_headers(bytes, start, format, packet)?;
        let audio = pages.cursor;
        let (base, stop) = measure(&mut pages, &synth, packet);
        let following = pages.following().filter(|_| stop.is_ok());
        pages.cursor = audio;
        let (stop, damage) = match stop {
            Ok(stop) => (Some(stop), None),
            Err(error @ OggError::Unsupported(_)) => return Err(error),
            Err(error) => (None, Some(error)),
        };
        let trim = base.min(0).unsigned_abs();
        let plan = LinkPlan {
            start,
            base,
            trim,
            stop,
        };
        Ok(Walked {
            link: Link {
                pages,
                audio,
                synth,
                plan,
                decoded: 0,
                first: trim,
            },
            comments,
            ident,
            damage,
            following,
        })
    }

    /// Reopens a stream the walk at open measured as `plan`, at its first
    /// audio packet.
    fn reopen(
        bytes: &'a [u8],
        plan: LinkPlan,
        format: (usize, u32),
        packet: &mut Vec<u8>,
    ) -> Result<Self, OggError> {
        let (pages, synth, _, _) = open_headers(bytes, plan.start, Some(format), packet)?;
        Ok(Link {
            audio: pages.cursor,
            pages,
            synth,
            plan,
            decoded: 0,
            first: plan.trim,
        })
    }

    /// Restarts at the stream's own frame `frame`; exact. A frame at or past
    /// its end leaves it at its end.
    ///
    /// The reader walks the packet headers from the first audio packet to
    /// the packet that holds the frame, and decodes from the packet before
    /// it, whose only use is to prime the overlap.
    fn seek(&mut self, frame: u64, packet: &mut Vec<u8>) -> Result<(), OggError> {
        self.pages.cursor = self.audio;
        self.synth.restart();
        let target = self.plan.trim.saturating_add(frame);
        self.first = target;
        self.decoded = 0;
        // The cursor and frame count before the last audio packet walked.
        let mut primer = None;
        let mut previous = None;
        loop {
            let before = self.pages.cursor;
            let Some(meta) = self.pages.next_packet(packet, HEAD_BYTES)? else {
                // Past the end: stay there.
                return Ok(());
            };
            let Some(size) = self.block_size(packet, &meta)? else {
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

    fn block_size(&self, packet: &[u8], meta: &PacketMeta) -> Result<Option<usize>, OggError> {
        self.synth
            .block_size(packet)
            .map_err(|reason| OggError::Packet {
                packet: meta.index,
                reason,
            })
    }

    /// Decodes packets until one leaves frames in `pending` from `*taken`
    /// on. `false` at the end of the stream.
    fn fill(
        &mut self,
        packet: &mut Vec<u8>,
        pending: &mut Vec<i16>,
        taken: &mut usize,
        channels: usize,
    ) -> Result<bool, OggError> {
        loop {
            pending.clear();
            *taken = 0;
            let Some(meta) = self.pages.next_packet(packet, usize::MAX)? else {
                return Ok(false);
            };
            let frames = self
                .synth
                .decode(packet, pending)
                .map_err(|reason| OggError::Packet {
                    packet: meta.index,
                    reason,
                })? as u64;
            let start = self.decoded;
            self.decoded += frames;
            let stop = self.plan.stop.or_else(|| stream_end(&meta, self.plan.base));
            let end = stop.map_or(self.decoded, |stop| stop.clamp(start, self.decoded));
            pending.truncate((end - start) as usize * channels);
            *taken = (self.first.saturating_sub(start).min(end - start)) as usize * channels;
            if *taken < pending.len() {
                return Ok(true);
            }
        }
    }
}

impl<'a> VorbisReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, OggError> {
        let mut packet = Vec::new();
        let first = Link::walk(bytes, 0, None, &mut packet)?;
        let format = (first.ident.channels, first.ident.rate);
        let mut plans = vec![first.link.plan];
        let mut damaged = first.damage.is_some();
        let mut following = first.following;
        // Walk the rest of the chain. Damage in a later stream ends the walk
        // there, as damage in one stream does; reading reports it on
        // reaching it. `Unsupported`, a change of format included, refuses
        // the whole file.
        while let Some(start) = following.filter(|_| !damaged) {
            match Link::walk(bytes, start, Some(format), &mut packet) {
                Ok(walked) => {
                    plans.push(walked.link.plan);
                    damaged = walked.damage.is_some();
                    following = walked.following;
                }
                Err(error @ OggError::Unsupported(_)) => return Err(error),
                Err(_) => {
                    plans.push(LinkPlan {
                        start,
                        base: 0,
                        trim: 0,
                        stop: None,
                    });
                    damaged = true;
                }
            }
        }
        let total_frames = plans.iter().try_fold(0u64, |total, plan| {
            Some(total.saturating_add(plan.frames()?))
        });
        let comments = first.comments;
        let (loop_start, loop_length, looping) =
            loop_comments(&comments, total_frames, first.ident.rate);
        Ok(Self {
            bytes,
            plans,
            index: 0,
            link: first.link,
            info: VorbisInfo {
                channels: first.ident.channels as u8,
                rate: first.ident.rate,
                total_frames,
                loop_start,
                loop_length,
            },
            comments,
            looping,
            packet,
            pending: Vec::new(),
            taken: 0,
            failed: None,
        })
    }

    pub fn info(&self) -> &VorbisInfo {
        &self.info
    }

    /// The first stream's user comments, each `NAME=value`, in stream order.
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

    /// Restart at source frame `frame` of the whole chain; exact. A frame at
    /// or past the end leaves the reader at the end.
    ///
    /// The frame is found in the stream that holds it from the lengths the
    /// walk at open measured; within that stream the reader walks the
    /// packet headers from its first audio packet to the packet that holds
    /// the frame, and decodes from the packet before it, whose only use is
    /// to prime the overlap.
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
        let mut rest = frame;
        let mut index = 0;
        // Pass over every stream that ends at or before the frame, except
        // the last one walked, which takes any frame past the end.
        while index + 1 < self.plans.len() {
            match self.plans[index].frames() {
                Some(frames) if rest >= frames => {
                    rest -= frames;
                    index += 1;
                }
                _ => break,
            }
        }
        self.enter(index)?;
        self.link.seek(rest, &mut self.packet)
    }

    /// Makes stream `index` of the chain the one being read, from its first
    /// audio packet.
    fn enter(&mut self, index: usize) -> Result<(), OggError> {
        if index != self.index {
            let format = (usize::from(self.info.channels), self.info.rate);
            self.link = Link::reopen(self.bytes, self.plans[index], format, &mut self.packet)?;
            self.index = index;
        }
        Ok(())
    }

    /// Decodes packets until one leaves frames in `pending`, going on to the
    /// next stream of the chain at the end of one. `false` at the end of
    /// the last.
    fn fill(&mut self) -> Result<bool, OggError> {
        let channels = usize::from(self.info.channels);
        loop {
            let filled = self.link.fill(
                &mut self.packet,
                &mut self.pending,
                &mut self.taken,
                channels,
            )?;
            if filled {
                return Ok(true);
            }
            if self.index + 1 >= self.plans.len() {
                return Ok(false);
            }
            self.enter(self.index + 1)?;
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
