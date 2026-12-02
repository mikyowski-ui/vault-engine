//! Vorbis I audio packet synthesis: floor curve, residue, inverse channel
//! coupling, the inverse transform, the window and the overlap-add.
//!
//! All sample arithmetic is `f32`, one operation at a time in a fixed order,
//! with no fused multiply-add and no platform maths call.
use super::bits::{BitReader, ilog};
use super::setup::{Codebook, Fail, Floor, Ident, Residue, SetupTables};
use super::tables::{INVERSE_DB, sin_cos_pi, window_slope};

type Complex = (f32, f32);

fn multiply(a: Complex, b: Complex) -> Complex {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn unit(numerator: usize, denominator: usize) -> Complex {
    // exp(-i x pi x numerator / denominator)
    let (sine, cosine) = sin_cos_pi(numerator, denominator);
    (cosine as f32, -sine as f32)
}

/// The inverse modified discrete cosine transform of one block size `n`:
/// `y[t] = sum over k of X[k] x cos(pi / m x (t + 1/2 + m/2) x (k + 1/2))`
/// for `m = n / 2` coefficients and `n` outputs, computed through a
/// complex transform of `n / 4` points.
struct Transform {
    /// `m`, the number of coefficients.
    half: usize,
    /// `exp(-i pi j / m)` for the `m / 2` input pairs.
    before: Vec<Complex>,
    /// `exp(-i pi (4k + 1) / (4m))` for the `m / 2` outputs.
    after: Vec<Complex>,
    /// `exp(-2 pi i k / (m / 2))` for the first half turn.
    roots: Vec<Complex>,
    /// The bit-reversed index of each point.
    reversed: Vec<u16>,
    work: Vec<Complex>,
    /// The `m` values the outputs are folded from.
    folded: Vec<f32>,
}

impl Transform {
    fn new(block: usize) -> Self {
        let half = block / 2;
        let points = half / 2;
        let bits = points.trailing_zeros();
        Self {
            half,
            before: (0..points).map(|j| unit(j, half)).collect(),
            after: (0..points).map(|k| unit(4 * k + 1, 4 * half)).collect(),
            roots: (0..points / 2).map(|k| unit(2 * k, points)).collect(),
            reversed: (0..points)
                .map(|index| (index.reverse_bits() >> (usize::BITS - bits)) as u16)
                .collect(),
            work: vec![(0.0, 0.0); points],
            folded: vec![0.0; half],
        }
    }

    /// Transforms `half` coefficients into the two halves of the block,
    /// `left` and `right`, each `half` samples.
    fn run(&mut self, spectrum: &[f32], left: &mut [f32], right: &mut [f32]) {
        let half = self.half;
        let points = half / 2;
        for j in 0..points {
            let pair = (spectrum[2 * j], spectrum[half - 1 - 2 * j]);
            self.work[usize::from(self.reversed[j])] = multiply(pair, self.before[j]);
        }
        let mut span = 2;
        while span <= points {
            let stride = points / span;
            for start in (0..points).step_by(span) {
                for offset in 0..span / 2 {
                    let low = self.work[start + offset];
                    let high = multiply(
                        self.work[start + offset + span / 2],
                        self.roots[offset * stride],
                    );
                    self.work[start + offset] = (low.0 + high.0, low.1 + high.1);
                    self.work[start + offset + span / 2] = (low.0 - high.0, low.1 - high.1);
                }
            }
            span *= 2;
        }
        for k in 0..points {
            let value = multiply(self.work[k], self.after[k]);
            self.folded[2 * k] = value.0;
            self.folded[half - 1 - 2 * k] = -value.1;
        }
        let quarter = half / 2;
        for t in 0..quarter {
            left[t] = self.folded[t + quarter];
            left[quarter + t] = -self.folded[half - 1 - t];
            right[t] = -self.folded[quarter - 1 - t];
            right[quarter + t] = -self.folded[t];
        }
    }
}

/// Decoder state for one stream: the tables, the previous block's tail and
/// the scratch space, all sized by the long block.
pub(super) struct Synth {
    ident: Ident,
    setup: SetupTables,
    transforms: [Transform; 2],
    /// The rising window half of each block size.
    slopes: [Vec<f32>; 2],
    /// Per channel: the windowed second half of the previous block.
    tail: Vec<Vec<f32>>,
    /// The previous block's size, once one has been decoded.
    previous: Option<usize>,
    /// Per channel: the residue, then the spectrum.
    spectrum: Vec<Vec<f32>>,
    /// Per channel: the floor curve.
    curve: Vec<Vec<f32>>,
    /// The interleaved vector of residue type 2.
    interleaved: Vec<Vec<f32>>,
    classes: Vec<u8>,
    left: Vec<f32>,
    right: Vec<f32>,
}

/// The shape of one audio packet's block.
#[derive(Clone, Copy)]
struct Shape {
    mode: usize,
    size: usize,
    /// For a long block: whether each neighbour is long too.
    long_before: bool,
    long_after: bool,
}

impl Synth {
    pub(super) fn new(ident: Ident, setup: SetupTables) -> Self {
        let long = ident.blocks[1];
        let channels = ident.channels;
        Self {
            transforms: [Transform::new(ident.blocks[0]), Transform::new(long)],
            slopes: [window_slope(ident.blocks[0] / 2), window_slope(long / 2)],
            tail: vec![vec![0.0; long / 2]; channels],
            previous: None,
            spectrum: vec![vec![0.0; long / 2]; channels],
            curve: vec![vec![0.0; long / 2]; channels],
            interleaved: vec![vec![0.0; long / 2 * channels]],
            classes: Vec::new(),
            left: vec![0.0; long / 2],
            right: vec![0.0; long / 2],
            ident,
            setup,
        }
    }

    /// Forgets the previous block, so the next packet only primes the overlap.
    pub(super) fn restart(&mut self) {
        self.previous = None;
    }

    fn shape(&self, bits: &mut BitReader) -> Result<Option<Shape>, &'static str> {
        const SHORT: &str = "the packet ends inside its mode header";
        if bits.read(1).map_err(|_| SHORT)? != 0 {
            return Ok(None);
        }
        let width = ilog(self.setup.modes.len() as u32 - 1);
        let mode = bits.read(width).map_err(|_| SHORT)? as usize;
        let Some(entry) = self.setup.modes.get(mode) else {
            return Err("mode number outside the setup");
        };
        let mut shape = Shape {
            mode,
            size: self.ident.blocks[usize::from(entry.long)],
            long_before: true,
            long_after: true,
        };
        if entry.long {
            shape.long_before = bits.read(1).map_err(|_| SHORT)? == 1;
            shape.long_after = bits.read(1).map_err(|_| SHORT)? == 1;
        }
        Ok(Some(shape))
    }

    /// The block size of a packet from its first bytes, without decoding
    /// it; `None` for a packet that is not audio.
    pub(super) fn block_size(&self, head: &[u8]) -> Result<Option<usize>, &'static str> {
        Ok(self
            .shape(&mut BitReader::new(head))?
            .map(|shape| shape.size))
    }

    /// The frames a block of `size` samples completes after the previous
    /// block: from the middle of that block to the middle of this one.
    pub(super) fn advance(previous: Option<usize>, size: usize) -> usize {
        previous.map_or(0, |before| before / 4 + size / 4)
    }

    /// Decodes one packet and appends its frames, interleaved, to `out`.
    /// Returns the number of frames.
    pub(super) fn decode(
        &mut self,
        packet: &[u8],
        out: &mut Vec<i16>,
    ) -> Result<usize, &'static str> {
        let mut bits = BitReader::new(packet);
        let Some(shape) = self.shape(&mut bits)? else {
            return Ok(0);
        };
        let channels = self.ident.channels;
        let half = shape.size / 2;
        let mapping = &self.setup.mappings[usize::from(self.setup.modes[shape.mode].mapping)];

        // Floor curves. A packet that ends here decodes as silence.
        let mut unused = [true; 2];
        let mut silent = false;
        for channel in 0..channels {
            let (floor, _) = mapping.submaps[usize::from(mapping.mux[channel])];
            let floor = &self.setup.floors[floor];
            match floor_curve(
                floor,
                &self.setup.books,
                &mut bits,
                &mut self.curve[channel][..half],
            ) {
                Ok(used) => unused[channel] = !used,
                Err(Fail::End) => {
                    silent = true;
                    break;
                }
                Err(Fail::Bad(reason)) => return Err(reason),
            }
        }
        if silent {
            unused = [true; 2];
        }

        // Residue, one submap at a time. A coupled pair decodes together.
        let mut skip = unused;
        for &(magnitude, angle) in &mapping.coupling {
            if !(skip[magnitude] && skip[angle]) {
                skip[magnitude] = false;
                skip[angle] = false;
            }
        }
        for channel in &mut self.spectrum[..channels] {
            channel[..half].fill(0.0);
        }
        if !silent {
            for (submap, &(_, residue)) in mapping.submaps.iter().enumerate() {
                let mut members = [0usize; 2];
                let mut flags = [false; 2];
                let mut count = 0;
                for channel in 0..channels {
                    if usize::from(mapping.mux[channel]) == submap {
                        members[count] = channel;
                        flags[count] = skip[channel];
                        count += 1;
                    }
                }
                if count == 0 {
                    continue;
                }
                let residue = &self.setup.residues[residue];
                let books = &self.setup.books;
                let outcome = if residue.kind == 2 {
                    if flags[..count].iter().all(|&flag| flag) {
                        continue;
                    }
                    let length = half * count;
                    self.interleaved[0][..length].fill(0.0);
                    let outcome = residue_vectors(
                        residue,
                        books,
                        &mut bits,
                        &mut self.interleaved,
                        &[0],
                        &[false],
                        length,
                        &mut self.classes,
                    );
                    for (slot, &channel) in members[..count].iter().enumerate() {
                        for (index, value) in self.spectrum[channel][..half].iter_mut().enumerate()
                        {
                            *value = self.interleaved[0][index * count + slot];
                        }
                    }
                    outcome
                } else {
                    residue_vectors(
                        residue,
                        books,
                        &mut bits,
                        &mut self.spectrum,
                        &members[..count],
                        &flags[..count],
                        half,
                        &mut self.classes,
                    )
                };
                match outcome {
                    // The end of the packet inside the residue is a normal stop.
                    Ok(()) | Err(Fail::End) => {}
                    Err(Fail::Bad(reason)) => return Err(reason),
                }
            }
        }

        // Inverse coupling, last step first.
        for &(magnitude, angle) in mapping.coupling.iter().rev() {
            for index in 0..half {
                let m = self.spectrum[magnitude][index];
                let a = self.spectrum[angle][index];
                let (new_m, new_a) = if m > 0.0 {
                    if a > 0.0 { (m, m - a) } else { (m + a, m) }
                } else if a > 0.0 {
                    (m, m + a)
                } else {
                    (m - a, m)
                };
                self.spectrum[magnitude][index] = new_m;
                self.spectrum[angle][index] = new_a;
            }
        }

        // Spectrum, transform, window and overlap-add, per channel.
        let frames = Self::advance(self.previous, shape.size);
        let first = out.len();
        out.resize(first + frames * channels, 0);
        let which = usize::from(self.setup.modes[shape.mode].long);
        let short_half = self.ident.blocks[0] / 2;
        for channel in 0..channels {
            if unused[channel] {
                self.left[..half].fill(0.0);
                self.right[..half].fill(0.0);
            } else {
                for (value, &floor) in self.spectrum[channel][..half]
                    .iter_mut()
                    .zip(&self.curve[channel][..half])
                {
                    *value *= floor;
                }
                self.transforms[which].run(
                    &self.spectrum[channel][..half],
                    &mut self.left[..half],
                    &mut self.right[..half],
                );
                // A long block beside a short one uses the short slope in
                // the middle of its half, zero outside it and one inside.
                let (rise, slope) = if which == 1 && !shape.long_before {
                    (short_half, &self.slopes[0])
                } else {
                    (half, &self.slopes[which])
                };
                let start = (half - rise) / 2;
                self.left[..start].fill(0.0);
                for (value, &weight) in self.left[start..start + rise].iter_mut().zip(slope.iter())
                {
                    *value *= weight;
                }
                let (fall, slope) = if which == 1 && !shape.long_after {
                    (short_half, &self.slopes[0])
                } else {
                    (half, &self.slopes[which])
                };
                let start = (half - fall) / 2;
                for (value, &weight) in self.right[start..start + fall]
                    .iter_mut()
                    .zip(slope.iter().rev())
                {
                    *value *= weight;
                }
                self.right[start + fall..half].fill(0.0);
            }
            if let Some(before) = self.previous {
                let tail = &self.tail[channel];
                let before_half = before / 2;
                // Both halves are centred on the same sample.
                let (tail_from, left_from) = if before_half >= half {
                    ((before_half - half) / 2, 0)
                } else {
                    (0, (half - before_half) / 2)
                };
                for frame in 0..frames {
                    let mut value = 0.0f32;
                    if frame < before_half {
                        value = tail[frame];
                    }
                    if frame >= tail_from && frame - tail_from + left_from < half {
                        value += self.left[frame - tail_from + left_from];
                    }
                    out[first + frame * channels + channel] = to_pcm(value);
                }
            }
            self.tail[channel][..half].copy_from_slice(&self.right[..half]);
        }
        self.previous = Some(shape.size);
        Ok(frames)
    }
}

