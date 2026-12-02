//! The Vorbis bit reader: values are packed from the least significant bit
//! of each byte upward, and a read past the end of the packet fails.

/// The packet ended before the requested bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EndOfPacket;

pub(super) struct BitReader<'a> {
    data: &'a [u8],
    /// Position in bits from the start of `data`.
    at: usize,
}

impl<'a> BitReader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    /// Bits not yet read.
    pub(super) fn remaining(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.at)
    }

    /// One bit.
    pub(super) fn bit(&mut self) -> Result<u32, EndOfPacket> {
        let Some(&byte) = self.data.get(self.at >> 3) else {
            return Err(EndOfPacket);
        };
        let bit = (byte >> (self.at & 7)) & 1;
        self.at += 1;
        Ok(u32::from(bit))
    }

    /// An unsigned value of `count` bits, 0 to 32. A failed read consumes
    /// the rest of the packet, so every later read fails too.
    pub(super) fn read(&mut self, count: u32) -> Result<u32, EndOfPacket> {
        let count = count.min(32) as usize;
        if count > self.remaining() {
            self.at = self.data.len() * 8;
            return Err(EndOfPacket);
        }
        let mut value = 0u64;
        let mut got = 0;
        while got < count {
            let byte = u64::from(self.data[self.at >> 3]);
            let shift = self.at & 7;
            let take = (8 - shift).min(count - got);
            value |= ((byte >> shift) & ((1 << take) - 1)) << got;
            got += take;
            self.at += take;
        }
        Ok(value as u32)
    }
}

/// The number of bits needed to write `value`: 0 for 0, else the position of
/// its highest set bit, counted from 1.
pub(super) fn ilog(value: u32) -> u32 {
    32 - value.leading_zeros()
}
