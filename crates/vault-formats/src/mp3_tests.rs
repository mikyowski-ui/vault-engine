//! SPEC-010 section 8 (Revision 4): the MP3 vectors M1-M6 against a stock
//! decoder's output, exact goldens of the engine's own output, the tone
//! checks, the tags, the safe rules for damaged input, and the mixer
//! stream.
//!
//! **Reference comparison.** The whole decode of every vector was compared
//! once with the stock decoder's (`tests/fixtures/sound/mp3.rs`): the same
//! length, the same alignment (no lag), and at most 1 LSB apart.
//!
//! | Vector | Frames | Samples that differ | Max error | SNR |
//! | --- | ---: | ---: | ---: | ---: |
//! | M1 joint 44.1 kHz | 4,410 | 34 | 1 LSB | 103.3 dB |
//! | M2 mono 48 kHz, CRC | 4,800 | 40 | 1 LSB | 101.6 dB |
//! | M3 MPEG-2 mono 22.05 kHz | 5,760 | 29 | 1 LSB | 102.6 dB |
//! | M4 VBR 32 kHz | 4,800 | 67 | 1 LSB | 100.9 dB |
//! | M5 tagged MPEG-2 24 kHz | 4,800 | 60 | 1 LSB | 102.9 dB |
//! | M6 click 44.1 kHz | 6,615 | 12 | 1 LSB | 100.3 dB |
//!
//! The committed windows of the reference are checked here against the
//! stated tolerance: at most 2 LSB, and an SNR of at least 90 dB.
use crate::mp3::{
    MixerStream, Mp3Error, Mp3Reader, decode, decode_to_mixer, decode_to_mixer_counted,
};
use crate::vorbis::{mixer_frames, resample_to_mixer};
use vault_fixtures::mp3 as fixtures;

/// The vectors, with their channel count, rate and trimmed length.
fn vectors() -> [(&'static str, Vec<u8>, u8, u32, u64); 6] {
    [
        ("M1", fixtures::joint_44100(), 2, 44100, 4410),
        ("M2", fixtures::mono_48000_crc(), 1, 48000, 4800),
        ("M3", fixtures::mono_22050(), 1, 22050, 5760),
        ("M4", fixtures::vbr_32000(), 2, 32000, 4800),
        ("M5", fixtures::tagged_24000(), 2, 24000, 4800),
        ("M6", fixtures::click_44100(), 1, 44100, 6615),
    ]
}

/// FNV-1a over the samples' little-endian bytes: the pin for exact goldens.
fn fingerprint(samples: &[i16]) -> u64 {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
        })
}

/// The amplitude of the `hz` component of one channel: its correlation
/// with a sine and a cosine under a Hann window, which keeps a window that
/// is not a whole number of periods from leaking.
fn amplitude(samples: &[i16], channels: usize, channel: usize, rate: u32, hz: f64) -> f64 {
    let frames = samples.len() / channels;
    let (mut sin, mut cos, mut weight) = (0.0, 0.0, 0.0);
    for (n, frame) in samples.chunks_exact(channels).enumerate() {
        let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / frames as f64).cos();
        let phase = 2.0 * std::f64::consts::PI * hz * n as f64 / f64::from(rate);
        let value = f64::from(frame[channel]) / 32767.0 * hann;
        sin += value * phase.sin();
        cos += value * phase.cos();
        weight += hann;
    }
    2.0 * (sin * sin + cos * cos).sqrt() / weight
}

