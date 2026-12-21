# SPEC-010: Sound Effect Names and ACM Audio Decoding

## Clean-Room Rules for Research Agents
- Document ONLY binary file layouts (byte offsets, endianness, data types), mathematical formulas, state transitions, and observable behavior.
- DO NOT copy C/C++ code, struct definitions, function names, or internal variable names from the reference implementation.
- Provide small synthetic hex/text test vectors at the bottom of the specification.

## 1. Overview & Scope

This specification describes the compressed `.ACM` audio format used for sound effects, speech, and music, the exact decoding of that format to 16-bit PCM, the playback format assigned to decoded effect and speech audio, the construction of sound-effect file names from game state, the lookup and alias chain used to find an effect file, speech file paths, distance-based effect volume, the `.LIP` phoneme file that goes with each dialogue speech file, and the lip-sync rule that turns playback position into talking-head speech frames.

Evidence comes from two sources:

- Static inspection of reference revision R1, targeting 32-bit Windows.
- Measurements over the local unpacked corpus: all **2511** `.ACM` files (864 under `sound/sfx`, 1646 under `sound/speech`, 1 under `data`), decoded by a research-side oracle that follows the rules below. The oracle tables are in `oracle/SPEC-010/` (section 4.6). No original executable was run; corpus agreement shows these rules are self-consistent with the shipped assets, not that the original game produced identical bytes.
- A parse of all **1601** `.LIP` files under `sound/speech` with the section 2.6 layout, checked against the header of each companion `.ACM` (section 5).

Compatibility tags follow project policy. **[Must-match]** marks behavior an implementation must reproduce exactly: decoded PCM, file layouts, name strings, and formulas. **[May-improve]** marks reference behavior that comes from memory-safety defects or unbounded loops. An implementation must not reproduce that behavior as undefined behavior; it must instead do what the tag text says (an explicit error, or a bounded result). Where a [May-improve] case never occurs in the corpus, this is stated.

**Revision 2 (2026-12-01)** adds section 6, Ogg Vorbis audio in mod layers: the portable decoder, its refusals, the conversion to the mixer's format and the loop comments. It changes nothing in sections 1 to 5, and a session with no Ogg file in a layer decodes and plays exactly what it did. Section 6 is written by the implementing side on the owner's brief of 2026-12-01 (`docs/ogg-audio-streaming.md`), from public format documents only; its provenance and decisions are in sections 6.1 and 6.12.

**Revision 3 (2026-12-20)** adds section 7, mod-layer voices and positioned sounds: dialogue speech with no talking head, the voiced bark of SPEC-024a's `mod_speak`, and the positioned effect of its `mod_play_sfx_at`. It changes nothing in sections 1 to 6. A session with no mod layer, or whose scripts never call those words, plays exactly what it did, sample for sample. Its provenance, revision history and decisions are in sections 7.1 and 7.8.

**Revision 4 (2026-12-21)** adds section 8, MP3 (MPEG-1 and MPEG-2 Layer III) audio in mod layers: the portable decoder, its refusals and safe rules, and an `.mp3` beside an `.acm` name wherever an `.ogg` is looked for. It also adds section 6.14, chained Ogg Vorbis streams. It changes nothing in sections 1 to 5, and a session with no `.mp3` file and no chained Ogg file in a layer decodes and plays exactly what it did. Its provenance, revision history and decisions are in sections 8.1 and 8.11 (and 6.14 for chained streams).

Out of scope: background-music streaming and fade control, the decoded-effect cache, and the script-opcode wrappers. Volume levels and their mapping to device attenuation are in section 3.13. Talking-head art selection, fidgets, and the phoneme-to-frame table are in SPEC-006 section 3.11; this document gives only the lip-sync timing that drives them. The wrappers are covered by SPEC-005 by opcode number (`0x80A3`, `0x80A5`, `0x813D`-`0x8142`); this document gives the name builders those opcodes call. Animation suffix letters are defined in SPEC-007 section 2.2, prototype layouts in SPEC-003, archive lookup in SPEC-008, and message sound fields in SPEC-002.

## 2. Binary Layout / Data Format (Byte Offset Tables)

### 2.1 Numeric and Bit-Order Conventions

All multi-byte fields of the ACM header are **little-endian**. This is the opposite of the big-endian prototype, map, and archive formats in SPEC-003 and SPEC-008.

After the header, an ACM file is one continuous **LSB-first bitstream**. Bit *i* of the stream is bit `i mod 8` (weight `2^(i mod 8)`) of byte `floor(i / 8)`. A *w*-bit field read at stream position *p* has value `sum(bit[p+j] * 2^j for j in 0..w-1)`. Equivalently, the reader keeps a little-endian accumulator, appends each new byte above the bits it already holds, and takes fields from the low end. Fields are not byte-aligned, and blocks begin wherever the previous block ended. **[Must-match]**

The header itself is also read through this bit reader. Because every header field is a whole number of bytes, it is identical to the plain byte layout in section 2.2.

Decoded samples are signed 16-bit two's-complement values, emitted in **little-endian** byte order.

### 2.2 ACM Header (14 bytes)

| Offset | Bytes | Type | Meaning |
| --- | ---: | --- | --- |
| `0x00` | 3 | bytes | Signature `97 28 03` (24-bit LSB-first value `0x032897`) |
| `0x03` | 1 | u8 | Version; must be `01` |
| `0x04` | 4 | u32 LE | Total sample count *N*: number of 16-bit samples to emit, counting all channels together |
| `0x08` | 2 | u16 LE | Header channel count |
| `0x0A` | 2 | u16 LE | Header sample rate in Hz |
| `0x0C` | 2 | u16 LE | Packed word *W*: levels `L = W & 0x000F`; rows `R = W >> 4` (0-4095) |

Derived values: column count `C = 2^L`; block size `R x C` samples.

Signature or version mismatch is a load failure, and the file plays nothing. **[Must-match]**

The sample count is stored as two 16-bit halves, low half first. That is the same as a single little-endian u32, and implementations may read it as one.

Corpus: every file has signature and version as above, `R = 16`, and `L = 7` (871 files) or `L = 8` (1640 files). Every file declares 22050 Hz. All 864 effect files declare 1 channel; all 1646 speech files and `data/kill13b.acm` declare **2 channels** (see section 3.6).

### 2.3 Block Bitstream Layout

The bitstream after the header is a sequence of blocks. Each block encodes `R x C` samples, stored row-major: sample `(row r, column c)` is block element `r x C + c`.

| Field | Width (bits) | Meaning |
| --- | ---: | --- |
| Step exponent *k* | 4 | Step-table half size is `2^k` |
| Step *s* | 16 | Unsigned step value 0-65535 |
| Then, for each column `c = 0 .. C-1` in order: |  |  |
| Column format *f* | 5 | Selects the coding of this column's *R* values (section 2.4) |
| Column payload | variable | Exactly *R* values for column *c*, rows 0 to R-1 in order |

All of column 0's payload comes before column 1's format field, and so on. Blocks continue until *N* samples have been emitted (section 3.5). There is no block count, length prefix, or end marker. **[Must-match]**

### 2.4 Column Format Codes

The step table `T` is defined in section 3.2; `T[j]` is a signed table entry. In the prefix-code rows below, "bit *b*" means the *b*-th not-yet-consumed bit of the column payload, numbering from bit 0. A code consumes only the bits listed for its case.

| *f* | Coding of one column (repeat until *R* values are produced) |
| ---: | --- |
| 0 | No payload bits. All *R* values are 0. |
| 1, 2 | Reserved: decoding fails (section 3.7). |
| 3-16 | Each value is an *f*-bit field *v*; the value is `T[v - 2^(f-1)]`. |
| 17 | bit0=0: two zeros (1 bit). bit0=1, bit1=0: one zero (2 bits). bit0=1, bit1=1: one value, `T[+1]` if bit2=1 else `T[-1]` (3 bits). |
| 18 | bit0=0: one zero (1 bit). bit0=1: `T[+1]` if bit1=1 else `T[-1]` (2 bits). |
| 19 | 5-bit field *v*. Base-3 digits `d0 = v mod 3`, `d1 = floor(v/3) mod 3`, `d2 = floor(v/9)` give three values `T[d0-1]`, `T[d1-1]`, `T[d2-1]`, in that order. |
| 20 | bit0=0: two zeros (1 bit). bit0=1, bit1=0: one zero (2 bits). bit0=1, bit1=1: one value from bits 2-3 (4 bits): `(bit3,bit2)` = `00`, `01`, `10`, `11` give `T[-2]`, `T[-1]`, `T[+1]`, `T[+2]`. |
| 21 | bit0=0: one zero (1 bit). bit0=1: one value from bits 1-2 (3 bits): `(bit2,bit1)` = `00`, `01`, `10`, `11` give `T[-2]`, `T[-1]`, `T[+1]`, `T[+2]`. |
| 22 | 7-bit field *v*. Base-5 digits `d0 = v mod 5`, `d1 = floor(v/5) mod 5`, `d2 = floor(v/25)` give `T[d0-2]`, `T[d1-2]`, `T[d2-2]`. |
| 23 | bit0=0: two zeros (1 bit). bit0=1, bit1=0: one zero (2 bits). bits 0-2 = 1,1,0: `T[+1]` if bit3=1 else `T[-1]` (4 bits). bits 0-2 = 1,1,1: one value from `t = (bit4,bit3)` (5 bits): t = 0, 1, 2, 3 give `T[-3]`, `T[-2]`, `T[+2]`, `T[+3]`. |
| 24 | bit0=0: one zero (1 bit). bit0=1, bit1=0: `T[+1]` if bit2=1 else `T[-1]` (3 bits). bit0=1, bit1=1: one value from `t = (bit3,bit2)` (4 bits): t = 0, 1, 2, 3 give `T[-3]`, `T[-2]`, `T[+2]`, `T[+3]`. |
| 25 | Reserved: decoding fails. |
| 26 | bit0=0: two zeros (1 bit). bit0=1, bit1=0: one zero (2 bits). bit0=1, bit1=1: one value from `t = (bit4,bit3,bit2)` (5 bits): t = 0..7 give `T[-4]`, `T[-3]`, `T[-2]`, `T[-1]`, `T[+1]`, `T[+2]`, `T[+3]`, `T[+4]`. |
| 27 | bit0=0: one zero (1 bit). bit0=1: one value from `t = (bit3,bit2,bit1)` (4 bits), mapped as in format 26. |
| 28 | Reserved: decoding fails. |
| 29 | 7-bit field *v*. Base-11 digits `d0 = v mod 11`, `d1 = floor(v/11)` give `T[d0-5]`, `T[d1-5]`. |
| 30, 31 | Reserved: decoding fails. |

Rules shared by all formats **[Must-match]**:

- When a column needs only one more value, a two-zeros code still consumes its 1 bit but stores a single zero. A grouped code (formats 19, 22, 29) still consumes its whole field, and the digits that would fall past row *R-1* are discarded. Nothing carries over to the next column.
- The zero produced by a zero code is literal 0, not a table lookup.
- Out-of-range grouped fields decode as all-minimum digits: format 19 with `v >= 27` gives three `T[-1]`; format 22 with `v >= 125` gives three `T[-2]`; format 29 with `v >= 121` gives two `T[-5]`. The corpus never contains such fields.

Corpus usage of formats (column count over all blocks): 0, 3-14, 17-24, 26, 27 and 29 occur. Formats 15 and 16 and all reserved codes never occur.

### 2.5 Prototype Bytes Used by Sound Names

These one-byte fields are listed as "uninterpreted" or "sound code" in SPEC-003. Their sound meaning is:

| Prototype | File offset | Meaning |
| --- | --- | --- |
| Item (any subtype) | `0x38` | Item sound byte; used as the container sound letter |
| Weapon item | `0x79` (weapon payload `0x40`) | Weapon sound byte |
| Scenery (any subtype) | `0x28` | Scenery sound byte; used as the door sound letter |

The corpus confirms these offsets. All 17 containers with a nonzero item sound byte use `A`-`D`, and every name built from them exists. All 42 doors use scenery sound bytes `A`-`R`, and every resulting open/close name exists. The other 60 containers and all non-container items hold zero, as do non-door scenery prototypes. Weapon sound bytes are ASCII digits and uppercase letters (`oracle/SPEC-010/sfx-proto-bytes.tsv`).

### 2.6 `.LIP` Phoneme File

A `.LIP` file gives the mouth shapes for one dialogue speech file. It holds a header, a phoneme table, and a marker table. Every multi-byte integer is a **big-endian** 32-bit two's-complement value, as in the archive and prototype formats. This is the opposite of the little-endian ACM header in section 2.2. The tables in this section are `[Must-match]`.

**Version 2 header (44 bytes).** All corpus files use this version.

| Offset | Bytes | Type | Meaning |
| --- | ---: | --- | --- |
| `0x00` | 4 | s32 BE | Version: 2 |
| `0x04` | 4 | s32 BE | Not used. Corpus: always 22528 (`0x5800`) |
| `0x08` | 4 | s32 BE | Flags. Bit 0 (value 1) is the repeat flag (section 3.12); no other bit is used. Corpus: 0 in 1501 files, 4 in 100 files |
| `0x0C` | 4 | s32 BE | Not used. Corpus: 0 |
| `0x10` | 4 | s32 BE | Speech length in bytes. Not used at playback. Corpus: 2N in 6 files and 2N + 1 in 1595 files, where N is the companion ACM sample count (section 2.2) |
| `0x14` | 4 | s32 BE | Phoneme count P |
| `0x18` | 4 | s32 BE | Not used. Corpus: 0 |
| `0x1C` | 4 | s32 BE | Marker count M |
| `0x20` | 8 | bytes | Audio stem: the companion ACM name with no directory or extension, padded with zero bytes. All 8 bytes may be name characters, with no terminator |
| `0x28` | 4 | bytes | Not used. Corpus: `VOC` and a zero byte |

**Phoneme table**, at `0x2C`: P bytes. Each byte is a phoneme number 0-41. SPEC-006 section 3.11 maps phoneme numbers to speech frames.

**Marker table**, at `0x2C + P`: M entries of 8 bytes each.

| Entry offset | Bytes | Type | Meaning |
| --- | ---: | --- | --- |
| +0 | 4 | s32 BE | Marker type, 0 or 1. Checked when loading (section 3.12), otherwise not used |
| +4 | 4 | s32 BE | Position: a byte offset into the decoded speech PCM |

The file is `44 + P + 8M` bytes long. Nothing after the marker table is read.

**Units.** Speech plays as mono 16-bit samples at 22050 Hz (section 3.6). A position therefore counts **bytes of decoded PCM**, two per sample: sample *s* starts at byte `2s`, and one second is 44100 bytes. The time of a marker is `position / 44100` seconds after the speech starts. Positions are not sample counts, ACM block numbers, or milliseconds. `[Must-match]` Corpus evidence: the length word at `0x10` is always 2N or 2N + 1, and the last marker always lies within -3019 to +24093 bytes of 2N, that is, -68 ms to +546 ms of the audio end. 36417 marker positions are odd numbers; that is valid, because the playback position is a byte count.

**Pairing.** Phoneme *i* is shown from marker *i* to marker *i* + 1. The last marker is the end-of-speech marker and has no phoneme of its own, so a well-formed file has `P = M - 1`. `[Must-match]` Corpus: `P = M - 1` in all 1601 files.

**Version 1 header (360 bytes)** `[May-improve]`. No corpus file uses it. The reference reads it as follows, and the phoneme table then starts at `0x168`:

