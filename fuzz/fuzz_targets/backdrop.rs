//! Pre-rendered backdrop `.bkd` index and `.bkc` chunk files.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_formats::backdrop::{BackdropChunk, BackdropIndex};

/// A valid index: elevation 1, chunk size 64, 70 by 3 pixels (two chunks),
/// compression 0 (stored) or 1 (zlib), planes 0x07 or, with `under`, all four
/// (0x0F).
fn index(compression: u8, under: bool) -> BackdropIndex {
    let mut bytes = b"VBKD\x00\x01\x02".to_vec();
    bytes.push(compression);
    bytes.extend_from_slice(&[0, 64, 0, 0, 0, 0, 0, 0]);
    bytes.extend_from_slice(&[0; 8]);
    bytes.extend_from_slice(&[
        1,
        7 | (u8::from(under) << 3),
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ]);
    bytes.extend_from_slice(&[0, 0, 0, 70, 0, 0, 0, 3, 0, 2, 0, 1, 0, 0, 0, 0]);
    bytes.extend_from_slice(&[1, 1]);
    BackdropIndex::parse(&bytes).expect("fixed index")
}

fuzz_target!(|data: &[u8]| {
    let _ = BackdropIndex::parse(data);
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    // Bit 0 of the first byte picks stored or zlib, bit 1 the under-floor plane.
    let _ = BackdropChunk::parse(rest, &index(first & 1, first & 2 != 0), 1);
});