/// Sections 8.2 and 8.9: every vector decodes to its format and trimmed
/// length, within 2 LSB and 90 dB SNR of the stock decoder's window.
#[test]
fn spec010_rev4_mp3_vectors_match_the_reference_decoder() {
    let references = fixtures::references();
    for ((name, bytes, channels, rate, frames), reference) in vectors().into_iter().zip(references)
    {
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.info.channels, channels, "{name}");
        assert_eq!(decoded.info.rate, rate, "{name}");
        assert_eq!(decoded.info.total_frames, frames, "{name}");
        assert_eq!(
            decoded.samples.len() as u64,
            frames * u64::from(channels),
            "{name}"
        );
        assert_eq!(decoded.skipped, 0, "{name}");
        let from = fixtures::REFERENCE_OFFSET * usize::from(channels);
        let window = &decoded.samples[from..from + reference.len()];
        assert_eq!(
            reference.len(),
            fixtures::REFERENCE_FRAMES * usize::from(channels)
        );
        let mut signal = 0f64;
        let mut noise = 0f64;
        for (mine, theirs) in window.iter().zip(&reference) {
            let error = i32::from(*mine) - i32::from(*theirs);
            assert!(error.abs() <= 2, "{name}: {mine} against {theirs}");
            signal += f64::from(*theirs).powi(2);
            noise += f64::from(error).powi(2);
        }
        let snr = 10.0 * (signal / noise.max(1e-9)).log10();
        assert!(snr >= 90.0, "{name}: {snr:.1} dB");
    }
}

/// Section 8.9: the tones come out at their frequency and amplitude. The
/// amplitudes are those the stock decoder's output measures too: LAME's
/// constant-bitrate encodes of these tones come out at 0.95 of the input
/// level in both decoders, its variable-bitrate one at the input level.
#[test]
fn spec010_rev4_mp3_tones_keep_frequency_and_amplitude() {
    // (vector, channel, hz, amplitude), measured over frames 1000-3000,
    // clear of the encoder's start and of M6's click.
    let checks: [(usize, usize, f64, f64); 9] = [
        (0, 0, 440.0, 0.475),
        (0, 1, 660.0, 0.285),
        (1, 0, 1000.0, 0.475),
        (2, 0, 440.0, 0.4736),
        (3, 0, 523.0, 0.4),
        (3, 1, 784.0, 0.4002),
        (4, 0, 330.0, 0.475),
        (4, 1, 330.0, 0.475),
        (5, 0, 440.0, 0.19),
    ];
    let vectors = vectors();
    for (vector, channel, hz, expected) in checks {
        let (name, bytes, channels, rate, _) = &vectors[vector];
        let decoded = decode(bytes).unwrap();
        let channels = usize::from(*channels);
        let part = &decoded.samples[1000 * channels..3000 * channels];
        let found = amplitude(part, channels, channel, *rate, hz);
        assert!(
            (found - expected).abs() < 0.002,
            "{name} channel {channel}: {found}"
        );
        // The tone dominates: a neighbouring frequency carries almost nothing.
        let beside = amplitude(part, channels, channel, *rate, hz * 1.5);
        assert!(
            beside < 0.01,
            "{name} channel {channel}: {beside} at {}",
            hz * 1.5
        );
    }
}

/// Section 8.7: the decoder's own output, pinned exactly (the arithmetic
/// is fixed, so every target gives these samples).
#[test]
fn spec010_rev4_mp3_exact_goldens() {
    let goldens: [u64; 6] = [
        9_106_351_435_981_542_663,
        6_466_639_531_233_599_321,
        2_019_559_330_823_876_903,
        10_468_989_226_038_585_925,
        7_960_845_131_269_829_193,
        4_329_451_040_868_535_846,
    ];
    for ((name, bytes, ..), golden) in vectors().into_iter().zip(goldens) {
        let decoded = decode(&bytes).unwrap();
        assert_eq!(fingerprint(&decoded.samples), golden, "{name}");
    }
}