| Offset | Bytes | Meaning |
| --- | ---: | --- |
| `0x00` | 4 | Version: 1 |
| `0x04` | 4 | Not used |
| `0x08` | 4 | Flags, as in version 2 |
| `0x0C`, `0x14`, `0x18`, `0x30` | 4 each | Values the reference stores where it keeps its own audio handle and table addresses |
| `0x10`, `0x1C`, `0x20`, `0x28`, and the 7 words at `0x34`-`0x4F` | 4 each | Not used (`0x20` is a start offset that loading always resets to 0) |
| `0x24` | 4 | Phoneme count P |
| `0x2C` | 4 | Marker count M |
| `0x50` | 8 | Audio stem, as in version 2 |
| `0x58`-`0x167` | 272 | Not used |

The reference later releases or deletes whatever the words at `0x0C` and `0x14` hold, as if they were its own resources. Safe rule: ignore the four words at `0x0C`, `0x14`, `0x18`, and `0x30`. An implementation may instead reject version 1 files and handle them as a missing `.LIP` (section 3.12).

## 3. Behavioral Rules & Edge Cases

### 3.1 Bit Supply and End of File

The bit reader takes bytes in file order. Once the file is exhausted, it supplies **zero bytes** without limit. **[Must-match]**

The reader often requests more bits than it will consume. Fixed-width fields need all their bits, but prefix-code formats look ahead by their longest code length: format 17 looks ahead 3 bits, formats 20 and 24 look ahead 4 bits, and formats 23 and 26 look ahead 5 bits. A one-bit code at the end of the file can therefore need up to 4 bits beyond the last stored byte. Those look-ahead bits must read as zero, and running out of data during look-ahead must not be treated as an error. Corpus: 2178 files need 1 zero byte past EOF and 135 need 2; only 198 end exactly on a byte. Every stored byte is consumed in all 2511 files.

A file truncated in the middle of real block data decodes by the same zero-supply rule. Zero bits decode deterministically: step exponent 0, step 0, format 0 in every column. That produces silent coefficients, but the carry state of section 3.4 still evolves, so the output is not necessarily silent. **[May-improve]**: an implementation may instead reject a file whose decoding needs a block header to start at or after EOF. It must not read beyond its buffer. No corpus file starts a block past EOF.

### 3.2 Step Table

At the start of each block, after reading *k* and *s*, set:

- `T[j] = wrap16(j x s)` for `j = 0 .. 2^k - 1`
- `T[-j] = wrap16(-j x s)` for `j = 1 .. 2^k`

Here `wrap16(x)` keeps the low 16 bits of the two's-complement value and reinterprets them as signed (`x mod 65536`, then subtract 65536 if the result is at least 32768). Entries hold 16-bit values even though block elements are 32-bit. For example, step 40000 gives `T[+1] = -25536` and `T[-1] = +25536`. **[Must-match]** (No corpus file reaches a wrapped entry, but the rule is cheap and exact.)

The table is asymmetric: it is filled for indexes `-2^k .. 2^k - 1`, so `T[+2^k]` is never written.

A column code that indexes outside the filled range reads a table entry left over from an earlier block, or from another file (the reference shares one table across all decoders), or from uninitialized memory. **[May-improve]**: an implementation must report a decode error for that file. For example, a format-29 column in a block with `k = 0` needs `T[±5]`. Format *f* in 3-16 is in range exactly when `f - 1 <= k`. No corpus file performs an out-of-range access.

### 3.3 Decoding One Block

1. Read *k* and *s*, then rebuild `T`.
2. For each column `c = 0 .. C-1`: read *f*, then produce *R* values by section 2.4, storing value *i* at block element `i x C + c`.
3. If any column format is reserved, the block fails (section 3.7).
4. Apply the inverse transform of section 3.4 to the block (skipped when `L = 0`).
5. Emit samples as in section 3.5.

### 3.4 Inverse Transform (Lifting)

When `L = 0`, block elements are output directly, with no transform and no bias. **[Must-match]**

When `L >= 1`, the decoder keeps carry pairs that **persist from block to block for the whole file**, all starting at zero. Level 1 has `C/2` pairs, level 2 has `C/4`, and so on down to level *L*, which has one pair. **[Must-match]**

**Row chunks.** Let `Q = max(1, floor(2048 / C) - 2)`. Each block is processed in consecutive chunks of `r = min(Q, rows remaining)` rows, starting at row 0. With `R = 16`, `L = 7` (Q = 14) gives chunks 14 and 2, and `L = 8` (Q = 6) gives chunks 6, 6, and 4.

**One lifting pass** over a region viewed as `M` rows by `K` columns (row-major, contiguous), with one carry pair `(a, b)` per column: for each column *x* independently, load `(a, b)` from that column's carry, then for each row pair `(2i, 2i+1)`, `i = 0 .. M/2 - 1`, with inputs `x0 = e[2i][x]` and `x1 = e[2i+1][x]`:

- `e[2i][x]   = x0 + 2b + a`
- `e[2i+1][x] = 2 x0 - b - x1`
- then `a = x0` and `b = x1` (the **input** values, not the outputs)

After the last pair, store `(a, b)` back into the column's carry. All arithmetic is 32-bit two's-complement with wraparound.

**Per chunk** of *r* rows, which is `r x C` contiguous elements:

1. View the chunk as `2r` rows by `C/2` columns and run one lifting pass with the level-1 carries. Then store each level-1 carry as `wrap16(a)`, `wrap16(b)`; the level-1 carries hold signed 16-bit values. **[Must-match]**
2. Add 1 to the element in column 0 of each of those `2r` rows. **[Must-match]**
3. For level `j = 2 .. L`: view the same chunk as `2^j x r` rows by `C / 2^j` columns and run one lifting pass with the level-*j* carries. These carries keep full 32-bit values.

These views reinterpret the same contiguous elements with different row widths. They are not transposes.

Corpus: no level-1 carry ever needs truncation, and decoding with full 32-bit level-1 carries and a 32-bit step table gives byte-identical PCM for all 2511 files.

**Odd chunks [May-improve].** The pairwise rule above needs an even number of rows, `2r` (always even) at level 1 and `2^j x r` at deeper levels. For odd *r*, the reference's level-1 code processes rows in groups of four. If *r* is 1, it skips the level-1 pass entirely. If *r* is odd and at least 3, it leaves the last two rows untouched and reads carry state that was never loaded. An implementation must apply the pairwise rule to all `2r` rows for every *r*. No corpus file produces an odd chunk, since every file has `R = 16` and the possible chunk sizes are 14, 2, 6, and 4.

### 3.5 Output Conversion and Sample Count

Each block yields up to `R x C` samples in block-element order (row-major). Each output sample is `wrap16(e >> L)`, where `>>` is an arithmetic (sign-propagating) right shift. Values outside the 16-bit range **wrap; they are not saturated**. **[Must-match]** Corpus: 32 effect files contain wrapped samples (124 in total, all listed in `oracle/SPEC-010/acm-wrap.tsv`). An example is `sound/sfx/mafeyebl.acm` sample 3985, where the shifted value -32828 is emitted as **+32708**. Saturating instead would give -32768 there and change the PCM hash.

Let *E* be the samples emitted so far. A block emits `min(R x C, N - E)` samples. Decoding stops once `E = N`, and no further block header is read. The rest of the final block is decoded and then discarded. **[Must-match]** The decoded byte length is `2N`.

### 3.6 Playback Format

Header channel count and sample rate do not configure effect or speech playback. **[Must-match]**

- Effects and speech are played as **mono 16-bit at the mixer rate of 22050 Hz**, whatever the header says. Each decoded sample is one mono sample.
- Background music streams are played as interleaved **stereo** at the mixer rate, whatever the header says.

The 1646 speech files declare 2 channels but are mono data. 1301 of them have an **odd** total sample count, which interleaved stereo could not have. Treating their samples as stereo frames would halve the duration and garble the speech.

### 3.7 Decode Failure and Degenerate Headers

**Reserved column format (1, 2, 25, 28, 30, 31).** The reference ends the stream at that block: samples from earlier blocks remain emitted, and nothing from the failing block is emitted. **[Must-match]** for the samples that come before the failing block. **[May-improve]**: an implementation must also report a decode error rather than a silently short sound. No corpus file contains a reserved format.

**R = 0.** Each block emits zero samples and the remaining count never decreases, so the reference never terminates. **[May-improve]**: an implementation must reject such a file with `N > 0`. A file with `N = 0` emits nothing for any *R*.

**Large L.** *L* may be up to 15 (`C = 32768`), in which case `Q = 1`. With `Q = 1`, every chunk is a single row and falls under the odd-chunk rule of section 3.4. Corpus files use only `L = 7` and `L = 8`.

### 3.8 Effect Name Construction

All builders produce a name **without** a directory or extension. Each converts ASCII `a`-`z` to uppercase, leaving every other byte unchanged. **[Must-match]** A zero byte inserted by a `%c`-style sound byte ends the name at that point. Builders return "no name" on the failures listed, and no sound is played then.

**Character effects** (object, animation code, extra selector):

1. Stem: the base token of the art list for the object's art category, at the object's art index (low 12 bits of its art identifier). For critters this is `critters.lst`. The **unaliased** row is used; the SPEC-007 alias substitution does not apply. If the index is beyond the list, there is no name. **[Must-match]**
2. Two letters: the SPEC-007 section 2.2 suffix for the animation code. The weapon code is normally bits 12-15 of the object's art identifier. For animation 38 (take out) the weapon code is the **extra selector** instead. If the suffix rule fails (weapon code 11-15, or weapon 0 for animations 38-47), there is no name. **[Must-match]**
3. Overrides of the **first** suffix letter only:
   - Animations 20 and 21 (fall back, fall front) with extra 2 (pass out) use `y`; with extra 3 (die) they use `z`.
   - Animations 16 and 17 (punch, kick) with extra 4 (contact) use `z`.
   - The other extra values are 0 (none) and 1 (knockdown); they change nothing. **[Must-match]**
4. Name = stem + two letters, uppercased. For example, the punch-contact name for stem `hmjmps` is `HMJMPSZQ`, and the pass-out fall-front name is `HMJMPSYB`.

**Weapon effects** (effect type, weapon, hit mode, target). Effect types 0-4 have letters `R` ready, `A` attack, `O` out of ammo, `F` projectile in flight, `H` hit.

- Weapon letter = the weapon sound byte (section 2.5). With no weapon it is zero, which ends the name after the second character. **[Must-match]**
- Variant digit = `1` for effect types R and O. For A, F, and H it is `1` when the hit mode is 0, 2, or 4 (left primary, right primary, punch) and `2` for every other hit mode, **including kick (5)**. **[Must-match]**
- Material letter = `X` unless the effect is H, a target is given, and the weapon damage type is not plasma (3), EMP (5), or explosion (6). Otherwise it comes from the target's prototype material (items, scenery, and walls only; other target categories count as no material). Glass, metal, or plastic (0-2) give `M`; wood (3) gives `W`; dirt, stone, or cement (4-6) give `S`; leather (7) and no material give `F`. **[Must-match]**
- Name = `W`, effect letter, weapon letter, variant digit, material letter, `XX`, `1`. Examples: `WHE1MXX1`, `WAH2XXX1`, `WRA1XXX1`.

**Open/close names** (object, action). Action letters are `O` open, `C` close, `L` lock, `N` unlock, `U` use, for actions 0-4.

- A scenery object gives `S`, action letter, `DOORS`, scenery sound byte. If the prototype cannot be loaded, the sound byte defaults to `A`. **[Must-match]**
- Any other object is treated as an item and gives `I`, action letter, `CNTNR`, item sound byte. A zero sound byte gives a 7-character name such as `IOCNTNR`, which normally matches no file. **[Must-match]**

**Formatted base names** (used only by script opcodes `0x813E`-`0x8140` and `0x8142`, whose wrappers are broken per SPEC-005):

- Ambient: `A`, base right-justified with **spaces** to at least 6 characters, `1`. For example, base `wind` gives `A  WIND1`.
- Interface/item: the same with `N`.
- Scenery: `S`, then `P` for selector 1 (passive) or `A` otherwise, action letter, base right-justified with spaces to at least 4 characters, `1`.
- Padding spaces are part of the name and of the file looked up. Bases longer than the minimum width are not truncated. **[Must-match]**

**Name length [May-improve].** The reference builds every name in a 13-byte buffer, so a name longer than 12 characters overruns it. This happens with a stem longer than 10, or an ambient/interface base longer than 10. An implementation must build the complete name in adequately sized storage. No corpus critter stem is longer than 6 characters.

**Literal names.** Fixed interface buttons use, for press/release: small red `ib1p1xx1`/`ib1lu1x1`; medium `ib2p1xx1`/`ib2lu1x1`; large `ib3p1xx1`/`ib3lu1x1`; toggle `toggle` for both. These are passed lowercase. They are not uppercased by a builder, but lookup is case-insensitive (section 3.9).

### 3.9 Effect Lookup and Alias Chain

Given name *n* and an optional owning object, try paths in order. The first archive entry that opens wins (SPEC-008 selected-database lookup; case-insensitive keys). The `.ACM` extension is appended in uppercase. **[Must-match]**

