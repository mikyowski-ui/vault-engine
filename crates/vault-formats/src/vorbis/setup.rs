//! The three Vorbis I header packets: identification, comments and setup
//! (codebooks, floors, residues, mappings and modes).
use super::OggError;
use super::bits::{BitReader, EndOfPacket, ilog};

/// The most codebook entries one setup header may declare, all codebooks
/// together. The format allows 2^24 per codebook, which a few bytes of an
/// ordered length list can ask for.
pub(super) const MAX_CODEBOOK_ENTRIES: u32 = 1 << 20;
/// The most points a floor type 1 curve may have.
const MAX_FLOOR_POINTS: usize = 65;

const LEAF: u32 = 0x8000_0000;
const ABSENT: u32 = 0;
/// No free position below a tree node.
const FULL: u8 = u8::MAX;

/// Why a packet could not be decoded with a codebook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fail {
    /// The packet ended; most stages treat this as a normal stop.
    End,
    /// The packet asks for something the setup does not hold.
    Bad(&'static str),
}

impl From<EndOfPacket> for Fail {
    fn from(_: EndOfPacket) -> Self {
        Self::End
    }
}

/// The identification header's fields.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ident {
    pub channels: usize,
    pub rate: u32,
    /// The short and the long block size, in samples.
    pub blocks: [usize; 2],
}

fn is_header(packet: &[u8], kind: u8) -> bool {
    packet.len() >= 7 && packet[0] == kind && &packet[1..7] == b"vorbis"
}

pub(super) fn parse_ident(packet: &[u8]) -> Result<Ident, OggError> {
    if !is_header(packet, 1) {
        return Err(OggError::Unsupported(
            "the first packet is not a Vorbis identification header",
        ));
    }
    if packet.len() < 30 {
        return Err(OggError::Header("identification header truncated"));
    }
    let word = |at: usize| {
        u32::from_le_bytes([packet[at], packet[at + 1], packet[at + 2], packet[at + 3]])
    };
    if word(7) != 0 {
        return Err(OggError::Header("Vorbis version is not 0"));
    }
    let channels = usize::from(packet[11]);
    let rate = word(12);
    if channels == 0 {
        return Err(OggError::Header("zero channels"));
    }
    if rate == 0 {
        return Err(OggError::Header("zero sample rate"));
    }
    let exponents = [packet[28] & 15, packet[28] >> 4];
    if exponents
        .iter()
        .any(|exponent| !(6..=13).contains(exponent))
        || exponents[0] > exponents[1]
    {
        return Err(OggError::Header(
            "block sizes outside 64-8192 or out of order",
        ));
    }
    if packet[29] & 1 == 0 {
        return Err(OggError::Header("identification header framing bit unset"));
    }
    if channels > 2 {
        return Err(OggError::Unsupported("more than two channels"));
    }
    if !(8_000..=192_000).contains(&rate) {
        return Err(OggError::Unsupported("sample rate outside 8000-192000 Hz"));
    }
    Ok(Ident {
        channels,
        rate,
        blocks: [1 << exponents[0], 1 << exponents[1]],
    })
}

/// The user comments, each `NAME=value`, in stream order. Bytes that are not
/// UTF-8 are replaced.
pub(super) fn parse_comments(packet: &[u8]) -> Result<Vec<String>, OggError> {
    if !is_header(packet, 3) {
        return Err(OggError::Header("missing comment header"));
    }
    const TRUNCATED: OggError = OggError::Header("comment header truncated");
    let mut at = 7;
    let field = |at: &mut usize| -> Result<&[u8], OggError> {
        let length = packet.get(*at..*at + 4).ok_or(TRUNCATED)?;
        let length = u32::from_le_bytes([length[0], length[1], length[2], length[3]]) as usize;
        *at += 4;
        let end = at.checked_add(length).ok_or(TRUNCATED)?;
        let text = packet.get(*at..end).ok_or(TRUNCATED)?;
        *at = end;
        Ok(text)
    };
    field(&mut at)?; // the vendor string
    let count = packet.get(at..at + 4).ok_or(TRUNCATED)?;
    let count = u32::from_le_bytes([count[0], count[1], count[2], count[3]]);
    at += 4;
    let mut comments = Vec::new();
    for _ in 0..count {
        comments.push(String::from_utf8_lossy(field(&mut at)?).into_owned());
    }
    match packet.get(at) {
        Some(framing) if framing & 1 == 1 => Ok(comments),
        Some(_) => Err(OggError::Header("comment header framing bit unset")),
        None => Err(TRUNCATED),
    }
}

