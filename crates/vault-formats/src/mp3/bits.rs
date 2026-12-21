//! Most-significant-bit-first reading over a byte slice. Reads past the end
//! give zero bits and still advance the position, so a caller detects an
//! overrun by comparing the position with its limit; nothing panics.

pub(super) struct Bits<'a> {
    data: &'a [u8],
    /// The next bit, counted from the first bit of `data`.
    position: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// A reader starting at bit `position`.
    pub(super) fn at(data: &'a [u8], position: usize) -> Self {
        Self { data, position }
    }

    pub(super) fn position(&self) -> usize {
        self.position
    }

    /// The next `count` bits (at most 32) as an unsigned number.
    pub(super) fn read(&mut self, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        let count = count.min(32);
        let byte = self.position / 8;
        let mut window = 0u64;
        for index in 0..5 {
            let next = byte
                .checked_add(index)
                .and_then(|at| self.data.get(at))
                .copied()
                .unwrap_or(0);
            window = (window << 8) | u64::from(next);
        }
        let shift = 40 - (self.position % 8) as u32 - count;
        self.position = self.position.saturating_add(count as usize);
        ((window >> shift) & ((1u64 << count) - 1)) as u32
    }

    pub(super) fn bit(&mut self) -> bool {
        self.read(1) == 1
    }
}
