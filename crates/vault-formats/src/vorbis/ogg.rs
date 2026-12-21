//! Ogg pages (RFC 3533) of one logical stream, and the packets laced
//! across them. A chain (RFC 3533 section 4: logical streams one after
//! another) is read one stream at a time: the reader of one stream stops
//! after its end-of-stream page, and [`Pages::following`] says where the
//! next one starts.
use super::OggError;

const CAPTURE: &[u8; 4] = b"OggS";
/// The fixed part of a page header; the segment table follows it.
const HEADER_BYTES: usize = 27;
const CONTINUED: u8 = 1;
const FIRST: u8 = 2;
const LAST: u8 = 4;

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = (index as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 0x8000_0000 != 0 {
                (value << 1) ^ 0x04C1_1DB7
            } else {
                value << 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

/// The checksum of one whole page: the 32-bit CRC with generator
/// `0x04C11DB7`, starting from 0, most significant bit first, with no final
/// inversion, over the page with its four checksum bytes (22-25) read as 0.
pub fn page_checksum(page: &[u8]) -> u32 {
    let mut crc = 0u32;
    for (index, &byte) in page.iter().enumerate() {
        let byte = if (22..26).contains(&index) { 0 } else { byte };
        crc = (crc << 8) ^ CRC_TABLE[usize::from((crc >> 24) as u8 ^ byte)];
    }
    crc
}

/// Where the reader stands, always between two packets. Copying it back
/// restarts the reader at that packet.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cursor {
    /// Offset of the next page to load.
    next_page: usize,
    /// The loaded page, if any: its offset, segment count and flags.
    page: usize,
    loaded: bool,
    segments: usize,
    flags: u8,
    granule: i64,
    /// The last segment of the page that ends a packet.
    last_end: Option<usize>,
    /// The next segment to read and the offset of its data.
    segment: usize,
    body: usize,
    /// The stream serial and the next page sequence number.
    serial: u32,
    sequence: u32,
    started: bool,
    /// The last granule position seen that was not -1.
    granule_before: i64,
    /// Packets returned so far.
    packets: u64,
}

/// What the stream says about one packet.
#[derive(Debug, Clone, Copy)]
pub(super) struct PacketMeta {
    /// The packet's number in the stream, from 0.
    pub index: u64,
    /// No later packet ends on this packet's page.
    pub last_on_page: bool,
    /// The page's granule position if `last_on_page`, else -1.
    pub granule: i64,
    /// `last_on_page`, on the last page of the stream.
    pub last: bool,
}

pub(super) struct Pages<'a> {
    bytes: &'a [u8],
    /// The offset of the stream's first page in `bytes`.
    start: usize,
    pub cursor: Cursor,
}

impl<'a> Pages<'a> {
    /// The logical stream whose first page is at `start`. Offsets in errors
    /// are offsets in the whole of `bytes`.
    pub(super) fn new(bytes: &'a [u8], start: usize) -> Self {
        Self {
            bytes,
            start,
            cursor: Cursor {
                next_page: start,
                page: 0,
                loaded: false,
                segments: 0,
                flags: 0,
                granule: -1,
                last_end: None,
                segment: 0,
                body: 0,
                serial: 0,
                sequence: 0,
                started: false,
                granule_before: -1,
                packets: 0,
            },
        }
    }

    /// The next packet, with at most its first `limit` bytes copied into
    /// `packet`. `None` at the end of the stream.
    pub(super) fn next_packet(
        &mut self,
        packet: &mut Vec<u8>,
        limit: usize,
    ) -> Result<Option<PacketMeta>, OggError> {
        packet.clear();
        let mut partial = false;
        loop {
            let cursor = self.cursor;
            if !cursor.loaded || cursor.segment == cursor.segments {
                let ended = cursor.loaded && cursor.flags & LAST != 0;
                if ended || cursor.next_page >= self.bytes.len() {
                    if partial {
                        return Err(page_error(cursor.page, "the stream ends inside a packet"));
                    }
                    if !cursor.started {
                        return Err(page_error(self.start, "truncated page header"));
                    }
                    if cursor.next_page < self.bytes.len() && !self.chained(cursor.next_page) {
                        return Err(page_error(
                            cursor.next_page,
                            "data after the end-of-stream page",
                        ));
                    }
                    return Ok(None);
                }
                self.load_page(partial)?;
                continue;
            }
            let lacing = usize::from(self.bytes[cursor.page + HEADER_BYTES + cursor.segment]);
            let take = lacing.min(limit.saturating_sub(packet.len()));
            packet.extend_from_slice(&self.bytes[cursor.body..cursor.body + take]);
            self.cursor.body += lacing;
            self.cursor.segment += 1;
            if lacing < 255 {
                let last_on_page = cursor.last_end == Some(cursor.segment);
                let final_page = cursor.flags & LAST != 0 || cursor.next_page >= self.bytes.len();
                self.cursor.packets += 1;
                return Ok(Some(PacketMeta {
                    index: cursor.packets,
                    last_on_page,
                    granule: if last_on_page { cursor.granule } else { -1 },
                    last: last_on_page && final_page,
                }));
            }
            partial = true;
        }
    }