/// One codebook: a prefix-code tree over its used entries, and the value
/// table that turns an entry into a vector.
pub(super) struct Codebook {
    pub dimensions: usize,
    pub entries: u32,
    /// Entries with a codeword.
    used: u32,
    /// The entry of a codebook with exactly one used entry.
    single: u32,
    /// Tree nodes; each holds its two children: `ABSENT`, a node index, or
    /// `LEAF | entry`.
    nodes: Vec<[u32; 2]>,
    /// 0 none, 1 a lattice of `values` multiplicands, 2 one per element.
    pub lookup: u8,
    minimum: f32,
    delta: f32,
    sequence: bool,
    values: u64,
    multiplicands: Vec<u16>,
}

impl Codebook {
    /// Reads one codeword and returns its entry number.
    pub(super) fn scalar(&self, bits: &mut BitReader) -> Result<u32, Fail> {
        match self.used {
            0 => Err(Fail::Bad("a codebook without entries is used")),
            // One used entry is a codeword of zero bits.
            1 => Ok(self.single),
            _ => {
                let mut node = 0usize;
                loop {
                    let next = self.nodes[node][bits.bit()? as usize];
                    if next & LEAF != 0 {
                        return Ok(next & !LEAF);
                    }
                    if next == ABSENT {
                        return Err(Fail::Bad("codeword outside the codebook"));
                    }
                    node = next as usize;
                }
            }
        }
    }

    /// Reads one codeword and hands each element of its vector to `put`.
    pub(super) fn vector(
        &self,
        bits: &mut BitReader,
        mut put: impl FnMut(usize, f32),
    ) -> Result<(), Fail> {
        let entry = self.scalar(bits)?;
        let mut last = 0.0f32;
        match self.lookup {
            1 if self.values > 0 => {
                let mut divisor = 1u64;
                for index in 0..self.dimensions {
                    let offset = (u64::from(entry) / divisor) % self.values;
                    let value = f32::from(self.multiplicands[offset as usize]) * self.delta
                        + self.minimum
                        + last;
                    if self.sequence {
                        last = value;
                    }
                    put(index, value);
                    divisor = divisor.saturating_mul(self.values);
                }
                Ok(())
            }
            2 => {
                let base = entry as usize * self.dimensions;
                let Some(row) = self.multiplicands.get(base..base + self.dimensions) else {
                    return Err(Fail::Bad("codebook entry outside its value table"));
                };
                for (index, &multiplicand) in row.iter().enumerate() {
                    let value = f32::from(multiplicand) * self.delta + self.minimum + last;
                    if self.sequence {
                        last = value;
                    }
                    put(index, value);
                }
                Ok(())
            }
            _ => Err(Fail::Bad(
                "a codebook without a value table is used for vectors",
            )),
        }
    }
}

/// Builds the prefix-code tree: each entry, in order, takes the lowest
/// codeword of its length that is still free.
struct TreeBuilder {
    nodes: Vec<[u32; 2]>,
    /// The depth of each node's children.
    depth: Vec<u8>,
    /// The shallowest depth with a free position below each node.
    free: Vec<u8>,
    limit: usize,
}

impl TreeBuilder {
    fn new(used: u32) -> Self {
        Self {
            nodes: vec![[ABSENT; 2]],
            depth: vec![1],
            free: vec![1],
            // A complete tree over `used` leaves has `used - 1` inner nodes.
            limit: (used as usize).max(2) - 1,
        }
    }