1. `sound\sfx\` + *n* + `.ACM`.
2. Only if an owning object was supplied, it is a critter, and *n* begins with uppercase `H` or `N`: let *g* = the second character of *n*. If *g* is `A`, replace it with `F` when the object's gender stat is female (1) and `M` otherwise. Any other *g*, including letters other than `F` and `M`, is kept as is. Try `sound\sfx\H` + *g* + `XXXX` + (*n* from character 7 on) + `.ACM`. The new prefix is always `H`, even when *n* began with `N`.
3. Only if step 2 ran and *g* is `F`: try `sound\sfx\HMXXXX` + (*n* from character 7 on) + `.ACM`.
4. If *n* begins with exactly `MALIEU` or `MAMTN2`, a case-sensitive match: try `sound\sfx\MAMTNT` + (*n* from character 7 on) + `.ACM`. This step does not depend on an object, and runs after steps 2-3 whenever those did not succeed.
5. Otherwise there is no sound.

Owning objects are supplied by animation-registered effects. Direct effect playback, including the `0x80A3` opcode and the literal button names, supplies none and so never takes the gender aliases. Step 4 still applies to it. The case-sensitive prefix test means lowercase `malieuan` does not alias, while `MALIEUAN` resolves to `MAMTNTAN`. **[Must-match]**

"*n* from character 7 on" assumes a name of at least 6 characters. **[May-improve]**: for a shorter *n*, the suffix is empty; the reference reads past the string end.

**Active effect limit.** At most 4 effects may be loaded or playing at once. A fifth request fails immediately, with nothing evicted. **[May-improve]**: a mixer with more voices is acceptable, as long as a request is never satisfied by stopping an earlier effect.

### 3.10 Speech File Paths

Dialogue speech uses the talking head's base stem from the head art list, and the message's sound field (SPEC-002):

- Stem *t*: the sound field up to (not including) its first `.`, then **at most 8 characters** of that. **[Must-match]**
- Head directory *h*: the head art stem. Head stems normally contain no dot. **[May-improve]**: when a head stem does contain one, the reference cuts the lip-file path at the dot but does not cut the audio path. An implementation may reject such a stem.
- Lip file: `SOUND\SPEECH\` + *h* + `\` + *t* + `.LIP` (section 2.6).
- Audio: `SOUND\SPEECH\` + *h* + `\` + *s* + `.ACM`. Here *s* is the audio stem stored in the lip file when one was read, and *t* otherwise (section 3.12). Corpus: the stored stem matches *t*, ignoring case, in all 1601 lip files.
- Non-dialogue narration (death and ending narration, the options narrator) passes a relative name such as `narrator\options` and plays `sound\speech\` + name + `.ACM`.
- **[May-improve]**: the reference copies the stem into fixed 8-byte and 16-byte storage. An 8-character stem overruns the first by its terminator, which is harmless there. A stem of 16 or more characters corrupts the lip extension and overruns a stack buffer. An implementation must apply the 8-character rule without memory corruption. Stems of exactly 8 characters (212 corpus files) must work.

Corpus: the 22 speech directories match the head-list stems exactly, plus `narrator`, which has no head entry. Speech stems are 5-8 characters long.

### 3.11 Relative Effect Volume

Effects tied to an object get a relative volume `V` in 0..32767. This is computed for item, critter, and scenery objects; any other object, or no object, gets 32767.

1. Use the object's outermost container or owner if it has one, otherwise the object itself.
2. If that object's screen bounding rectangle overlaps the game display window (inclusive pixel bounds), `V = 32767`. The rectangle is the object's current frame placed at its hex, as drawn (SPEC-014 §3.44), and is 1 pixel larger on every side while the object is outlined.
   - **No elevation condition.** Neither the rectangle nor the distance below looks at elevation. An object on another elevation counts as on screen when its hex's position on the shared screen grid overlaps the window.
   - **Unreadable art.** When the object's art cannot be loaded, the rectangle is (0, 0) to (0, 0), which overlaps the window, so V = 32767.
   - **No hex.** An object with no hex uses its stored screen position.

   `[Must-match]`
3. Otherwise let *d* = hex distance from that object to the player, minus 1 for each of the two that is a multi-hex object, but not below 0, and let *P* = the player's Perception:
   - `d <= P` gives `V = 32767`
   - `P < d < 2P` gives `V = 32767 - floor(21844 x (d - P) / P)`
   - otherwise `V = 10922`

   With `P = 0` and `d >= 1`, the result is 10922; there is no division by zero. **[Must-match]**

The applied effect volume is `floor(V x S / 32767)`, where *S* is the effect volume setting (0..32767). **[Must-match]** Section 3.13 turns it into device attenuation.

### 3.12 Lip-Sync Playback

Dialogue speech plays through lip-sync, whichever opcode supplied the text: message-backed replies, `message_str`, and Ask About answers all make the same request. SPEC-006 section 3.9 ("Speech requests") says when a lookup requests speech. Narration that plays through relative names (section 3.10) has no lip file and no head, and does not use this section.

**Loading.** A speech request has the speech stem *t* and the head directory *h* (section 3.10). It runs these steps in order. `[Must-match]`

1. Stop and release any speech that is still loaded. No head frame is drawn for this.
2. Open the lip file. If it opens, read the version word.
   - Version 2: read the rest of the 44-byte header.
   - Version 1: read the 360-byte header (section 2.6).
   - Any other version is logged and is otherwise handled as a missing `.LIP` (see **Missing or malformed files**).
3. Read P phoneme bytes, then M markers.
4. Check the tables. The checks only log: a phoneme of 42 or more, a marker type other than 0 or 1, a nonzero position at marker 0, and a position lower than the one before it. **Nothing is rejected.** Corpus: no file fails any check, marker positions are strictly increasing in every file, and marker 0 always has type 1 and position 0.
5. If P or M is 0, abandon the speech. Abandoning means that no audio plays and no new speech state begins. Any earlier speech was already stopped by step 1; if its speech state still exists, the next tick ends it as a normal ending.
6. Load the audio from the section 3.10 path, using the stored audio stem. The ACM is decoded **completely** before playback begins. It plays as one non-repeating mono 16-bit 22050 Hz buffer (section 3.6) of 2N bytes. If the audio cannot be loaded, the speech still goes ahead without it (see **Missing or malformed files**).
7. Set the marker index to 0 and the current phoneme to phoneme 0.

**Start.** Playback begins as soon as loading finishes, inside the reply display. The audio starts before the reply text is drawn, and before the next head updater tick (SPEC-006 section 3.11). `[Must-match]`

1. Lip-sync becomes **running**.
2. The audio position is set to byte 0.
3. Starting from marker 0, skip every marker whose position is below 0. After skipping *k* markers, the marker index is *k* and the current phoneme is phoneme *k*. With non-negative positions, as in every corpus file, nothing is skipped. `[May-improve]`: when every position is negative, the reference scan runs past the end of the table. Safe rule: treat a negative position as 0.
4. Set the speech volume to `trunc(0.69 x V)`, where *V* is the speech volume setting (`speech_volume`, 0-32767).
5. Start the audio. If it cannot start, for example because no audio was loaded, lip-sync stops running. The speech state remains, and the next tick ends it.

The reference computes the volume factor as a floating-point product. For some multiples of 100 (300, 600, 700, ...) the result can be one lower than `floor(69 x V / 100)`. That difference cannot be heard. `[May-improve]` Safe rule: use `floor(69 x V / 100)`.

**Per-tick rule.** While a speech state exists, each head updater tick runs the steps below instead of the idle fidget logic. Let *p* be the audio playback position in bytes, read **once per tick**. Let *i* be the marker index, *pos(j)* the position of marker *j*, and *ph(j)* phoneme *j*. `[Must-match]`

1. If lip-sync is running, read *p*. Then, while `p > pos(i)` (**strictly greater**):
   - set the current phoneme to *ph(i)* and add 1 to *i*;
   - if *i* has reached M, the final marker has been passed. Set *i* to 0 and the current phoneme to *ph(0)*. Unless the repeat flag is set, stop the audio at once and stop lip-sync. Leave the loop.
2. If lip-sync is still running and `i >= M - 1`, let *k* = 3 when M > 5 and *k* = 0 otherwise. If `p < pos(k)`, handle it as if the final marker had been passed in step 1. This test catches a playback position that has jumped back to the start. A position that never decreases never triggers it. With *k* = 0 it can never trigger at all. Corpus: one file (`harry\harry_0a.lip`) has M = 5.
3. If the current phoneme differs from the **last drawn phoneme**, set that to the current phoneme and mark a redraw.
4. The mixer checks whether the audio has finished.
5. If a redraw is marked, draw frame *F*(current phoneme) of the current mood's speech art (selectors 9-11, SPEC-006 section 3.11), where *F* is the SPEC-006 phoneme table. Then clear the mark.
6. If the audio is no longer playing, end the speech normally: release it, draw speech frame 0, enter the waiting-for-next-fidget state, set the idle-second counter to 3, and reset the fidget frame counter to 0 (SPEC-006 section 3.11).

So for `pos(j) < p <= pos(j+1)` the head shows phoneme *j*. At `p = pos(j+1)` exactly, phoneme *j* still shows. A tick that passes several markers at once draws only the **last** phoneme it reaches; the phonemes in between are never drawn. Frames change only on ticks, so synchronous work that runs no ticks (a reaction transition, the window scroll-in) delays the mouth while the audio keeps playing. When the next tick comes, the head jumps to the right phoneme. `[Must-match]`

The repeat flag (bit 0 of the flags word) keeps the audio running past the final marker. Each later tick passes all the markers again, so the head holds *ph(0)* until the audio ends. No corpus file sets the flag. `[Must-match]`

**Last drawn phoneme.** The redraw test compares **phoneme numbers**, not frames, and the last drawn phoneme carries over from speech to speech and from session to session. At program start it is 0, with a redraw already marked. In practice, the first speech of a program run draws its first frame on its first tick. A later speech draws nothing until its current phoneme differs from the last phoneme drawn by an earlier speech. Until then the head keeps its previous image: the paused fidget frame, or, for the first reply of a session, the dialogue backdrop with no scene or head drawn yet. In the corpus, 1600 files begin and end with phoneme 0 (`lieut\lieut2.lip` begins with 31 and ends with 19). The first phoneme change comes 150 to 15834 bytes into the speech (median 259 bytes, 6 ms; at most 359 ms). This is a display glitch. `[May-improve]` Safe rule: draw the speech frame for the current phoneme on the first tick of every speech, and keep every later rule unchanged.

**Final marker and audio end.** Speech ends in whichever of these comes first:

- The audio finishes. In 1393 corpus files the final marker lies after the audio end, and in 6 it equals 2N, so these always end this way.
- The playback position passes the final marker. The audio is stopped on that tick, so its tail is cut off. This happens in the 202 corpus files whose final marker lies before 2N, and it cuts at most 3019 bytes (68 ms). `[Must-match]`

Either way, the tick ends with speech frame 0 drawn, and the head goes through the SPEC-006 waiting state. `[Must-match]`

**Stopping without an ending.** These events stop and release speech without drawing a frame. They do not enter the waiting state and do not change the idle-second counter or the fidget frame counter: choosing an option, opening the Review screen, switching to Barter, closing Ask About with Escape, ending the session, and a new speech request. Choosing an option also does its own SPEC-006 reaction handling. Until something else draws, the head keeps the last speech frame drawn. `[Must-match]`

Pressing Ask About (button or `a`) is meant to stop speech the same way. Instead the reference restarts playback on the speech that is already playing, so speech and lip-sync go on while the Ask About panel is open. `[May-improve]` Safe rule: stop speech on Ask About as described for Review and Barter.

**Fidget interaction.** While a speech state exists, the idle fidget is frozen. No fidget frame is drawn, no wait is timed, and no random number is drawn. The fidget frame counter and the retained fidget timestamp keep their values. Lip-sync itself makes **no random draws**. `[Must-match]`

- After a normal ending, the waiting state begins. If no fidget frame has been shown in this session, the retained timestamp is still 0, so the next tick makes the threshold draw and then the next fidget draw (SPEC-006 section 3.11).
- After a stop without an ending, the fidget resumes from its saved frame counter on the next tick.

A reaction transition that a script requests while speech plays runs to completion, with no lip updates, while the audio continues. Afterwards lip-sync uses the speech art of the destination mood. `[Must-match]`

The head updater does nothing while the session's fidget art is not loaded. In that case lip-sync never runs and speech never ends through the per-tick rule. Every corpus head has fidget art. `[May-improve]` Safe rule: run the per-tick rule whenever a speech state exists.

A phoneme of 42 or more indexes past the SPEC-006 table. A phoneme index of P or more, which arises when `P < M - 1`, reads past the phoneme table. In a well-formed file, the only read at index P comes when the final marker is passed, and it is replaced by *ph(0)* on the same step. `[May-improve]` Safe rule: treat both cases as phoneme 0. The corpus has no phoneme above 41, and all 63 speech FRMs (`gp`, `np`, `bp` for 21 heads) have 9 frames, which covers the largest table value, 8.

**Missing or malformed files.**

- **Missing `.LIP`, or a version other than 1 or 2.** The reference keeps the counts, flags, and version of the most recently loaded lip file; at program start these are all 0. With a zero count it abandons the speech (loading step 5). With counts left over from an earlier file, it builds tables of those sizes. For a missing file, no bytes are read into them. For a wrong version, they are filled from the bytes after the version word. In both cases the audio named by *t* then plays, with lip-sync driven by those table contents. `[May-improve]` Safe rule: load the audio from *t* as usual and handle the speech as one phoneme 0 whose final marker lies after the audio end. The head then shows speech frame 0 for the whole speech, and the speech ends when the audio finishes.
- **A file shorter than its header and counts require.** The speech is abandoned (loading step 5). `[Must-match]` The reference also leaves the file open. `[May-improve]` Safe rule: close it.
- **Missing `.ACM` with a `.LIP` present**, or the sound system not initialized (`fallout.cfg` key `initialize` = 0 in the sound section). Loading succeeds with no audio, start step 5 stops lip-sync, and the next tick ends the speech normally. The head shows speech frame 0, the waiting state begins, and the idle-second counter becomes 3. `[Must-match]`

Corpus: 2043 dialogue messages have a sound field. 2039 of them name a stem that has both a `.LIP` and an `.ACM`. Four name a stem with neither: `cabbot.msg` 167, `harry.msg` 174, `laura.msg` 110, and `vree.msg` 194 (`Vree300)`). Four speech ACMs have no `.LIP`, and no message names them: `gizmo\gizmo34a`, `gizmo\gizmo36b`, `gizmo\gizmoalt`, and `harry\hary207b`. The other 41 lip-less ACMs are narration.

**Settings.** Speech volume 0 plays the speech silently, and lip-sync runs normally. The sound-section `fallout.cfg` key `speech`, which switches off narration speech, is **not consulted** for talking-head speech. The subtitles preference does not apply to dialogue either: reply text is always shown. `[Must-match]`

### 3.13 Volume Levels and Master Volume

All settings are 0..32767: `master_volume`, `music_volume`, `sndfx_volume` and `speech_volume` (SPEC-014 §2.3, SPEC-008 preference words 14-17).

**Level.** Every game sound has a level L in 0..32767, set when it starts. The table is exact. `[Must-match]`

| Sound | Level L |
| --- | --- |
| Effect with an object (section 3.11) | `floor(V x sndfx_volume / 32767)` |
| Effect without an object: interface buttons, `play_sfx` (`0x80A3`) | `sndfx_volume` |
| Talking-head speech (section 3.12) and narration | `trunc(0.69 x speech_volume)` |
| Background music | `trunc(0.94 x music_volume)` |
| Library sound started by `soundplay` (`0x8098`, SPEC-005) | 32767. No opcode changes it, and no game setting except master volume applies |

**Device attenuation.** The level is scaled by master volume and converted to an attenuation A, in hundredths of a decibel. `[Must-match]`

1. Compute `v = floor(master_volume x L / 32767)`, and cap v at 32767.
2. If v = 0, then A = -10000.
3. Otherwise A = `-1000 x log2(32767 / v)`, computed in double precision. Clamp it to -10000..0, then truncate it toward zero to an integer.

The output amplitude factor is `10^(A / 2000)`. Every halving of v lowers the sound by 10 dB. Any v of 31 or less gives -10000, which is silence.

**When levels apply.**

- Changing master volume re-applies this rule at once to every sound that is loaded, playing or not. `[Must-match]`
- A sound's level is applied again whenever its buffer is created, so a sound loaded after the change also follows the new master volume. `[Must-match]`
- Changing `music_volume` updates the playing music at once. Changing `speech_volume` updates playing narration at once; talking-head speech takes its level when it starts. `[Must-match]`
- A new `sndfx_volume` applies only to effects started afterwards. `[Must-match]`

**Movie audio** is the exception. It uses the same conversion with v = `trunc(0.94 x music_volume)` directly. Master volume does **not** scale it, except that master volume 0 turns music off (SPEC-008 §3.10), which sets the movie level to 0 (SPEC-012 §3.8). `[Must-match]`

At the default settings, all 22281, the attenuations are:

| Sound | A |
| --- | --- |
| On-screen effect | -1112 |
| Distant effect, V = 10922 | -2698 |
| Music | -1202 |
| Speech | -1648 |
| Library sound | -556 |
| Movie audio | -645 |

## 4. Synthetic Test Fixtures (Hex / Text)

### 4.1 ACM Vectors A-D: Valid Streams

Each vector is a complete file. Header fields are given as N / channel count / sample rate / L / R. Expected output is the decoded sample sequence (decimal, signed 16-bit). Binary copies are in `oracle/SPEC-010/synthetic/`.

**A** (`4 / 1 / 22050 / 0 / 4`; one column; no transform). Block: `k=2`, `s=100`; format 3; fields 7, 0, 4, 5.

```text
0000: 97 28 03 01 04 00 00 00 01 00 22 56 40 00 42 06
0010: 30 0E 16
```

Expected `300, -400, 0, 100`. Field *v* maps to `T[v-4]`, and since `L = 0` no +1 bias is applied.

**B** (`7 / 1 / 22050 / 1 / 2`; two columns; two blocks; final block truncated).

- Block 1: `k=2`, `s=100`. Column 0 has format 3 with fields 7, 2 (values 300, -200). Column 1 has format 0.
- Block 2: `k=0`, `s=0`, both columns format 0.

```text
0000: 97 28 03 01 07 00 00 00 01 00 22 56 21 00 42 06
0010: 30 2E 00 00 00 00 00
```

Expected `150, 300, 50, -200, -100, 0, 0`.

Block 1 elements are `[300, 0, -200, 0]`, viewed as 4 rows by 1 column. Lifting with zero carry gives `300, 600, 100, -400`. The +1 bias gives `301, 601, 101, -399`, and the shift right by 1 gives `150, 300, 50, -200`; note that -399 shifts to -200, not -199. The level-1 carry becomes `(-200, 0)`.

Block 2 is all zeros, but its first output is `0 + 2x0 + (-200) + 1 = -199`, which shifts to -100. This shows that **carry persists across blocks**. Only 3 of block 2's 4 samples are emitted, because N = 7.

**C** (`5 / 1 / 22050 / 0 / 5`). `k=3`, `s=10`; format 29; fields 0, 120, 27.

```text
0000: 97 28 03 01 05 00 00 00 01 00 22 56 50 00 A3 00
0010: D0 01 F8 0D
```

Expected `-50, -50, 50, 50, 0`. Field 27 has digits (5, 2). Only the first digit fits in the column; the second is discarded, while its 7 bits are still consumed.

**D** (`5 / 1 / 22050 / 0 / 5`). `k=1`, `s=7`; format 17; codes, in stream bit order, `1 1 1`, `0`, `1 1 0`, `1 0`.

```text
0000: 97 28 03 01 05 00 00 00 01 00 22 56 50 00 71 00
0010: 10 6F 01
```

Expected `7, 0, 0, -7, 0`.

### 4.2 ACM Vectors E-H: Edge Cases

**E** (reserved format). `N = 2`, `R = 2`, `L = 0`; `k=0`, `s=0`; column format 1.

```text
0000: 97 28 03 01 02 00 00 00 01 00 22 56 20 00 00 00
0010: 10 00
```

The reference emits **no** samples, a silently empty sound. An implementation emits none and reports a decode error. [Must-match] / [May-improve] per section 3.7.

**F** (out-of-range table index). `k=0`, `s=9`; format 29; field 0, which needs `T[-5]` twice, but only `T[0]` and `T[-1]` exist.

```text
0000: 97 28 03 01 02 00 00 00 01 00 22 56 20 00 90 00
0010: D0 01
```

The implementation must report a decode error [May-improve]. The reference output depends on stale memory and is **not** an expected value.

**G** (16-bit step table). `N = 4`, `L = 1`, `R = 2`. `k=1`, `s=40000`. Column 0 has format 3 with fields 5, 3, which select `T[+1] = -25536` and `T[-1] = +25536`. Column 1 has format 0.

```text
0000: 97 28 03 01 04 00 00 00 01 00 22 56 21 00 01 C4
0010: 39 3A 00
```

Expected `-12768, -25536, 0, 25536` [Must-match]. Lifting gives `-25536, -51072, 0, 51072`; adding the bias and shifting right by 1 gives the expected values. A 32-bit step table would give `20000, -25536, 0, 25536` instead. The first sample therefore separates the two table widths, which `L = 0` vectors cannot do.

**H** (look-ahead past EOF). `N = 4`, `R = 4`, `L = 0`; `k=1`, `s=7`; format 17; codes `1 1 1`, `1 1 0`, `0`. The last code is bit 31, the final stored bit.

```text
0000: 97 28 03 01 04 00 00 00 01 00 22 56 40 00 71 00
0010: 10 3F
```

Expected `7, -7, 0, 0`. Format 17's 3-bit look-ahead needs one zero byte beyond the file, and this must not be an error [Must-match].

### 4.3 Name Construction Vectors

| Input | Expected name |
| --- | --- |
| Character: stem `hmjmps`, animation 16 (punch, suffix `aq`), extra 4 | `HMJMPSZQ` |
| Character: stem `hmjmps`, animation 21 (fall front, `bb`), extra 2 | `HMJMPSYB` |
| Character: stem `hmjmps`, animation 20 (fall back, `ba`), extra 1 | `HMJMPSBA` |
| Character: stem `hmjmps`, animation 38, art weapon bits 0, extra 5 | `HMJMPSHC` (extra supplies weapon 5, letter `h`) |
| Character: animation 39, art weapon bits 0 | No name (weapon 0 rejected) |
| Weapon: effect 4 (H), sound byte `E`, hit mode 2, target item of material 1, damage type 0 | `WHE1MXX1` |
| Weapon: effect 4, sound byte `E`, hit mode 5 (kick), same target | `WHE2MXX1` |
| Weapon: effect 4, sound byte `H`, hit mode 0, critter target | `WHH1FXX1` |
| Weapon: effect 4, sound byte `H`, hit mode 0, target material 1, damage type 6 | `WHH1XXX1` |
| Weapon: effect 1 (A), sound byte `H`, hit mode 3 | `WAH2XXX1` |
| Weapon: effect 0 (R), sound byte `A`, hit mode 3 | `WRA1XXX1` (variant always 1 for R) |
| Weapon: effect 1, no weapon | `WA` (zero sound byte ends the name) |
| Open: scenery door, action 1, scenery sound byte `C` | `SCDOORSC` |
| Open: container, action 0, item sound byte `B` | `IOCNTNRB` |
| Open: container, action 0, item sound byte 0 | `IOCNTNR` |
| Ambient: base `wind` | `A  WIND1` (two spaces) |
| Scenery: selector 1, action 4, base `ab` | `SPU  AB1` |

### 4.4 Lookup Vectors (against an effect directory holding exactly the listed files)

Directory contents: `HMXXXXAN.ACM`, `HFXXXXAA.ACM`, `HMXXXXAA.ACM`, `MAMTNTAN.ACM`, `IB1P1XX1.ACM`.

| Request | Owner | Attempt order | Result |
| --- | --- | --- | --- |
| `HAPOWRAA` | Critter, gender 0 | `HAPOWRAA`, `HMXXXXAA` | `HMXXXXAA` |
| `HAPOWRAA` | Critter, gender 1 | `HAPOWRAA`, `HFXXXXAA` | `HFXXXXAA` |
| `HFCMBTAN` | Critter | `HFCMBTAN`, `HFXXXXAN`, `HMXXXXAN` | `HMXXXXAN` (male fallback) |
| `NACHLDAA` | Critter, gender 1 | `NACHLDAA`, `HFXXXXAA` | `HFXXXXAA` (prefix becomes `H`) |
| `HAPOWRAA` | None | `HAPOWRAA` | No sound |
| `MALIEUAN` | None | `MALIEUAN`, `MAMTNTAN` | `MAMTNTAN` |
| `malieuan` | None | `malieuan` | No sound (case-sensitive prefix) |
| `ib1p1xx1` | None | `ib1p1xx1` | `IB1P1XX1` (case-insensitive file match) |

### 4.5 Relative Volume Vectors (object off-screen)

| *d* | *P* | *V* | Applied at *S* = 16383 |
| ---: | ---: | ---: | ---: |
| 5 | 5 | 32767 | 16383 |
| 6 | 5 | 28399 | 14199 |
| 9 | 5 | 15292 | 7645 |
| 10 | 5 | 10922 | 5460 |
| 7 | 4 | 16384 | 8191 |
| 3 | 0 | 10922 | 5460 |
| 0 | 0 | 32767 | 16383 |

An on-screen object gets *V* = 32767 whatever *d* and *P* are.

### 4.6 Corpus Oracle Tables

These tables are generated from the local corpus. They contain hashes, header values, and a few sample values only, no asset content. Rows are keyed by corpus-relative path and source SHA-256, so they apply only to byte-identical assets.

| File | Contents |
| --- | --- |
| `oracle/SPEC-010/acm-corpus.tsv` | One row per ACM (2511 rows): source SHA-256, size, *N*, header channels/rate, *L*, *R*, block count, zero bytes read past EOF, **SHA-256 of decoded PCM (s16le, 2N bytes)**, first 8 and last 4 samples |
| `oracle/SPEC-010/acm-wrap.tsv` | All 124 output samples that wrap (section 3.5): path, index, shifted value, emitted value |
| `oracle/SPEC-010/acm-summary.txt` | Corpus-wide counters backing the tags in section 3 |
| `oracle/SPEC-010/sfx-resolution.tsv` | 760 name-lookup cases over real critter stems, weapon sound bytes, button literals, and alias prefixes, with attempt order and resolved stem |
| `oracle/SPEC-010/sfx-proto-bytes.tsv` | Distribution of item, scenery, and weapon sound bytes by prototype subtype, and which open/close names exist |

Acceptance for the decoder: for every row of `acm-corpus.tsv`, decoding the asset with that source hash must give the listed PCM hash. A saturating, stereo-interpreting, carry-resetting, or EOF-erroring decoder fails this check.

### 4.7 Lip-Sync Vectors

**LIP-A** is a complete synthetic version 2 file of 97 bytes. Its stem is `SYNTH01`, with P = 5 and M = 6. The phonemes are 0, 9, 19, 23, 0, which map to speech frames 0, 8, 2, 4, 0. The marker positions are 0, 100, 300, 301, 600, 1000, and marker 2 has type 0. The length word is 1001. The companion audio is taken to have N = 500 samples, so 2N = 1000.

```text
0000: 00 00 00 02 00 00 58 00 00 00 00 00 00 00 00 00
0010: 00 00 03 E9 00 00 00 05 00 00 00 00 00 00 00 06
0020: 53 59 4E 54 48 30 31 00 56 4F 43 00 00 09 13 17
0030: 00 00 00 00 01 00 00 00 00 00 00 00 01 00 00 00
0040: 64 00 00 00 00 00 00 01 2C 00 00 00 01 00 00 01
0050: 2D 00 00 00 01 00 00 02 58 00 00 00 01 00 00 03
0060: E8
```

In the table below, each row is one head updater tick and *p* is the position read on that tick. The last drawn phoneme before the speech is 0, with no redraw marked. Expected results:

| *p* | Marker index after the tick | Current phoneme | Frame drawn |
| ---: | ---: | ---: | --- |
| 0 | 0 | 0 | none; the head keeps its previous image |
| 50 | 1 | 0 | none |
| 100 | 1 | 0 | none (`100 > 100` is false) |
| 101 | 2 | 9 | 8 |
| 300 | 2 | 9 | none |
| 301 | 3 | 19 | 2 |
| 302 | 4 | 23 | 4 |
| 601 | 5 | 0 | 0 |
| 999 | 5 | 0 | none (`999 < pos(3) = 301` is false) |
| audio finished | 5 | 0 | speech frame 0; the speech ends normally and the idle-second counter becomes 3 |

The same file with last drawn phoneme 23 left by an earlier speech draws frame 0 on the first tick, at *p* = 0. Under the section 3.12 safe rule, both cases draw frame 0 on the first tick.

**LIP-B** is LIP-A with the final marker position changed to 900. Bytes `0x5D`-`0x60` become `00 00 03 84`. Ticks at 601 and 900 behave as in LIP-A. At *p* = 901 the final marker is passed: the current phoneme becomes *ph(0)* = 0, the audio is stopped at byte 901 (99 bytes, about 2 ms, before its end), and the tick ends the speech with speech frame 0.

**LIP-C** uses LIP-A, but the first tick reads *p* = 350. Markers 0-3 are passed on that one tick, so the marker index becomes 4 and the current phoneme 23. Only frame 4 is drawn; phonemes 9 and 19 never appear.

**LIP-D** checks the units. A marker at position 44100 is reached one second after the speech starts, which is sample 22050. It is not reached at 44.1 seconds or at 2 seconds.

### 4.8 Volume Vectors

These vectors use the section 3.13 rule, with master volume M.

| Input | v | A |
| --- | ---: | ---: |
| M 22281, effect L 22281 | 15150 | -1112 |
| M 22281, effect V 10922, `sndfx_volume` 22281: L = 7426 | 5049 | -2698 |
| M 22281, music L = `trunc(0.94 x 22281)` = 20944 | 14241 | -1202 |
| M 22281, speech L = `trunc(0.69 x 22281)` = 15373 | 10453 | -1648 |
| M 22281, library sound L 32767 | 22281 | -556 |
| M 32767, L 32 | 32 | -9999 |
| M 32767, L 31 | 31 | -10000 |
| M 0, any L | 0 | -10000 |
| Movie audio, music 22281, any M above 0 | 20944 | -645 |

## 5. Clean-Room Verification Checklist
- [x] Zero C/C++ code snippets or struct definitions included
- [x] All multi-byte integer endianness explicitly stated
- [x] Synthetic test vectors included
- [x] Every documented quirk tagged `[Must-match]` or `[May-improve]`
- [x] No internal reference symbol names; only public SSL opcode names and file-format key literals
- [x] Spec linter run against `fallout1-re` symbols with no findings
- [x] Revision 4: every rule of section 8 tagged `[Must-match]`, `[Safe rule]` or `[May-improve]`; vectors synthetic only (section 8.9); decisions recorded (section 8.11); `cargo xtask clean-room-check` passes

Verification notes: `tools/spec_lint.py` gives 0 errors. Its 5 plain-word warnings were reviewed and are benign: the math notation "column" and "remaining", the directory name "data", and the resource literal "toggle". Sound-name script opcodes are cited by number only, because CLAUDE.md bans their names. Vectors A-H were decoded by the research oracle and match the expected values above. The section 4.4 lookups were checked against the oracle resolver. The section 4.5 volumes were computed from the section 3.11 formula.

Lip-sync verification: a research-side scan parsed all 1601 corpus `.LIP` files with the section 2.6 layout and compared each with its companion ACM header. The scan found no anomalies:

- Every file is version 2, has `0x5800` at `0x04`, zeros at `0x0C` and `0x18`, `VOC` at `0x28`, and an exact size of `44 + P + 8M`.
- Flags are 0 or 4.
- `P = M - 1` in every file, and M ranges over 5-508.
- Every phoneme is below 42.
- Marker types are 0 (9440 markers) or 1 (72509). Marker 0 always has type 1 and position 0, and positions strictly increase.
- The stored stem equals the file stem, ignoring case, in every file (39 differ in case only). Every lip file has an ACM.
- The length word is 2N or 2N + 1.
- The final marker lies before 2N in 202 files (by at most 3019 bytes), equals it in 6, and lies after it in 1393.

The phoneme-to-frame table was checked against the 63 corpus speech FRMs: every one has 9 frames with zero per-frame offsets. Vectors LIP-A to LIP-C were stepped through the section 3.12 rule by a research-side model. The lip-sync text adds two plain-word linter warnings, both public `fallout.cfg` key names in the sound section: "initialize" and "speech".

Update notes (2026-10-23): section 3.11 states that the on-screen test has no elevation condition, and gives the outlined and unreadable-art rectangles and the multi-hex distance adjustment. Section 3.12 points to the shared speech request of SPEC-006 §3.9, which `message_str` also uses. New section 3.13 gives every sound's level, the master-volume scaling, the hundredths-of-a-decibel attenuation and the movie-audio exception, with section 4.8 vectors. Section 1 no longer puts volume mapping out of scope. Net tags: +8 `[Must-match]`. `tools/spec_lint.py` gives 0 errors.

Update notes (2026-12-01): Revision 2 adds section 6 (Ogg Vorbis audio in mod layers) with its own vectors (section 6.10) and decisions (section 6.12). Sections 1 to 5, their vectors and their tags are unchanged.

Update notes (2026-12-20): Revision 3 adds section 7 (mod-layer voices and positioned sounds) with its own vectors (section 7.6) and decisions (section 7.8, D-30 to D-38). Sections 1 to 6, their vectors and their tags are unchanged.

Update notes (2026-12-21): Revision 4 adds section 8 (MP3 audio in mod layers) with its own vectors (section 8.9), required tests (section 8.10) and decisions (section 8.11, D-39 to D-56), and section 6.14 (chained Ogg Vorbis streams, decisions D-57 to D-64). Section 8.5 extends the lookup of sections 6.13 and 7.2 to a same-stem `.mp3`; sections 1 to 5, their vectors and their tags are unchanged.

## 6. Ogg Vorbis Audio in Mod Layers (Revision 2)

### 6.1 Scope and Provenance

**Provenance.** Author: the implementing side, 2026-12-01, as an owner instruction on the owner's brief of 2026-12-01 (`docs/ogg-audio-streaming.md`), whose section 8 recommendations are all taken. Source categories: public format specifications (RFC 3533, the Ogg encapsulation format; the Xiph.Org Vorbis I specification), the project's own approved specs, the owner's brief, and tool output (a stock encoder to make the fixtures, and two stock decoders' output to compare samples). No decoder's source was read, no game asset was used, and no reference executable is involved: the original games do not play Ogg Vorbis, so nothing in this section is a claim about them.

**Tags in this section.** `[Must-match]`: must be exactly as stated, and leaves every session without an Ogg file in a layer exactly as before. `[Safe rule]`: what the engine does with data the base game never has; the rule is the engine's own, and is exact. `[May-improve]`: an implementation freedom that changes no stated result.

**What this section covers.** The decoder and resampler in `vault_formats::vorbis`: which streams are accepted, every refusal, the conversion to 16-bit samples, the conversion to the mixer's format (section 3.6), the loop comments, and the rule that makes the output identical on every host. Which file a request reads, streaming, loops at play time, lip-sync and volume are the platform's part: section 6.13.

**Module boundary.** `[Safe rule]` The decoder reads a byte slice. It opens no file, reads no clock, starts no thread, and has no dependency beyond the crate's own, so it compiles for `wasm32-unknown-unknown` (SPEC-023 §3.17) with the allow-list unchanged.

### 6.2 Container: Ogg Pages and Packets

A stream is a run of pages. Each page starts with a 27-byte header, little-endian, followed by its segment table and its body (RFC 3533):

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 4 | Capture pattern, the bytes `4F 67 67 53` |
| 4 | 1 | Stream structure version, 0 |
| 5 | 1 | Flags: bit 0 the first packet continues one from the page before, bit 1 first page of the stream, bit 2 last page of the stream |
| 6 | 8 | Granule position, signed; -1 when no packet ends on the page |
| 14 | 4 | Stream serial number |
| 18 | 4 | Page sequence number |
| 22 | 4 | Checksum |
| 26 | 1 | Segment count N |
| 27 | N | Segment table: one length byte per segment |

The body is the segments end to end. A packet is a run of segments that ends with the first one shorter than 255 bytes; a packet may continue on the next page.

**Checksum.** The 32-bit CRC with generator `0x04C11DB7`, start value 0, most significant bit first, no bit reflection and no final inversion, over the whole page with bytes 22-25 taken as zero. Its value for the nine ASCII bytes `123456789` is `0x89A1897F`.

**Refusals.** `[Safe rule]` Each is `OggError::Page` with the page's byte offset, unless stated:

1. the page does not start with the capture pattern (this includes an empty input), or the input ends inside the 27-byte header;
2. the version is not 0;
3. the segment table or the body runs past the input;
4. the checksum does not match;
5. the first page of the input is not flagged as the first page of a stream, or a later page with the same serial is;
6. a page's serial differs from the first page's. If that page is flagged as a first page, the refusal is `OggError::Unsupported("multiplexed or chained streams")` instead (Revision 4: a chain is recognised only after a page flagged last, section 6.14);
7. a page's sequence number is not the previous page's plus one;
8. a page's continuation flag disagrees with whether the previous page ended inside a packet;
9. a granule position below -1, or one lower than an earlier page's (-1 is skipped in the comparison);
10. the stream ends inside a packet;
11. bytes follow the page flagged last that do not begin with the capture pattern (or with as much of it as the input holds): a page error at their offset. Bytes that do begin with it are the next stream of a chain (Revision 4, section 6.14).

A stream whose final page is not flagged last ends at the end of the input. `[Safe rule]`

### 6.3 Headers and Accepted Streams

The first three packets are the Vorbis I identification, comment and setup headers. `[Safe rule]`

**Accepted.** One logical Vorbis I stream, or a chain of such streams (section 6.14), with 1 or 2 channels at 8,000 to 192,000 Hz, floors of type 1, residues of types 0, 1 and 2, codebooks with ordered or listed (dense or sparse) lengths and value tables of lookup types 0, 1 and 2, mappings with any number of submaps and coupling steps, and both block sizes from 64 to 8,192.

**Refused as `OggError::Unsupported`:**

- a first packet that is not a Vorbis identification header (another codec);
- 3 or more channels, or a rate outside 8,000-192,000 Hz;
- floor type 0. No current encoder writes it, and its curve needs transcendental functions the determinism rule (section 6.7) would have to fix; a later revision may add it;
- a setup header whose codebooks declare more than 1,048,576 entries in total. The format allows 2^24 per codebook, which a few bytes of an ordered length list can ask for;
- multiplexed streams (section 6.2), and a chain that changes format (section 6.14).

**Refused as `OggError::Header`:** a missing or truncated header packet; a Vorbis version other than 0; 0 channels; a rate of 0; a block size outside 64-8,192, or a short block larger than the long one; an unset framing bit in any header; and a setup header the Vorbis I specification calls undecodable:

- a codebook without its sync pattern, with a lookup type above 2, or with 0 dimensions;
- codeword lengths that ask for more codewords than exist, or that leave part of the code tree unused, except for a codebook with exactly one used entry;
- a time-domain placeholder, mapping type, mode window type or mode transform type that is not 0;
- a floor type above 1, a floor with more than 65 points, or two floor points at one position;
- a residue type above 2;
- a codebook, floor, residue, submap or mapping number that does not exist, or a coupling step that names a channel twice or one that does not exist;
- a residue stage that uses a codebook with no value table, or a residue class book with fewer entries than `classes ^ dimensions`.

The channel count is checked before the Vorbis limits on it: 0 channels is a header error, 3 is unsupported.

**Codewords.** Each used entry, in order, takes the lowest-valued free codeword of its length; codewords are read one bit at a time from the first bit. A codebook with exactly one used entry is read as a codeword of no bits. `[Safe rule]`

### 6.4 Audio Packets

Audio packets decode as the Vorbis I specification states: mode number and window flags, one floor curve per channel, the residue of each submap, inverse coupling from the last step to the first, the product of floor and residue, the inverse modified discrete cosine transform, the window, and the overlap-add with the previous block. A block of size `n` after a block of size `p` yields `p / 4 + n / 4` frames; the first audio packet yields none. The points this engine fixes where the format leaves a choice or the data may be damaged: `[Safe rule]`

1. A packet whose first bit is 1 is not audio. It is passed over and yields nothing.
2. A packet that ends before its mode number or window flags, or that names a mode that does not exist, is `OggError::Packet` with the packet's number in the stream (the identification header is packet 0) and stops the stream there.
3. A packet that ends inside a floor decodes as silence for every channel; the block still overlaps its neighbours.
4. A packet that ends inside the residue keeps the values read so far.
5. A codeword read from a codebook with no used entry is `OggError::Packet`.
6. A floor amplitude outside its range is clamped to the range, and a residue vector that would write past its partition is cut at the partition's end.
7. An unused floor makes its channel's block silent, whatever the residue holds.
8. The window of a long block beside a short one uses the short slope centred on the quarter points, as the format states; the flags are read from the packet and not checked against the neighbours.

### 6.5 Length, Trimming and Seeking

The reader walks every packet header once when it opens a stream, reading only the mode number of each, so it knows the block sizes without decoding. With `decoded` the frames the packets decode to: `[Safe rule]`

1. **Start.** The first audio page is the page on which the first audio packet ends. If it is not the last page and carries a granule position `g`, and its packets decode to `d` frames, then decoded frame 0 has granule position `g - d`. When that is negative, the first `d - g` frames are dropped. When it is positive the stream simply starts late; nothing is dropped. A stream with one audio page starts at 0.
2. **End.** If the last packet's page carries a granule position `G`, the stream ends at granule position `G`: frames at or past it are dropped (Vorbis I end truncation). A granule position past the decoded frames changes nothing.
3. `total_frames` is the count left after both trims. A 0-frame stream (headers only, or one audio packet) is valid and gives no samples.
4. When the walk meets damage (any refusal of section 6.2 or 6.4 rule 2), `total_frames` is `None`, except that an `Unsupported` refusal refuses the stream at once. Reading such a stream gives the frames before the damage, then the error on the next call and on every call after it. A whole-file decode of it is an error.
5. **Granule positions of other pages** are checked only for order (section 6.2 item 9).
6. **Seek** is exact: after `seek(n)`, the frames read are those a read from the start gives from frame `n` on, sample for sample. A seek at or past the end leaves the stream at its end. `[May-improve]` The engine walks packet headers from the first audio packet and decodes from the packet before the one that holds the frame; a page-level bisection, or an index, would give the same samples sooner.

### 6.6 Sample Conversion

A decoded sample `x` becomes `clamp(round(x x 32767), -32768, 32767)`, with halves rounded away from zero. The product is computed in single precision. A value that is not a number gives 0. `[Safe rule]`

### 6.7 Determinism

One file decodes to the same samples on every host and on `wasm32`. `[Safe rule]`

1. Every sample operation is a single-precision addition, subtraction or multiplication, done one at a time in a fixed order. No fused multiply-add is used.
2. No platform maths routine is called. The floor amplitude table is 256 constants: entry `i` is `exp((i - 255) x 0.546875 x 0.11512925)` written to eight significant digits, as the Vorbis I specification lists it. Sines and cosines for the window and transform tables come from one fixed polynomial evaluated in double precision with additions, multiplications and divisions only (the power series of sine and cosine to 11 terms on `0..pi/4`, reflected for larger angles), and each table value is rounded once to single precision.
3. Codebook values are `multiplicand x delta + minimum + previous`, in that order, in single precision.
4. The inverse transform of a block of `n` samples is `y[t] = sum over k of X[k] x cos(pi / m x (t + 1/2 + m/2) x (k + 1/2))` for `m = n / 2`. The engine computes it through a radix-2 complex transform of `n / 4` points with fixed tables. `[May-improve]` Another algorithm may replace it only together with new goldens (section 6.10), since its rounding differs.
5. Everything after the 16-bit conversion is integer arithmetic.

The vectors are checked two ways: by tolerance against the tone or the format's definition, and exactly against the engine's own goldens.

### 6.8 Conversion to the Mixer's Format

Every Ogg source is converted before mixing to mono (effects, speech, narration) or stereo (music) at 22,050 Hz, matching section 3.6. `[Safe rule]`

1. **Channels first.** Stereo to mono is `trunc((left + right) / 2)`. Mono to stereo duplicates the sample. Equal counts pass through.
2. **Then the rate.** Output frame `n` reads source position `p = n x rate / 22050`. With `i = floor(p)` and `f = floor((n x rate mod 22050) x 2^32 / 22050)`, the frame is `s[i] + trunc((s[i + 1] - s[i]) x f / 2^32)` per channel, where `s[i + 1]` past the end is `s[i]`. `p` is computed from `n` each time, so no error accumulates and a conversion restarted at any output frame gives the same samples.
3. The output has `ceil(frames x 22050 / rate)` frames.
4. `decode_to_mixer` refuses a stream whose output would exceed `MAX_SAMPLES` (33,554,432 samples, all channels together) with `OggError::TooLong`, before decoding when the length is known. An output channel count other than 1 or 2 is `Unsupported`.
5. `MixerResampler` is the same conversion fed in pieces, and `MixerStream` is the reader and the conversion together with an exact seek in mixer frames (it seeks the reader to source frame `floor(n x rate / 22050)`). Both give exactly the samples of `decode_to_mixer`, in any chunk sizes. Streaming has no length limit.

### 6.9 Loop Comments

The comment header's entries are `NAME=value`. Three names are read, without regard to ASCII case; a value is one or more ASCII digits, a decimal count of source frames that fits 64 bits. `[Safe rule]`

1. `LOOPSTART` gives the loop's first frame. `LOOPLENGTH` gives its length, or `LOOPEND` its end (one past its last frame). With both, `LOOPLENGTH` is read. Of a repeated name, the first is read.
2. `LOOPSTART` alone loops from that frame to the end of the stream; `LOOPSTART=0` alone is the whole stream.
3. With no such comment there is no loop point, and a looping request repeats the whole stream.
4. The comments are present but not honoured, with one stated reason, when: a value is not such a number (a sign, a fraction, a space, a letter, nothing, or too large); a length or end comes without `LOOPSTART`; the end is at or before the start; a point is past the end of the stream; the stream's length is unknown (section 6.5 rule 4); or the loop is shorter than one mixer frame. `VorbisInfo` then carries no loop values, and `loop_points` returns the reason, so the caller can report it once and loop from frame 0.
5. In mixer frames the loop is `floor(start x 22050 / rate)` to `floor(end x 22050 / rate)`; a loop to the end of the stream ends at the converted stream's length (section 6.8 rule 3).

### 6.10 Synthetic Vectors

Each fixture is a tone computed from its parameters (sample `n` is `amplitude x sin(2 x pi x hz x n / rate)`), written as 16-bit PCM and encoded with a stock Vorbis I encoder; the encoded bytes are committed as offset-addressed hex under `tests/fixtures/sound/vorbis/`, and the fixture module states the command. No game audio is used.

| Vector | Stream | Frames | Bytes |
| --- | --- | ---: | ---: |
| A | 440 Hz, amplitude 0.5, mono, 22,050 Hz, quality 10 | 2,205 | 4,336 |
| B | the same tone, mono, 44,100 Hz, quality 10 | 4,410 | 5,508 |
| C | stereo, 22,050 Hz, left as A and right silent, quality 10 | 2,205 | 4,184 |
| D | 330 Hz, amplitude rising 0.1 to 0.6, mono, 22,050 Hz, quality 0, with `LOOPSTART=11025` and `LOOPLENGTH=5512` | 22,050 | 4,599 |
| Speech | 220 Hz, amplitude 0.4, mono, 22,050 Hz, quality 2 | 11,025 | 4,077 |
| Click | 440 Hz, amplitude 0.2, plus 0.7 with alternating sign on frames 3000-3015, mono, 22,050 Hz, quality 4 | 6,615 | 4,094 |

**Vector A.** 1 channel, 22,050 Hz, 2,205 frames; its packets decode to 2,688 frames and the last page's granule position cuts them to 2,205. `decode_to_mixer(A, 1)` gives 2,205 samples. Sample 0 is within 64 of 0, the sample at frame 12 within 1,024 of 16,384, the RMS within 5% of 11,585, and every sample within 1,024 of the tone.

**Vector B.** `decode_to_mixer(B, 1)` gives `ceil(4410 x 22050 / 44100)` = 2,205 samples, each within 1,024 of vector A's at the same index, and each equal to source frame `2n`.

**Vector C.** `decode_to_mixer(C, 1)` gives 2,205 samples within 1,024 of half of vector A's; `decode_to_mixer(C, 2)` gives 4,410 samples whose right samples are within 64 of 0; each mono sample is the truncated mean of its stereo frame.

**Vector D.** `loop_start` 11025, `loop_length` 5512, loop points 11025 to 16537 in mixer frames. Played looping for two seconds: frames 0-22049 are the stream, and frame `22050 + k` is stream frame `11025 + (k mod 5512)`.

**Click.** The blocks are long, then three short ones around the click, then long: both window transitions.

**Exact goldens.** The fingerprint is 64-bit FNV-1a (offset basis `0xCBF29CE484222325`, prime `0x100000001B3`) over the samples' little-endian bytes, of the stream at its own rate and channel count:

| Stream | Samples | Fingerprint |
| --- | ---: | --- |
| A | 2,205 | `0xC58FE7368C3E36A5` |
| B | 4,410 | `0x0D2953F5DC1617DB` |
| C | 4,410 | `0x5D3E867FE2051DB2` |
| D | 22,050 | `0x19547858DBAD55A6` |
| Speech | 11,025 | `0xE1C273EB600AA9B7` |
| Click | 6,615 | `0x630789ADCC0B3F40` |
| `decode_to_mixer(B, 2)` | 4,410 | `0xD53AF64A321F013D` |

Vector A begins -5, 2045, 4060, 6012, 7868, 9601, 11183, 12588, 13796, 14787, 15547, 16063, 16327, 16332, 16083, 15582.

**Vector F (refused).** The four bytes `4F 67 67 54`: a page error at offset 0. Vector A with byte 22 changed: a page error at offset 0, checksum mismatch. Vector A with byte 39 (the channel count) set to 0 and the first page's checksum made good: a header error. The same with 3: `Unsupported`.

**Vector G (written by hand).** A mono stream at 8,000 Hz with both block sizes 64, built bit by bit from the format: a class book of two one-bit entries; a codebook of four two-bit entries of 2 dimensions with lookup type 2, minimum -3/512, delta 1/512 and multiplicands 0-7; a codebook of four two-bit entries of 2 dimensions with lookup type 1, delta 1/512, running sums and multiplicands 1 and 3; a floor of two points at 0 and 32, both coded 255, which is a curve of 1.0; one residue over 0-32 in partitions of 8, with two classes, of which class 0 uses the second codebook in pass 0 and the third in pass 1. Five packets with different class layouts give 128 frames, of which the page keeps 120. For residue types 0, 1 and 2 in turn, every sample is within 1 of the value the definitions give: the spectrum the codewords spell, the transform of section 6.7 rule 4 evaluated term by term in double precision, the window `sin(pi / 2 x sin^2((t + 1/2) / 64 x pi))`, the overlap-add and the conversion of section 6.6.

**Resampler vectors** (mono unless stated; input, rate, output):

| Input | Rate | Output |
| --- | ---: | --- |
| 1, -2, 3 | 22,050 | 1, -2, 3 |
| 0, 10, 20, 30, 40 | 44,100 | 0, 20, 40 |
| 0, 100, -100 | 11,025 | 0, 50, 100, 0, -100, -100 |
| 0, 5, -2, 7 | 33,075 | 0, 2, 7 |
| 0, 22050 | 8,000 | 0, 7999, 15999, 22050, 22050, 22050 |
| stereo (3, 4), (-3, -4), (32767, 32767) to mono | 22,050 | 3, -3, 32767 |
| 7, -8 to stereo | 22,050 | 7, 7, -8, -8 |
| stereo (0, 100), (10, 0) to stereo | 11,025 | (0, 100), (5, 50), (10, 0), (10, 0) |
| stereo (1, 2), (9, 10) to mono | 11,025 | 1, 5, 9, 9 |

In the fourth row frame 1 is `5 + trunc(-7 / 2)` = 2: truncation toward zero. In the fifth, the 32-bit fraction of `8000 / 22050` is rounded down, so `22050 x f / 2^32` truncates to 7999.

**Loop vectors** (comments, stream frames, rate: source start, source length, mixer loop):

| Comments | Frames | Rate | Result |
| --- | ---: | ---: | --- |
| `LOOPSTART=0` | 100 | 22,050 | 0, none, 0-100 |
| `LOOPSTART=10`, `LOOPLENGTH=20` | 100 | 22,050 | 10, 20, 10-30 |
| `loopend=100`, `LoopStart=10` | 100 | 22,050 | 10, 90, 10-100 |
| `LOOPSTART=1001`, `LOOPLENGTH=2002` | 4,410 | 44,100 | 1001, 2002, 500-1501 |
| `LOOPSTART=3` | 4,411 | 44,100 | 3, none, 1-2206 |
| `LOOPSTART=100`, `LOOPEND=200` | 8,000 | 8,000 | 100, 100, 275-551 |
| `LOOPSTART=-1`; `LOOPSTART=1.5`; `LOOPSTART=` | 100 | 22,050 | not honoured: not a number |
| `LOOPSTART=50`, `LOOPEND=50` | 100 | 22,050 | not honoured: end at or before start |
| `LOOPSTART=50`, `LOOPLENGTH=51` | 100 | 22,050 | not honoured: past the end |
| `LOOPLENGTH=5` | 100 | 22,050 | not honoured: no `LOOPSTART` |

**Fuzzing.** The `ogg` target of the `fuzz/` workspace runs `decode_to_mixer` for one and two output channels and a seek on arbitrary bytes, with these streams as seeds. `[Safe rule]`

### 6.11 Required Tests

`vorbis_tests` in `vault-formats` holds the vectors above, and also: truncation of vector A at every byte length (an error each time, except at the end of the header pages, which is a 0-frame stream); every byte of the setup and audio pages of three streams changed in turn with the checksum made good, and every bit of vector G's, without a panic; every page refusal of section 6.2; a damaged last page (the frames before it, then the error); end truncation, start trimming and a late start by granule position; seek exactness on four streams; reads in any chunk sizes; the stream and whole-file conversions agreeing, with seeks; the `TooLong` refusal; and the setup refusals of section 6.3 on hand-written headers.

### 6.12 Decisions

| # | Decision | Kind | Reason |
| --- | --- | --- | --- |
| D-1 | The decoder is written by hand in `vault-formats`, with no new dependency | Owner instruction (brief of 2026-12-01, question 1) | Keeps the crate dependency-free and the wasm allow-list unchanged |
| D-2 | Output is bit-identical within this engine, checked by tolerance against the format and exactly against the engine's own goldens | Owner instruction (brief of 2026-12-01, question 4) | A speech's length and samples reach the dialogue head, so two hosts must agree |
| D-3 | Loop comments are `LOOPSTART`, `LOOPLENGTH` and `LOOPEND` only, names without regard to case, decimal values | Owner instruction (brief of 2026-12-01, question 7) | The names common tools write |
| D-4 | One logical stream of 1 or 2 channels at 8,000-192,000 Hz; chained, multiplexed and other-codec streams are `Unsupported`; no Opus or FLAC | Owner instruction (brief of 2026-12-01, section 3.2 and question 8). **Amended by Revision 4** (owner brief of 2026-12-21): chains of streams of one format are accepted (section 6.14) | The mixer has no use for more |
| D-5 | Samples convert by `clamp(round(x x 32767))`, halves away from zero; the resampler is the 32.32 integer rule of section 6.8 | Owner instruction (brief of 2026-12-01, sections 3.2 and 3.3) | Stated by the brief |
| D-6 | Floor type 0 is refused as `Unsupported` | Implementing-side default | No current encoder writes it; its curve needs cosines and an arctangent per packet, which the determinism rule would have to fix first |
| D-7 | The tables come from 256 constants and a fixed double-precision polynomial, never from a platform maths routine | Implementing-side default | Platform `sin`, `cos`, `exp` and `pow` are not guaranteed identical between hosts and `wasm32` |
| D-8 | A codebook with one used entry is read as a codeword of no bits | Implementing-side default | The Vorbis I specification's wording for that case; no stock encoder was seen to write one, so no fixture covers it |
| D-9 | Codeword lengths that leave part of the code tree unused are refused, except in D-8's case | Implementing-side default | The Vorbis I specification calls such a codebook an error |
| D-10 | Codebooks are limited to 1,048,576 entries in a setup header | Implementing-side default | Bounds memory against a header of a few bytes; stock encoders use a few tens of thousands |
| D-11 | The page rules are strict: sequence gaps, a wrong continuation flag, a missing first-page flag and bytes after the last page are refusals | Implementing-side default | A gap would decode as a click or as wrong frames; a refusal is reported once, as an unreadable ACM is |
| D-12 | A packet that is not audio is passed over; a packet too short for its mode header stops the stream with an error | Implementing-side default | The first is harmless by the format; the second leaves the block size unknown, so the stream's length would be too |
| D-13 | A packet that ends inside a floor is silence for all channels; one that ends inside the residue keeps what it read | Implementing-side default | The Vorbis I specification's end-of-packet rules as the implementing side reads them |
| D-14 | Granule positions place the stream only on the first audio page (start trim) and on the last page (end truncation); elsewhere only their order is checked | Implementing-side default | The frame count is taken from the packets themselves, which is exact and needs no trust in the pages |
| D-15 | `total_frames` is found when the stream is opened by walking packet headers; damage found then is reported when playback reaches it, and `Unsupported` at once | Implementing-side default | Gives speech its exact length before it starts, and lets a stream that fails partway play up to the damage (brief section 4 item 7) |
| D-16 | Seek restarts from the first audio packet, walks headers, and decodes from one packet before the target | Implementing-side default | Exact without an index; the brief leaves a faster search as a freedom |
| D-17 | Channel conversion comes before the rate conversion | Implementing-side default | The brief states both rules and not their order; this order halves the work for stereo effects |
| D-18 | With both `LOOPLENGTH` and `LOOPEND`, the length is read; of a repeated name, the first; `LOOPSTART` alone with a value above 0 loops from there to the end; a length or end without `LOOPSTART` is not honoured | Implementing-side default | The brief does not say; each choice is the least surprising one |
| D-19 | A loop point is "past the end" when it is above the stream's frame count; an end equal to the count is allowed | Implementing-side default | `LOOPEND` is one past the last frame, so the count itself is the natural end |
| D-20 | Vector A is encoded at quality 10 | Implementing-side default | At quality 8 the same encoder gave 110 for sample 0, outside the brief's bound of 64; at 10 it gives -5 |

### 6.13 Platform: Lookup, Streaming, Loop Playback, Lip-Sync and Volume

This subsection is `vault-platform`'s part, with the lookup rule itself in `vault_formats::sfx` (`read_audio`).

**Lookup (vector E).**

1. `[Safe rule]` Every audio request names an `.acm` path: an effect (each attempted stem of the section 3.9 alias chain), dialogue speech (including the stem a lip file stores), narration, city and map music, and a library sound name ending `.acm`. The mod layers are searched from the highest down. In each layer the `.acm` file wins, then the file with the same stem and `.ogg`. The first layer holding either serves the request.
2. `[Must-match]` With neither in any layer, the path is read exactly as before this revision. The base data is never searched for `.ogg`, so a session with no layer, or with no `.ogg` in any layer, reads the bytes it read before.
3. `[Safe rule]` A library sound name that already ends `.ogg` is read as named, from layers only.
4. `[Must-match]` Case folds as for every `VfsPath`. A folder layer and a layer in memory (SPEC-023 section 3.4) behave alike.
5. `[Safe rule]` Only an absent file lets the search go on to a lower layer. Any other read failure of a layer is reported and ends the request.
6. `[Must-match]` Movies keep their own audio; nothing here changes `.mve` playback.

**Effects, speech and narration.** `[Safe rule]` An Ogg file for one of these is decoded whole to mono 16-bit samples at 22,050 Hz (`decode_to_mixer` with one output channel, bounded by `acm::MAX_SAMPLES`) before it starts, at the point where an ACM file is decoded. `[Must-match]` It then plays as a decoded ACM voice does: the same channel, the four-effect limit of section 3.6, and the levels of section 3.13 scaled by master volume.

**Streaming.**

1. `[Safe rule]` Music (stereo; a mono stream is duplicated) and looping library sounds (mono) stream. A worker thread decodes into a ring of 2 seconds of mixer frames, 88,200 samples for stereo and 44,100 for mono, and the output callback drains the ring without ever blocking.
2. `[Safe rule]` An underrun plays silence for the missing frames with the voice's clock held, so late frames still play in order. It is logged once per track.
3. `[Safe rule]` The whole-file cache of decoded music is not used for Ogg music. Memory per streamed track is the ring and the decoder's tables.
4. `[Safe rule]` A voice that is stopped or replaced stops its worker before the next decoded chunk.
5. `[Must-match]` The mixer's own resampling to the device rate and its gain code are unchanged; a streamed voice and a decoded voice of the same samples give the same output.

**Loops.**

1. `[Must-match]` A looping request with no loop comment loops the whole stream from frame 0, as ACM music does.
2. `[Safe rule]` With valid loop points (section 6.9), the whole stream plays once, and then `[start, end)` repeats, in mixer frames. This is vector D's reading (section 6.10).
3. `[Safe rule]` Loop comments that cannot be honoured give one diagnostic, and the track loops from frame 0.
4. `[Safe rule]` A request that is not looping ignores the comments. Loop comments apply to looping library sounds as well as music.

**Failures.**

1. `[Safe rule]` A file whose headers fail plays nothing and is reported once per path, as an unreadable ACM file is. A layer's failing `.ogg` never falls back to a lower layer's `.acm`.
2. `[Safe rule]` A stream that fails partway stops after its last good frame, with one diagnostic; a looping track then stops rather than restarting.
3. `[Safe rule]` A stream of 0 frames plays nothing and counts as finished at once.

**Lip-sync.**

1. `[Safe rule]` An Ogg speech uses its `.LIP` file exactly as section 3.12 says. Marker positions are bytes of the converted mono 22,050 Hz stream, and the speech position and the speech's end come from the exact converted sample count.
2. `[Must-match]` Without a `.LIP` file, the speech plays as one phoneme 0.
3. `[Safe rule]` The audio stem a lip file stores is looked up by the lookup rule above, so a `.LIP` may name an Ogg-backed stem. The `.LIP` file itself is found by the ordinary layered lookup.

**Determinism.** `[Must-match]` Audio output never changes `state_hash`, `combat_hash`, the checkpoint stream, saves or the replay digest. A replay runs no device, so a speech never starts there and the rule in force before this revision applies whatever the codec.

**Decisions of this subsection.**

| # | Decision | Kind | Reason |
| --- | --- | --- | --- |
| D-21 | Layers only: the base data is never searched for `.ogg` | Owner instruction (brief of 2026-12-01, question 3) | The base game cannot change by accident |
| D-22 | The ring holds 2 seconds of mixer frames | Owner instruction (brief of 2026-12-01, question 6) | Covers a slow worker on small devices |
| D-23 | A replay keeps the earlier speech rule; modelling speech length in a replay is a separate change | Owner instruction (brief of 2026-12-01, question 5) | It would apply to ACM and Ogg alike |
| D-24 | With loop points, the whole stream plays once before `[start, end)` repeats | Implementing-side default | The brief's vector D states it; the brief's section 3.5 item 2 can also be read as jumping back on first reaching the loop's end, so the owner may want to confirm |
| D-25 | Ogg effects and speech decode at the point where ACM ones do, not on a separate worker | Implementing-side default | Speech start timing stays as it is for ACM |
| D-26 | An underrun holds the voice's clock and skips nothing | Implementing-side default | Music keeps its order; a movie stream, which must stay in step with frames, resyncs instead |
| D-27 | A `.LIP` file is found by the ordinary layered lookup, in whatever layer holds it | Implementing-side default | It is how every other file of a layer is found |
| D-28 | Loop comments also apply to looping library sounds | Implementing-side default | One loop rule for every streamed voice |
| D-29 | A talking head from a registered `[[art]]` row of category `heads` (SPEC-024a section 2.4) has fidget counts of 0 and no fidget files are probed | Implementing-side default. **Answered by SPEC-024a Revision 8 (owner instruction, 2026-12-03):** the row may now give its counts with `good_fidgets`, `neutral_fidgets` and `bad_fidgets` (SPEC-024a section 2.4.1, Decision D-70). A row without them keeps this decision's counts of 0 | The row has a file name and no counts; a count of 0 is the case SPEC-006 section 3.11 already defines, so no new draw rule is needed. The owner may want a way to give counts |

### 6.14 Chained Streams (Revision 4)

**Provenance.** The implementing side, 2026-12-21, from the owner's brief "chained Ogg clips and MP3 music in mods", section 2 (owner decision 2026-12-21: the converter stays copy-only and joins a multi-clip line byte for byte). Sources: RFC 3533 section 4, the project's own approved specs (sections 6.2 to 6.13 of this one) and the brief. No decoder's source was read; the fixtures are section 6.10's, joined byte for byte. Decisions D-57 to D-64.

**Rules.**

1. `[Must-match]` A file of two or more complete Ogg Vorbis logical streams one after another (RFC 3533 section 4) decodes to their samples in file order, with no gap and no overlap. Each stream has its own three headers, serial, page sequence and granule positions, and is read by sections 6.2 to 6.5 as if it were alone: its own start trim and end truncation apply, and its first audio packet only primes its own overlap. A file of one stream decodes exactly as before: the same samples, the same errors, the same state hash.
2. `[Safe rule]` A next stream begins only directly after a page flagged last, when the following bytes begin with the capture pattern or with as much of it as the input still holds. Serials are not compared between streams (D-57, D-58).
3. `[Must-match]` Every stream must have the first stream's channel count and sample rate. A later stream that differs refuses the whole file as `OggError::Unsupported("chain changes format")`, at open; it is not resampled. Any other `Unsupported` refusal in a later stream refuses the whole file too (D-60).
4. `[Must-match]` `total_frames` is the sum of every stream's length after its own trims. Speech timing, lip-sync and its fallback, `TooLong`, and the streamed length use it.
5. `[Must-match]` Loop comments are read from the first stream's comment header only, as frame positions in the whole chain, checked against the chain's `total_frames` (D-61).
6. `[Safe rule]` Damage in a later stream (a truncated last stream included) is handled as in section 6.5 item 4. Every earlier stream and the frames before the damage play, then the error is reported. `total_frames` is `None`, and a whole-file decode is an error. A last stream cut at a page boundary after its headers simply ends there.
7. `[Safe rule]` Multiplexed streams stay unsupported. So does a first page of a new serial after a page not flagged last: `Unsupported("multiplexed or chained streams")`, or with the same serial "a second beginning-of-stream page" (D-59).
8. `[Must-match]` Seek is exact across the chain. The conversion to the mixer's format (section 6.8) treats the chain as one signal, with no resampler restart at a join (D-62). `[May-improve]` The engine keeps one stream's setup in memory and re-reads a stream's headers when it enters that stream (D-64).

**Vectors.** Chains are the fixtures of section 6.10 joined byte for byte. A+A (with the same serial and with a new one), speech+click, D+A, B+B and C+C, and the three-stream chains A+speech+click and A+A+A each decode to their streams' separate decodes end to end, with exact seeks at every join. A+B (rate), B+A, A+C (channels) and A+speech+B are refused with "chain changes format". A followed by speech, cut at every length, plays A and then the complete part of speech, with an error unless the cut is at a page boundary after its headers. D first gives loop points 11,025..16,537 over a total of 24,255 frames. Speech three times gives `total_frames` 33,075.

**Decisions.**

| # | Decision | Kind | Reason |
| --- | --- | --- | --- |
| D-57 | A new stream is recognised only directly after a page flagged last, and only when the next bytes begin with the capture pattern or as much of it as the input holds; otherwise "data after the end-of-stream page" stays a page error | Implementing-side default | RFC 3533 section 4's grouping; a cut capture pattern is a truncated next stream and reports "truncated page header" at its offset |
| D-58 | Serials are not compared between streams; a repeated serial is accepted | Implementing-side default | A byte-for-byte join of one clip with itself repeats the serial; only one stream is ever open |
| D-59 | A beginning-of-stream page after a page not flagged last stays `Unsupported("multiplexed or chained streams")`, or "a second beginning-of-stream page" with the same serial | Implementing-side default | RFC 3533 cannot tell it from multiplexing, which the brief keeps unsupported |
| D-60 | Any `Unsupported` refusal in a later stream (format change, 3 channels, another codec, floor 0) refuses the whole file at open; any other damage in a later stream plays up to the damage | Implementing-side default | Extends D-15's split unchanged |
| D-61 | Loop comments and the comment list come from the first stream only; loop positions count frames of the whole chain | Implementing-side default | The first stream's comments describe the file; a later stream's are ignored |
| D-62 | The chain is resampled as one signal, with no resampler restart at a join | Implementing-side default | No gap and no overlap at the mixer rate too; at 22,050 Hz it equals the separate mixer decodes end to end |
| D-63 | Packet numbers in `OggError::Packet` count from 0 within each stream; page errors carry their byte offset in the whole file | Implementing-side default | Keeps the error type; the offset locates the stream |
| D-64 | The reader keeps one stream's setup in memory, walks every stream once at open, and re-reads a stream's headers when reading or seeking enters it | Implementing-side default | Memory bounded by one setup, whatever the number of streams |

## 7. Mod-Layer Voices and Positioned Sounds (Revision 3)

### 7.1 Scope, Provenance and Revision History

**Provenance.** Author: the implementing side, 2026-12-20, as an owner instruction from the owner's parity plan for the converter that turns another game's data into a mod layer (its engine list items "`.ogg` playback for mods (voice, narration, music)" and "`PlaySound3D`"). Source categories: the project's own approved specs (sections 3.9 to 3.13 and 6.13 of this one, SPEC-006 section 3.9, SPEC-024a section 7) and public format documents. No decompilation, disassembly, re-implementation source or game asset was used. The original games play no speech without a talking head and have neither word, so nothing in this section is a claim about them.

**Revision history.**

- **Revision 1.** Sections 1 to 5.
- **Revision 2 (2026-12-01).** Section 6, Ogg Vorbis in mod layers.
- **Revision 3 (2026-12-20, the implementing side).** Section 7: headless dialogue speech from mod layers (section 7.3), `mod_speak`'s bark (section 7.4) and `mod_play_sfx_at`'s positioned effect (section 7.5), with vectors MS-1 to MS-18 and Decisions D-30 to D-38. Unchanged: sections 1 to 6, their vectors and tags, and every session with no mod layer.
- **Revision 4 (2026-12-21, the implementing side).** Section 8, MP3 in mod layers; section 6.14, chained Ogg streams. Section 8.5 extends sections 7.2 and 7.5 to `.mp3` names and same-stem `.mp3` files.

**Tags in this section.** `[Must-match]`: must be exactly as stated, and leaves every session without a mod layer, or without the new words, exactly as before. `[Safe rule]`: the engine's own exact rule for what the base games never do. `[May-improve]`: a freedom that changes no stated result.

**Module boundary.** The name rule and the layer test are in `vault_formats::sfx`; the requests in `vault_core::host_sound` and the dialogue lookup of SPEC-006 section 3.9; the playback in `vault-platform`'s audio code.

### 7.2 Mod Sound Names and the Layer Test

1. `[Safe rule]` A **mod sound name** is 1 or more bytes, each in `[A-Za-z0-9_./-]`. `/` separates subfolders, for example `fnv/goodsprings/0012ab_1`. A name is refused when it is empty, starts with `/` (absolute), holds a backslash or any other byte outside that set, or has an empty, `.` or `..` segment (so `a//b` and a trailing `/` are refused too). One diagnostic names the refusal.
2. `[Safe rule]` A **speech name** gives the path `sound/speech/` + name, with `.acm` appended unless the name already ends `.acm` or `.ogg`, compared without case. No 8-character cut applies (section 3.10's stem rule is the head path's).
3. `[Safe rule]` **The layer test.** A path is served by a layer when some mod layer holds the path itself, or, for a path ending `.acm`, its same-stem `.ogg` (section 6.13 rules 1, 3 and 4). The base data is never consulted, whatever it holds.
4. `[Must-match]` Playing a served path reads it by section 6.13's lookup, which then finds it in the layers: an `.acm` before an `.ogg` in the highest layer holding either. No `.LIP` file is read.