/// `clamp(round(x x 32767), -32768, 32767)`, halves away from zero. A value
/// that is not a number gives 0.
pub(super) fn to_pcm(sample: f32) -> i16 {
    let scaled = sample * 32767.0;
    if scaled.is_nan() {
        return 0;
    }
    let scaled = scaled.clamp(-32768.0, 32767.0);
    let whole = scaled as i32;
    let fraction = scaled - whole as f32;
    let rounded = if fraction >= 0.5 {
        whole + 1
    } else if fraction <= -0.5 {
        whole - 1
    } else {
        whole
    };
    rounded as i16
}

/// Decodes one channel's floor type 1 curve into `curve`. `Ok(false)` is a
/// channel the packet marks unused.
fn floor_curve(
    floor: &Floor,
    books: &[Codebook],
    bits: &mut BitReader,
    curve: &mut [f32],
) -> Result<bool, Fail> {
    if bits.read(1)? == 0 {
        return Ok(false);
    }
    let range = [256, 128, 86, 64][usize::from(floor.multiplier) - 1];
    let points = floor.xs.len();
    let mut ys = [0i32; 65];
    let width = ilog(range as u32 - 1);
    ys[0] = bits.read(width)? as i32;
    ys[1] = bits.read(width)? as i32;
    let mut point = 2;
    for &class in &floor.partition_classes {
        let class = usize::from(class);
        let subclass_bits = floor.class_subclasses[class];
        let mut selector = 0;
        if subclass_bits > 0 {
            selector = books[usize::from(floor.class_masterbooks[class])].scalar(bits)?;
        }
        for _ in 0..floor.class_dimensions[class] {
            let book =
                floor.subclass_books[class][(selector & ((1 << subclass_bits) - 1)) as usize];
            selector >>= subclass_bits;
            ys[point] = if book >= 0 {
                books[book as usize].scalar(bits)? as i32
            } else {
                0
            };
            point += 1;
        }
    }

    // Each later point is coded against the line through its neighbours.
    let mut drawn = [false; 65];
    let mut level = [0i32; 65];
    drawn[0] = true;
    drawn[1] = true;
    level[0] = ys[0].min(range - 1);
    level[1] = ys[1].min(range - 1);
    for point in 2..points {
        let low = usize::from(floor.low[point]);
        let high = usize::from(floor.high[point]);
        let predicted = line_point(
            floor.xs[low] as i32,
            level[low],
            floor.xs[high] as i32,
            level[high],
            floor.xs[point] as i32,
        );
        let value = ys[point];
        let high_room = range - predicted;
        let low_room = predicted;
        let room = high_room.min(low_room) * 2;
        let found = if value == 0 {
            predicted
        } else {
            drawn[low] = true;
            drawn[high] = true;
            drawn[point] = true;
            if value >= room {
                if high_room > low_room {
                    value - low_room + predicted
                } else {
                    predicted - value + high_room - 1
                }
            } else if value % 2 == 1 {
                predicted - (value + 1) / 2
            } else {
                predicted + value / 2
            }
        };
        // A value outside the range only comes from a damaged packet.
        level[point] = found.clamp(0, range - 1);
    }

    // Join the drawn points, in position order, with integer lines.
    let multiplier = i32::from(floor.multiplier);
    let length = curve.len();
    let mut from_x = 0usize;
    let mut from_y = level[0] * multiplier;
    for &point in &floor.sorted[1..] {
        let point = usize::from(point);
        if !drawn[point] {
            continue;
        }
        let to_x = floor.xs[point] as usize;
        let to_y = level[point] * multiplier;
        let dy = to_y - from_y;
        let adx = (to_x - from_x) as i32;
        let base = dy / adx;
        let step = if dy < 0 { base - 1 } else { base + 1 };
        let remainder = dy.abs() - base.abs() * adx;
        let mut y = from_y;
        let mut error = 0;
        for (index, slot) in curve.iter_mut().enumerate().take(to_x).skip(from_x) {
            if index > from_x {
                error += remainder;
                if error >= adx {
                    error -= adx;
                    y += step;
                } else {
                    y += base;
                }
            }
            *slot = INVERSE_DB[y.clamp(0, 255) as usize];
        }
        from_x = to_x;
        from_y = to_y;
    }
    if from_x < length {
        curve[from_x..].fill(INVERSE_DB[from_y.clamp(0, 255) as usize]);
    }
    Ok(true)
}