    fn insert(&mut self, entry: u32, length: u8) -> Result<(), OggError> {
        const OVER: OggError = OggError::Header("codebook lengths leave no free codeword");
        let mut path = [0usize; 33];
        let mut steps = 0;
        let mut node = 0usize;
        loop {
            path[steps] = node;
            steps += 1;
            let side = (0..2).find(|&side| {
                let child = self.nodes[node][side];
                child == ABSENT || (child & LEAF == 0 && self.free[child as usize] <= length)
            });
            let Some(side) = side else {
                return Err(OVER);
            };
            let child = self.nodes[node][side];
            if child != ABSENT {
                node = child as usize;
                continue;
            }
            // Free from here down: take the leftmost position at `length`.
            let mut side = side;
            let mut depth = self.depth[node];
            while depth < length {
                if self.nodes.len() >= self.limit {
                    return Err(OggError::Header(
                        "codebook lengths do not fill the code tree",
                    ));
                }
                let made = self.nodes.len();
                self.nodes.push([ABSENT; 2]);
                self.depth.push(depth + 1);
                self.free.push(depth + 1);
                self.nodes[node][side] = made as u32;
                node = made;
                side = 0;
                depth += 1;
                path[steps] = node;
                steps += 1;
            }
            self.nodes[node][side] = LEAF | entry;
            break;
        }
        for &node in path[..steps].iter().rev() {
            self.free[node] = self.nodes[node]
                .iter()
                .map(|&child| match child {
                    ABSENT => self.depth[node],
                    leaf if leaf & LEAF != 0 => FULL,
                    inner => self.free[inner as usize],
                })
                .min()
                .unwrap_or(FULL);
        }
        Ok(())
    }
}

/// A 32-bit packed float: 21 bits of mantissa, 10 of exponent biased by
/// 788, and a sign.
fn unpack_float(word: u32) -> f32 {
    let mantissa = f64::from(word & 0x1F_FFFF);
    let exponent = u64::from((word >> 21) & 0x3FF);
    // 2^(exponent - 788), built from its bits: always a normal `f64`.
    let scale = f64::from_bits((exponent + 1023 - 788) << 52);
    let value = mantissa * scale;
    (if word & 0x8000_0000 != 0 {
        -value
    } else {
        value
    }) as f32
}

/// The greatest `r` with `r^dimensions <= entries`.
fn lattice_values(entries: u32, dimensions: usize) -> u64 {
    let fits = |root: u64| {
        let mut power = 1u64;
        for _ in 0..dimensions {
            power = power.saturating_mul(root);
            if power > u64::from(entries) {
                return false;
            }
        }
        true
    };
    if dimensions == 1 {
        return u64::from(entries);
    }
    let mut root = 0u64;
    while fits(root + 1) {
        root += 1;
    }
    root
}

const TRUNCATED: OggError = OggError::Header("setup header truncated");

struct Setup<'a> {
    bits: BitReader<'a>,
}

