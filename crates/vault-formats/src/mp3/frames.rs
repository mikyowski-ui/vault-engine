//! Frame headers, tags and the frame index of a Layer III file.

/// The MPEG version of a frame; MPEG-2.5 is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Version {
    Mpeg1,
    Mpeg2,
}

/// The channel mode field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Stereo,
    Joint,
    Dual,
    Mono,
}

/// A frame header the decoder accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Header {
    pub(super) version: Version,
    /// A 16-bit CRC follows the header.
    pub(super) protected: bool,
    pub(super) bitrate: u32,
    pub(super) rate_index: usize,
    pub(super) rate: u32,
    pub(super) padding: bool,
    pub(super) mode: Mode,
    pub(super) mode_extension: u8,
}

const BITRATES_MPEG1: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const BITRATES_MPEG2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
const RATES_MPEG1: [u32; 3] = [44100, 48000, 32000];
const RATES_MPEG2: [u32; 3] = [22050, 24000, 16000];

impl Header {
    /// The header in the four bytes at `at`, when it is one this decoder
    /// accepts: Layer III of MPEG-1 or MPEG-2, a stated bitrate (free
    /// format is refused), a defined sampling frequency and emphasis.
    pub(super) fn at(bytes: &[u8], at: usize) -> Option<Self> {
        let word = bytes.get(at..at.checked_add(4)?)?;
        let word = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        if word >> 21 != 0x7FF {
            return None;
        }
        let version = match (word >> 19) & 3 {
            3 => Version::Mpeg1,
            2 => Version::Mpeg2,
            _ => return None,
        };
        if (word >> 17) & 3 != 1 {
            return None;
        }
        let bitrate_index = ((word >> 12) & 15) as usize;
        let rate_index = ((word >> 10) & 3) as usize;
        if bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 || word & 3 == 2 {
            return None;
        }
        let (bitrate, rate) = match version {
            Version::Mpeg1 => (BITRATES_MPEG1[bitrate_index], RATES_MPEG1[rate_index]),
            Version::Mpeg2 => (BITRATES_MPEG2[bitrate_index], RATES_MPEG2[rate_index]),
        };
        Some(Self {
            version,
            protected: (word >> 16) & 1 == 0,
            bitrate,
            rate_index,
            rate,
            padding: (word >> 9) & 1 == 1,
            mode: match (word >> 6) & 3 {
                0 => Mode::Stereo,
                1 => Mode::Joint,
                2 => Mode::Dual,
                _ => Mode::Mono,
            },
            mode_extension: ((word >> 4) & 3) as u8,
        })
    }

    pub(super) fn mpeg1(&self) -> bool {
        self.version == Version::Mpeg1
    }

    pub(super) fn channels(&self) -> usize {
        if self.mode == Mode::Mono { 1 } else { 2 }
    }

    /// Granules per frame: two in MPEG-1, one in MPEG-2.
    pub(super) fn granules(&self) -> usize {
        if self.mpeg1() { 2 } else { 1 }
    }

    /// Output frames per channel.
    pub(super) fn samples(&self) -> usize {
        576 * self.granules()
    }

    /// The frame's length in bytes, header included.
    pub(super) fn frame_bytes(&self) -> usize {
        let scale = if self.mpeg1() { 144_000 } else { 72_000 };
        (scale * self.bitrate / self.rate) as usize + usize::from(self.padding)
    }

    /// The side information's length in bytes.
    pub(super) fn side_bytes(&self) -> usize {
        match (self.mpeg1(), self.channels()) {
            (true, 1) => 17,
            (true, _) => 32,
            (false, 1) => 9,
            (false, _) => 17,
        }
    }

    /// Where the side information starts in the frame.
    pub(super) fn side_offset(&self) -> usize {
        if self.protected { 6 } else { 4 }
    }

    /// Whether `other` continues the stream this header starts: the same
    /// version, sampling frequency and channel count.
    pub(super) fn matches(&self, other: &Self) -> bool {
        self.version == other.version
            && self.rate_index == other.rate_index
            && self.channels() == other.channels()
    }
}

/// One frame of the index.
#[derive(Debug, Clone, Copy)]
pub(super) struct FrameRef {
    pub(super) offset: usize,
    pub(super) header: Header,
    /// Bytes were skipped between the previous frame and this one, so the
    /// bit reservoir does not reach across.
    pub(super) after_gap: bool,
}

/// The frames of a file, and the trim its encoder tag states.
#[derive(Debug, Clone, Default)]
pub(super) struct Layout {
    pub(super) frames: Vec<FrameRef>,
    /// The first audio frame was a Xing, Info or VBRI frame (not played).
    pub(super) info_frame: bool,
    /// Output frames dropped from the start and the end, from a LAME tag.
    pub(super) start_trim: u64,
    pub(super) end_trim: u64,
}

