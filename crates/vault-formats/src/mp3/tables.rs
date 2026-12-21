//! Fixed tables of ISO/IEC 11172-3 and 13818-3 Layer III, and the
//! deterministic trigonometry the transforms are built from.
//!
//! No platform maths routine is called: sine and cosine come from a fixed
//! `f64` series after an exact integer range reduction, the cube roots of
//! the requantiser from Newton steps, and the other constants from square
//! roots, which IEEE 754 rounds exactly. Every table is rounded once to
//! `f32`, so one file decodes to the same samples on every target.
use std::f64::consts::PI;
use std::sync::OnceLock;

/// Scale factor band boundaries of one sampling frequency: 23 long-block
/// boundaries and 14 short-block (per window) boundaries.
pub(super) struct Bands {
    pub(super) long: [u16; 23],
    pub(super) short: [u16; 14],
}

const fn bands(long: [u16; 23], short: [u16; 14]) -> Bands {
    Bands { long, short }
}

/// MPEG-1: 44.1, 48 and 32 kHz.
const MPEG1: [Bands; 3] = [
    bands(
        [
            0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 52, 62, 74, 90, 110, 134, 162, 196, 238, 288, 342,
            418, 576,
        ],
        [0, 4, 8, 12, 16, 22, 30, 40, 52, 66, 84, 106, 136, 192],
    ),
    bands(
        [
            0, 4, 8, 12, 16, 20, 24, 30, 36, 42, 50, 60, 72, 88, 106, 128, 156, 190, 230, 276, 330,
            384, 576,
        ],
        [0, 4, 8, 12, 16, 22, 28, 38, 50, 64, 80, 100, 126, 192],
    ),
    bands(
        [
            0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 54, 66, 82, 102, 126, 156, 194, 240, 296, 364,
            448, 550, 576,
        ],
        [0, 4, 8, 12, 16, 22, 30, 42, 58, 78, 104, 138, 180, 192],
    ),
];

/// MPEG-2 lower sampling frequencies: 22.05, 24 and 16 kHz.
const MPEG2: [Bands; 3] = [
    bands(
        [
            0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396,
            464, 522, 576,
        ],
        [0, 4, 8, 12, 18, 24, 32, 42, 56, 74, 100, 132, 174, 192],
    ),
    bands(
        [
            0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 114, 136, 162, 194, 232, 278, 332, 394,
            464, 540, 576,
        ],
        [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 136, 180, 192],
    ),
    bands(
        [
            0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396,
            464, 522, 576,
        ],
        [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192],
    ),
];

/// The bands of sampling-frequency index `rate_index` (0 to 2).
pub(super) fn bands_for(mpeg1: bool, rate_index: usize) -> &'static Bands {
    let table = if mpeg1 { &MPEG1 } else { &MPEG2 };
    &table[rate_index.min(2)]
}

/// The preemphasis added to long-block scale factors when `preflag` is set.
pub(super) const PRETAB: [u8; 22] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0,
];