/// Section 8.3: what the frame index finds in each vector.
#[test]
fn spec010_rev4_mp3_info_frames_and_trim() {
    let expect = [
        // (version, MPEG frames, Info frame, start trim, end trim)
        (1, 5, true, 1105, 245),
        (1, 6, true, 1105, 1007),
        (2, 10, false, 0, 0),
        (1, 6, true, 1105, 1007),
        (2, 11, true, 1105, 431),
        (1, 7, true, 1105, 344),
    ];
    for ((name, bytes, ..), (version, frames, info_frame, start, end)) in
        vectors().into_iter().zip(expect)
    {
        let reader = Mp3Reader::new(&bytes).unwrap();
        let info = reader.info();
        assert_eq!(
            (
                info.version,
                info.mpeg_frames,
                info.info_frame,
                info.start_trim,
                info.end_trim
            ),
            (version, frames, info_frame, start, end),
            "{name}"
        );
    }
}

/// Section 8.4: tags are skipped wherever they are. M5's own ID3v2 and
/// ID3v1 tags are already covered above; here an ID3v2.4 tag with a
/// footer, two ID3v2 tags in a row, and an APE tag before an ID3v1 tag.
#[test]
fn spec010_rev4_mp3_tags_are_skipped() {
    let plain = fixtures::mono_22050();
    let expected = decode(&plain).unwrap().samples;
    let id3v2 = |footer: bool, body: &[u8]| {
        let size = body.len() as u32;
        let mut tag = b"ID3\x04\x00".to_vec();
        tag.push(if footer { 0x10 } else { 0 });
        tag.extend([
            (size >> 21) as u8 & 0x7F,
            (size >> 14) as u8 & 0x7F,
            (size >> 7) as u8 & 0x7F,
            size as u8 & 0x7F,
        ]);
        tag.extend_from_slice(body);
        if footer {
            tag.extend_from_slice(b"3DI\x04\x00\x10");
            tag.extend_from_within(6..10);
        }
        tag
    };
    // A body full of bytes that look like frame sync, so a decoder that
    // read into the tag would find frames.
    let body: Vec<u8> = [0xFF, 0xFB, 0x90, 0x64].repeat(200);
    let mut ape = b"APETAGEX".to_vec();
    ape.extend(2000u32.to_le_bytes());
    ape.extend(32u32.to_le_bytes());
    ape.extend(0u32.to_le_bytes());
    ape.extend(0u32.to_le_bytes());
    ape.extend([0; 8]);
    let mut id3v1 = b"TAG".to_vec();
    id3v1.extend([0xFF; 125]);

    let cases: Vec<Vec<u8>> = vec![
        [id3v2(true, &body), plain.clone()].concat(),
        [id3v2(false, &body), id3v2(false, b"x"), plain.clone()].concat(),
        [plain.clone(), ape, id3v1].concat(),
    ];
    for (index, bytes) in cases.iter().enumerate() {
        let decoded = decode(bytes).unwrap();
        assert_eq!(decoded.samples, expected, "case {index}");
    }
}

/// Section 8.6 rule 1: a frame whose header is damaged is skipped, and
/// decoding resumes at the next frame; the frames before it are exact.
#[test]
fn spec010_rev4_mp3_damaged_header_resumes_at_next_frame() {
    let plain = fixtures::mono_22050();
    let intact = decode(&plain).unwrap();
    let offsets = offsets(&plain);
    assert_eq!(offsets.len(), 10);
    let mut damaged = plain.clone();
    damaged[offsets[5]..offsets[5] + 4].copy_from_slice(&[0, 0, 0, 0]);
    let decoded = decode(&damaged).unwrap();
    assert_eq!(decoded.info.mpeg_frames, 9);
    assert_eq!(decoded.samples.len(), 9 * 576);
    assert_eq!(decoded.samples[..5 * 576], intact.samples[..5 * 576]);
    // The frames after the gap cannot reach back into the lost frame: those
    // whose main data starts there play as silence.
    assert_eq!(decoded.skipped, 2);
    // The first decodable frame after them is heard in the last output
    // frame: the filterbanks delay their output by 529 samples.
    let tail = &decoded.samples[8 * 576..];
    assert!(amplitude(tail, 1, 0, 22050, 440.0) > 0.25);
}

