//! SPEC-010 section 6: the Ogg Vorbis vectors A-D and F of the owner brief,
//! the hand-built vector G, exact goldens of the engine's own output, seek
//! and truncation behaviour, the loop comments and the mixer resampler; and
//! Revision 4's chained streams (the `spec010_rev4_` tests).
use crate::acm::MAX_SAMPLES;
use crate::vorbis::{
    LoopPoints, MixerResampler, MixerStream, OggError, VorbisReader, decode_to_mixer,
    loop_comments, mixer_frame_floor, mixer_frames, page_checksum, resample_to_mixer,
};

use vault_fixtures::vorbis as fixtures;

/// Reads a stream to its end in chunks of `chunk` samples.
fn read_all(reader: &mut VorbisReader, chunk: usize) -> Result<Vec<i16>, OggError> {
    let channels = usize::from(reader.info().channels);
    let mut buffer = vec![0i16; chunk];
    let mut out = Vec::new();
    loop {
        let frames = reader.read(&mut buffer)?;
        if frames == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&buffer[..frames * channels]);
    }
}

/// The whole stream at its own rate and channel count.
fn decode(bytes: &[u8]) -> Vec<i16> {
    read_all(&mut VorbisReader::new(bytes).unwrap(), 1000).unwrap()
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

/// The offset and length of every page of a well-formed stream.
fn pages(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let segments = usize::from(bytes[at + 26]);
        let body: usize = bytes[at + 27..at + 27 + segments]
            .iter()
            .map(|&lacing| usize::from(lacing))
            .sum();
        found.push((at, 27 + segments + body));
        at += 27 + segments + body;
    }
    found
}

/// Rewrites a page's checksum after its bytes were changed.
fn reseal(bytes: &mut [u8], (at, length): (usize, usize)) {
    let checksum = page_checksum(&bytes[at..at + length]);
    bytes[at + 22..at + 26].copy_from_slice(&checksum.to_le_bytes());
}

fn set_granule(bytes: &mut [u8], page: (usize, usize), granule: i64) {
    bytes[page.0 + 6..page.0 + 14].copy_from_slice(&granule.to_le_bytes());
    reseal(bytes, page);
}

/// One page holding whole packets, each under 255 x 255 bytes.
fn page(sequence: u32, flags: u8, granule: i64, packets: &[&[u8]]) -> Vec<u8> {
    let mut lacing = Vec::new();
    for packet in packets {
        lacing.extend(std::iter::repeat_n(255u8, packet.len() / 255));
        lacing.push((packet.len() % 255) as u8);
    }
    let mut bytes = b"OggS\0".to_vec();
    bytes.push(flags);
    bytes.extend_from_slice(&granule.to_le_bytes());
    bytes.extend_from_slice(&0x5641_554Cu32.to_le_bytes());
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.push(lacing.len() as u8);
    bytes.extend_from_slice(&lacing);
    for packet in packets {
        bytes.extend_from_slice(packet);
    }
    let length = bytes.len();
    reseal(&mut bytes, (0, length));
    bytes
}