/// The height at `x` of the line from `(x0, y0)` to `(x1, y1)`, with the
/// offset truncated toward `y0`.
fn line_point(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let dy = y1 - y0;
    let adx = x1 - x0;
    let offset = dy.abs() * (x - x0) / adx;
    if dy < 0 { y0 - offset } else { y0 + offset }
}

/// Decodes the residue of the vectors `vectors[members[..]]`, each `length`
/// values, adding into them. `skip` marks members that are not decoded.
#[allow(clippy::too_many_arguments)]
fn residue_vectors(
    residue: &Residue,
    books: &[Codebook],
    bits: &mut BitReader,
    vectors: &mut [Vec<f32>],
    members: &[usize],
    skip: &[bool],
    length: usize,
    classes: &mut Vec<u8>,
) -> Result<(), Fail> {
    let begin = residue.begin.min(length);
    let end = residue.end.min(length);
    let size = residue.partition;
    let partitions = end.saturating_sub(begin) / size;
    if partitions == 0 || skip.iter().all(|&flag| flag) {
        return Ok(());
    }
    let classbook = &books[usize::from(residue.classbook)];
    let words = classbook.dimensions;
    let row = partitions + words;
    classes.clear();
    classes.resize(row * members.len(), 0);
    for pass in 0..residue.passes {
        let mut partition = 0;
        while partition < partitions {
            if pass == 0 {
                for (slot, _) in members.iter().enumerate().filter(|&(slot, _)| !skip[slot]) {
                    let mut word = classbook.scalar(bits)? as usize;
                    for index in (0..words).rev() {
                        classes[slot * row + partition + index] = (word % residue.classes) as u8;
                        word /= residue.classes;
                    }
                }
            }
            for _ in 0..words {
                if partition >= partitions {
                    break;
                }
                for (slot, &member) in members.iter().enumerate().filter(|&(slot, _)| !skip[slot]) {
                    let class = usize::from(classes[slot * row + partition]);
                    let book = residue.stages[class][pass];
                    if book < 0 {
                        continue;
                    }
                    let book = &books[book as usize];
                    let start = begin + partition * size;
                    let target = &mut vectors[member][start..start + size];
                    if residue.kind == 0 {
                        let step = size / book.dimensions;
                        for index in 0..step {
                            book.vector(bits, |element, value| {
                                target[index + element * step] += value
                            })?;
                        }
                    } else {
                        let mut index = 0;
                        while index < size {
                            book.vector(bits, |element, value| {
                                if let Some(slot) = target.get_mut(index + element) {
                                    *slot += value;
                                }
                            })?;
                            index += book.dimensions;
                        }
                    }
                }
                partition += 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Transform, to_pcm};

    #[test]
    fn vorbis_pcm_rounds_halves_away_from_zero_and_clamps() {
        let step = 1.0 / 32767.0;
        assert_eq!(to_pcm(0.0), 0);
        assert_eq!(to_pcm(0.49 * step), 0);
        assert_eq!(to_pcm(0.5 * step), 1);
        assert_eq!(to_pcm(-0.5 * step), -1);
        assert_eq!(to_pcm(1.5 * step), 2);
        assert_eq!(to_pcm(-1.5 * step), -2);
        assert_eq!(to_pcm(2.4 * step), 2);
        assert_eq!(to_pcm(-2.6 * step), -3);
        assert_eq!(to_pcm(1.0), 32767);
        assert_eq!(to_pcm(-1.0), -32767);
        assert_eq!(to_pcm(-1.00002), -32768);
        assert_eq!(to_pcm(7.0), 32767);
        assert_eq!(to_pcm(-7.0), -32768);
        assert_eq!(to_pcm(f32::INFINITY), 32767);
        assert_eq!(to_pcm(f32::NEG_INFINITY), -32768);
        assert_eq!(to_pcm(f32::NAN), 0);
    }

    #[test]
    fn vorbis_transform_matches_its_definition() {
        use std::f64::consts::PI;
        for block in [64usize, 128, 2048] {
            let half = block / 2;
            // A fixed pseudo-random spectrum in -1..1.
            let mut state = 99u32;
            let spectrum: Vec<f32> = (0..half)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 8) as f32 / 8_388_608.0 - 1.0
                })
                .collect();
            let mut left = vec![0.0; half];
            let mut right = vec![0.0; half];
            Transform::new(block).run(&spectrum, &mut left, &mut right);
            for t in (0..block).step_by(block / 64) {
                let direct: f64 = (0..half)
                    .map(|k| {
                        let angle = PI / half as f64
                            * (t as f64 + 0.5 + half as f64 / 2.0)
                            * (k as f64 + 0.5);
                        f64::from(spectrum[k]) * angle.cos()
                    })
                    .sum();
                let fast = if t < half { left[t] } else { right[t - half] };
                assert!(
                    (f64::from(fast) - direct).abs() < 1e-4 * (half as f64).sqrt(),
                    "block {block}, sample {t}: {fast} for {direct}"
                );
            }
        }
    }
}