### 7.3 Headless Dialogue Speech

1. `[Safe rule]` **When.** SPEC-006 section 3.9's speech-enabled lookup (reply text at display time, `message_str`, Ask About answers) runs in a talk session whose open dialogue shows no talking head, and the message's sound field is not empty. With a talking head, section 3.12 applies unchanged.
2. `[Must-match]` **No layer, no change.** With no mod layer mounted, nothing happens: no request, no diagnostic. The base games therefore behave exactly as before.
3. `[Safe rule]` **Request.** With a layer mounted, the sound field is taken as a speech name (section 7.2 item 2). A refused name gives one diagnostic and nothing plays. A name no layer serves plays nothing, silently: a base game's sound field is never voiced from the base data.
4. `[Safe rule]` **Playback.** The served file plays once on the speech channel, at section 3.13's speech level `trunc(0.69 x speech_volume)` scaled by master volume. It replaces whatever the speech channel plays. There is no lip-sync and no mouth.
5. `[Safe rule]` **Stopping.** A new speech request (headless or with a head) replaces it; a dialogue choice and the dialogue closing stop it, as they stop any speech.
6. `[Must-match]` **Determinism.** It is presentation only: it adds nothing to the world's state (no speech or lip-sync state), is never saved, is outside `state_hash`, `combat_hash` and the checkpoint stream, draws no random number, and the dialogue never waits for it.