/// The synthesis window's first 257 coefficients in units of 2^-16, as
/// the standard tabulates them; the rest follow by symmetry
/// ([`synthesis_window`]).
const WINDOW_HALF: [i32; 257] = [
    0, -1, -1, -1, -1, -1, -1, -2, -2, -2, -2, -3, -3, -4, -4, -5, //
    -5, -6, -7, -7, -8, -9, -10, -11, -13, -14, -16, -17, -19, -21, -24, -26, //
    -29, -31, -35, -38, -41, -45, -49, -53, -58, -63, -68, -73, -79, -85, -91, -97, //
    -104, -111, -117, -125, -132, -139, -147, -154, -161, -169, -176, -183, -190, -196, -202,
    -208, //
    213, 218, 222, 225, 227, 228, 228, 227, 224, 221, 215, 208, 200, 189, 177, 163, //
    146, 127, 106, 83, 57, 29, -2, -36, -72, -111, -153, -197, -244, -294, -347, -401, //
    -459, -519, -581, -645, -711, -779, -848, -919, -991, -1064, -1137, -1210, -1283, -1356, -1428,
    -1498, //
    -1567, -1634, -1698, -1759, -1817, -1870, -1919, -1962, -2001, -2032, -2057, -2075, -2085,
    -2087, -2080, -2063, //
    2037, 2000, 1952, 1893, 1822, 1739, 1644, 1535, 1414, 1280, 1131, 970, 794, 605, 402,
    185, //
    -45, -288, -545, -814, -1095, -1388, -1692, -2006, -2330, -2663, -3004, -3351, -3705, -4063,
    -4425, -4788, //
    -5153, -5517, -5879, -6237, -6589, -6935, -7271, -7597, -7910, -8209, -8491, -8755, -8998,
    -9219, -9416, -9585, //
    -9727, -9838, -9916, -9959, -9966, -9935, -9863, -9750, -9592, -9389, -9139, -8840, -8492,
    -8092, -7640, -7134, //
    6574, 5959, 5288, 4561, 3776, 2935, 2037, 1082, 70, -998, -2122, -3300, -4533, -5818, -7154,
    -8540, //
    -9975, -11455, -12980, -14548, -16155, -17799, -19478, -21189, -22929, -24694, -26482, -28289,
    -30112, -31947, -33791, -35640, //
    -37489, -39336, -41176, -43006, -44821, -46617, -48390, -50137, -51853, -53534, -55178, -56778,
    -58333, -59838, -61289, -62684, //
    -64019, -65290, -66494, -67629, -68692, -69679, -70590, -71420, -72169, -72835, -73415, -73908,
    -74313, -74630, -74856, -74992, //
    75038,
];

/// The alias-reduction coefficients `c[i]`.
const ALIAS: [f64; 8] = [
    -0.6, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037,
];

/// `sin(x)` and `cos(x)` for `|x| <= pi / 4` from their Taylor series.
fn series(x: f64) -> (f64, f64) {
    let square = x * x;
    let (mut sin, mut cos) = (0.0, 0.0);
    let (mut sin_term, mut cos_term) = (x, 1.0);
    for step in 0..12 {
        sin += sin_term;
        cos += cos_term;
        let n = (2 * step + 2) as f64;
        sin_term = -sin_term * square / (n * (n + 1.0));
        cos_term = -cos_term * square / ((n - 1.0) * n);
    }
    (sin, cos)
}

/// `cos(pi x numerator / denominator)`, reduced exactly in integers.
pub(super) fn cos_pi(numerator: i64, denominator: i64) -> f64 {
    let den = denominator.max(1);
    // The angle in [0, 2 pi), then folded to [0, pi].
    let mut n = numerator.rem_euclid(2 * den);
    if n > den {
        n = 2 * den - n;
    }
    // cos(pi - a) = -cos(a): the angle in [0, pi / 2].
    let (sign, n) = if 2 * n > den {
        (-1.0, den - n)
    } else {
        (1.0, n)
    };
    if 4 * n > den {
        // cos(a) = sin(pi / 2 - a), with pi / 2 - a below pi / 4.
        sign * series(PI * (den - 2 * n) as f64 / (2 * den) as f64).0
    } else {
        sign * series(PI * n as f64 / den as f64).1
    }
}

/// `sin(pi x numerator / denominator)`.
pub(super) fn sin_pi(numerator: i64, denominator: i64) -> f64 {
    cos_pi(2 * numerator - denominator, 2 * denominator)
}

/// The cube root of `x >= 1` by Newton steps from above.
fn cube_root(x: f64) -> f64 {
    let mut y = 1.0;
    while y * y * y < x {
        y *= 2.0;
    }
    for _ in 0..64 {
        let next = (2.0 * y + x / (y * y)) / 3.0;
        if next >= y {
            break;
        }
        y = next;
    }
    y
}

/// The largest magnitude a Huffman pair value reaches: 15 plus 13 linbits.
pub(super) const MAX_VALUE: usize = 15 + 8191;

