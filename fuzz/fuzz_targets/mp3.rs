//! SPEC-010 section 8 MP3: the tag skipping and frame index, the whole
//! bounded decode at the file's rate and to the mixer's format, and a seek.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_formats::mp3::{self, Mp3Reader};

fuzz_target!(|data: &[u8]| {
    let frames = match Mp3Reader::new(data) {
        Ok(reader) => reader.info().total_frames,
        Err(_) => return,
    };
    let _ = mp3::decode(data);
    let _ = mp3::decode_to_mixer(data, 1);
    let _ = mp3::decode_to_mixer(data, 2);
    // A seek to the middle, then the frames that follow it.
    if let Ok(mut reader) = Mp3Reader::new(data) {
        reader.seek(frames / 2);
        let mut buffer = [0i16; 4096];
        while reader.read(&mut buffer) > 0 {}
    }
});