fn rms(samples: &[i16]) -> f64 {
    (samples
        .iter()
        .map(|&sample| f64::from(sample).powi(2))
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt()
}

fn assert_close(actual: &[i16], expected: impl Fn(usize) -> i32, tolerance: i32) {
    for (index, &sample) in actual.iter().enumerate() {
        let wanted = expected(index);
        assert!(
            (i32::from(sample) - wanted).abs() <= tolerance,
            "sample {index}: {sample} is not within {tolerance} of {wanted}"
        );
    }
}

// --- Vectors A-D -----------------------------------------------------------

#[test]
fn vorbis_vector_a_is_the_tone() {
    let bytes = fixtures::tone_mono_22050();
    let reader = VorbisReader::new(&bytes).unwrap();
    let info = reader.info();
    assert_eq!(
        (info.channels, info.rate, info.total_frames),
        (1, 22050, Some(2205))
    );
    assert_eq!((info.loop_start, info.loop_length), (None, None));
    assert_eq!(reader.loop_points(), Ok(None));
    assert_eq!(reader.comments(), ["encoder=Lavc libvorbis"]);

    let samples = decode_to_mixer(&bytes, 1).unwrap();
    assert_eq!(samples.len(), 2205);
    assert!(samples[0].abs() <= 64, "sample 0 is {}", samples[0]);
    assert!(
        (i32::from(samples[12]) - 16384).abs() <= 1024,
        "frame 12 is {}",
        samples[12]
    );
    let level = rms(&samples);
    assert!((level - 11585.0).abs() <= 11585.0 * 0.05, "RMS {level}");
    // The whole tone, not only the brief's three points.
    assert_close(
        &samples,
        |n| (16383.5 * (2.0 * std::f64::consts::PI * 440.0 * n as f64 / 22050.0).sin()) as i32,
        1024,
    );
    // At the mixer's own rate and channel count the conversion changes nothing.
    assert_eq!(samples, decode(&bytes));
}

#[test]
fn vorbis_vector_b_resamples_to_vector_a() {
    let a = decode_to_mixer(&fixtures::tone_mono_22050(), 1).unwrap();
    let bytes = fixtures::tone_mono_44100();
    let info = VorbisReader::new(&bytes).unwrap().info().clone();
    assert_eq!(
        (info.channels, info.rate, info.total_frames),
        (1, 44100, Some(4410))
    );
    let b = decode_to_mixer(&bytes, 1).unwrap();
    assert_eq!(b.len(), 2205);
    assert_close(&b, |n| i32::from(a[n]), 1024);
    // Half the rate with a whole step: every second source frame.
    let source = decode(&bytes);
    assert!(
        b.iter()
            .enumerate()
            .all(|(n, &sample)| sample == source[2 * n])
    );
}

#[test]
fn vorbis_vector_c_mixes_and_keeps_channels() {
    let a = decode_to_mixer(&fixtures::tone_mono_22050(), 1).unwrap();
    let bytes = fixtures::tone_stereo_left();
    let info = VorbisReader::new(&bytes).unwrap().info().clone();
    assert_eq!(
        (info.channels, info.rate, info.total_frames),
        (2, 22050, Some(2205))
    );

    let mono = decode_to_mixer(&bytes, 1).unwrap();
    assert_eq!(mono.len(), 2205);
    assert_close(&mono, |n| i32::from(a[n]) / 2, 1024);

    let stereo = decode_to_mixer(&bytes, 2).unwrap();
    assert_eq!(stereo.len(), 4410);
    assert!(
        stereo
            .iter()
            .skip(1)
            .step_by(2)
            .all(|right| right.abs() <= 64)
    );
    assert_close(
        &stereo.iter().step_by(2).copied().collect::<Vec<_>>(),
        |n| i32::from(a[n]),
        1024,
    );
    // Mono is the truncated mean of each frame.
    for (frame, &sample) in stereo.as_chunks::<2>().0.iter().zip(&mono) {
        assert_eq!(
            i32::from(sample),
            (i32::from(frame[0]) + i32::from(frame[1])) / 2
        );
    }
    // A mono stream for a stereo output is duplicated.
    let doubled = decode_to_mixer(&fixtures::tone_mono_22050(), 2).unwrap();
    assert_eq!(doubled.len(), 4410);
    assert!(
        doubled
            .as_chunks::<2>()
            .0
            .iter()
            .zip(&a)
            .all(|(frame, &sample)| *frame == [sample, sample])
    );
}

#[test]
fn vorbis_vector_d_loop_comments_and_looped_playback() {
    let bytes = fixtures::loop_stream();
    let reader = VorbisReader::new(&bytes).unwrap();
    let info = reader.info();
    assert_eq!(
        (info.channels, info.rate, info.total_frames),
        (1, 22050, Some(22050))
    );
    assert_eq!(
        (info.loop_start, info.loop_length),
        (Some(11025), Some(5512))
    );
    assert_eq!(
        reader.loop_points(),
        Ok(Some(LoopPoints {
            start: 11025,
            end: 16537
        }))
    );
    let comments = reader.comments();
    assert!(comments.contains(&"LOOPSTART=11025".to_owned()));
    assert!(comments.contains(&"LOOPLENGTH=5512".to_owned()));

    // Two seconds of looped playback as a streaming caller produces them:
    // the stream once, then frames 11025-16536 again and again.
    let whole = decode_to_mixer(&bytes, 1).unwrap();
    assert_eq!(whole.len(), 22050);
    let points = reader.loop_points().unwrap().unwrap();
    let mut stream = MixerStream::new(&bytes, 1).unwrap();
    let mut played = vec![0i16; 44100];
    let mut filled = stream.read(&mut played).unwrap();
    assert_eq!(filled, 22050);
    assert_eq!(stream.read(&mut played[filled..]).unwrap(), 0);
    while filled < played.len() {
        stream.seek(points.start).unwrap();
        let room = (played.len() - filled).min((points.end - points.start) as usize);
        assert_eq!(
            stream.read(&mut played[filled..filled + room]).unwrap(),
            room
        );
        filled += room;
    }
    assert_eq!(played[..22050], whole[..]);
    for (offset, &sample) in played[22050..].iter().enumerate() {
        assert_eq!(
            sample,
            whole[11025 + offset % 5512],
            "looped frame {}",
            22050 + offset
        );
    }
    // The tone is really there: 330 Hz at a rising level.
    assert!(rms(&whole[..2205]) < rms(&whole[19845..]));
}

#[test]
fn vorbis_goldens_pin_the_decoder() {
    // The engine's own output, exactly. A change here is a change of every
    // Ogg speech length and sample on every host.
    let golden = |bytes: Vec<u8>| {
        let samples = decode(&bytes);
        (samples.len(), fingerprint(&samples))
    };
    assert_eq!(golden(fixtures::tone_mono_22050()), (2205, GOLDEN_A));
    assert_eq!(golden(fixtures::tone_mono_44100()), (4410, GOLDEN_B));
    assert_eq!(golden(fixtures::tone_stereo_left()), (4410, GOLDEN_C));
    assert_eq!(golden(fixtures::loop_stream()), (22050, GOLDEN_D));
    assert_eq!(golden(fixtures::speech_tone()), (11025, GOLDEN_SPEECH));
    assert_eq!(golden(fixtures::click_tone()), (6615, GOLDEN_CLICK));
    assert_eq!(
        decode(&fixtures::tone_mono_22050())[..16],
        GOLDEN_A_HEAD,
        "the first samples of vector A"
    );
    let mixed = decode_to_mixer(&fixtures::tone_mono_44100(), 2).unwrap();
    assert_eq!(
        (mixed.len(), fingerprint(&mixed)),
        (4410, GOLDEN_B_MIXER_STEREO)
    );
}

const GOLDEN_A: u64 = 0xC58F_E736_8C3E_36A5;
const GOLDEN_B: u64 = 0x0D29_53F5_DC16_17DB;
const GOLDEN_C: u64 = 0x5D3E_867F_E205_1DB2;
const GOLDEN_D: u64 = 0x1954_7858_DBAD_55A6;
const GOLDEN_SPEECH: u64 = 0xE1C2_73EB_600A_A9B7;
const GOLDEN_CLICK: u64 = 0x6307_89AD_CC0B_3F40;
const GOLDEN_B_MIXER_STEREO: u64 = 0xD53A_F64A_321F_013D;
const GOLDEN_A_HEAD: [i16; 16] = [
    -5, 2045, 4060, 6012, 7868, 9601, 11183, 12588, 13796, 14787, 15547, 16063, 16327, 16332,
    16083, 15582,
];

#[test]
fn vorbis_click_stream_follows_its_signal() {
    // Long blocks, three short ones around the click, long again.
    let samples = decode(&fixtures::click_tone());
    let tone = |n: usize| 0.2 * (2.0 * std::f64::consts::PI * 440.0 * n as f64 / 22050.0).sin();
    assert_close(&samples[..2900], |n| (32767.0 * tone(n)) as i32, 1024);
    assert_close(
        &samples[3200..],
        |n| (32767.0 * tone(n + 3200)) as i32,
        1024,
    );
    let peak = samples[3000..3016]
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap();
    assert!(peak > 16000, "the click peaks at {peak}");
}

// --- Vector F and other refusals -------------------------------------------

#[test]
fn vorbis_vector_f_refusals() {
    let wrong_capture = [0x4F, 0x67, 0x67, 0x54];
    assert!(matches!(
        VorbisReader::new(&wrong_capture),
        Err(OggError::Page { offset: 0, .. })
    ));
    assert!(matches!(
        decode_to_mixer(&wrong_capture, 1),
        Err(OggError::Page { offset: 0, .. })
    ));
    assert!(matches!(
        decode_to_mixer(&[], 1),
        Err(OggError::Page { offset: 0, .. })
    ));

    let valid = fixtures::tone_mono_22050();
    let mut bad_crc = valid.clone();
    bad_crc[22] ^= 0x01;
    assert_eq!(
        decode_to_mixer(&bad_crc, 1),
        Err(OggError::Page {
            offset: 0,
            reason: "checksum mismatch"
        })
    );

    // The identification packet starts at byte 28; its channel count is
    // its byte 11.
    let first = pages(&valid)[0];
    assert_eq!(first, (0, 58));
    let mut silent = valid.clone();
    silent[39] = 0;
    reseal(&mut silent, first);
    assert_eq!(
        decode_to_mixer(&silent, 1),
        Err(OggError::Header("zero channels"))
    );

    let mut three = valid.clone();
    three[39] = 3;
    reseal(&mut three, first);
    assert_eq!(
        decode_to_mixer(&three, 1),
        Err(OggError::Unsupported("more than two channels"))
    );
}

#[test]
fn vorbis_identification_limits() {
    let valid = fixtures::tone_mono_22050();
    let first = pages(&valid)[0];
    let patched = |change: &dyn Fn(&mut [u8])| {
        let mut bytes = valid.clone();
        change(&mut bytes[28..58]);
        reseal(&mut bytes, first);
        VorbisReader::new(&bytes).err()
    };
    assert_eq!(patched(&|_| {}), None);
    assert_eq!(
        patched(&|ident| ident[12..16].fill(0)),
        Some(OggError::Header("zero sample rate"))
    );
    assert_eq!(
        patched(&|ident| ident[12..16].copy_from_slice(&7999u32.to_le_bytes())),
        Some(OggError::Unsupported("sample rate outside 8000-192000 Hz"))
    );
    assert_eq!(
        patched(&|ident| ident[12..16].copy_from_slice(&192_001u32.to_le_bytes())),
        Some(OggError::Unsupported("sample rate outside 8000-192000 Hz"))
    );
    assert_eq!(
        patched(&|ident| ident[7] = 1),
        Some(OggError::Header("Vorbis version is not 0"))
    );
    for sizes in [0x55, 0xE6, 0x9A] {
        // 32 samples, 16,384 samples, and a short block above the long one.
        assert_eq!(
            patched(&|ident| ident[28] = sizes),
            Some(OggError::Header(
                "block sizes outside 64-8192 or out of order"
            ))
        );
    }
    assert_eq!(
        patched(&|ident| ident[29] = 0),
        Some(OggError::Header("identification header framing bit unset"))
    );
    assert_eq!(
        patched(&|ident| ident[1] = b'V'),
        Some(OggError::Unsupported(
            "the first packet is not a Vorbis identification header"
        ))
    );
    assert!(matches!(
        decode_to_mixer(&valid, 0),
        Err(OggError::Unsupported(_))
    ));
    assert!(matches!(
        decode_to_mixer(&valid, 3),
        Err(OggError::Unsupported(_))
    ));
}

#[test]
fn vorbis_page_structure_refusals() {
    let valid = fixtures::loop_stream();
    let all = pages(&valid);
    assert_eq!(all.len(), 4);
    let (last, _) = all[3];
    let page_error = |bytes: &[u8]| match decode_to_mixer(bytes, 1) {
        Err(OggError::Page { offset, reason }) => (offset, reason),
        other => panic!("expected a page error, got {other:?}"),
    };

    let mut version = valid.clone();
    version[last + 4] = 1;
    reseal(&mut version, all[3]);
    assert_eq!(
        page_error(&version),
        (last as u64, "stream structure version is not 0")
    );

    let mut serial = valid.clone();
    serial[last + 14] ^= 0xFF;
    reseal(&mut serial, all[3]);
    assert_eq!(
        page_error(&serial),
        (
            last as u64,
            "the stream serial differs from the first page's"
        )
    );
    // A second stream beginning inside the first is multiplexing.
    serial[last + 5] |= 2;
    reseal(&mut serial, all[3]);
    assert_eq!(
        decode_to_mixer(&serial, 1),
        Err(OggError::Unsupported("multiplexed or chained streams"))
    );

    let mut sequence = valid.clone();
    sequence[last + 18] += 1;
    reseal(&mut sequence, all[3]);
    assert_eq!(
        page_error(&sequence),
        (last as u64, "a page is missing (sequence number gap)")
    );

    // Vector D's first audio page ends at granule 22016.
    let mut backwards = valid.clone();
    set_granule(&mut backwards, all[3], 22015);
    assert_eq!(
        page_error(&backwards),
        (last as u64, "the granule position goes backwards")
    );

    let mut continued = valid.clone();
    continued[last + 5] |= 1;
    reseal(&mut continued, all[3]);
    assert_eq!(
        page_error(&continued),
        (
            last as u64,
            "the continuation flag disagrees with the previous page"
        )
    );

    let mut segments = valid.clone();
    segments.truncate(last + 27);
    assert_eq!(
        page_error(&segments),
        (last as u64, "the segment table runs past the input")
    );
    let mut body = valid.clone();
    body.pop();
    assert_eq!(
        page_error(&body),
        (last as u64, "the page body runs past the input")
    );

    let mut junk = valid.clone();
    junk.extend_from_slice(b"tail");
    assert_eq!(
        page_error(&junk),
        (valid.len() as u64, "data after the end-of-stream page")
    );

    // Two streams end to end are a chain (Revision 4): they decode one
    // after the other (see the `spec010_rev4_` tests).
    let chained = [valid.clone(), valid.clone()].concat();
    let once = decode_to_mixer(&valid, 1).unwrap();
    assert_eq!(
        decode_to_mixer(&chained, 1),
        Ok([once.clone(), once].concat())
    );

    // A stream that does not begin with a beginning-of-stream page.
    assert_eq!(
        page_error(&valid[all[1].0..]),
        (0, "the first page is not a beginning-of-stream page")
    );
    // Only the identification page, then only two of the three headers.
    assert_eq!(
        decode_to_mixer(&valid[..all[1].0], 1),
        Err(OggError::Header("missing comment header"))
    );
    let ident = &valid[28..58];
    let comment = [&b"\x03vorbis"[..], &[0; 8][..], &[1][..]].concat();
    let two_headers = [page(0, 2, 0, &[ident]), page(1, 0, 0, &[&comment])].concat();
    assert_eq!(
        decode_to_mixer(&two_headers, 1),
        Err(OggError::Header("missing setup header"))
    );
    let swapped = [page(0, 2, 0, &[ident]), page(1, 0, 0, &[ident])].concat();
    assert_eq!(
        decode_to_mixer(&swapped, 1),
        Err(OggError::Header("missing comment header"))
    );
}

#[test]
fn vorbis_damage_partway_plays_up_to_it() {
    // The last page of vector D is damaged: the reader opens, plays the
    // 22,016 frames of the page before it, then reports the page.
    let mut bytes = fixtures::loop_stream();
    let last = pages(&bytes)[3].0;
    bytes[last + 30] ^= 0x40;
    let whole = decode(&fixtures::loop_stream());
    let mut reader = VorbisReader::new(&bytes).unwrap();
    assert_eq!(reader.info().total_frames, None);
    assert_eq!(reader.loop_points(), Err("the stream's length is unknown"));
    let mut buffer = vec![0i16; 30000];
    let frames = reader.read(&mut buffer).unwrap();
    assert_eq!(frames, 22016);
    assert_eq!(buffer[..frames], whole[..frames]);
    let error = OggError::Page {
        offset: last as u64,
        reason: "checksum mismatch",
    };
    assert_eq!(reader.read(&mut buffer), Err(error.clone()));
    assert_eq!(reader.read(&mut buffer), Err(error.clone()));
    // The whole-file decode refuses the file.
    assert_eq!(decode_to_mixer(&bytes, 1), Err(error));
}

#[test]
fn vorbis_truncation_at_every_offset_is_an_error_not_a_panic() {
    let bytes = fixtures::tone_mono_22050();
    let headers_end = pages(&bytes)[2].0;
    for length in 0..bytes.len() {
        let cut = &bytes[..length];
        let outcome = decode_to_mixer(cut, 1);
        if length == headers_end {
            // The three headers and no audio: a stream of no frames.
            assert_eq!(outcome, Ok(Vec::new()));
        } else {
            assert!(outcome.is_err(), "{length} bytes decoded");
        }
        if let Ok(mut reader) = VorbisReader::new(cut) {
            let _ = read_all(&mut reader, 512);
            let _ = reader.seek(100);
            let _ = read_all(&mut reader, 512);
        }
    }
}

#[test]
fn vorbis_changed_bytes_never_panic() {
    // Every byte of the setup and audio pages of vector A and of the click
    // stream changed in turn, with the page checksum made good again so the
    // change reaches the header parser and the packet decoder.
    for bytes in [
        fixtures::tone_mono_22050(),
        fixtures::tone_stereo_left(),
        fixtures::click_tone(),
    ] {
        let all = pages(&bytes);
        for &(at, length) in &all[1..] {
            for index in at + 27..at + length {
                let mut changed = bytes.clone();
                changed[index] ^= 1 << (index % 8);
                reseal(&mut changed, (at, length));
                let _ = decode_to_mixer(&changed, 2);
            }
        }
        // And without the checksum repair: every byte is covered by one.
        for index in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[index] ^= 0x80;
            assert!(
                matches!(decode_to_mixer(&changed, 1), Err(OggError::Page { .. })),
                "byte {index}"
            );
        }
    }
}