/// The byte offsets of the audio frames a file is indexed into.
fn offsets(bytes: &[u8]) -> Vec<usize> {
    Mp3Reader::new(bytes).unwrap().frame_offsets()
}

/// Section 8.6 rule 1: a frame whose CRC does not match plays as one
/// frame of zero spectral lines: the length is kept and the frame counted.
#[test]
fn spec010_rev4_mp3_crc_mismatch_plays_one_silent_frame() {
    let plain = fixtures::mono_48000_crc();
    let intact = decode(&plain).unwrap();
    // Audio frame 2 (after the Info frame): flip a side-information bit.
    let offsets = offsets(&plain);
    let mut damaged = plain.clone();
    damaged[offsets[2] + 8] ^= 0x10;
    let decoded = decode(&damaged).unwrap();
    assert_eq!(decoded.skipped, 1);
    assert_eq!(decoded.samples.len(), intact.samples.len());
    // Audio frame 2 spans decoded frames 2304-3455, output 1199-2350 after
    // the 1,105-frame start trim; once the filterbank tails of the frame
    // before it have died away it is far quieter than the intact decode.
    let quiet = |samples: &[i16]| {
        samples[2100..2340]
            .iter()
            .map(|s| i64::from(*s).abs())
            .sum::<i64>()
    };
    assert!(quiet(&decoded.samples) * 4 < quiet(&intact.samples));
    assert_eq!(decoded.samples[..1100], intact.samples[..1100]);
}

/// Section 8.6 rule 1: a bit-reservoir underflow (a frame whose main data
/// starts before the first frame) is counted and plays as silence.
#[test]
fn spec010_rev4_mp3_reservoir_underflow_is_a_silent_frame() {
    let plain = fixtures::mono_22050();
    let offsets = offsets(&plain);
    // Drop the first frames: the next one reaches back into them.
    let cut = plain[offsets[UNDERFLOW_CUT]..].to_vec();
    let decoded = decode(&cut).unwrap();
    assert_eq!(decoded.info.mpeg_frames, 10 - UNDERFLOW_CUT as u64);
    assert_eq!(decoded.samples.len(), (10 - UNDERFLOW_CUT) * 576);
    assert_eq!(decoded.skipped, 1);
    assert!(decoded.samples[..400].iter().all(|sample| *sample == 0));
    // The tone comes back.
    assert!(amplitude(&decoded.samples[3 * 576..], 1, 0, 22050, 440.0) > 0.4);
}

/// The frames of M3 dropped so that its next frame's main data starts in
/// them.
const UNDERFLOW_CUT: usize = 2;

/// Section 8.6 rules 2 and 4: a file with no frame, an empty file, only a
/// tag, garbage, and refused formats are `NoFrames`; nothing panics.
#[test]
fn spec010_rev4_mp3_no_frame_is_refused() {
    let mut garbage = Vec::new();
    let mut state = 0x1234_5678u32;
    for _ in 0..8192 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        garbage.push((state >> 24) as u8);
    }
    // MPEG-2.5 (version bits 00), free format (bitrate index 0) and
    // Layer II headers, each repeated as if frames.
    let repeated = |header: [u8; 4], length: usize| {
        let mut frame = header.to_vec();
        frame.resize(length, 0);
        frame.repeat(8)
    };
    let mpeg25 = repeated([0xFF, 0xE3, 0x90, 0xC4], 288);
    let free = repeated([0xFF, 0xFB, 0x00, 0xC4], 417);
    let layer2 = repeated([0xFF, 0xFD, 0x90, 0xC4], 417);
    let only_tag = b"ID3\x03\x00\x00\x00\x00\x00\x05hello".to_vec();
    for (name, bytes) in [
        ("empty", Vec::new()),
        ("garbage", garbage),
        ("MPEG-2.5", mpeg25),
        ("free format", free),
        ("Layer II", layer2),
        ("only a tag", only_tag),
        ("three bytes", vec![0xFF, 0xFB, 0x90]),
    ] {
        assert_eq!(
            Mp3Reader::new(&bytes).err(),
            Some(Mp3Error::NoFrames),
            "{name}"
        );
        assert_eq!(
            decode_to_mixer(&bytes, 2),
            Err(Mp3Error::NoFrames),
            "{name}"
        );
    }
}