    /// Whether the bytes at `offset`, after the page that ended the stream,
    /// begin another page: the capture pattern, or as much of it as the
    /// input still holds. They are the next stream of a chain, which is read
    /// (and, when cut short, refused) as a stream of its own.
    fn chained(&self, offset: usize) -> bool {
        let rest = &self.bytes[offset..];
        let seen = rest.len().min(CAPTURE.len());
        rest[..seen] == CAPTURE[..seen]
    }

    /// After `next_packet` returned `None`: the offset of the next stream of
    /// the chain, when bytes follow the end-of-stream page.
    pub(super) fn following(&self) -> Option<usize> {
        let cursor = &self.cursor;
        (cursor.loaded && cursor.flags & LAST != 0 && cursor.next_page < self.bytes.len())
            .then_some(cursor.next_page)
    }

    /// Validates and enters the page at `next_page`. `partial` says a
    /// packet is open, which the page's continuation flag must agree with.
    fn load_page(&mut self, partial: bool) -> Result<(), OggError> {
        let offset = self.cursor.next_page;
        let fail = |reason| Err(page_error(offset, reason));
        let bytes: &'a [u8] = self.bytes;
        let rest = &bytes[offset..];
        let seen = rest.len().min(CAPTURE.len());
        if rest[..seen] != CAPTURE[..seen] {
            return fail("no OggS capture pattern");
        }
        if rest.len() < HEADER_BYTES {
            return fail("truncated page header");
        }
        if rest[4] != 0 {
            return fail("stream structure version is not 0");
        }
        let flags = rest[5];
        let word =
            |at: usize| u32::from_le_bytes([rest[at], rest[at + 1], rest[at + 2], rest[at + 3]]);
        let granule = (u64::from(word(6)) | u64::from(word(10)) << 32) as i64;
        let serial = word(14);
        let sequence = word(18);
        let segments = usize::from(rest[26]);
        let Some(table) = rest.get(HEADER_BYTES..HEADER_BYTES + segments) else {
            return fail("the segment table runs past the input");
        };
        let body: usize = table.iter().map(|&lacing| usize::from(lacing)).sum();
        let length = HEADER_BYTES + segments + body;
        let Some(page) = rest.get(..length) else {
            return fail("the page body runs past the input");
        };
        if page_checksum(page) != word(22) {
            return fail("checksum mismatch");
        }
        let cursor = &mut self.cursor;
        if cursor.started {
            if serial != cursor.serial {
                if flags & FIRST != 0 {
                    return Err(OggError::Unsupported("multiplexed or chained streams"));
                }
                return fail("the stream serial differs from the first page's");
            }
            if flags & FIRST != 0 {
                return fail("a second beginning-of-stream page");
            }
            if sequence != cursor.sequence {
                return fail("a page is missing (sequence number gap)");
            }
        } else if flags & FIRST == 0 {
            return fail("the first page is not a beginning-of-stream page");
        }
        if (flags & CONTINUED != 0) != partial {
            return fail("the continuation flag disagrees with the previous page");
        }
        if granule < -1 {
            return fail("negative granule position");
        }
        if granule != -1 {
            if granule < cursor.granule_before {
                return fail("the granule position goes backwards");
            }
            cursor.granule_before = granule;
        }
        cursor.started = true;
        cursor.serial = serial;
        cursor.sequence = sequence.wrapping_add(1);
        cursor.page = offset;
        cursor.loaded = true;
        cursor.segments = segments;
        cursor.flags = flags;
        cursor.granule = granule;
        cursor.last_end = table.iter().rposition(|&lacing| lacing < 255);
        cursor.segment = 0;
        cursor.body = offset + HEADER_BYTES + segments;
        cursor.next_page = offset + length;
        Ok(())
    }
}

fn page_error(offset: usize, reason: &'static str) -> OggError {
    OggError::Page {
        offset: offset as u64,
        reason,
    }
}