// --- Length, trimming and seeking ------------------------------------------

#[test]
fn vorbis_zero_frame_stream() {
    let bytes = fixtures::tone_mono_22050();
    let headers = &bytes[..pages(&bytes)[2].0];
    let mut reader = VorbisReader::new(headers).unwrap();
    assert_eq!(reader.info().total_frames, Some(0));
    assert_eq!(reader.read(&mut [0; 64]), Ok(0));
    reader.seek(0).unwrap();
    reader.seek(5).unwrap();
    assert_eq!(reader.read(&mut [0; 64]), Ok(0));
    assert_eq!(decode_to_mixer(headers, 2), Ok(Vec::new()));
}

#[test]
fn vorbis_end_granule_truncates_and_start_granule_trims() {
    // Vector A's packets decode to 2,688 frames; its last page says 2,205.
    let bytes = fixtures::tone_mono_22050();
    let last = pages(&bytes)[2];
    let whole = decode(&bytes);
    assert_eq!(whole.len(), 2205);

    let mut shorter = bytes.clone();
    set_granule(&mut shorter, last, 2000);
    assert_eq!(
        VorbisReader::new(&shorter).unwrap().info().total_frames,
        Some(2000)
    );
    assert_eq!(decode(&shorter), whole[..2000]);

    let mut longer = bytes.clone();
    set_granule(&mut longer, last, 1 << 40);
    let all = decode(&longer);
    assert_eq!(
        VorbisReader::new(&longer).unwrap().info().total_frames,
        Some(2688)
    );
    assert_eq!(all.len(), 2688);
    assert_eq!(all[..2205], whole[..]);

    let mut none = bytes.clone();
    set_granule(&mut none, last, 0);
    assert_eq!(
        VorbisReader::new(&none).unwrap().info().total_frames,
        Some(0)
    );
    assert_eq!(decode(&none), Vec::<i16>::new());

    // Vector D's first audio page decodes to 22,016 frames and says so. A
    // page that says 21,916 trims the first 100 frames of the stream.
    let bytes = fixtures::loop_stream();
    let all = pages(&bytes);
    let whole = decode(&bytes);
    let mut trimmed = bytes.clone();
    set_granule(&mut trimmed, all[2], 21916);
    set_granule(&mut trimmed, all[3], 21950);
    let reader = VorbisReader::new(&trimmed).unwrap();
    assert_eq!(reader.info().total_frames, Some(21950));
    // LOOPSTART + LOOPLENGTH still fits.
    assert_eq!(
        reader.loop_points(),
        Ok(Some(LoopPoints {
            start: 11025,
            end: 16537
        }))
    );
    assert_eq!(decode(&trimmed), whole[100..]);
    let mut reader = VorbisReader::new(&trimmed).unwrap();
    reader.seek(5000).unwrap();
    assert_eq!(read_all(&mut reader, 777).unwrap(), whole[5100..]);

    // A first page that says more than it decodes starts the stream late
    // and trims nothing.
    let mut late = bytes.clone();
    set_granule(&mut late, all[2], 30000);
    set_granule(&mut late, all[3], 30034);
    assert_eq!(decode(&late), whole);
}

#[test]
fn vorbis_seek_is_exact() {
    for bytes in [
        fixtures::tone_mono_22050(),
        fixtures::tone_stereo_left(),
        fixtures::click_tone(),
        fixtures::loop_stream(),
    ] {
        let mut reader = VorbisReader::new(&bytes).unwrap();
        let channels = usize::from(reader.info().channels);
        let total = reader.info().total_frames.unwrap() as usize;
        let whole = read_all(&mut reader, 4096).unwrap();
        assert_eq!(whole.len(), total * channels);
        let mut targets = vec![
            0,
            1,
            255,
            256,
            257,
            511,
            512,
            513,
            1023,
            1024,
            2047,
            total - 1,
            total,
            total + 9,
        ];
        targets.extend((0..total).step_by(397));
        for frame in targets {
            reader.seek(frame as u64).unwrap();
            let rest = read_all(&mut reader, 333 * channels).unwrap();
            assert_eq!(
                rest,
                whole[frame.min(total) * channels..],
                "after seek({frame})"
            );
        }
        // A seek in the middle of a read, and back to the start.
        reader.seek(100).unwrap();
        let mut some = vec![0i16; 50 * channels];
        assert_eq!(reader.read(&mut some), Ok(50));
        assert_eq!(some, whole[100 * channels..150 * channels]);
        reader.seek(0).unwrap();
        assert_eq!(read_all(&mut reader, 10 * channels).unwrap(), whole);
    }
}

#[test]
fn vorbis_reads_in_any_chunks_agree() {
    let bytes = fixtures::tone_stereo_left();
    let whole = decode(&bytes);
    for chunk in [2, 6, 100, 1022, 100_000] {
        assert_eq!(
            read_all(&mut VorbisReader::new(&bytes).unwrap(), chunk).unwrap(),
            whole
        );
    }
    // An odd buffer holds whole frames only; an empty one reads nothing.
    let mut reader = VorbisReader::new(&bytes).unwrap();
    let mut odd = [0i16; 7];
    assert_eq!(reader.read(&mut odd), Ok(3));
    assert_eq!(odd[..6], whole[..6]);
    assert_eq!(reader.read(&mut odd[..1]), Ok(0));
}

