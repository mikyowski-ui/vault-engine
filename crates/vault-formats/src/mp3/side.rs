//! Side information and scale factors.
use super::bits::Bits;
use super::frames::Header;

/// One granule of one channel.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Granule {
    pub(super) part2_3_length: usize,
    pub(super) big_values: usize,
    pub(super) global_gain: i32,
    pub(super) scalefac_compress: u32,
    /// 0 normal, 1 start, 2 short, 3 stop.
    pub(super) block_type: u8,
    pub(super) mixed: bool,
    pub(super) table_select: [u8; 3],
    pub(super) subblock_gain: [i32; 3],
    /// Where regions 1 and 2 start, in spectral lines (before clamping to
    /// the big values).
    pub(super) region1_start: usize,
    pub(super) region2_start: usize,
    pub(super) preflag: bool,
    pub(super) scalefac_scale: bool,
    pub(super) count1_table_b: bool,
}

/// A frame's side information.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SideInfo {
    pub(super) main_data_begin: usize,
    pub(super) scfsi: [[bool; 4]; 2],
    /// `[granule][channel]`.
    pub(super) granules: [[Granule; 2]; 2],
}

/// Reads the side information in `bytes` (exactly its length).
pub(super) fn parse(header: &Header, bytes: &[u8]) -> Result<SideInfo, &'static str> {
    let mut bits = Bits::new(bytes);
    let channels = header.channels();
    let mpeg1 = header.mpeg1();
    let bands = super::tables::bands_for(mpeg1, header.rate_index);
    let mut side = SideInfo {
        main_data_begin: bits.read(if mpeg1 { 9 } else { 8 }) as usize,
        ..SideInfo::default()
    };
    let private = match (mpeg1, channels) {
        (true, 1) => 5,
        (true, _) => 3,
        (false, 1) => 1,
        (false, _) => 2,
    };
    bits.read(private);
    if mpeg1 {
        for scfsi in side.scfsi.iter_mut().take(channels) {
            for flag in scfsi.iter_mut() {
                *flag = bits.bit();
            }
        }
    }
    for granule in side.granules.iter_mut().take(header.granules()) {
        for entry in granule.iter_mut().take(channels) {
            entry.part2_3_length = bits.read(12) as usize;
            entry.big_values = bits.read(9) as usize;
            if entry.big_values > 288 {
                return Err("big_values beyond 576 lines");
            }
            entry.global_gain = bits.read(8) as i32;
            entry.scalefac_compress = bits.read(if mpeg1 { 4 } else { 9 });
            if bits.bit() {
                entry.block_type = bits.read(2) as u8;
                if entry.block_type == 0 {
                    return Err("window switching with a normal block");
                }
                entry.mixed = bits.bit();
                for table in entry.table_select.iter_mut().take(2) {
                    *table = bits.read(5) as u8;
                }
                for gain in entry.subblock_gain.iter_mut() {
                    *gain = bits.read(3) as i32;
                }
                entry.region1_start = if entry.block_type == 2 {
                    36
                } else {
                    usize::from(bands.long[8])
                };
                entry.region2_start = 576;
            } else {
                for table in entry.table_select.iter_mut() {
                    *table = bits.read(5) as u8;
                }
                let region0 = bits.read(4) as usize;
                let region1 = bits.read(3) as usize;
                entry.region1_start = usize::from(bands.long[(region0 + 1).min(22)]);
                entry.region2_start = usize::from(bands.long[(region0 + region1 + 2).min(22)]);
            }
            if mpeg1 {
                entry.preflag = bits.bit();
            }
            entry.scalefac_scale = bits.bit();
            entry.count1_table_b = bits.bit();
        }
    }
    Ok(side)
}

/// One channel's scale factors, and for MPEG-2 intensity stereo the
/// illegal position of each band.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Scalefactors {
    pub(super) long: [u8; 22],
    pub(super) short: [[u8; 3]; 13],
    pub(super) long_limit: [u8; 22],
    pub(super) short_limit: [u8; 13],
}

const SLEN: [[u32; 16]; 2] = [
    [0, 0, 0, 0, 3, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4],
    [0, 1, 2, 3, 0, 1, 2, 3, 1, 2, 3, 1, 2, 3, 2, 3],
];