### 7.4 Voiced Barks (`mod_speak`)

1. `[Safe rule]` The word's name is a speech name (section 7.2 item 2) that must pass the layer test; its object must be live. SPEC-024a section 7.7 gives its pushes and refusals.
2. `[Must-match]` The served file plays once on the **effect** channel at level `floor(V x sndfx_volume / 32767)`, where V is section 3.11's relative volume of the object (its outermost owner, the on-screen test, then the hex distance against the player's Perception, with no elevation condition), scaled by master volume (section 3.13). It counts toward section 3.9's four-effect limit; a fifth fails at once, with nothing evicted and no message to the script. It never touches the speech channel, so it never interrupts dialogue speech.
3. `[Must-match]` Presentation only, as section 7.3 item 6.

### 7.5 Positioned Effects (`mod_play_sfx_at`)

1. `[Safe rule]` The name passes the name rule of section 7.2 item 1, then is read as `play_sfx` (`0x80A3`) reads its name: section 3.9's lookup with no owning object (so no gender alias; step 4 still applies), each attempted `sound\sfx\` stem found when the data holds its `.ACM` or a layer its same-stem `.ogg` (section 6.13 rules 1 and 2). A name ending `.ogg` names `sound/sfx/` + name, read as named from the layers only (section 6.13 rule 3).
2. `[Must-match]` The found file plays as section 7.4 item 2 says: effect channel, the object's section 3.11 volume, the four-effect limit.
3. `[Must-match]` Presentation only, as section 7.3 item 6.