#[test]
fn vorbis_mixer_stream_matches_the_whole_decode() {
    for (bytes, channels) in [
        (fixtures::tone_mono_44100(), 1usize),
        (fixtures::tone_mono_44100(), 2),
        (fixtures::tone_stereo_left(), 1),
        (fixtures::click_tone(), 2),
    ] {
        let whole = decode_to_mixer(&bytes, channels as u8).unwrap();
        let mut stream = MixerStream::new(&bytes, channels as u8).unwrap();
        assert_eq!(stream.total_frames(), Some((whole.len() / channels) as u64));
        for chunk in [1usize, 7, 4096] {
            stream.seek(0).unwrap();
            let mut out = Vec::new();
            let mut buffer = vec![0i16; chunk * channels];
            loop {
                let frames = stream.read(&mut buffer).unwrap();
                if frames == 0 {
                    break;
                }
                out.extend_from_slice(&buffer[..frames * channels]);
            }
            assert_eq!(out, whole);
        }
        let frames = whole.len() / channels;
        for frame in [0, 1, 2, 1000, 1101, frames - 1, frames, frames + 5] {
            stream.seek(frame as u64).unwrap();
            let mut rest = vec![0i16; whole.len() + 16];
            let read = stream.read(&mut rest).unwrap();
            assert_eq!(
                rest[..read * channels],
                whole[frame.min(frames) * channels..],
                "mixer seek({frame})"
            );
        }
    }
}

#[test]
fn vorbis_too_long_is_refused_before_decoding() {
    // 3,000 one-byte packets of silent 8,192-sample blocks at 8,000 Hz: 12.3
    // million frames, 33.9 million mixer samples, over the 2^25 limit.
    let stream = handmade(&Handmade {
        block_exponent: 13,
        ..Handmade::default()
    });
    let mut bytes = stream.headers.clone();
    let silent: &[u8] = &[0];
    for index in 0..12 {
        bytes.extend(page(2 + index, 0, -1, &[silent; 250]));
    }
    let reader = VorbisReader::new(&bytes).unwrap();
    assert_eq!(reader.info().total_frames, Some(2999 * 4096));
    assert!(mixer_frames(2999 * 4096, 8000) > u64::from(MAX_SAMPLES));
    assert_eq!(
        decode_to_mixer(&bytes, 1),
        Err(OggError::TooLong(u64::from(MAX_SAMPLES)))
    );
    // The streaming path has no such limit, and silence is silence.
    let mut stream = MixerStream::new(&bytes, 2).unwrap();
    let mut buffer = [1i16; 512];
    assert_eq!(stream.read(&mut buffer), Ok(256));
    assert_eq!(buffer, [0; 512]);
}

// --- Loop comments -----------------------------------------------------------

#[test]
fn vorbis_loop_comment_rules() {
    let read = |comments: &[&str], total: Option<u64>, rate: u32| {
        let comments: Vec<String> = comments.iter().map(|&comment| comment.to_owned()).collect();
        loop_comments(&comments, total, rate)
    };
    let points = |start, end| Ok(Some(LoopPoints { start, end }));
    // No loop comment: nothing to say.
    assert_eq!(
        read(&["TITLE=x", "LOOPING=1"], Some(100), 22050),
        (None, None, Ok(None))
    );
    // LOOPSTART alone loops to the end of the stream; 0 is the whole stream.
    assert_eq!(
        read(&["LOOPSTART=0"], Some(100), 22050),
        (Some(0), None, points(0, 100))
    );
    assert_eq!(
        read(&["LOOPSTART=40"], Some(100), 22050),
        (Some(40), None, points(40, 100))
    );
    // A length, an end, and names in any case.
    assert_eq!(
        read(&["LOOPSTART=10", "LOOPLENGTH=20"], Some(100), 22050),
        (Some(10), Some(20), points(10, 30))
    );
    assert_eq!(
        read(&["loopend=100", "LoopStart=10"], Some(100), 22050),
        (Some(10), Some(90), points(10, 100))
    );
    // LOOPLENGTH is read before LOOPEND, and the first of a repeated name.
    assert_eq!(
        read(
            &[
                "LOOPSTART=10",
                "LOOPEND=90",
                "LOOPLENGTH=20",
                "LOOPSTART=50"
            ],
            Some(100),
            22050
        ),
        (Some(10), Some(20), points(10, 30))
    );
    // Source frames become mixer frames by floor(x * 22050 / rate); a
    // stream-long loop ends at the converted stream's last frame.
    assert_eq!(
        read(&["LOOPSTART=1001", "LOOPLENGTH=2002"], Some(4410), 44100),
        (Some(1001), Some(2002), points(500, 1501))
    );
    assert_eq!(
        read(&["LOOPSTART=3"], Some(4411), 44100),
        (Some(3), None, points(1, 2206))
    );
    assert_eq!(
        read(&["LOOPSTART=100", "LOOPEND=200"], Some(8000), 8000),
        (Some(100), Some(100), points(275, 551))
    );

    // Present but not honoured: one reason, no loop values.
    let refused = |comments: &[&str], total, rate| match read(comments, total, rate) {
        (None, None, Err(reason)) => reason,
        other => panic!("{comments:?} gave {other:?}"),
    };
    const NUMBER: &str = "a loop comment is not a decimal number of frames";
    for value in [
        "-1",
        "+1",
        "1.5",
        "",
        " 5",
        "0x10",
        "five",
        "99999999999999999999999",
    ] {
        assert_eq!(
            refused(&[&format!("LOOPSTART={value}")], Some(100), 22050),
            NUMBER
        );
        assert_eq!(
            refused(
                &["LOOPSTART=1", &format!("LOOPLENGTH={value}")],
                Some(100),
                22050
            ),
            NUMBER
        );
        assert_eq!(
            refused(
                &["LOOPSTART=1", &format!("LOOPEND={value}")],
                Some(100),
                22050
            ),
            NUMBER
        );
    }
    assert_eq!(
        refused(
            &["LOOPSTART=1", "LOOPLENGTH=18446744073709551615"],
            Some(100),
            22050
        ),
        NUMBER
    );
    const ORDER: &str = "the loop ends at or before its start";
    assert_eq!(
        refused(&["LOOPSTART=50", "LOOPEND=50"], Some(100), 22050),
        ORDER
    );
    assert_eq!(
        refused(&["LOOPSTART=50", "LOOPEND=49"], Some(100), 22050),
        ORDER
    );
    assert_eq!(
        refused(&["LOOPSTART=50", "LOOPLENGTH=0"], Some(100), 22050),
        ORDER
    );
    assert_eq!(refused(&["LOOPSTART=100"], Some(100), 22050), ORDER);
    assert_eq!(refused(&["LOOPSTART=0"], Some(0), 22050), ORDER);
    const PAST: &str = "a loop point is past the end of the stream";
    assert_eq!(
        refused(&["LOOPSTART=50", "LOOPEND=101"], Some(100), 22050),
        PAST
    );
    assert_eq!(
        refused(&["LOOPSTART=50", "LOOPLENGTH=51"], Some(100), 22050),
        PAST
    );
    assert_eq!(
        refused(&["LOOPSTART=101", "LOOPLENGTH=5"], Some(100), 22050),
        PAST
    );
    assert_eq!(
        refused(&["LOOPLENGTH=5"], Some(100), 22050),
        "a loop length or end without LOOPSTART"
    );
    assert_eq!(
        refused(&["LOOPEND=5"], Some(100), 22050),
        "a loop length or end without LOOPSTART"
    );
    assert_eq!(
        refused(&["LOOPSTART=0"], None, 22050),
        "the stream's length is unknown"
    );
    assert_eq!(
        refused(&["LOOPSTART=1", "LOOPLENGTH=4"], Some(1000), 192_000),
        "the loop is shorter than one mixer frame"
    );
}

// --- The resampler -----------------------------------------------------------