/// Section 8.6 rule 3: a truncated last frame is dropped; the frames
/// before it are exact.
#[test]
fn spec010_rev4_mp3_truncated_last_frame_is_dropped() {
    let plain = fixtures::mono_22050();
    let intact = decode(&plain).unwrap();
    let truncated = &plain[..plain.len() - 50];
    let decoded = decode(truncated).unwrap();
    assert_eq!(decoded.info.mpeg_frames, 9);
    assert_eq!(decoded.samples[..], intact.samples[..9 * 576]);
    // Every prefix of a file decodes without panicking.
    let tagged = fixtures::tagged_24000();
    for end in (0..tagged.len()).step_by(37) {
        let _ = decode(&tagged[..end]);
    }
}

/// Section 8.6 rule 5: damaged bytes anywhere never panic.
#[test]
fn spec010_rev4_mp3_damage_never_panics() {
    let mut state = 0x9E37_79B9u32;
    for (_, bytes, ..) in vectors() {
        for _ in 0..40 {
            let mut damaged = bytes.clone();
            for _ in 0..8 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (state as usize >> 8) % damaged.len();
                damaged[at] ^= (state >> 24) as u8 | 1;
            }
            if let Ok(decoded) = decode(&damaged) {
                let channels = u64::from(decoded.info.channels);
                assert_eq!(
                    decoded.samples.len() as u64,
                    decoded.info.total_frames * channels
                );
            }
        }
    }
}

/// Section 8.8: the mixer conversion is Ogg Vorbis's, the stream gives the
/// whole decode in any chunk sizes, and seeking is exact.
#[test]
fn spec010_rev4_mp3_mixer_stream_matches_whole_decode() {
    for (name, bytes, ..) in vectors() {
        let decoded = decode(&bytes).unwrap();
        for channels_out in [1u8, 2] {
            let whole = decode_to_mixer(&bytes, channels_out).unwrap();
            let expected = resample_to_mixer(
                &decoded.samples,
                decoded.info.channels,
                decoded.info.rate,
                channels_out,
            );
            assert_eq!(whole, expected, "{name}");
            let mut stream = MixerStream::new(&bytes, channels_out).unwrap();
            assert_eq!(
                stream.total_frames(),
                mixer_frames(decoded.info.total_frames, decoded.info.rate)
            );
            assert_eq!(
                whole.len() as u64,
                stream.total_frames() * u64::from(channels_out)
            );
            let mut pieces = Vec::new();
            let mut chunk = vec![0i16; 333 * usize::from(channels_out)];
            loop {
                let frames = stream.read(&mut chunk);
                if frames == 0 {
                    break;
                }
                pieces.extend_from_slice(&chunk[..frames * usize::from(channels_out)]);
            }
            assert_eq!(pieces, whole, "{name}");
            for target in [0u64, 1, 777] {
                stream.seek(target);
                let mut tail = Vec::new();
                loop {
                    let frames = stream.read(&mut chunk);
                    if frames == 0 {
                        break;
                    }
                    tail.extend_from_slice(&chunk[..frames * usize::from(channels_out)]);
                }
                let from = target as usize * usize::from(channels_out);
                assert_eq!(tail[..], whole[from..], "{name} seek {target}");
            }
        }
    }
    assert!(matches!(
        MixerStream::new(&fixtures::mono_22050(), 3),
        Err(Mp3Error::Unsupported(_))
    ));
    let (_, skipped) = decode_to_mixer_counted(&fixtures::mono_22050(), 1).unwrap();
    assert_eq!(skipped, 0);
}
