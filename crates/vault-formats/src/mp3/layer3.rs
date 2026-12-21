//! One frame's Layer III decoding: the bit reservoir, Huffman decoding,
//! requantisation, stereo processing, reordering and alias reduction, then
//! the filterbanks of [`super::synth`].
use super::bits::Bits;
use super::frames::{Header, Mode};
use super::huffman::{Pair, Trees};
use super::side::{self, Granule, Scalefactors, SideInfo};
use super::synth::ChannelSynth;
use super::tables::{Bands, MAX_VALUE, PRETAB, Tables, bands_for, pow2_quarter, tables};

/// Main data kept for the bit reservoir: more than `main_data_begin` can
/// reach back (511 bytes) plus the largest frame.
const RESERVOIR_BYTES: usize = 4096;

/// The decoder state that runs from frame to frame.
pub(super) struct Decoder {
    trees: Trees,
    reservoir: Vec<u8>,
    synth: [ChannelSynth; 2],
    factors: [Scalefactors; 2],
}

/// Spectral lines of one frame: `[granule][channel]`.
type Lines = [[[f32; 576]; 2]; 2];

impl Decoder {
    pub(super) fn new() -> Self {
        Self {
            trees: Trees::new(),
            reservoir: Vec::new(),
            synth: [ChannelSynth::default(), ChannelSynth::default()],
            factors: [Scalefactors::default(); 2],
        }
    }

    /// Back to the state before the first frame.
    pub(super) fn reset(&mut self) {
        self.reservoir.clear();
        self.synth = [ChannelSynth::default(), ChannelSynth::default()];
        self.factors = [Scalefactors::default(); 2];
    }

    /// Decodes one frame (`bytes` is the whole frame) and appends its
    /// `samples() x channels()` interleaved output samples. A frame that
    /// cannot be decoded is played as one whose spectral lines are all
    /// zero, and `false` is returned.
    pub(super) fn frame(
        &mut self,
        bytes: &[u8],
        header: &Header,
        after_gap: bool,
        out: &mut Vec<i16>,
    ) -> bool {
        if after_gap {
            self.reservoir.clear();
        }
        let mut lines: Box<Lines> = Box::new([[[0.0; 576]; 2]; 2]);
        let mut kinds = [[(0u8, false); 2]; 2];
        let decoded = self.spectra(bytes, header, &mut lines, &mut kinds);
        if decoded.is_err() {
            *lines = [[[0.0; 576]; 2]; 2];
            kinds = [[(0, false); 2]; 2];
        }
        let tables = tables();
        let channels = header.channels();
        let mut pcm = [[0f32; 576]; 2];
        for granule in 0..header.granules() {
            for channel in 0..channels {
                let (block_type, mixed) = kinds[granule][channel];
                self.synth[channel].granule(
                    tables,
                    &lines[granule][channel],
                    block_type,
                    mixed,
                    &mut pcm[channel],
                );
            }
            for index in 0..576 {
                for samples in pcm.iter().take(channels) {
                    out.push(to_i16(samples[index]));
                }
            }
        }
        decoded.is_ok()
    }

    fn spectra(
        &mut self,
        bytes: &[u8],
        header: &Header,
        lines: &mut Lines,
        kinds: &mut [[(u8, bool); 2]; 2],
    ) -> Result<(), &'static str> {
        let side_at = header.side_offset();
        let main_at = side_at + header.side_bytes();
        let side_bytes = bytes.get(side_at..main_at);
        // The frame's main data joins the reservoir whatever else fails.
        let before = self.reservoir.len();
        self.reservoir
            .extend_from_slice(bytes.get(main_at..).unwrap_or(&[]));
        let outcome = (|| {
            let side_bytes = side_bytes.ok_or("frame shorter than its side information")?;
            if header.protected {
                let stored = u16::from_be_bytes([bytes[4], bytes[5]]);
                if crc16(&[&bytes[2..4], side_bytes]) != stored {
                    return Err("CRC mismatch");
                }
            }
            let side = side::parse(header, side_bytes)?;
            let start = before
                .checked_sub(side.main_data_begin)
                .ok_or("bit reservoir underflow")?;
            let Self {
                trees,
                reservoir,
                factors,
                ..
            } = self;
            decode_main(
                trees,
                factors,
                header,
                &side,
                &reservoir[start..],
                lines,
                kinds,
            )
        })();
        if self.reservoir.len() > RESERVOIR_BYTES {
            let excess = self.reservoir.len() - RESERVOIR_BYTES;
            self.reservoir.drain(..excess);
        }
        outcome
    }
}