/// The tables every decoder shares, built once.
pub(super) struct Tables {
    /// `n^(4/3)` for `n` in `0..=MAX_VALUE`.
    pub(super) pow43: Vec<f32>,
    /// `2^(k/4)` for `k` in 0..4.
    pub(super) quarter: [f32; 4],
    /// The 36-point IMDCT: `cos(pi / 72 x (2i + 19)(2k + 1))`, row `i`.
    pub(super) imdct_long: [[f32; 18]; 36],
    /// The 12-point IMDCT: `cos(pi / 24 x (2i + 7)(2k + 1))`, row `i`.
    pub(super) imdct_short: [[f32; 6]; 12],
    /// The windows of block types 0, 1 and 3 (index 2 unused).
    pub(super) windows: [[f32; 36]; 4],
    /// The short window `sin(pi / 12 x (i + 1/2))`.
    pub(super) short_window: [f32; 12],
    /// Alias reduction: `cs[i]` and `ca[i]`.
    pub(super) alias_cs: [f32; 8],
    pub(super) alias_ca: [f32; 8],
    /// The synthesis matrix `cos((16 + i)(2k + 1) pi / 64)`, row `i`.
    pub(super) synthesis: Vec<[f32; 32]>,
    /// The 512-coefficient synthesis window.
    pub(super) window: [f32; 512],
    /// MPEG-1 intensity stereo: the left and right factors of `is_pos`
    /// 0 to 6, `tan / (1 + tan)` and `1 / (1 + tan)`.
    pub(super) intensity: [(f32, f32); 7],
}

/// The shared tables.
pub(super) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(build)
}

/// The full synthesis window: the prototype is symmetric about
/// coefficient 256, and the tabulated coefficients change sign with every
/// block of 64.
pub(super) fn synthesis_window() -> [f32; 512] {
    let sign = |index: usize| if (index / 64) % 2 == 1 { -1 } else { 1 };
    let mut window = [0f32; 512];
    for (index, value) in window.iter_mut().enumerate() {
        let prototype = if index <= 256 {
            WINDOW_HALF[index] * sign(index)
        } else {
            WINDOW_HALF[512 - index] * sign(512 - index)
        };
        *value = (f64::from(prototype * sign(index)) / 65536.0) as f32;
    }
    window
}

fn build() -> Tables {
    let pow43 = (0..=MAX_VALUE)
        .map(|n| {
            let x = n as f64;
            if n == 0 {
                0.0
            } else {
                (x * cube_root(x)) as f32
            }
        })
        .collect();
    let root2 = 2f64.sqrt();
    let root4 = root2.sqrt();
    let quarter = [1.0, root4 as f32, root2 as f32, (root2 * root4) as f32];

    let mut imdct_long = [[0f32; 18]; 36];
    for (i, row) in imdct_long.iter_mut().enumerate() {
        for (k, value) in row.iter_mut().enumerate() {
            *value = cos_pi(((2 * i + 19) * (2 * k + 1)) as i64, 72) as f32;
        }
    }
    let mut imdct_short = [[0f32; 6]; 12];
    for (i, row) in imdct_short.iter_mut().enumerate() {
        for (k, value) in row.iter_mut().enumerate() {
            *value = cos_pi(((2 * i + 7) * (2 * k + 1)) as i64, 24) as f32;
        }
    }

    let long = |i: usize| sin_pi(2 * i as i64 + 1, 72);
    let short = |i: usize| sin_pi(2 * i as i64 + 1, 24);
    let mut windows = [[0f32; 36]; 4];
    for i in 0..36 {
        windows[0][i] = long(i) as f32;
        windows[1][i] = match i {
            0..18 => long(i),
            18..24 => 1.0,
            24..30 => short(i - 18),
            _ => 0.0,
        } as f32;
        windows[3][i] = match i {
            0..6 => 0.0,
            6..12 => short(i - 6),
            12..18 => 1.0,
            _ => long(i),
        } as f32;
    }
    let mut short_window = [0f32; 12];
    for (i, value) in short_window.iter_mut().enumerate() {
        *value = short(i) as f32;
    }

    let mut alias_cs = [0f32; 8];
    let mut alias_ca = [0f32; 8];
    for (i, c) in ALIAS.iter().enumerate() {
        let norm = (1.0 + c * c).sqrt();
        alias_cs[i] = (1.0 / norm) as f32;
        alias_ca[i] = (c / norm) as f32;
    }

    let synthesis = (0..64)
        .map(|i| {
            let mut row = [0f32; 32];
            for (k, value) in row.iter_mut().enumerate() {
                *value = cos_pi(((16 + i) * (2 * k + 1)) as i64, 64) as f32;
            }
            row
        })
        .collect();

    let mut intensity = [(0f32, 0f32); 7];
    for (position, factors) in intensity.iter_mut().enumerate() {
        let sin = sin_pi(position as i64, 12);
        let cos = cos_pi(position as i64, 12);
        *factors = ((sin / (sin + cos)) as f32, (cos / (sin + cos)) as f32);
    }

    Tables {
        pow43,
        quarter,
        imdct_long,
        imdct_short,
        windows,
        short_window,
        alias_cs,
        alias_ca,
        synthesis,
        window: synthesis_window(),
        intensity,
    }
}