#[test]
fn vorbis_resampler_hand_vectors() {
    // The mixer's own rate: unchanged.
    assert_eq!(resample_to_mixer(&[1, -2, 3], 1, 22050, 1), [1, -2, 3]);
    // Twice the rate: p = 2n, every second frame; ceil(5 / 2) = 3 frames.
    assert_eq!(
        resample_to_mixer(&[0, 10, 20, 30, 40], 1, 44100, 1),
        [0, 20, 40]
    );
    // Half the rate: p = n / 2. Frame 3 is 100 + trunc(-200 / 2); frame 5
    // reads past the end, where the next sample is the last one.
    assert_eq!(
        resample_to_mixer(&[0, 100, -100], 1, 11025, 1),
        [0, 50, 100, 0, -100, -100]
    );
    // 33,075 Hz: p = 1.5 n, ceil(4 / 1.5) = 3 frames. Frame 1 is
    // 5 + trunc(-7 / 2) = 5 - 3: truncation toward zero, not a floor.
    assert_eq!(resample_to_mixer(&[0, 5, -2, 7], 1, 33075, 1), [0, 2, 7]);
    // 8,000 Hz: frame 1 is at p = 8000 / 22050, whose 32-bit fraction is
    // floor(2^32 x 8000 / 22050); 22050 times it, over 2^32, truncates to
    // 7999. ceil(2 x 22050 / 8000) = 6 frames.
    assert_eq!(
        resample_to_mixer(&[0, 22050], 1, 8000, 1),
        [0, 7999, 15999, 22050, 22050, 22050]
    );
    // Channels: the truncated mean, and duplication.
    assert_eq!(
        resample_to_mixer(&[3, 4, -3, -4, 32767, 32767], 2, 22050, 1),
        [3, -3, 32767]
    );
    assert_eq!(resample_to_mixer(&[7, -8], 1, 22050, 2), [7, 7, -8, -8]);
    assert_eq!(resample_to_mixer(&[1, 2, 3, 4], 2, 22050, 2), [1, 2, 3, 4]);
    // Each channel is interpolated on its own.
    assert_eq!(
        resample_to_mixer(&[0, 100, 10, 0], 2, 11025, 2),
        [0, 100, 5, 50, 10, 0, 10, 0]
    );
    // The mean comes first: (1 + 2) / 2 = 1 and (9 + 10) / 2 = 9, then 1 + 8 / 2.
    assert_eq!(resample_to_mixer(&[1, 2, 9, 10], 2, 11025, 1), [1, 5, 9, 9]);
    assert_eq!(resample_to_mixer(&[], 2, 48000, 1), Vec::<i16>::new());

    assert_eq!(mixer_frames(4410, 44100), 2205);
    assert_eq!(mixer_frames(4411, 44100), 2206);
    assert_eq!(mixer_frames(2, 8000), 6);
    assert_eq!(mixer_frames(1, 192_000), 1);
    assert_eq!(mixer_frames(0, 22050), 0);
    assert_eq!(mixer_frame_floor(4411, 44100), 2205);
    assert_eq!(mixer_frame_floor(11025, 22050), 11025);
}

#[test]
fn vorbis_resampler_is_the_same_in_pieces_and_after_a_seek() {
    // A fixed pseudo-random stereo signal.
    let mut state = 0x2545_F491u32;
    let source: Vec<i16> = (0..4000)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 16) as i16
        })
        .collect();
    for rate in [8000, 11025, 22050, 32000, 44100, 48000, 96000, 192_000] {
        for (channels_in, channels_out) in [(1u8, 1u8), (1, 2), (2, 1), (2, 2)] {
            let frames = source.len() / usize::from(channels_in);
            let whole = resample_to_mixer(&source, channels_in, rate, channels_out);
            let out_frames = whole.len() / usize::from(channels_out);
            assert_eq!(out_frames as u64, mixer_frames(frames as u64, rate));

            let mut resampler = MixerResampler::new(rate, channels_in, channels_out);
            let mut pieces = Vec::new();
            for (index, piece) in source.chunks(usize::from(channels_in) * 37).enumerate() {
                // Uneven pieces: split every third one again.
                let middle = if index % 3 == 0 {
                    usize::from(channels_in)
                } else {
                    0
                };
                resampler.push(&piece[..middle], &mut pieces);
                resampler.push(&piece[middle..], &mut pieces);
            }
            resampler.finish(&mut pieces);
            assert_eq!(pieces, whole, "{rate} Hz {channels_in}->{channels_out}");
            assert_eq!(resampler.position(), out_frames as u64);

            for frame in [1usize, 2, out_frames / 2, out_frames - 1, out_frames] {
                let first = resampler.seek(frame as u64) as usize;
                assert_eq!(first as u64, frame as u64 * u64::from(rate) / 22050);
                let mut rest = Vec::new();
                resampler.push(
                    &source[first.min(frames) * usize::from(channels_in)..],
                    &mut rest,
                );
                resampler.finish(&mut rest);
                assert_eq!(
                    rest,
                    whole[frame * usize::from(channels_out)..],
                    "{rate} Hz seek({frame})"
                );
            }
        }
    }
}

#[test]
fn vorbis_page_checksum_check_value() {
    // The standard check input for this generator, start value and bit order.
    assert_eq!(page_checksum(b"123456789"), 0x89A1_897F);
    // Bytes 22-25 are read as zero.
    let mut page = [0x5Au8; 40];
    let before = page_checksum(&page);
    page[22..26].copy_from_slice(&[1, 2, 3, 4]);
    assert_eq!(page_checksum(&page), before);
    let bytes = fixtures::tone_stereo_left();
    for (at, length) in pages(&bytes) {
        let stored = u32::from_le_bytes(bytes[at + 22..at + 26].try_into().unwrap());
        assert_eq!(page_checksum(&bytes[at..at + length]), stored);
    }
}

// --- Vector G: a stream written by hand from the format ----------------------

/// Packs bits from the least significant bit of each byte upward.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    used: usize,
}

impl BitWriter {
    fn put(&mut self, value: u32, count: usize) {
        for bit in 0..count {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= ((value >> bit & 1) as u8) << (self.used % 8);
            self.used += 1;
        }
    }
}

/// The 32-bit packed float `mantissa x 2^exponent`.
fn packed_float(mantissa: i32, exponent: i32) -> u32 {
    (if mantissa < 0 { 1 << 31 } else { 0 })
        | ((exponent + 788) as u32) << 21
        | mantissa.unsigned_abs()
}

/// The parameters of a hand-written mono stream at 8,000 Hz with one block
/// size, one floor of two points, one residue and one mode.
struct Handmade {
    block_exponent: u32,
    residue_kind: u32,
    floor_kind: u32,
    /// The codeword lengths of codebook 0, the class book.
    class_lengths: Vec<u32>,
    /// Written as an ordered length list of one run instead.
    ordered_entries: Option<u32>,
    time_transform: u32,
    mapping_kind: u32,
    mode_mapping: u32,
    setup_framing: u32,
}

impl Default for Handmade {
    fn default() -> Self {
        Self {
            block_exponent: 6,
            residue_kind: 0,
            floor_kind: 1,
            class_lengths: vec![1, 1],
            ordered_entries: None,
            time_transform: 0,
            mapping_kind: 0,
            mode_mapping: 0,
            setup_framing: 1,
        }
    }
}

struct HandmadeStream {
    /// The identification page, then the comment and setup page.
    headers: Vec<u8>,
}

fn handmade(parameters: &Handmade) -> HandmadeStream {
    let mut ident = b"\x01vorbis".to_vec();
    ident.extend_from_slice(&0u32.to_le_bytes());
    ident.push(1);
    ident.extend_from_slice(&8000u32.to_le_bytes());
    ident.extend_from_slice(&[0; 12]);
    ident.push((parameters.block_exponent * 17) as u8);
    ident.push(1);
    let comment = [&b"\x03vorbis"[..], &[0; 8][..], &[1][..]].concat();

    let mut setup = BitWriter::default();
    setup.put(2, 8); // three codebooks
    // Codebook 0: scalar, one dimension; by default two entries of one bit.
    setup.put(0x56_4342, 24);
    setup.put(1, 16);
    if let Some(entries) = parameters.ordered_entries {
        setup.put(entries, 24);
        setup.put(1, 1);
        setup.put(23, 5); // every entry 24 bits long
        setup.put(entries, 32 - entries.leading_zeros() as usize);
    } else {
        setup.put(parameters.class_lengths.len() as u32, 24);
        setup.put(0, 2);
        for &length in &parameters.class_lengths {
            setup.put(length - 1, 5);
        }
    }
    setup.put(0, 4);
    // Codebook 1: two dimensions, four entries of two bits, a value per
    // element (lookup type 2): entry e is (m[2e], m[2e + 1]) / 512 - 3 / 512.
    setup.put(0x56_4342, 24);
    setup.put(2, 16);
    setup.put(4, 24);
    setup.put(0, 2);
    for _ in 0..4 {
        setup.put(1, 5);
    }
    setup.put(2, 4);
    setup.put(packed_float(-3, -9), 32);
    setup.put(packed_float(1, -9), 32);
    setup.put(2, 4); // three bits a value
    setup.put(0, 1);
    for value in BOOK_1 {
        setup.put(value, 3);
    }
    // Codebook 2: two dimensions, four entries of two bits, a 2 x 2 lattice
    // (lookup type 1) with running sums: entry e is (m[e % 2], m[e / 2] +
    // m[e % 2]) / 512.
    setup.put(0x56_4342, 24);
    setup.put(2, 16);
    setup.put(4, 24);
    setup.put(0, 2);
    for _ in 0..4 {
        setup.put(1, 5);
    }
    setup.put(1, 4);
    setup.put(packed_float(0, 0), 32);
    setup.put(packed_float(1, -9), 32);
    setup.put(1, 4); // two bits a value
    setup.put(1, 1);
    for value in BOOK_2 {
        setup.put(value, 2);
    }
    // One time-domain placeholder.
    setup.put(0, 6);
    setup.put(parameters.time_transform, 16);
    // One floor of type 1: no partitions, multiplier 1, points at 0 and 32.
    setup.put(0, 6);
    setup.put(parameters.floor_kind, 16);
    setup.put(0, 5);
    setup.put(0, 2);
    setup.put(5, 4);
    // One residue over 0..32 in partitions of 8 with two classes: class 0
    // uses codebook 1 in pass 0 and codebook 2 in pass 1, class 1 nothing.
    setup.put(0, 6);
    setup.put(parameters.residue_kind, 16);
    setup.put(0, 24);
    setup.put(32, 24);
    setup.put(7, 24);
    setup.put(1, 6);
    setup.put(0, 8);
    setup.put(0b011, 3);
    setup.put(0, 1);
    setup.put(0, 3);
    setup.put(0, 1);
    setup.put(1, 8);
    setup.put(2, 8);
    // One mapping: one submap, no coupling, floor 0, residue 0.
    setup.put(0, 6);
    setup.put(parameters.mapping_kind, 16);
    setup.put(0, 1);
    setup.put(0, 1);
    setup.put(0, 2);
    setup.put(0, 8);
    setup.put(0, 8);
    setup.put(0, 8);
    // One mode: a short block (both sizes are equal), mapping 0.
    setup.put(0, 6);
    setup.put(0, 1);
    setup.put(0, 16);
    setup.put(0, 16);
    setup.put(parameters.mode_mapping, 8);
    setup.put(parameters.setup_framing, 1);
    let setup = [&b"\x05vorbis"[..], &setup.bytes].concat();

    HandmadeStream {
        headers: [page(0, 2, 0, &[&ident]), page(1, 0, 0, &[&comment, &setup])].concat(),
    }
}