/// CRC-16 with the polynomial `x^16 + x^15 + x^2 + 1`, initial value
/// 0xFFFF, most significant bit first.
fn crc16(parts: &[&[u8]]) -> u16 {
    let mut crc = 0xFFFFu16;
    for byte in parts.iter().flat_map(|part| part.iter()) {
        for bit in (0..8).rev() {
            let top = (crc >> 15) & 1;
            crc <<= 1;
            if top ^ u16::from((byte >> bit) & 1) == 1 {
                crc ^= 0x8005;
            }
        }
    }
    crc
}

fn to_i16(sample: f32) -> i16 {
    (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

/// Decodes the granules of one frame from its main data.
fn decode_main(
    trees: &Trees,
    factors: &mut [Scalefactors; 2],
    header: &Header,
    side: &SideInfo,
    main: &[u8],
    lines: &mut Lines,
    kinds: &mut [[(u8, bool); 2]; 2],
) -> Result<(), &'static str> {
    let tables = tables();
    let mpeg1 = header.mpeg1();
    let bands = bands_for(mpeg1, header.rate_index);
    let channels = header.channels();
    let joint = header.mode == Mode::Joint;
    let intensity = joint && header.mode_extension & 1 != 0;
    let mut position = 0usize;
    let available = main.len().saturating_mul(8);
    for granule in 0..header.granules() {
        for channel in 0..channels {
            let entry = &side.granules[granule][channel];
            let end = position
                .checked_add(entry.part2_3_length)
                .filter(|end| *end <= available)
                .ok_or("main data overruns the frame")?;
            let mut bits = Bits::at(main, position);
            let preflag = if mpeg1 {
                side::read_mpeg1(
                    &mut bits,
                    entry,
                    side.scfsi[channel],
                    granule == 1,
                    &mut factors[channel],
                );
                entry.preflag
            } else {
                side::read_mpeg2(
                    &mut bits,
                    entry,
                    intensity && channel == 1,
                    &mut factors[channel],
                )
            };
            if bits.position() > end {
                return Err("scale factors overrun the granule");
            }
            let mut values = [0i32; 576];
            let count = huffman(trees, &mut bits, entry, end, &mut values)?;
            requantize(
                tables,
                bands,
                entry,
                preflag,
                &factors[channel],
                &values[..count],
                mpeg1,
                &mut lines[granule][channel],
            );
            kinds[granule][channel] = if entry.block_type == 2 {
                (2, entry.mixed)
            } else {
                (entry.block_type, false)
            };
            position = end;
        }
        if channels == 2 && joint {
            stereo(
                tables,
                header,
                bands,
                &side.granules[granule],
                &factors[1],
                &mut lines[granule],
            );
        }
        for channel in 0..channels {
            let entry = &side.granules[granule][channel];
            let lines = &mut lines[granule][channel];
            if entry.block_type == 2 {
                reorder(bands, entry.mixed, lines);
            }
            alias_reduce(tables, entry, lines);
        }
    }
    Ok(())
}

/// Decodes the big values and the count1 quadruples into `values`, and
/// returns how many lines were decoded (the rest are zero).
fn huffman(
    trees: &Trees,
    bits: &mut Bits,
    granule: &Granule,
    end: usize,
    values: &mut [i32; 576],
) -> Result<usize, &'static str> {
    let big = granule.big_values * 2;
    let region1 = granule.region1_start.min(big);
    let region2 = granule.region2_start.clamp(region1, big);
    let mut index = 0;
    while index < big {
        let region = if index < region1 {
            0
        } else if index < region2 {
            1
        } else {
            2
        };
        let pair = trees
            .pair(granule.table_select[region])
            .ok_or("Huffman table 4 or 14")?;
        if let Pair::Coded {
            tree,
            width,
            linbits,
        } = pair
        {
            let value = tree.decode(bits).ok_or("invalid Huffman code")?;
            let mut x = (value / width) as i32;
            let mut y = (value % width) as i32;
            if linbits > 0 && x == 15 {
                x += bits.read(linbits) as i32;
            }
            if x != 0 && bits.bit() {
                x = -x;
            }
            if linbits > 0 && y == 15 {
                y += bits.read(linbits) as i32;
            }
            if y != 0 && bits.bit() {
                y = -y;
            }
            values[index] = x;
            values[index + 1] = y;
        }
        if bits.position() > end {
            return Err("Huffman data overruns the granule");
        }
        index += 2;
    }
    while index + 4 <= 576 && bits.position() < end {
        let quad = if granule.count1_table_b {
            (bits.read(4) ^ 15) as usize
        } else {
            trees.quad_a.decode(bits).ok_or("invalid Huffman code")?
        };
        let mut quadruple = [0i32; 4];
        for (shift, value) in quadruple.iter_mut().enumerate() {
            if (quad >> (3 - shift)) & 1 == 1 {
                *value = if bits.bit() { -1 } else { 1 };
            }
        }
        if bits.position() > end {
            // The quadruple that runs past the granule is not part of it.
            break;
        }
        values[index..index + 4].copy_from_slice(&quadruple);
        index += 4;
    }
    Ok(index)
}