/// MPEG-1 scale factors of one granule. In the second granule a band group
/// whose `scfsi` flag is set keeps the first granule's values.
pub(super) fn read_mpeg1(
    bits: &mut Bits,
    granule: &Granule,
    scfsi: [bool; 4],
    second: bool,
    factors: &mut Scalefactors,
) {
    let index = granule.scalefac_compress as usize & 15;
    let (slen1, slen2) = (SLEN[0][index], SLEN[1][index]);
    if granule.block_type == 2 {
        let mut sfb = 0;
        if granule.mixed {
            for value in factors.long.iter_mut().take(8) {
                *value = bits.read(slen1) as u8;
            }
            sfb = 3;
        }
        for (band, row) in factors.short.iter_mut().enumerate().take(12).skip(sfb) {
            let length = if band < 6 { slen1 } else { slen2 };
            for value in row.iter_mut() {
                *value = bits.read(length) as u8;
            }
        }
        factors.short[12] = [0; 3];
        return;
    }
    const GROUPS: [(usize, usize); 4] = [(0, 6), (6, 11), (11, 16), (16, 21)];
    for (group, &(from, to)) in GROUPS.iter().enumerate() {
        if second && scfsi[group] {
            continue;
        }
        let length = if group < 2 { slen1 } else { slen2 };
        for value in &mut factors.long[from..to] {
            *value = bits.read(length) as u8;
        }
    }
    factors.long[21] = 0;
}

/// Bands per partition, by table and block kind (long, short, mixed).
const PARTITIONS: [[[usize; 4]; 3]; 6] = [
    [[6, 5, 5, 5], [9, 9, 9, 9], [6, 9, 9, 9]],
    [[6, 5, 7, 3], [9, 9, 12, 6], [6, 9, 12, 6]],
    [[11, 10, 0, 0], [18, 18, 0, 0], [15, 18, 0, 0]],
    [[7, 7, 7, 0], [12, 12, 12, 0], [6, 15, 12, 0]],
    [[6, 6, 6, 3], [12, 9, 9, 6], [6, 12, 9, 6]],
    [[8, 8, 5, 0], [15, 12, 9, 0], [6, 18, 9, 0]],
];

/// MPEG-2 scale factors (ISO/IEC 13818-3). `intensity_right` is the right
/// channel of a frame with intensity stereo on. Returns the preflag the
/// compress value implies.
pub(super) fn read_mpeg2(
    bits: &mut Bits,
    granule: &Granule,
    intensity_right: bool,
    factors: &mut Scalefactors,
) -> bool {
    let compress = granule.scalefac_compress;
    let (slen, table, preflag) = if intensity_right {
        let compress = compress >> 1;
        if compress < 180 {
            (
                [compress / 36, (compress % 36) / 6, compress % 6, 0],
                3,
                false,
            )
        } else if compress < 244 {
            let c = compress - 180;
            ([(c % 64) >> 4, (c % 16) >> 2, c % 4, 0], 4, false)
        } else {
            let c = compress - 244;
            ([c / 3, c % 3, 0, 0], 5, false)
        }
    } else if compress < 400 {
        (
            [
                (compress >> 4) / 5,
                (compress >> 4) % 5,
                (compress % 16) >> 2,
                compress % 4,
            ],
            0,
            false,
        )
    } else if compress < 500 {
        let c = compress - 400;
        ([(c >> 2) / 5, (c >> 2) % 5, c % 4, 0], 1, false)
    } else {
        let c = compress - 500;
        ([c / 3, c % 3, 0, 0], 2, true)
    };
    let kind = match (granule.block_type == 2, granule.mixed) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 2,
    };
    // The values in transmission order, with each one's illegal position.
    let mut values = [(0u8, 0u8); 39];
    let mut count = 0;
    for (partition, &bands) in PARTITIONS[table][kind].iter().enumerate() {
        let length = slen[partition].min(5);
        for _ in 0..bands {
            if count < values.len() {
                values[count] = (bits.read(length) as u8, ((1u32 << length) - 1) as u8);
                count += 1;
            }
        }
    }
    *factors = Scalefactors::default();
    let mut next = values[..count].iter().copied();
    if kind == 0 {
        for band in 0..21 {
            let (value, limit) = next.next().unwrap_or((0, 0));
            factors.long[band] = value;
            factors.long_limit[band] = limit;
        }
    } else {
        let mut first = 0;
        if kind == 2 {
            for band in 0..6 {
                let (value, limit) = next.next().unwrap_or((0, 0));
                factors.long[band] = value;
                factors.long_limit[band] = limit;
            }
            first = 3;
        }
        for band in first..12 {
            for window in 0..3 {
                let (value, limit) = next.next().unwrap_or((0, 0));
                factors.short[band][window] = value;
                factors.short_limit[band] = limit;
            }
        }
    }
    // The last band takes the band before it's intensity position.
    factors.long_limit[21] = factors.long_limit[20];
    factors.short_limit[12] = factors.short_limit[11];
    preflag
}