const BOOK_1: [u32; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const BOOK_2: [u32; 2] = [1, 3];

/// One audio packet of the hand-written stream, and the spectrum it holds.
/// `classes` gives each of the four partitions its class; `entries` yields
/// the codebook entries in the order the packet stores them.
fn handmade_packet(
    kind: u32,
    classes: [u32; 4],
    mut entries: impl FnMut() -> u32,
) -> (Vec<u8>, [f64; 32]) {
    let mut bits = BitWriter::default();
    let mut spectrum = [0.0f64; 32];
    bits.put(0, 1); // an audio packet; one mode takes no bits
    bits.put(1, 1); // the floor is used
    bits.put(255, 8); // both points at the top of the range: a curve of 1.0
    bits.put(255, 8);
    // A two-bit entry is stored first bit first.
    let mut codeword = |bits: &mut BitWriter| {
        let entry = entries();
        bits.put(entry >> 1, 1);
        bits.put(entry & 1, 1);
        entry as usize
    };
    for pass in 0..2 {
        for (partition, &class) in classes.iter().enumerate() {
            if pass == 0 {
                bits.put(class, 1);
            }
            if class != 0 {
                continue;
            }
            let target = &mut spectrum[partition * 8..partition * 8 + 8];
            for word in 0..4 {
                let entry = codeword(&mut bits);
                let vector = if pass == 0 {
                    [
                        f64::from(BOOK_1[2 * entry]) / 512.0 - 3.0 / 512.0,
                        f64::from(BOOK_1[2 * entry + 1]) / 512.0 - 3.0 / 512.0,
                    ]
                } else {
                    let first = f64::from(BOOK_2[entry % 2]) / 512.0;
                    [first, f64::from(BOOK_2[entry / 2]) / 512.0 + first]
                };
                if kind == 0 {
                    // Type 0: the vector's elements are four apart.
                    target[word] += vector[0];
                    target[word + 4] += vector[1];
                } else {
                    // Types 1 and 2: the vectors follow one another.
                    target[2 * word] += vector[0];
                    target[2 * word + 1] += vector[1];
                }
            }
        }
    }
    (bits.bytes, spectrum)
}

/// The windowed inverse transform of one 64-sample block, straight from
/// its definition.
fn direct_block(spectrum: &[f64; 32]) -> [f64; 64] {
    use std::f64::consts::PI;
    std::array::from_fn(|t| {
        let sum: f64 = (0..32)
            .map(|k| spectrum[k] * (PI / 32.0 * (t as f64 + 0.5 + 16.0) * (k as f64 + 0.5)).cos())
            .sum();
        let window = (PI / 2.0 * ((t as f64 + 0.5) / 64.0 * PI).sin().powi(2)).sin();
        sum * window
    })
}

#[test]
fn vorbis_vector_g_handmade_stream_matches_the_definition() {
    for kind in 0..3 {
        let stream = handmade(&Handmade {
            residue_kind: kind,
            ..Handmade::default()
        });
        let mut state = 5u32;
        let mut entries = || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            state >> 16 & 3
        };
        let layouts = [
            [0, 0, 0, 0],
            [0, 1, 0, 0],
            [1, 0, 1, 0],
            [0, 0, 1, 1],
            [1, 1, 1, 1],
        ];
        let (packets, blocks): (Vec<Vec<u8>>, Vec<[f64; 64]>) = layouts
            .iter()
            .map(|&classes| {
                let (packet, spectrum) = handmade_packet(kind, classes, &mut entries);
                (packet, direct_block(&spectrum))
            })
            .unzip();
        let packets: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
        let mut bytes = stream.headers.clone();
        // 4 x 32 frames decode; the page keeps 120.
        bytes.extend(page(2, 4, 120, &packets));

        let mut reader = VorbisReader::new(&bytes).unwrap();
        assert_eq!(reader.info().channels, 1);
        assert_eq!(reader.info().rate, 8000);
        assert_eq!(reader.info().total_frames, Some(120));
        let samples = read_all(&mut reader, 64).unwrap();
        assert_eq!(samples.len(), 120);
        let mut loudest = 0;
        for (index, &sample) in samples.iter().enumerate() {
            let (block, t) = (index / 32, index % 32);
            let value = blocks[block][32 + t] + blocks[block + 1][t];
            let wanted = (value * 32767.0).round().clamp(-32768.0, 32767.0) as i32;
            assert!(
                (i32::from(sample) - wanted).abs() <= 1,
                "residue type {kind}, frame {index}: {sample} for {wanted}"
            );
            loudest = loudest.max(wanted.abs());
        }
        assert!(loudest > 2000, "the vector is not silence: {loudest}");
        // Resampled from 8,000 Hz: ceil(120 x 22050 / 8000) frames.
        assert_eq!(decode_to_mixer(&bytes, 1).unwrap().len(), 331);

        // Every bit of the setup header and of the audio page changed in
        // turn, checksums made good: errors or sound, never a panic.
        let all = pages(&bytes);
        for &(at, length) in &all[1..] {
            for bit in (at + 27) * 8..(at + length) * 8 {
                let mut changed = bytes.clone();
                changed[bit / 8] ^= 1 << (bit % 8);
                reseal(&mut changed, (at, length));
                let _ = decode_to_mixer(&changed, 2);
            }
        }
    }
}

#[test]
fn vorbis_setup_refusals() {
    let refused = |parameters: Handmade| {
        let stream = handmade(&parameters);
        VorbisReader::new(&stream.headers).err()
    };
    assert_eq!(refused(Handmade::default()), None);
    // Floor type 0 is not decoded in this revision.
    assert_eq!(
        refused(Handmade {
            floor_kind: 0,
            ..Handmade::default()
        }),
        Some(OggError::Unsupported("floor type 0"))
    );
    assert_eq!(
        refused(Handmade {
            floor_kind: 2,
            ..Handmade::default()
        }),
        Some(OggError::Header("floor type above 1"))
    );
    assert_eq!(
        refused(Handmade {
            residue_kind: 3,
            ..Handmade::default()
        }),
        Some(OggError::Header("residue type above 2"))
    );
    // Codeword lengths that ask for more codewords than exist, or leave
    // some unused.
    assert_eq!(
        refused(Handmade {
            class_lengths: vec![1, 1, 1],
            ..Handmade::default()
        }),
        Some(OggError::Header("codebook lengths leave no free codeword"))
    );
    assert_eq!(
        refused(Handmade {
            class_lengths: vec![1, 2],
            ..Handmade::default()
        }),
        Some(OggError::Header(
            "codebook lengths do not fill the code tree"
        ))
    );
    assert_eq!(
        refused(Handmade {
            class_lengths: vec![1, 2, 2, 3],
            ..Handmade::default()
        }),
        Some(OggError::Header("codebook lengths leave no free codeword"))
    );
    // Lengths that fill the tree in any order, and a deeper tree.
    assert_eq!(
        refused(Handmade {
            class_lengths: vec![2, 3, 2, 3, 2],
            ..Handmade::default()
        }),
        None
    );
    assert_eq!(
        refused(Handmade {
            class_lengths: vec![1, 2, 3, 4, 5, 6, 7, 8, 8],
            ..Handmade::default()
        }),
        None
    );
    // A class book of one entry cannot spell two classes.
    assert_eq!(
        refused(Handmade {
            class_lengths: vec![1],
            ..Handmade::default()
        }),
        Some(OggError::Header("residue classbook has too few entries"))
    );
    // An ordered list may declare millions of entries in a few bytes.
    assert_eq!(
        refused(Handmade {
            ordered_entries: Some((1 << 20) + 1),
            ..Handmade::default()
        }),
        Some(OggError::Unsupported("more than 1048576 codebook entries"))
    );
    assert_eq!(
        refused(Handmade {
            ordered_entries: Some(1 << 20),
            ..Handmade::default()
        }),
        Some(OggError::Header(
            "codebook lengths do not fill the code tree"
        ))
    );
    assert_eq!(
        refused(Handmade {
            time_transform: 1,
            ..Handmade::default()
        }),
        Some(OggError::Header("time-domain transform is not 0"))
    );
    assert_eq!(
        refused(Handmade {
            mapping_kind: 1,
            ..Handmade::default()
        }),
        Some(OggError::Header("mapping type is not 0"))
    );
    assert_eq!(
        refused(Handmade {
            mode_mapping: 1,
            ..Handmade::default()
        }),
        Some(OggError::Header("mode names a mapping that does not exist"))
    );
    assert_eq!(
        refused(Handmade {
            setup_framing: 0,
            ..Handmade::default()
        }),
        Some(OggError::Header("setup header framing bit unset"))
    );
    // A setup header cut short at every byte.
    let stream = handmade(&Handmade::default());
    let (at, length) = pages(&stream.headers)[1];
    let body = &stream.headers[at + 28 + 1..at + length];
    let (comment, setup) = body.split_at(16);
    for cut in 0..setup.len() {
        let bytes = [
            &stream.headers[..at],
            &page(1, 0, 0, &[comment, &setup[..cut]]),
        ]
        .concat();
        assert!(
            matches!(VorbisReader::new(&bytes), Err(OggError::Header(_))),
            "setup header cut to {cut} bytes"
        );
    }
}