/// `values[i]` requantised into `out[i]`: `sign x |v|^(4/3) x 2^(e/4)`.
#[allow(clippy::too_many_arguments)]
fn requantize(
    tables: &Tables,
    bands: &Bands,
    granule: &Granule,
    preflag: bool,
    factors: &Scalefactors,
    values: &[i32],
    mpeg1: bool,
    out: &mut [f32; 576],
) {
    *out = [0.0; 576];
    let multiplier = if granule.scalefac_scale { 4 } else { 2 };
    let gain = granule.global_gain - 210;
    let mut fill = |from: usize, to: usize, exponent: i32| {
        let scale = pow2_quarter(tables, exponent);
        for index in from..to.min(values.len()) {
            let value = values[index];
            if value != 0 {
                let magnitude = (value.unsigned_abs() as usize).min(MAX_VALUE);
                let sample = tables.pow43[magnitude] * scale;
                out[index] = if value < 0 { -sample } else { sample };
            }
        }
    };
    let long_exponent = |band: usize| {
        let pre = if preflag { i32::from(PRETAB[band]) } else { 0 };
        gain - multiplier * (i32::from(factors.long[band]) + pre)
    };
    if granule.block_type != 2 {
        for band in 0..22 {
            fill(
                usize::from(bands.long[band]),
                usize::from(bands.long[band + 1]),
                long_exponent(band),
            );
        }
        return;
    }
    let mut first = 0;
    if granule.mixed {
        let switch = if mpeg1 { 8 } else { 6 };
        for band in 0..switch {
            fill(
                usize::from(bands.long[band]),
                usize::from(bands.long[band + 1]),
                long_exponent(band),
            );
        }
        first = 3;
    }
    for band in first..13 {
        let start = 3 * usize::from(bands.short[band]);
        let width = usize::from(bands.short[band + 1] - bands.short[band]);
        for window in 0..3 {
            let exponent = gain
                - 8 * granule.subblock_gain[window]
                - multiplier * i32::from(factors.short[band][window]);
            let from = start + window * width;
            fill(from, from + width, exponent);
        }
    }
}

/// A scale factor band in the pre-reordering layout: its lines, and its
/// long band or short band and window.
#[derive(Clone, Copy)]
struct Band {
    from: usize,
    to: usize,
    long: Option<usize>,
    short: Option<(usize, usize)>,
}

fn layout(bands: &Bands, granule: &Granule, mpeg1: bool) -> Vec<Band> {
    let mut list = Vec::with_capacity(40);
    let long = |list: &mut Vec<Band>, count: usize| {
        for band in 0..count {
            list.push(Band {
                from: usize::from(bands.long[band]),
                to: usize::from(bands.long[band + 1]),
                long: Some(band),
                short: None,
            });
        }
    };
    if granule.block_type != 2 {
        long(&mut list, 22);
        return list;
    }
    let mut first = 0;
    if granule.mixed {
        long(&mut list, if mpeg1 { 8 } else { 6 });
        first = 3;
    }
    for band in first..13 {
        let start = 3 * usize::from(bands.short[band]);
        let width = usize::from(bands.short[band + 1] - bands.short[band]);
        for window in 0..3 {
            list.push(Band {
                from: start + window * width,
                to: start + (window + 1) * width,
                long: None,
                short: Some((band, window)),
            });
        }
    }
    list
}