/// The audio between leading ID3v2 tags and trailing ID3v1 and APE tags.
pub(super) fn audio_span(bytes: &[u8]) -> (usize, usize) {
    let mut start = 0usize;
    // ID3v2: "ID3", version (2), flags, a 28-bit sync-safe size; a footer
    // flag adds 10 bytes.
    while let Some(tag) = bytes.get(start..start.saturating_add(10)) {
        if &tag[..3] != b"ID3" || tag[6..10].iter().any(|byte| byte & 0x80 != 0) {
            break;
        }
        let size = tag[6..10]
            .iter()
            .fold(0usize, |size, byte| (size << 7) | usize::from(*byte));
        let footer = if tag[5] & 0x10 != 0 { 10 } else { 0 };
        start = start.saturating_add(10 + size + footer).min(bytes.len());
    }
    let mut end = bytes.len();
    if end - start >= 128 && &bytes[end - 128..end - 125] == b"TAG" {
        end -= 128;
    }
    // APE: a 32-byte footer "APETAGEX" whose size counts the items and the
    // footer; flag bit 31 adds a 32-byte header.
    if end - start >= 32 && &bytes[end - 32..end - 24] == b"APETAGEX" {
        let footer = &bytes[end - 32..end];
        let size = u32::from_le_bytes([footer[12], footer[13], footer[14], footer[15]]) as usize;
        let flags = u32::from_le_bytes([footer[20], footer[21], footer[22], footer[23]]);
        let total = size.saturating_add(if flags & 0x8000_0000 != 0 { 32 } else { 0 });
        if total >= 32 && total <= end - start {
            end -= total;
        }
    }
    (start, end)
}

/// Indexes every frame of `bytes`. A header is taken where the previous
/// frame ends; elsewhere (the first frame, or after damage) a candidate
/// must be followed by a matching header or end exactly at the end of the
/// audio. Bytes that hold no frame are skipped one at a time. A last frame
/// that runs past the end of the audio is dropped.
pub(super) fn index(bytes: &[u8]) -> Layout {
    let (start, end) = audio_span(bytes);
    let audio = &bytes[..end];
    let mut frames: Vec<FrameRef> = Vec::new();
    let mut locked: Option<Header> = None;
    let mut position = start;
    let mut gap = false;
    while position.saturating_add(4) <= end {
        let found = Header::at(audio, position)
            .filter(|header| locked.is_none_or(|locked| locked.matches(header)));
        if let Some(header) = found {
            let next = position + header.frame_bytes();
            if next > end {
                if locked.is_some() && !gap {
                    // A truncated last frame.
                    break;
                }
            } else {
                let confirmed = (locked.is_some() && !gap)
                    || next == end
                    || Header::at(audio, next).is_some_and(|after| header.matches(&after));
                if confirmed {
                    frames.push(FrameRef {
                        offset: position,
                        header,
                        after_gap: gap,
                    });
                    locked.get_or_insert(header);
                    gap = false;
                    position = next;
                    continue;
                }
            }
        }
        gap = true;
        position += 1;
    }
    let mut layout = Layout::default();
    if let Some(first) = frames.first().copied()
        && let Some((start_trim, end_trim)) = info_frame(audio, &first)
    {
        frames.remove(0);
        layout.info_frame = true;
        layout.start_trim = start_trim;
        layout.end_trim = end_trim;
    }
    layout.frames = frames;
    layout
}

/// The decoder delay a LAME-tag trim counts on top of the encoder delay:
/// the synthesis filterbank's 528 samples and one more.
pub(super) const DECODER_DELAY: u64 = 529;

/// When `frame` is a Xing, Info or VBRI frame: the start and end trim its
/// LAME tag states (0 and 0 without one).
fn info_frame(bytes: &[u8], frame: &FrameRef) -> Option<(u64, u64)> {
    let header = frame.header;
    let body = bytes.get(frame.offset..frame.offset + header.frame_bytes())?;
    // The tag follows the side information; encoders place it there
    // whether or not the frame carries a CRC, so both places are looked at.
    let is_tag = |at: usize| matches!(body.get(at..at + 4), Some(b"Xing" | b"Info"));
    let Some(xing) = [4, header.side_offset()]
        .map(|at| at + header.side_bytes())
        .into_iter()
        .find(|at| is_tag(*at))
    else {
        return (body.get(36..40) == Some(b"VBRI")).then_some((0, 0));
    };
    let flags = body.get(xing + 4..xing + 8)?;
    let flags = u32::from_be_bytes([flags[0], flags[1], flags[2], flags[3]]);
    let mut at = xing + 8;
    for (bit, size) in [(1, 4), (2, 4), (4, 100), (8, 4)] {
        if flags & bit != 0 {
            at += size;
        }
    }
    let lame = body.get(at..at + 24);
    let trim = lame
        .filter(|lame| matches!(&lame[..4], b"LAME" | b"Lavc" | b"Lavf"))
        .map(|lame| {
            let delay = (u64::from(lame[21]) << 4) | u64::from(lame[22] >> 4);
            let padding = (u64::from(lame[22] & 15) << 8) | u64::from(lame[23]);
            (delay + DECODER_DELAY, padding.saturating_sub(DECODER_DELAY))
        });
    Some(trim.unwrap_or((0, 0)))
}