#[test]
fn vorbis_packet_errors_name_the_packet() {
    let stream = handmade(&Handmade::default());
    let (good, _) = handmade_packet(0, [0, 1, 0, 1], || 2);
    // A packet of no bytes has no mode header. Packets 0-2 are the headers.
    let mut bytes = stream.headers.clone();
    bytes.extend(page(2, 4, 64, &[&good, &good, &[]]));
    let mut reader = VorbisReader::new(&bytes).unwrap();
    assert_eq!(reader.info().total_frames, None);
    let mut buffer = [0i16; 256];
    assert_eq!(reader.read(&mut buffer), Ok(32));
    let error = OggError::Packet {
        packet: 5,
        reason: "the packet ends inside its mode header",
    };
    assert_eq!(reader.read(&mut buffer), Err(error.clone()));
    assert_eq!(reader.seek(40), Err(error.clone()));
    assert_eq!(reader.read(&mut buffer), Err(error.clone()));
    // A seek before the damage still works.
    reader.seek(8).unwrap();
    assert_eq!(reader.read(&mut buffer), Ok(24));
    assert_eq!(decode_to_mixer(&bytes, 1), Err(error));

    // A packet whose first bit is set is not audio: it is passed over.
    let mut bytes = stream.headers.clone();
    bytes.extend(page(2, 4, 64, &[&good, &[1], &good, &good]));
    assert_eq!(decode(&bytes).len(), 64);
    // A packet that ends in its floor is silence; one that ends in its
    // residue keeps what it had.
    let mut bytes = stream.headers.clone();
    bytes.extend(page(2, 4, 96, &[&good, &good[..1], &good[..5], &good]));
    let samples = decode(&bytes);
    assert_eq!(samples.len(), 96);
    assert!(samples[32..64].iter().any(|&sample| sample != 0));
}

// --- Revision 4: chained streams ---------------------------------------------

/// Every page of `bytes` given serial `serial`.
fn with_serial(mut bytes: Vec<u8>, serial: u32) -> Vec<u8> {
    for page in pages(&bytes) {
        bytes[page.0 + 14..page.0 + 18].copy_from_slice(&serial.to_le_bytes());
        reseal(&mut bytes, page);
    }
    bytes
}

/// Reads `bytes` to its end in chunks of `chunk` samples, and every frame
/// before an error with that error.
fn read_until_error(bytes: &[u8], chunk: usize) -> (Vec<i16>, Option<OggError>) {
    let mut reader = VorbisReader::new(bytes).unwrap();
    let channels = usize::from(reader.info().channels);
    let mut buffer = vec![0i16; chunk];
    let mut out = Vec::new();
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return (out, None),
            Ok(frames) => out.extend_from_slice(&buffer[..frames * channels]),
            Err(error) => return (out, Some(error)),
        }
    }
}

/// Checks a chain of `streams` against their separate decodes: the samples
/// in file order with no gap and no overlap, the total length, reads in
/// any chunks, the mixer path as one signal, and exact seeks.
fn assert_chain(streams: &[Vec<u8>]) {
    let bytes = fixtures::chain(streams);
    let separate: Vec<Vec<i16>> = streams.iter().map(|stream| decode(stream)).collect();
    let expected = separate.concat();
    let first = VorbisReader::new(&streams[0]).unwrap().info().clone();
    let channels = usize::from(first.channels);
    let total = (expected.len() / channels) as u64;

    let reader = VorbisReader::new(&bytes).unwrap();
    assert_eq!(reader.info().total_frames, Some(total));
    assert_eq!(
        (reader.info().channels, reader.info().rate),
        (first.channels, first.rate)
    );
    for chunk in [2, 7 * channels, 1000, 100_000] {
        assert_eq!(
            read_all(&mut VorbisReader::new(&bytes).unwrap(), chunk).unwrap(),
            expected,
            "chunk {chunk}"
        );
    }

    // The mixer path resamples the chain as one signal; at the mixer rate
    // that is the separate mixer decodes end to end.
    for channels_out in [1u8, 2] {
        let mixed = decode_to_mixer(&bytes, channels_out).unwrap();
        assert_eq!(
            mixed,
            resample_to_mixer(&expected, first.channels, first.rate, channels_out)
        );
        let stream = MixerStream::new(&bytes, channels_out).unwrap();
        assert_eq!(
            stream.total_frames(),
            Some((mixed.len() / usize::from(channels_out)) as u64)
        );
        if first.rate == 22050 {
            let parts: Vec<Vec<i16>> = streams
                .iter()
                .map(|stream| decode_to_mixer(stream, channels_out).unwrap())
                .collect();
            assert_eq!(mixed, parts.concat());
        }
    }

    // Seeks land exactly, across every boundary between streams.
    let mut reader = VorbisReader::new(&bytes).unwrap();
    let mut targets = vec![0, 1, total - 1, total, total + 9];
    let mut boundary = 0;
    for part in &separate {
        boundary += (part.len() / channels) as u64;
        targets.extend([boundary.saturating_sub(1), boundary, boundary + 1]);
    }
    targets.extend((0..total).step_by(1009));
    for frame in targets {
        reader.seek(frame).unwrap();
        let rest = read_all(&mut reader, 333 * channels).unwrap();
        let from = frame.min(total) as usize * channels;
        assert_eq!(rest, expected[from..], "after seek({frame})");
    }
}

#[test]
fn spec010_rev4_chain_of_two_decodes_to_the_separate_decodes_end_to_end() {
    let a = fixtures::tone_mono_22050();
    // A with itself repeats the serial, as a byte-for-byte join of one
    // clip does; with a new serial it is a chain as RFC 3533 writes one.
    assert_chain(&[a.clone(), a.clone()]);
    assert_chain(&[a.clone(), with_serial(a.clone(), 0x1234_5678)]);
    assert_chain(&[fixtures::speech_tone(), fixtures::click_tone()]);
    assert_chain(&[fixtures::loop_stream(), a.clone()]);
    // Another shared format: 44,100 Hz, and stereo.
    assert_chain(&[fixtures::tone_mono_44100(), fixtures::tone_mono_44100()]);
    assert_chain(&[fixtures::tone_stereo_left(), fixtures::tone_stereo_left()]);
    // The separate decodes are the pinned ones.
    let samples = decode(&fixtures::chain(&[a.clone(), a]));
    assert_eq!(samples.len(), 4410);
    assert_eq!(fingerprint(&samples[..2205]), GOLDEN_A);
    assert_eq!(fingerprint(&samples[2205..]), GOLDEN_A);
}

#[test]
fn spec010_rev4_chain_of_three_decodes_the_same_way() {
    assert_chain(&[
        fixtures::tone_mono_22050(),
        fixtures::speech_tone(),
        fixtures::click_tone(),
    ]);
    let a = fixtures::tone_mono_22050();
    assert_chain(&[a.clone(), a.clone(), a]);
}

#[test]
fn spec010_rev4_a_chain_that_changes_format_is_refused() {
    let refused = Err(OggError::Unsupported("chain changes format"));
    let a = fixtures::tone_mono_22050();
    for streams in [
        // Another sample rate, then another channel count.
        vec![a.clone(), fixtures::tone_mono_44100()],
        vec![fixtures::tone_mono_44100(), a.clone()],
        vec![a.clone(), fixtures::tone_stereo_left()],
        // The change in the third stream refuses the whole file too.
        vec![
            a.clone(),
            fixtures::speech_tone(),
            fixtures::tone_mono_44100(),
        ],
    ] {
        let bytes = fixtures::chain(&streams);
        assert_eq!(VorbisReader::new(&bytes).err(), refused.clone().err());
        assert_eq!(MixerStream::new(&bytes, 2).err(), refused.clone().err());
        assert_eq!(decode_to_mixer(&bytes, 1), refused);
    }
}