### 7.6 Synthetic Vectors

Names (`vault_formats::sfx`):

| Vector | Name | Result |
| --- | --- | --- |
| MS-1 | `fnv/goodsprings/0012ab_1` | `sound/speech/fnv/goodsprings/0012ab_1.acm` |
| MS-2 | `bark-01.ogg` | `sound/speech/bark-01.ogg` |
| MS-3 | `Line.ACM` | `sound/speech/Line.ACM` |
| MS-4 | empty | Refused: empty |
| MS-5 | `/abs` | Refused: absolute |
| MS-6 | `a/../b`, `a//b`, `a/` | Refused: segment |
| MS-7 | `a\b` | Refused: backslash |
| MS-8 | `a b`, `a:b` | Refused: byte `0x20`, `0x3a` |
| MS-9 | effect `fnv/door.OGG`; effect `WAE1XXX1` | `sound/sfx/fnv/door.OGG`; the section 3.9 lookup |

World (one layer holding `sound/speech/fnv/goodsprings/0012ab_1.ogg` and `sound/speech/bark.acm`; a talk session with no head):

| Vector | Input | Result |
| --- | --- | --- |
| MS-10 | A reply with sound field `fnv/goodsprings/0012ab_1` | One headless speech of `sound/speech/fnv/goodsprings/0012ab_1.acm`; no speech or lip-sync state, the same random state and state hash |
| MS-11 | Sound field `basegame`, which only the base data could hold | Nothing, and no diagnostic |
| MS-12 | Any sound field, no layer mounted | Nothing at all |
| MS-13 | Sound fields `../escape`, `a\b`, `a b` | One diagnostic each, nothing plays |
| MS-14 | MS-10 with talking head `harry` | Section 3.12's request for `fnv/goodsprings/0012ab_1`, as before |
| MS-15 | A choice after MS-10 | Speech stopped |