/// Mid/side and intensity stereo of one granule (ISO/IEC 11172-3 and, for
/// the intensity positions of MPEG-2, 13818-3).
fn stereo(
    tables: &Tables,
    header: &Header,
    bands: &Bands,
    granules: &[Granule; 2],
    right: &Scalefactors,
    lines: &mut [[f32; 576]; 2],
) {
    let mid_side = header.mode_extension & 2 != 0;
    let intensity = header.mode_extension & 1 != 0;
    let ms = |lines: &mut [[f32; 576]; 2], from: usize, to: usize| {
        if mid_side {
            for index in from..to {
                let (mid, side) = (lines[0][index], lines[1][index]);
                lines[0][index] = (mid + side) * std::f32::consts::FRAC_1_SQRT_2;
                lines[1][index] = (mid - side) * std::f32::consts::FRAC_1_SQRT_2;
            }
        }
    };
    if !intensity {
        ms(lines, 0, 576);
        return;
    }
    let granule = &granules[1];
    let list = layout(bands, granule, header.mpeg1());
    let zero = |band: &Band| lines[1][band.from..band.to].iter().all(|v| *v == 0.0);
    // A band is intensity-coded when it and every band above it in its
    // window hold only zero right-channel lines.
    let mut coded = vec![false; list.len()];
    let mut all_short_zero = true;
    for window in 0..3 {
        for (index, band) in list.iter().enumerate().rev() {
            if band.short.is_some_and(|(_, w)| w == window) {
                if !zero(band) {
                    all_short_zero = false;
                    break;
                }
                coded[index] = true;
            }
        }
    }
    if granule.block_type != 2 || all_short_zero {
        for (index, band) in list.iter().enumerate().rev() {
            if band.long.is_some() {
                if !zero(band) {
                    break;
                }
                coded[index] = true;
            }
        }
    }
    let scale_half = granule.scalefac_compress & 1 == 1;
    for (band, coded) in list.iter().zip(coded) {
        let (position, limit) = match (band.long, band.short) {
            (Some(long), _) => (right.long[long.min(20)], right.long_limit[long]),
            (_, Some((short, window))) => {
                (right.short[short.min(11)][window], right.short_limit[short])
            }
            _ => (0, 0),
        };
        let factors = if !coded {
            None
        } else if header.mpeg1() {
            (position < 7).then(|| tables.intensity[usize::from(position)])
        } else if position == limit {
            None
        } else {
            // MPEG-2: an odd position scales the left channel down, an
            // even one the right, by 2^(-1/4) or 2^(-1/2) per step.
            let step = (i32::from(position) + 1) / 2 * if scale_half { 2 } else { 1 };
            let factor = pow2_quarter(tables, -step);
            Some(if position % 2 == 1 {
                (factor, 1.0)
            } else {
                (1.0, factor)
            })
        };
        match factors {
            Some((left, right)) => {
                for index in band.from..band.to {
                    let value = lines[0][index];
                    lines[0][index] = value * left;
                    lines[1][index] = value * right;
                }
            }
            None => ms(lines, band.from, band.to),
        }
    }
}

/// Short-block lines from window-major order within each band to the
/// frequency-major order the IMDCT reads.
fn reorder(bands: &Bands, mixed: bool, lines: &mut [f32; 576]) {
    let source = *lines;
    for band in if mixed { 3 } else { 0 }..13 {
        let start = 3 * usize::from(bands.short[band]);
        let width = usize::from(bands.short[band + 1] - bands.short[band]);
        for window in 0..3 {
            for line in 0..width {
                lines[start + 3 * line + window] = source[start + window * width + line];
            }
        }
    }
}

/// The butterflies between neighbouring subbands of long blocks (only
/// the first boundary of a mixed block; none for short blocks).
fn alias_reduce(tables: &Tables, granule: &Granule, lines: &mut [f32; 576]) {
    let boundaries = match (granule.block_type == 2, granule.mixed) {
        (false, _) => 31,
        (true, true) => 1,
        (true, false) => 0,
    };
    for subband in 1..=boundaries {
        for i in 0..8 {
            let low = 18 * subband - 1 - i;
            let high = 18 * subband + i;
            let (a, b) = (lines[low], lines[high]);
            lines[low] = a * tables.alias_cs[i] - b * tables.alias_ca[i];
            lines[high] = b * tables.alias_cs[i] + a * tables.alias_ca[i];
        }
    }
}