impl Setup<'_> {
    fn read(&mut self, count: u32) -> Result<u32, OggError> {
        self.bits.read(count).map_err(|_| TRUNCATED)
    }

    fn flag(&mut self) -> Result<bool, OggError> {
        Ok(self.read(1)? == 1)
    }

    /// An index below `count`, read from 8 bits.
    fn index(&mut self, count: usize, reason: &'static str) -> Result<u8, OggError> {
        let index = self.read(8)?;
        if index as usize >= count {
            return Err(OggError::Header(reason));
        }
        Ok(index as u8)
    }

    fn codebook(&mut self, budget: &mut u32) -> Result<Codebook, OggError> {
        if self.read(24)? != 0x56_4342 {
            return Err(OggError::Header("codebook sync pattern missing"));
        }
        let dimensions = self.read(16)? as usize;
        let entries = self.read(24)?;
        if dimensions == 0 {
            return Err(OggError::Header("codebook with zero dimensions"));
        }
        if entries > *budget {
            return Err(OggError::Unsupported("more than 1048576 codebook entries"));
        }
        *budget -= entries;
        let mut lengths = vec![0u8; entries as usize];
        if self.flag()? {
            let mut entry = 0u32;
            let mut length = self.read(5)? + 1;
            while entry < entries {
                let run = self.read(ilog(entries - entry))?;
                if run > entries - entry || length > 32 {
                    return Err(OggError::Header("ordered codebook lengths overrun"));
                }
                lengths[entry as usize..(entry + run) as usize].fill(length as u8);
                entry += run;
                length += 1;
            }
        } else {
            let sparse = self.flag()?;
            for length in &mut lengths {
                if !sparse || self.flag()? {
                    *length = self.read(5)? as u8 + 1;
                }
            }
        }
        let used = lengths.iter().filter(|&&length| length != 0).count() as u32;
        let mut single = 0;
        let mut nodes = Vec::new();
        if used == 1 {
            single = lengths.iter().position(|&length| length != 0).unwrap_or(0) as u32;
        } else if used > 1 {
            let mut tree = TreeBuilder::new(used);
            for (entry, &length) in lengths.iter().enumerate() {
                if length != 0 {
                    tree.insert(entry as u32, length)?;
                }
            }
            if tree.free[0] != FULL {
                return Err(OggError::Header(
                    "codebook lengths do not fill the code tree",
                ));
            }
            nodes = tree.nodes;
        }
        drop(lengths);
        let lookup = self.read(4)? as u8;
        let mut book = Codebook {
            dimensions,
            entries,
            used,
            single,
            nodes,
            lookup,
            minimum: 0.0,
            delta: 0.0,
            sequence: false,
            values: 0,
            multiplicands: Vec::new(),
        };
        match lookup {
            0 => {}
            1 | 2 => {
                book.minimum = unpack_float(self.read(32)?);
                book.delta = unpack_float(self.read(32)?);
                let value_bits = self.read(4)? + 1;
                book.sequence = self.flag()?;
                book.values = if lookup == 1 {
                    lattice_values(entries, dimensions)
                } else {
                    u64::from(entries) * dimensions as u64
                };
                if book.values.saturating_mul(u64::from(value_bits)) > self.bits.remaining() as u64
                {
                    return Err(TRUNCATED);
                }
                book.multiplicands = (0..book.values)
                    .map(|_| self.read(value_bits).map(|value| value as u16))
                    .collect::<Result<_, _>>()?;
            }
            _ => return Err(OggError::Header("codebook lookup type above 2")),
        }
        Ok(book)
    }

    fn floor(&mut self, books: usize) -> Result<Floor, OggError> {
        const BOOK: &str = "floor names a codebook that does not exist";
        match self.read(16)? {
            0 => return Err(OggError::Unsupported("floor type 0")),
            1 => {}
            _ => return Err(OggError::Header("floor type above 1")),
        }
        let partitions = self.read(5)? as usize;
        let mut floor = Floor {
            partition_classes: Vec::with_capacity(partitions),
            class_dimensions: [0; 16],
            class_subclasses: [0; 16],
            class_masterbooks: [0; 16],
            subclass_books: [[-1; 8]; 16],
            multiplier: 0,
            xs: vec![0],
            sorted: Vec::new(),
            low: Vec::new(),
            high: Vec::new(),
        };
        let mut classes = 0;
        for _ in 0..partitions {
            let class = self.read(4)? as u8;
            classes = classes.max(usize::from(class) + 1);
            floor.partition_classes.push(class);
        }
        for class in 0..classes {
            floor.class_dimensions[class] = self.read(3)? as u8 + 1;
            floor.class_subclasses[class] = self.read(2)? as u8;
            if floor.class_subclasses[class] != 0 {
                floor.class_masterbooks[class] = self.index(books, BOOK)?;
            }
            for slot in 0..1 << floor.class_subclasses[class] {
                let book = self.read(8)? as i16 - 1;
                if book >= books as i16 {
                    return Err(OggError::Header(BOOK));
                }
                floor.subclass_books[class][slot] = book;
            }
        }
        floor.multiplier = self.read(2)? as u8 + 1;
        let range_bits = self.read(4)?;
        floor.xs.push(1 << range_bits);
        for &class in &floor.partition_classes {
            for _ in 0..floor.class_dimensions[usize::from(class)] {
                floor.xs.push(self.read(range_bits)?);
            }
        }
        let points = floor.xs.len();
        if points > MAX_FLOOR_POINTS {
            return Err(OggError::Header("floor with more than 65 points"));
        }
        floor.sorted = (0..points as u8).collect();
        floor
            .sorted
            .sort_by_key(|&point| floor.xs[usize::from(point)]);
        if floor
            .sorted
            .windows(2)
            .any(|pair| floor.xs[usize::from(pair[0])] == floor.xs[usize::from(pair[1])])
        {
            return Err(OggError::Header("floor points share a position"));
        }
        // For each point, the nearest earlier point on each side of it.
        for point in 0..points {
            let x = floor.xs[point];
            let earlier = || (0..point).map(|other| (floor.xs[other], other as u8));
            let low = earlier().filter(|&(other, _)| other < x).max();
            let high = earlier().filter(|&(other, _)| other > x).min();
            floor.low.push(low.map_or(0, |(_, index)| index));
            floor.high.push(high.map_or(0, |(_, index)| index));
        }
        Ok(floor)
    }

    fn residue(&mut self, books: &[Codebook]) -> Result<Residue, OggError> {
        const BOOK: &str = "residue names a codebook that does not exist";
        let kind = self.read(16)?;
        if kind > 2 {
            return Err(OggError::Header("residue type above 2"));
        }
        let begin = self.read(24)? as usize;
        let end = self.read(24)? as usize;
        let partition = self.read(24)? as usize + 1;
        let classes = self.read(6)? as usize + 1;
        let classbook = self.index(books.len(), BOOK)?;
        let mut cascades = [0u32; 64];
        for cascade in &mut cascades[..classes] {
            let low = self.read(3)?;
            let high = if self.flag()? { self.read(5)? } else { 0 };
            *cascade = high << 3 | low;
        }
        let mut stages = vec![[-1i16; 8]; classes];
        let mut passes = 0;
        for (class, stage) in stages.iter_mut().enumerate() {
            for (pass, slot) in stage.iter_mut().enumerate() {
                if cascades[class] >> pass & 1 == 1 {
                    let book = self.index(books.len(), BOOK)?;
                    if books[usize::from(book)].lookup == 0 {
                        return Err(OggError::Header("residue codebook without a value table"));
                    }
                    *slot = i16::from(book);
                    passes = passes.max(pass + 1);
                }
            }
        }
        // Every class number a codeword can spell must exist.
        let book = &books[usize::from(classbook)];
        let mut spelled = 1u64;
        for _ in 0..book.dimensions {
            spelled = spelled.saturating_mul(classes as u64);
            if spelled > u64::from(book.entries) {
                return Err(OggError::Header("residue classbook has too few entries"));
            }
        }
        Ok(Residue {
            kind: kind as u8,
            begin,
            end,
            partition,
            classes,
            classbook,
            stages,
            passes,
        })
    }

    fn mapping(
        &mut self,
        channels: usize,
        floors: usize,
        residues: usize,
    ) -> Result<Mapping, OggError> {
        if self.read(16)? != 0 {
            return Err(OggError::Header("mapping type is not 0"));
        }
        let submaps = if self.flag()? {
            self.read(4)? as usize + 1
        } else {
            1
        };
        let mut coupling = Vec::new();
        if self.flag()? {
            let steps = self.read(8)? + 1;
            let width = ilog(channels as u32 - 1);
            for _ in 0..steps {
                let magnitude = self.read(width)? as usize;
                let angle = self.read(width)? as usize;
                if magnitude == angle || magnitude >= channels || angle >= channels {
                    return Err(OggError::Header(
                        "channel coupling names a bad channel pair",
                    ));
                }
                coupling.push((magnitude, angle));
            }
        }
        if self.read(2)? != 0 {
            return Err(OggError::Header("mapping reserved field is not 0"));
        }
        let mut mux = vec![0u8; channels];
        if submaps > 1 {
            for slot in &mut mux {
                *slot = self.read(4)? as u8;
                if usize::from(*slot) >= submaps {
                    return Err(OggError::Header(
                        "mapping names a submap that does not exist",
                    ));
                }
            }
        }
        let mut parts = Vec::with_capacity(submaps);
        for _ in 0..submaps {
            self.read(8)?; // unused time configuration
            let floor = self.index(floors, "mapping names a floor that does not exist")?;
            let residue = self.index(residues, "mapping names a residue that does not exist")?;
            parts.push((usize::from(floor), usize::from(residue)));
        }
        Ok(Mapping {
            coupling,
            mux,
            submaps: parts,
        })
    }
}