/// `2^(exponent / 4)` in `f32`; 0 below the normal range.
pub(super) fn pow2_quarter(tables: &Tables, exponent: i32) -> f32 {
    let whole = exponent.div_euclid(4);
    let fraction = exponent.rem_euclid(4) as usize;
    if whole < -126 {
        return 0.0;
    }
    let whole = whole.min(127);
    f32::from_bits(((whole + 127) as u32) << 23) * tables.quarter[fraction]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec010_rev4_mp3_trigonometry_is_accurate() {
        for denominator in [12i64, 24, 64, 72] {
            for numerator in -300..300 {
                let angle = PI * numerator as f64 / denominator as f64;
                assert!((cos_pi(numerator, denominator) - angle.cos()).abs() < 1e-13);
                assert!((sin_pi(numerator, denominator) - angle.sin()).abs() < 1e-13);
            }
        }
        let tables = tables();
        for n in [1usize, 2, 7, 100, 8206] {
            let exact = (n as f64).powf(4.0 / 3.0);
            assert!(
                (f64::from(tables.pow43[n]) - exact).abs() <= exact * 1e-7,
                "{n}"
            );
        }
        assert_eq!(pow2_quarter(tables, 0), 1.0);
        assert_eq!(pow2_quarter(tables, -8), 0.25);
        assert!((f64::from(pow2_quarter(tables, -3)) - 2f64.powf(-0.75)).abs() < 1e-7);
        assert_eq!(pow2_quarter(tables, -4 * 200), 0.0);
    }

    /// The synthesis window: symmetric about coefficient 256 up to the
    /// sign of each block of 64, peaking at 1.144989014, and power
    /// complementary (the property that makes the filterbank reconstruct).
    #[test]
    fn spec010_rev4_mp3_synthesis_window_has_its_properties() {
        let window = synthesis_window();
        assert_eq!(window[0], 0.0);
        assert!((window[256] - 1.144_989).abs() < 1e-6);
        let sign = |i: usize| if (i / 64) % 2 == 1 { -1.0f64 } else { 1.0 };
        for i in 1..256 {
            let left = f64::from(window[i]) * sign(i);
            let right = f64::from(window[512 - i]) * sign(512 - i);
            assert_eq!(left, right, "{i}");
        }
        for n in 0..32 {
            let energy: f64 = (0..8)
                .flat_map(|k| [n + 64 * k, n + 32 + 64 * k])
                .map(|i| f64::from(window[i]).powi(2))
                .sum();
            assert!((energy - 2.0).abs() < 1e-4, "{n}: {energy}");
        }
    }
}