Shell (the synthetic corpus with one layer):

| Vector | Input | Result |
| --- | --- | --- |
| MS-16 | MS-10's speech | The speech channel plays the decoded file at the speech level |
| MS-17 | An object sound at an object, near and then at hex 0 | Each plays at exactly the level an effect owned by that object gets; the far one is quieter; the speech channel stays silent |
| MS-18 | Five object sounds at once | Four play |

### 7.7 Required Tests

Vectors MS-1 to MS-18; SPEC-024a's vectors W28 to W36; and, with no layer, every earlier audio test unchanged.

### 7.8 Decisions

| # | Decision | Kind | Reason |
| --- | --- | --- | --- |
| D-30 | A reply's sound field with no talking head plays as speech from the mod layers | Owner instruction (2026-12-20, parity plan item "`.ogg` playback for mods") | Converted speakers have no head art |
| D-31 | Headless speech searches the mod layers only, never the base data, and does nothing without a layer | Owner instruction (2026-12-20) | The base games never play speech without a head, and must not start to |
| D-32 | No `.LIP` is read and no mouth is drawn; the dialogue does not wait | Owner instruction (2026-12-20) | There is no head to animate |
| D-33 | Names allow `[A-Za-z0-9_./-]` with `/` subfolders; empty, absolute, `..`, backslash and other bytes are refused with one diagnostic | Owner instruction (2026-12-20) | Converter paths are folder trees; the rest could leave `sound/speech` |
| D-34 | Empty and `.` segments are refused too, and `.acm` is appended unless the name ends `.acm` or `.ogg` | Implementing-side default | An empty or `.` segment is never needed; the converter can name the Ogg file directly or give a stem |
| D-35 | Headless speech starts at the same lookup point as head speech (SPEC-006 section 3.9), so `message_str` and Ask About answers voice it as replies do | Implementing-side default | One lookup point for every dialogue speech, as section 3.12 already has |
| D-36 | The bark plays on the effect channel, at the object's section 3.11 volume, under the four-effect limit | Owner instruction (2026-12-20) | It must not cut dialogue speech; an effect has a distance volume and a speech has not |
| D-37 | `mod_play_sfx_at` reads names as `play_sfx` (`0x80A3`) does, with no owner | Implementing-side default, on the owner's instruction to read them as the existing sound word does | `play_sfx` is the word whose names the converter already emits; an owner would add the gender alias, which a positioned sound does not want |
| D-38 | A refused name in a headless reply is diagnosed only with a layer mounted | Implementing-side default | Keeps a session without layers free of new diagnostics |

## 8. MP3 Audio in Mod Layers (Revision 4)

### 8.1 Scope, Provenance and Revision History