#[test]
fn spec010_rev4_a_single_stream_is_unchanged() {
    // The same samples (the pinned goldens) and the same errors.
    for (bytes, golden) in [
        (fixtures::tone_mono_22050(), GOLDEN_A),
        (fixtures::tone_mono_44100(), GOLDEN_B),
        (fixtures::tone_stereo_left(), GOLDEN_C),
        (fixtures::loop_stream(), GOLDEN_D),
        (fixtures::speech_tone(), GOLDEN_SPEECH),
        (fixtures::click_tone(), GOLDEN_CLICK),
    ] {
        assert_eq!(fingerprint(&decode(&bytes)), golden);
        let mut junk = bytes.clone();
        junk.extend_from_slice(b"tail");
        assert_eq!(
            decode_to_mixer(&junk, 1),
            Err(OggError::Page {
                offset: bytes.len() as u64,
                reason: "data after the end-of-stream page"
            })
        );
    }
    // A second beginning inside the stream is still multiplexing.
    let valid = fixtures::loop_stream();
    let last = pages(&valid)[3];
    let mut serial = valid.clone();
    serial[last.0 + 14] ^= 0xFF;
    serial[last.0 + 5] |= 2;
    reseal(&mut serial, last);
    assert_eq!(
        decode_to_mixer(&serial, 1),
        Err(OggError::Unsupported("multiplexed or chained streams"))
    );
}

#[test]
fn spec010_rev4_multiplexed_and_unterminated_joins_stay_refused() {
    let a = fixtures::tone_mono_22050();
    // The first stream's last page is not flagged last: the next stream's
    // beginning is inside it, which is multiplexing as before.
    let mut open = a.clone();
    let last = *pages(&open).last().unwrap();
    open[last.0 + 5] &= !4;
    reseal(&mut open, last);
    let other = with_serial(a.clone(), 0x0BAD_CAFE);
    assert_eq!(
        decode_to_mixer(&fixtures::chain(&[open.clone(), other]), 1),
        Err(OggError::Unsupported("multiplexed or chained streams"))
    );
    // With the same serial it is a second beginning of one stream.
    let joined = fixtures::chain(&[open, a.clone()]);
    assert_eq!(
        decode_to_mixer(&joined, 1),
        Err(OggError::Page {
            offset: a.len() as u64,
            reason: "a second beginning-of-stream page"
        })
    );
    // Bytes between the streams that are not a page stay an error at their
    // offset, after the first stream has played.
    let gap = [a.clone(), b"junk".to_vec(), a.clone()].concat();
    let error = OggError::Page {
        offset: a.len() as u64,
        reason: "data after the end-of-stream page",
    };
    assert_eq!(decode_to_mixer(&gap, 1), Err(error.clone()));
    assert_eq!(VorbisReader::new(&gap).unwrap().info().total_frames, None);
    assert_eq!(read_until_error(&gap, 512), (decode(&a), Some(error)));
    // A second stream that does not begin with a beginning-of-stream page.
    let headless = fixtures::chain(&[a.clone(), a[pages(&a)[1].0..].to_vec()]);
    assert_eq!(
        read_until_error(&headless, 512),
        (
            decode(&a),
            Some(OggError::Page {
                offset: a.len() as u64,
                reason: "the first page is not a beginning-of-stream page"
            })
        )
    );
    // Unsupported in a later stream refuses the file: three channels.
    let mut three = a.clone();
    three[39] = 3;
    reseal(&mut three, pages(&a)[0]);
    assert_eq!(
        decode_to_mixer(&fixtures::chain(&[a.clone(), three]), 1),
        Err(OggError::Unsupported("more than two channels"))
    );
}

#[test]
fn spec010_rev4_a_truncated_last_stream_plays_what_is_complete() {
    let a = fixtures::tone_mono_22050();
    let speech = fixtures::speech_tone();
    let first = decode(&a);
    let second = decode(&speech);
    let bytes = fixtures::chain(&[a.clone(), speech.clone()]);
    let boundaries: Vec<usize> = pages(&speech)
        .iter()
        .map(|&(at, length)| a.len() + at + length)
        .collect();
    let headers_end = a.len() + pages(&speech)[2].0;
    for length in a.len()..=bytes.len() {
        let cut = &bytes[..length];
        let (samples, error) = read_until_error(cut, 1000);
        assert_eq!(samples[..first.len()], first[..], "{length} bytes");
        let rest = &samples[first.len()..];
        assert_eq!(rest[..], second[..rest.len()], "{length} bytes");
        let whole = length == a.len() || length == bytes.len();
        // Cut at a page boundary past the headers, the second stream simply
        // ends at the end of the input, as a single stream does.
        let clean = whole || (length >= headers_end && boundaries.contains(&length));
        assert_eq!(error.is_none(), clean, "{length} bytes: {error:?}");
        assert_eq!(decode_to_mixer(cut, 1).is_ok(), clean, "{length} bytes");
        let total = VorbisReader::new(cut).unwrap().info().total_frames;
        if clean {
            assert_eq!(total, Some((samples.len()) as u64), "{length} bytes");
        } else {
            assert_eq!(total, None, "{length} bytes");
        }
    }
    // The last page cut by a byte: the first stream, the second up to the
    // page before (vector D's 22,016 frames), then the page reported at its
    // offset in the file.
    let d = fixtures::loop_stream();
    let bytes = fixtures::chain(&[a.clone(), d.clone()]);
    let last = *pages(&d).last().unwrap();
    let (samples, error) = read_until_error(&bytes[..bytes.len() - 1], 4096);
    assert_eq!(
        error,
        Some(OggError::Page {
            offset: (a.len() + last.0) as u64,
            reason: "the page body runs past the input"
        })
    );
    assert_eq!(samples, [&first[..], &decode(&d)[..22016]].concat());
    // The capture pattern cut short is the next stream's truncated header.
    assert_eq!(
        read_until_error(&bytes[..a.len() + 3], 64).1,
        Some(OggError::Page {
            offset: a.len() as u64,
            reason: "truncated page header"
        })
    );
}

#[test]
fn spec010_rev4_damage_in_a_later_stream_plays_up_to_it() {
    let a = fixtures::tone_mono_22050();
    let d = fixtures::loop_stream();
    let mut bytes = fixtures::chain(&[a.clone(), d.clone()]);
    let last = a.len() + pages(&d)[3].0;
    bytes[last + 30] ^= 0x40;
    let mut reader = VorbisReader::new(&bytes).unwrap();
    assert_eq!(reader.info().total_frames, None);
    let error = OggError::Page {
        offset: last as u64,
        reason: "checksum mismatch",
    };
    let (samples, reported) = read_until_error(&bytes, 3000);
    // A's 2,205 frames and the 22,016 of D's page before the damage.
    assert_eq!(samples.len(), 2205 + 22016);
    assert_eq!(samples[..2205], decode(&a)[..]);
    assert_eq!(samples[2205..], decode(&d)[..22016]);
    assert_eq!(reported, Some(error.clone()));
    assert_eq!(decode_to_mixer(&bytes, 1), Err(error.clone()));
    // A seek before the damage works; one past it reports it.
    reader.seek(2205 + 100).unwrap();
    let mut buffer = vec![0i16; 64];
    assert_eq!(reader.read(&mut buffer), Ok(64));
    assert_eq!(buffer[..], decode(&d)[100..164]);
    assert_eq!(reader.seek(2205 + 22030), Err(error));
}

#[test]
fn spec010_rev4_loop_comments_come_from_the_first_stream() {
    let a = fixtures::tone_mono_22050();
    let d = fixtures::loop_stream();
    // Vector D first: its LOOPSTART and LOOPLENGTH are positions in the
    // chain, checked against the chain's length.
    let d_first = fixtures::chain(&[d.clone(), a.clone()]);
    let reader = VorbisReader::new(&d_first).unwrap();
    assert_eq!(reader.info().total_frames, Some(22050 + 2205));
    assert_eq!(
        (reader.info().loop_start, reader.info().loop_length),
        (Some(11025), Some(5512))
    );
    assert_eq!(
        reader.loop_points(),
        Ok(Some(LoopPoints {
            start: 11025,
            end: 16537
        }))
    );
    assert_eq!(reader.comments(), VorbisReader::new(&d).unwrap().comments());
    // A later stream's comments are not read.
    let a_first = fixtures::chain(&[a.clone(), d]);
    let reader = VorbisReader::new(&a_first).unwrap();
    assert_eq!(reader.loop_points(), Ok(None));
    assert_eq!(reader.comments(), VorbisReader::new(&a).unwrap().comments());
}

#[test]
fn spec010_rev4_speech_length_is_the_whole_chain() {
    // A narrated line of three clips: speech and lip-sync without a `.lip`
    // run for the whole decoded length, which is every clip's length.
    let speech = fixtures::speech_tone();
    let line = fixtures::chain(&[speech.clone(), speech.clone(), speech]);
    let reader = VorbisReader::new(&line).unwrap();
    assert_eq!(reader.info().total_frames, Some(3 * 11025));
    assert_eq!(
        MixerStream::new(&line, 1).unwrap().total_frames(),
        Some(mixer_frames(3 * 11025, 22050))
    );
    assert_eq!(decode_to_mixer(&line, 1).unwrap().len(), 3 * 11025);
}
