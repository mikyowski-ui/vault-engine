//! Synthetic MP3 fixtures (SPEC-010 section 8.9, vectors M1-M6).
//!
//! Every file is a tone computed from the parameters below, written as a
//! 16-bit WAV file with `round(x * 32767)`, and encoded with the stock LAME
//! 3.100 encoder (`LAME 64bits version 3.100`). No game or third-party
//! audio is involved. The encoded bytes are committed as offset-addressed
//! hex under `mp3/`.
//!
//! Sample `n` of a tone is `amplitude * sin(2 * pi * hz * n / rate)`.
//!
//! | Function | Tone | Frames | Command (after `lame --quiet`) |
//! | --- | --- | --- | --- |
//! | `joint_44100` (M1) | left 440 Hz 0.5, right 660 Hz 0.3, 44,100 Hz | 4,410 | `-m f -b 128 --resample 44.1` |
//! | `mono_48000_crc` (M2) | 1,000 Hz 0.5, mono, 48,000 Hz | 4,800 | `-m m -b 64 -p --resample 48` |
//! | `mono_22050` (M3) | 440 Hz 0.5, mono, 22,050 Hz | 4,410 | `-m m -b 32 -t --resample 22.05` |
//! | `vbr_32000` (M4) | left 523 Hz 0.4, right 784 Hz 0.4, 32,000 Hz | 4,800 | `-V 2 -m j --resample 32` |
//! | `tagged_24000` (M5) | 330 Hz 0.5 in both channels, 24,000 Hz | 4,800 | `-m j -b 64 --resample 24 --tt Tone --ta Synthetic --add-id3v2` |
//! | `click_44100` (M6) | 440 Hz 0.2, plus 0.7 with alternating sign (positive on even frames) on frames 3000-3015, mono, 44,100 Hz | 6,615 | `-m m -b 128 --resample 44.1` |
//!
//! The command is `lame --quiet <options> tone.wav out.mp3`. What each file
//! carries:
//!
//! - M1: MPEG-1 Layer III, joint stereo with mid/side on every frame (`-m
//!   f`), 128 kbit/s CBR, an Info frame with a LAME tag.
//! - M2: MPEG-1 mono with a CRC on every frame (`-p`), 64 kbit/s, Info frame.
//! - M3: MPEG-2 (22.05 kHz) mono, 32 kbit/s, no Info frame (`-t`), so no
//!   trim: 10 frames of 576 samples.
//! - M4: MPEG-1 at 32 kHz, variable bitrate with a Xing frame and LAME tag.
//! - M5: MPEG-2 at 24 kHz, joint stereo, 64 kbit/s, an ID3v2.3 tag at the
//!   start (title, artist and LAME's own encoder-settings frame) and an
//!   ID3v1 tag at the end.
//! - M6: the click makes the encoder switch to short blocks and back.
//!
//! The reference decodes are made by `ffmpeg -bitexact -i x.mp3 -f s16le
//! -acodec pcm_s16le -fflags +bitexact ref.s16` (ffmpeg 8.1.3, its default
//! floating-point MP3 decoder, used as a black box), which trims by the
//! LAME tag as the engine does. Each `*.reference.hex` file holds
//! [`REFERENCE_FRAMES`] interleaved 16-bit little-endian frames of that
//! decode, starting at output frame [`REFERENCE_OFFSET`]; the figures of
//! the whole-file comparison are in `crates/vault-formats/src/mp3_tests.rs`.

/// The first output frame of each reference window.
pub const REFERENCE_OFFSET: usize = 2900;
/// The frames of each reference window.
pub const REFERENCE_FRAMES: usize = 256;

fn hex(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let (address, payload) = line.split_once(':').unwrap();
        assert_eq!(usize::from_str_radix(address, 16).unwrap(), bytes.len());
        bytes.extend(
            payload
                .split_whitespace()
                .map(|byte| u8::from_str_radix(byte, 16).unwrap()),
        );
    }
    bytes
}

/// M1: 0.1 s of joint (mid/side) stereo at 44,100 Hz, 128 kbit/s.
pub fn joint_44100() -> Vec<u8> {
    hex(include_str!("mp3/tone-a-joint-44100.mp3.hex"))
}

/// M2: 0.1 s of mono at 48,000 Hz, 64 kbit/s, CRC-protected.
pub fn mono_48000_crc() -> Vec<u8> {
    hex(include_str!("mp3/tone-b-mono-48000-crc.mp3.hex"))
}

/// M3: 0.2 s of MPEG-2 mono at 22,050 Hz, 32 kbit/s, no Info frame.
pub fn mono_22050() -> Vec<u8> {
    hex(include_str!("mp3/tone-c-mono-22050.mp3.hex"))
}

/// M4: 0.15 s of stereo at 32,000 Hz, variable bitrate, Xing frame.
pub fn vbr_32000() -> Vec<u8> {
    hex(include_str!("mp3/vbr-d-stereo-32000.mp3.hex"))
}

/// M5: 0.2 s of MPEG-2 joint stereo at 24,000 Hz with ID3v2 and ID3v1 tags.
pub fn tagged_24000() -> Vec<u8> {
    hex(include_str!("mp3/tagged-e-stereo-24000.mp3.hex"))
}

/// M6: 0.15 s of mono at 44,100 Hz with a click that forces short blocks.
pub fn click_44100() -> Vec<u8> {
    hex(include_str!("mp3/click-f-mono-44100.mp3.hex"))
}

/// A reference window: [`REFERENCE_FRAMES`] frames of the stock decoder's
/// output from [`REFERENCE_OFFSET`], interleaved.
fn reference(text: &str) -> Vec<i16> {
    let bytes = hex(text);
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
}

/// The reference windows of M1 to M6, in that order.
pub fn references() -> [Vec<i16>; 6] {
    [
        reference(include_str!("mp3/tone-a-joint-44100.reference.hex")),
        reference(include_str!("mp3/tone-b-mono-48000-crc.reference.hex")),
        reference(include_str!("mp3/tone-c-mono-22050.reference.hex")),
        reference(include_str!("mp3/vbr-d-stereo-32000.reference.hex")),
        reference(include_str!("mp3/tagged-e-stereo-24000.reference.hex")),
        reference(include_str!("mp3/click-f-mono-44100.reference.hex")),
    ]
}
