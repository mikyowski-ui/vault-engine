//! The hybrid filterbank's second half: the IMDCT with its windows and
//! overlap, frequency inversion, and the polyphase synthesis filterbank.
use super::tables::Tables;

/// One channel's filter memory.
#[derive(Clone)]
pub(super) struct ChannelSynth {
    /// The IMDCT's second halves, per subband.
    overlap: [[f32; 18]; 32],
    /// The synthesis vector `V`, newest values first from `offset`.
    vector: Box<[f32; 1024]>,
    offset: usize,
}

impl Default for ChannelSynth {
    fn default() -> Self {
        Self {
            overlap: [[0.0; 18]; 32],
            vector: Box::new([0.0; 1024]),
            offset: 0,
        }
    }
}

impl ChannelSynth {
    /// Transforms one granule of 576 spectral lines (after reordering and
    /// alias reduction) to 576 output samples in `out`. `block_type` and
    /// `mixed` say which window each subband takes.
    pub(super) fn granule(
        &mut self,
        tables: &Tables,
        lines: &[f32; 576],
        block_type: u8,
        mixed: bool,
        out: &mut [f32; 576],
    ) {
        // Subband samples, time slot major: `slots[t][sb]`.
        let mut slots = [[0f32; 32]; 18];
        for subband in 0..32 {
            let input = &lines[subband * 18..subband * 18 + 18];
            let kind = if mixed && subband < 2 { 0 } else { block_type };
            let mut raw = [0f32; 36];
            if input.iter().any(|value| *value != 0.0) {
                if kind == 2 {
                    short_imdct(tables, input, &mut raw);
                } else {
                    long_imdct(tables, input, usize::from(kind), &mut raw);
                }
            }
            let overlap = &mut self.overlap[subband];
            for i in 0..18 {
                let mut value = raw[i] + overlap[i];
                // Frequency inversion: odd samples of odd subbands.
                if subband % 2 == 1 && i % 2 == 1 {
                    value = -value;
                }
                slots[i][subband] = value;
                overlap[i] = raw[i + 18];
            }
        }
        for (slot, samples) in slots.iter().zip(out.as_chunks_mut::<32>().0) {
            self.synthesize(tables, slot, samples);
        }
    }

    /// The polyphase synthesis of one time slot's 32 subband samples.
    fn synthesize(&mut self, tables: &Tables, subbands: &[f32; 32], out: &mut [f32]) {
        self.offset = (self.offset + 1024 - 64) % 1024;
        for (i, row) in tables.synthesis.iter().enumerate() {
            let mut sum = 0f32;
            for (coefficient, sample) in row.iter().zip(subbands) {
                sum += coefficient * sample;
            }
            self.vector[(self.offset + i) % 1024] = sum;
        }
        for (j, sample) in out.iter_mut().enumerate().take(32) {
            let mut sum = 0f32;
            for i in 0..8 {
                let low = (self.offset + 128 * i + j) % 1024;
                let high = (self.offset + 128 * i + 96 + j) % 1024;
                sum += self.vector[low] * tables.window[64 * i + j];
                sum += self.vector[high] * tables.window[64 * i + 32 + j];
            }
            *sample = sum;
        }
    }
}

/// The 36-point IMDCT of one subband, windowed by block type 0, 1 or 3.
fn long_imdct(tables: &Tables, input: &[f32], kind: usize, out: &mut [f32; 36]) {
    let window = &tables.windows[kind.min(3)];
    for (i, value) in out.iter_mut().enumerate() {
        let mut sum = 0f32;
        for (coefficient, line) in tables.imdct_long[i].iter().zip(input) {
            sum += coefficient * line;
        }
        *value = sum * window[i];
    }
}

/// Three 12-point IMDCTs of one subband's interleaved short windows,
/// windowed and overlapped into 36 samples.
fn short_imdct(tables: &Tables, input: &[f32], out: &mut [f32; 36]) {
    for window in 0..3 {
        for i in 0..12 {
            let mut sum = 0f32;
            for k in 0..6 {
                sum += tables.imdct_short[i][k] * input[3 * k + window];
            }
            out[6 + 6 * window + i] += sum * tables.short_window[i];
        }
    }
}
