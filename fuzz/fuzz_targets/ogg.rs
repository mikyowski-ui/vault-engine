//! SPEC-010 section 6 Ogg Vorbis: the page reader, the three headers, the
//! whole bounded decode to the mixer's format, and a seek.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_formats::vorbis::{self, VorbisReader};

fuzz_target!(|data: &[u8]| {
    // The decoder's own bound (2^25 samples) is too generous for a fuzzing
    // loop: a one-byte packet can stand for 4,096 silent frames. Skip
    // inputs whose packet headers promise more than 2^20 frames.
    let frames = match VorbisReader::new(data) {
        Ok(reader) => reader.info().total_frames,
        Err(_) => return,
    };
    if frames.is_some_and(|frames| frames > 1 << 20) {
        return;
    }
    let _ = vorbis::decode_to_mixer(data, 1);
    let _ = vorbis::decode_to_mixer(data, 2);
    // A seek to the middle, then the frames that follow it.
    if let Ok(mut reader) = VorbisReader::new(data)
        && reader.seek(frames.unwrap_or(1024) / 2).is_ok()
    {
        let mut buffer = [0i16; 4096];
        while let Ok(1..) = reader.read(&mut buffer) {}
    }
});