**Provenance.** Author: the implementing side, 2026-12-21, as an owner instruction from the owner's brief "chained Ogg clips and MP3 music in mods", section 3 (owner decision 2026-12-21: the converter stays copy-only, so the engine plays the MP3 files a converted mod ships). Source categories: ISO/IEC 11172-3 and ISO/IEC 13818-3 as publicly described (MPEG-1 and MPEG-2 audio, Layer III), the project's own approved specs (sections 3.6, 3.12, 3.13, 6.8, 6.13 and 7 of this one; SPEC-023 section 3.17), the owner's brief, and tool output (a stock encoder to make the fixtures and a stock decoder's output to compare samples, both used as black boxes). No decoder's source was read, no game asset was used, and no reference executable is involved: the original games do not play MP3, so nothing in this section is a claim about them.

**Revision history.** Revision 4 (2026-12-21, the implementing side): this section, with vectors M1 to M6 and Decisions D-39 to D-56; section 6.14 (chained Ogg streams). Unchanged: sections 1 to 5, their vectors and tags, and every session with no `.mp3` file in a layer.

**Tags in this section.** `[Must-match]`: must be exactly as stated, and leaves every session without an `.mp3` in a layer exactly as before. `[Safe rule]`: the engine's own exact rule for data the base games never have. `[May-improve]`: an implementation freedom that changes no stated result.

**Module boundary.** `[Safe rule]` The decoder is `vault_formats::mp3`. It reads a byte slice, opens no file, reads no clock, starts no thread and adds no dependency, so it compiles for `wasm32-unknown-unknown` (SPEC-023 section 3.17) with the allow-list unchanged. The lookup is in `vault_formats::sfx`; playback is `vault-platform`'s audio code.

### 8.2 Accepted Streams

1. `[Safe rule]` A frame is a Layer III frame of MPEG-1 (32,000, 44,100 or 48,000 Hz) or MPEG-2 (16,000, 22,050 or 24,000 Hz), mono, stereo, joint stereo or dual channel, at any bitrate of the version's table. Its 4-byte header is read big-endian: a sync of 11 one-bits, then version, layer, protection, bitrate index, sampling-frequency index, padding, private, mode, mode extension, copyright, original and emphasis, as the standards lay them out.
2. `[Safe rule]` These headers are not frames: MPEG-2.5, Layers I and II, free format (bitrate index 0), bitrate index 15, sampling-frequency index 3 and emphasis value 2.
3. `[Safe rule]` **Format lock.** The first frame found fixes the version, the sampling frequency and the channel count. A later header of another format is not a frame of this stream.
4. `[Safe rule]` **Frame length.** `floor(144 x bitrate / rate) + padding` bytes for MPEG-1 and `floor(72 x bitrate / rate) + padding` for MPEG-2. A frame gives 1,152 samples per channel (MPEG-1, 2 granules) or 576 (MPEG-2, 1 granule).
5. `[Safe rule]` **Tags.** One or more ID3v2 tags at the start (10-byte header, a synch-safe 28-bit size, plus 10 for a footer when its flag is set) are passed over. An ID3v1 tag (the last 128 bytes starting `TAG`) and an APE tag footer (32 bytes starting `APETAGEX`, with its header when flagged) at the end are excluded. Tag contents are not read.
6. `[Safe rule]` **Info frame.** A first frame whose side-information area is all zero and which holds `Xing`, `Info` or `VBRI` right after it is not played and counts as no frame. If it also carries an encoder tag (`LAME`, `Lavc` or `Lavf`), its 12-bit encoder delay and 12-bit padding trim the output: `delay + 529` frames from the start and `padding - 529` from the end, each clamped to 0 and to the length. The tag is looked for after the side information both counting and not counting the 2 CRC bytes. Without an encoder tag nothing is trimmed.

### 8.3 Decoding

`[Must-match]` Within this engine, decoding follows the two standards' Layer III description:

1. Side information (17 or 32 bytes for MPEG-1, 9 or 17 for MPEG-2) gives `main_data_begin`, per-channel scale-factor selection (MPEG-1) and, per granule and channel, `part2_3_length`, `big_values`, `global_gain`, the scale-factor compression, window switching with block type and mixed flag, table selection, subblock gains or region counts, pre-emphasis, scale-factor scale and the count1 table.
2. Main data begins `main_data_begin` bytes back in the bit reservoir: the main data of earlier frames, held up to 4,096 bytes.
3. Scale factors: MPEG-1 by `slen1`/`slen2` with scale-factor reuse across granules; MPEG-2 by the `slen` partitions of 13818-3, including the intensity-stereo partitions of the right channel and its intensity limits.
4. Huffman decoding with the 32 tables of 11172-3 Table B.7: pair tables 0 to 15, tables 16 to 23 and 24 to 31 sharing two codes with `linbits` escapes, and the two count1 quad tables. Tables 4 and 14 are unused and a frame naming one is damage.
5. Requantisation `sign(v) x |v|^(4/3) x 2^((global_gain - 210 - scaling)/4)` with the long-block, short-block, pre-emphasis and subblock-gain terms of the standard.
6. Mid/side stereo by `1/sqrt(2)`; intensity stereo by the tangent ratios of 11172-3 for MPEG-1 and the `io^n` ratios of 13818-3 for MPEG-2.
7. Reordering of short blocks, alias reduction with the 8 butterfly coefficients, the 36-point and 12-point inverse MDCT with the windows of block types 0 to 3, overlap-add, frequency inversion of odd subbands, and the 32-band polyphase synthesis with the standard's 512-coefficient window.
8. Output samples convert by `clamp(round(x x 32768), -32768, 32767)`, halves away from zero.

`[May-improve]` How the steps are computed is free provided the output is the same on every host (section 8.7). Against a stock decoder the vectors of section 8.9 differ by at most 1 in any sample, with a signal-to-noise ratio of at least 100 dB over each whole file; the tests allow 2 and 90 dB.

### 8.4 Length

1. `[Safe rule]` A stream's length is the sum of the frame lengths of every frame found (section 8.6 rule 1 includes damaged frames), less the trims of section 8.2 item 6. It is known when the stream is opened, before any sample is decoded.
2. `[Safe rule]` The output starts at the first played sample of the first frame, with the filterbanks' delay of 529 samples not removed unless an encoder tag removes it.

### 8.5 Lookup

1. `[Safe rule]` Wherever section 6.13's lookup looks for a same-stem `.ogg` beside an `.acm` request (effects through section 3.9's alias chain, dialogue speech and the stem a lip file stores, narration, city and map music, and library sound names ending `.acm`), it also looks for the same-stem `.mp3`. In each layer the `.acm` wins, then the `.ogg`, then the `.mp3`. The first layer, from the highest down, holding any of the three serves the request.
2. `[Must-match]` With none of them in any layer, the path is read exactly as before. The base data is never searched for `.mp3`.
3. `[Safe rule]` A name that already ends `.mp3` (a library sound name, a section 7.2 speech name, a section 7.5 effect name) is read as named, from the layers only. Section 7.2 item 2 appends no `.acm` to such a name, and section 7.2 item 3's layer test counts a same-stem `.mp3`.
4. `[Must-match]` The companion keeps the case of the request's extension (`A.ACM` gives `A.MP3`); case otherwise folds as for every `VfsPath`. A folder layer and a layer in memory behave alike.
5. `[Safe rule]` Only an absent file lets the search go on, as section 6.13 rule 5 says.

### 8.6 Safe Rules for Damaged Input

1. `[Safe rule]` **Resync.** Bytes that do not begin a frame are passed over one at a time. After a gap, a candidate header counts as a frame only when the next header of the same format follows it exactly, or it ends exactly at the end of the audio. Passed-over bytes give no samples. The frame after a gap starts with an empty reservoir.
2. `[Safe rule]` **Undecodable frame.** A frame whose header is valid but whose CRC does not match (when protected; polynomial `0x8005`, initial value `0xFFFF`, over header bytes 2 and 3 and the side information), whose side information is invalid (`big_values` above 288, block type 0 with window switching), whose `main_data_begin` reaches back past the bytes the reservoir holds, or whose Huffman data names an unused table or runs past its granule, is decoded as zero spectral lines for all its granules. It keeps its length, the earlier frame's overlap plays out, and it is counted as skipped.
3. `[Safe rule]` **Truncated end.** A last frame that does not fit in the audio is dropped.
4. `[Safe rule]` **No frame.** A file in which no frame is found is refused (`NoFrames`). It plays nothing and is reported once per path, as an unreadable ACM is; a layer's refused `.mp3` never falls back to a lower layer's file.
5. `[Safe rule]` A whole decode (effect, speech) or a streamed pass (music, looping library sound) that met skipped frames gives one diagnostic, and plays.
6. `[Safe rule]` A stream longer than `acm::MAX_SAMPLES` mixer samples is refused when decoded whole (`TooLong`).
7. `[Safe rule]` No input makes the decoder panic, loop without end or allocate beyond the reservoir, the frame index and its output. A fuzz target (`mp3`) checks this.

### 8.7 Determinism

`[Must-match]` The output is bit-identical on every host, `wasm32` included. The decoder uses no platform `sin`, `cos`, `pow`, `exp` or `cbrt`: cosines and sines come from a fixed Taylor series after exact integer range reduction, `x^(4/3)` from a fixed Newton iteration for the cube root, `2^(k/4)` from exact powers of two and four constants, and the synthesis window from 257 stored integers scaled by `2^-16` with the standard's symmetry. Only IEEE-754 addition, multiplication, division and square root are used, in a fixed order.

### 8.8 Mixer and Platform

1. `[Safe rule]` Conversion to the mixer's format (section 3.6) is section 6.8's: channels first, then the 32.32 integer resampler to 22,050 Hz.
2. `[Must-match]` Effects, speech and narration from an `.mp3` decode whole to mono at the point where an ACM file decodes and then play as a decoded ACM voice does: the same channel, the four-effect limit, the levels of section 3.13.
3. `[Safe rule]` Music (stereo) and looping library sounds (mono) stream through section 6.13's ring, with its underrun, stop and cache rules.
4. `[Safe rule]` **Loops.** An MP3 has no loop comments: a looping request loops the whole stream from its first frame, as ACM music does.
5. `[Safe rule]` **Lip-sync.** An MP3 speech uses its `.LIP` file as section 6.13 says for Ogg: positions are bytes of the converted mono 22,050 Hz stream, and the speech's length is the exact converted sample count.
6. `[Must-match]` Audio output changes no hash, save, checkpoint or replay digest (section 6.13, Determinism).

### 8.9 Synthetic Vectors

Six files made from synthetic tones by a stock encoder, committed as hex beside 256 frames of a stock decoder's output each, starting at frame 2,900 of the decoded stream:

| Vector | Format | Content | Frames | Info frame | Start trim | End trim |
| --- | --- | --- | --- | --- | --- | --- |
| M1 | MPEG-1, 44,100 Hz, joint stereo, CBR | Two tones | 5 | Yes | 1,105 | 245 |
| M2 | MPEG-1, 48,000 Hz, mono, CRC | One tone | 6 | Yes | 1,105 | 1,007 |
| M3 | MPEG-2, 22,050 Hz, mono, no tag | One tone | 10 | No | 0 | 0 |
| M4 | MPEG-1, 32,000 Hz, stereo, VBR | Two tones | 6 | Yes | 1,105 | 1,007 |
| M5 | MPEG-2, 24,000 Hz, stereo, ID3v2 and ID3v1 tags | Two tones | 11 | Yes | 1,105 | 431 |
| M6 | MPEG-1, 44,100 Hz, mono | Clicks (short blocks) | 7 | Yes | 1,105 | 344 |

Each also has an exact golden: an FNV-1a digest of the whole decoded output, which fixes the engine's own samples. Damage vectors, made from these: a header damaged in the middle (two frames skipped, the rest plays); a CRC byte changed (one silent frame); the first frames cut so `main_data_begin` underflows (one silent frame); the last frame cut (dropped); no frame at all (`NoFrames`); every byte changed in turn (no panic).

Lookup vectors: a layer's `sound/sfx/a.mp3` serves `sound/sfx/a.ACM` as `sound/sfx/a.MP3`; a layer holding `a.mp3` and `a.ogg` serves the `.ogg`; a higher layer's `.mp3` wins over a lower layer's `.ogg`; a base `b.mp3` serves nothing; a layer's `.mp3` music, effect and talking-head speech play exactly as decoded voices of the decoder's output.

### 8.10 Required Tests

Named `spec010_rev4_...`: in `vault-formats`, the vectors above, the table and trigonometry checks, the Huffman prefix-code checks, the safe rules, the streaming and whole-file conversions agreeing, and the lookup vectors; in `vault-core`, `mod_speak` and `mod_play_sfx_at` with `.mp3` names and stems; in `vault-platform`, music streaming and looping, the Ogg-over-MP3 order, a broken file reported once, MP3 effects, a looping library MP3, and an MP3 talking head lip-syncing for its decoded length. Every earlier audio test passes unchanged.

### 8.11 Decisions

| # | Decision | Kind | Reason |
| --- | --- | --- | --- |
| D-39 | The decoder is written by hand in `vault-formats` from the public standards, with no new dependency and no decoder source read | Owner instruction (brief of 2026-12-21, section 3) | Keeps the crate dependency-free and the wasm allow-list unchanged |
| D-40 | An `.mp3` beside an `.acm` name serves music, effects and speech; `.ogg` wins over `.mp3`; nothing changes when neither exists | Owner instruction (brief of 2026-12-21, section 3) | The converter stays copy-only (owner decision 2026-12-21) |
| D-41 | Layers only: the base data is never searched for `.mp3` | Implementing-side default, following D-21 | The base game cannot change by accident |
| D-42 | In one layer `.acm` comes before `.ogg` before `.mp3`; across layers the highest layer holding any of them wins | Implementing-side default | Extends section 6.13's order without changing it |
| D-43 | A name ending `.mp3` is read as named, from the layers only | Implementing-side default | As `.ogg` names, section 6.13 rule 3 |
| D-44 | MPEG-2.5 is not accepted; a file of only such frames is `NoFrames` | Implementing-side default | Not in either ISO standard; rates below 16,000 Hz add nothing for the mixer's 22,050 Hz |
| D-45 | Free format and Layers I and II are not accepted | Implementing-side default | Free format needs a guessed frame length; no music tool writes Layers I or II for game audio |
| D-46 | Xing, Info and VBRI frames are not played | Implementing-side default | They hold no audio, only an index |
| D-47 | An encoder tag trims `delay + 529` at the start and `padding - 529` at the end; without one nothing is trimmed | Implementing-side default | The encoder's own gapless convention; the stock decoder compared against trims the same |
| D-48 | ID3 and APE tags are skipped unread, so an MP3 has no loop points and loops whole | Implementing-side default | No common loop-point convention exists for MP3 |
| D-49 | The stream locks to its first frame's version, rate and channel count; another format is damage | Implementing-side default | The mixer conversion is fixed when the stream opens |
| D-50 | A frame with a valid header and undecodable contents plays as zero spectral lines for its full length | Implementing-side default | Keeps the length and lip-sync timing, and lets the overlap fade out instead of clicking |
| D-51 | A gap of non-frame bytes produces no samples and empties the reservoir | Implementing-side default | Main data cannot be trusted across a gap |
| D-52 | A truncated last frame is dropped | Implementing-side default | Its main data is incomplete |
| D-53 | A file with no frame is refused, reported once, and never falls back to a lower layer | Implementing-side default, following section 6.13 Failures rule 1 | One failure rule for every codec |
| D-54 | Skipped frames give one diagnostic per whole decode or streamed pass, and the file plays | Implementing-side default | Damage is reported without flooding the log |
| D-55 | The CRC, when present, is checked; a mismatch makes the frame silent | Implementing-side default | The standard's purpose for it; a damaged frame would otherwise play as noise |
| D-56 | Output is bit-identical on every host, by fixed series and integer tables rather than platform maths routines | Implementing-side default, following D-2 and D-7 | A speech's length and samples reach the dialogue head |
