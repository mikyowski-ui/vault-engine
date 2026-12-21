//! Synthetic Ogg Vorbis fixtures (SPEC-010 section 6.9, vectors A-D).
//!
//! Every stream is a tone computed from the parameters below, written as a
//! 16-bit WAV file with `round(x * 32767)`, and encoded with a stock Vorbis I
//! encoder. No game audio is involved. The encoded bytes are committed as
//! offset-addressed hex under `vorbis/`.
//!
//! | Function | Tone | Frames | Encoder quality |
//! | --- | --- | --- | --- |
//! | `tone_mono_22050` (A) | 440 Hz sine, amplitude 0.5, mono, 22,050 Hz | 2,205 | 10 |
//! | `tone_mono_44100` (B) | the same tone, mono, 44,100 Hz | 4,410 | 10 |
//! | `tone_stereo_left` (C) | left as A, right silent, 22,050 Hz | 2,205 | 10 |
//! | `loop_stream` (D) | 330 Hz sine, amplitude rising linearly 0.1 to 0.6, mono, 22,050 Hz | 22,050 | 0 |
//! | `speech_tone` | 220 Hz sine, amplitude 0.4, mono, 22,050 Hz | 11,025 | 2 |
//! | `click_tone` | 440 Hz sine, amplitude 0.2, plus 0.7 with alternating sign on frames 3000-3015, mono, 22,050 Hz | 6,615 | 4 |
//!
//! Sample `n` of a tone is `amplitude * sin(2 * pi * hz * n / rate)`. Vector
//! D carries the comments `LOOPSTART=11025` and `LOOPLENGTH=5512`.
//!
//! The command, with `Q` the quality above:
//!
//! ```text
//! ffmpeg -i tone.wav -c:a libvorbis -q:a Q -map_metadata -1 \
//!     -fflags +bitexact -flags:a +bitexact out.ogg
//! ```
//!
//! and for vector D also `-metadata LOOPSTART=11025 -metadata LOOPLENGTH=5512`.
//! (ffmpeg 8.1.3 with libvorbis.) Each stream is three or four pages: the
//! identification header, the comment and setup headers, then the audio.
//!
//! SPEC-010 Revision 4 chains (RFC 3533 section 4) are these streams joined
//! byte for byte by [`chain`]; no other encoding is involved.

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

/// Vector A: 0.1 s of a 440 Hz mono tone at 22,050 Hz, 2,205 frames.
pub fn tone_mono_22050() -> Vec<u8> {
    hex(include_str!("vorbis/tone-a-mono-22050.ogg.hex"))
}

/// Vector B: vector A's tone at 44,100 Hz, 4,410 frames.
pub fn tone_mono_44100() -> Vec<u8> {
    hex(include_str!("vorbis/tone-b-mono-44100.ogg.hex"))
}

/// Vector C: stereo at 22,050 Hz, left vector A's tone and right silence,
/// 2,205 frames.
pub fn tone_stereo_left() -> Vec<u8> {
    hex(include_str!("vorbis/tone-c-stereo-left.ogg.hex"))
}

/// Vector D: 1 s mono at 22,050 Hz with `LOOPSTART=11025` and
/// `LOOPLENGTH=5512`.
pub fn loop_stream() -> Vec<u8> {
    hex(include_str!("vorbis/loop-d-mono-22050.ogg.hex"))
}

/// A 0.5 s mono tone at 22,050 Hz, 11,025 frames: a speech-length stream.
pub fn speech_tone() -> Vec<u8> {
    hex(include_str!("vorbis/speech-tone-mono-22050.ogg.hex"))
}

/// A 0.3 s mono tone at 22,050 Hz with a 16-frame click in the middle,
/// 6,615 frames: the click makes the encoder switch from long blocks to
/// short ones and back.
pub fn click_tone() -> Vec<u8> {
    hex(include_str!("vorbis/click-mono-22050.ogg.hex"))
}

/// Streams joined byte for byte: an Ogg chain (RFC 3533 section 4), as a
/// mod's converter joins the clips of one narrated line (SPEC-010
/// Revision 4).
pub fn chain(streams: &[Vec<u8>]) -> Vec<u8> {
    streams.concat()
}