/// A floor type 1 configuration.
pub(super) struct Floor {
    pub partition_classes: Vec<u8>,
    pub class_dimensions: [u8; 16],
    pub class_subclasses: [u8; 16],
    pub class_masterbooks: [u8; 16],
    /// Codebook per subclass, -1 for none.
    pub subclass_books: [[i16; 8]; 16],
    pub multiplier: u8,
    /// The curve's point positions, in stream order.
    pub xs: Vec<u32>,
    /// Point indices by rising position.
    pub sorted: Vec<u8>,
    /// Per point, the earlier points nearest below and above it.
    pub low: Vec<u8>,
    pub high: Vec<u8>,
}

pub(super) struct Residue {
    pub kind: u8,
    pub begin: usize,
    pub end: usize,
    pub partition: usize,
    pub classes: usize,
    pub classbook: u8,
    /// Per class, the codebook of each pass, -1 for none.
    pub stages: Vec<[i16; 8]>,
    /// Passes that have a codebook in some class.
    pub passes: usize,
}

pub(super) struct Mapping {
    /// Magnitude and angle channel of each coupling step.
    pub coupling: Vec<(usize, usize)>,
    /// The submap of each channel.
    pub mux: Vec<u8>,
    /// The floor and residue of each submap.
    pub submaps: Vec<(usize, usize)>,
}

#[derive(Clone, Copy)]
pub(super) struct Mode {
    pub long: bool,
    pub mapping: u8,
}

pub(super) struct SetupTables {
    pub books: Vec<Codebook>,
    pub floors: Vec<Floor>,
    pub residues: Vec<Residue>,
    pub mappings: Vec<Mapping>,
    pub modes: Vec<Mode>,
}

pub(super) fn parse_setup(packet: &[u8], channels: usize) -> Result<SetupTables, OggError> {
    if !is_header(packet, 5) {
        return Err(OggError::Header("missing setup header"));
    }
    let mut setup = Setup {
        bits: BitReader::new(&packet[7..]),
    };
    let mut budget = MAX_CODEBOOK_ENTRIES;
    let mut books = Vec::new();
    for _ in 0..setup.read(8)? + 1 {
        books.push(setup.codebook(&mut budget)?);
    }
    for _ in 0..setup.read(6)? + 1 {
        if setup.read(16)? != 0 {
            return Err(OggError::Header("time-domain transform is not 0"));
        }
    }
    let mut floors = Vec::new();
    for _ in 0..setup.read(6)? + 1 {
        floors.push(setup.floor(books.len())?);
    }
    let mut residues = Vec::new();
    for _ in 0..setup.read(6)? + 1 {
        residues.push(setup.residue(&books)?);
    }
    let mut mappings = Vec::new();
    for _ in 0..setup.read(6)? + 1 {
        mappings.push(setup.mapping(channels, floors.len(), residues.len())?);
    }
    let mut modes = Vec::new();
    for _ in 0..setup.read(6)? + 1 {
        let long = setup.flag()?;
        if setup.read(16)? != 0 || setup.read(16)? != 0 {
            return Err(OggError::Header("mode window or transform type is not 0"));
        }
        let mapping = setup.index(mappings.len(), "mode names a mapping that does not exist")?;
        modes.push(Mode { long, mapping });
    }
    if !setup.flag()? {
        return Err(OggError::Header("setup header framing bit unset"));
    }
    Ok(SetupTables {
        books,
        floors,
        residues,
        mappings,
        modes,
    })
}
