# Owner brief: an under-floor colour plane for pre-rendered backdrops

Basis: `vault-engine` at revision `a84701f` (Engine Wave 2A). Modules:
`vault_formats::backdrop` (`BackdropIndex`, `BackdropElevation`,
`BackdropChunk`, `Planes` and its plane byte), `vault_formats::inflate`
(zlib), the backdrop view and reference compositor of `vault_render::map`
(the floor pass, the depth groups, the foreground fade through the player
mask and the cursor peek), and the instanced path that builds one image per
draw item. Specifications: SPEC-022 section 3.17 (Revision 5: files, index,
chunk, depth, sort keys and drawing, foreground fade, picking, both paths,
errors and memory, vectors), section 3.10 (the roof peek mask) and section
3.13 (what the path never changes); SPEC-014 section 3.37 (the player
see-through cutout and its compositing formula); SPEC-001 section 3.7 (the
intensity and mix tables); SPEC-003 section 3.7 (the hex under a canvas
point); `docs/prerendered-backdrop-cutaway.md` sections 3.6, 3.7 and 10.

Tags: `[Must-match]` must be exactly as stated, and leaves every backdrop
without plane bit 3 drawn byte for byte as today; `[May-improve]` an
implementation freedom that changes no stated result; `[Safe rule]` what
the engine does with data it cannot honour.

## 1. Purpose

A map elevation drawn from a painted backdrop has no floor tiles where the
painting holds upright geometry: the floor squares are blank, and the
painting has one colour per pixel, so under a wall pixel there is nothing.
When the engine fades a foreground pixel around the player (SPEC-022
section 3.17.6), the pixel is blended with what the canvas holds beneath
it, which is the blank floor: the player stands inside a dark patch shaped
like the mask, and under the cursor peek the dissolved wall opens onto
black.

A mod can avoid this today only by placing real floor tiles under every
square a fade can reach. Those tiles are art: one painted map can need
thousands of distinct ones, and the floor art list holds at most 4,096
entries for the whole game, so a few such maps exhaust it.

This brief asks for an optional fourth chunk plane, the **under-floor
colour plane**: one palette index per pixel, saying what lies beneath a
foreground pixel. The engine draws it in the floor pass, under everything,
so that a faded or dissolved foreground pixel shows the floor that was
meant to be there, and no floor tile is needed.

## 2. What happens today (`a84701f`)

1. **Planes.** The elevation record's plane byte (offset `+0x01`) and the
   chunk header's (offset `0x07`) carry bit 0 colour (always set), bit 1
   depth and bit 2 fade; bits 3 to 7 must be clear, and a parser refuses
   an unknown plane bit (section 3.17.8 item 4).
2. **Floor pass.** One draw item, key `(layer 0, primary 10000, secondary
   0)`, draws every pixel with D = 0 and colour not 0 over the floor tiles
   (section 3.17.5 item 1). A pixel with D of 1 or more draws only in its
   group, `(layer 2, primary B, secondary 0xFFFFFFFF)`.
3. **Fade.** A foreground pixel (fade bit set, D of 1 or more) whose group
   hex is greater than the player's hex, inside the mask rectangle, is
   drawn through the mask: with source s and mask weight m above 0 the
   result is `mix[intensity[s][m]][intensity[destination][128 - m]]`
   (SPEC-014 section 3.37); the core of the mask (m = 1) shows almost only
   the destination. Under a roof peek, a foreground pixel the peek's disc
   and dither remove is not drawn (section 3.17.6 item 2).
4. **Result.** The destination under a foreground pixel is whatever the
   floor tiles and the objects drawn before its group left there. On a
   painted elevation with blank floor squares that is index 0 wherever no
   object stands.

## 3. Proposed layout

All multi-byte numbers big-endian, as in SPEC-003. `[Must-match]` for this
section once approved.

### 3.1 Plane bit 3

| Where | Byte | Change |
| --- | --- | --- |
| Elevation record | `+0x01` Planes | bit 3 (`0x08`): the under-floor colour plane; bits 4-7 stay clear |
| Chunk header | `0x07` Planes | equal to the elevation record's, bit 3 included |

Bit 3 is optional per elevation, as bits 1 and 2 are: one elevation of a
backdrop may carry it and another not. Bit 0 stays required, so bit 3
always comes with the colour plane.

### 3.2 The chunk payload

The decoded payload is, in order:

1. `w × h` colour bytes;
2. with bit 1, `w × h` depth values of 2 bytes;
3. with bit 2, `h × ceil(w / 8)` fade bytes, bit 7 of each byte first, each
   row padded to a whole byte;
4. **with bit 3, `w × h` under-floor colour bytes**, row-major, one palette
   index per pixel; 0 means "nothing given".

So the payload length is `w × h × (1 + 2·depth + 1·underfloor) + fade ×
h × ceil(w / 8)` with each plane bit counted 0 or 1, and the header's
payload length must equal it. Compression is unchanged: the whole payload
is stored, or one zlib stream (RFC 1950), as the index says.

### 3.3 Version

The `.bkd` and `.bkc` versions stay 1. Bit 3 is a new optional plane bit,
as depth and fade are. An engine at an earlier revision refuses the file
with its existing "unknown plane bit" error, and the map draws without its
backdrop (section 3.17.8 item 2), so an old engine never misdraws such a
file. `[Safe rule]`

## 4. Behaviour

Let P be a canvas point of a backdrop pixel with colour c, depth D, fade
bit f and under-floor colour U (U = 0 when the elevation has no bit 3).
Call P an **under-floor pixel** when c is not 0, D is 1 or more, f is set
and U is not 0: the pixel is a foreground pixel with something given
beneath it.

### 4.1 Drawing

1. The floor pass (key `(layer 0, primary 10000, secondary 0)`) draws, in
   addition to every pixel with D = 0 and colour not 0, the colour U at
   every under-floor pixel, over the floor tiles. The two pixel sets are
   disjoint (D = 0 against D of 1 or more), so their order within the item
   does not matter. No new draw item and no new sort key. `[Must-match]`
2. Everything after the floor pass draws as today: the Flat layer, the
   upright objects and the depth groups by hex, the Roof layer and the
   rest. An object drawn before a pixel's group draws over U there, as it
   draws over a floor tile today. `[Must-match]`
3. A foreground pixel that is drawn opaque covers U completely, so the
   canvas differs from today's only where a foreground pixel is drawn
   through the player mask with m above 0 or removed by the cursor peek.
   `[Must-match]`
4. U at a pixel that is not a foreground pixel (colour 0, D = 0 or the fade
   bit clear) is never drawn. `[Safe rule]` A writer should store 0 there;
   it compresses to almost nothing.
5. U = 0 at a foreground pixel leaves that pixel exactly as today: the
   canvas as drawn. `[Must-match]`

### 4.2 Through the player's mask

A faded foreground pixel is drawn with the SPEC-014 section 3.37 formula
unchanged: `mix[intensity[s][m]][intensity[destination][128 - m]]`. Rule
4.1 only changes the destination: at an under-floor pixel where nothing was
drawn after the floor pass, the destination is U as lit there (section
4.4), instead of what the floor tiles left. In the flat core of the mask
(m = 1) the pixel is almost only U, so the player stands on the intended
floor. An object between the floor and the group (the player, a critter, a
container behind the wall) still shows through the fade, since it drew
over U. `[Must-match]`

### 4.3 Under the cursor peek

A foreground pixel the peek removes (section 3.17.6 item 2) is not drawn,
as today; at an under-floor pixel the canvas there shows U and whatever
objects drew over it, instead of the blank floor. `[Must-match]`

### 4.4 Light

U is lit as a floor pixel at P: like a D = 0 pixel (section 3.17.5 item 5),
by the hex under P's canvas point (SPEC-003 section 3.7), at the ambient
level when that point is off the grid; the level is `trunc(max(ambient,
light) / 512)` through the SPEC-001 section 3.7 intensity table, and
indexes 229-255 stay unlit. The mask's own lighting rule (a masked pixel
lit without the 229-255 exemption) applies to the foreground pixel s, not
to U, which was drawn in the floor pass. `[Safe rule]`

### 4.5 What the plane never changes

1. **Depth groups.** U belongs to no group: it never moves a pixel to
   another group, never reorders anything, and a pixel's group is decided
   by c and D alone, as today. `[Must-match]`
2. **Picking.** The pick test (section 3.17.7) reads c and D only. U never
   covers a sprite pixel and never uncovers one. `[Must-match]`
3. **World state.** Blocking, sight, line of fire, doors, exit grids,
   suppression, roofs and roof hiding are unchanged; `state_hash`,
   `combat_hash`, the checkpoint stream, saves and the random number
   stream are the same with or without the plane (section 3.13).
   `[Must-match]`
4. **Files without bit 3.** A backdrop none of whose records carries bit
   3 parses, draws, picks and hashes exactly as today. `[Must-match]`

### 4.6 Both paths

The instanced path draws the same canvas, byte for byte: the floor pass's
per-item image, built on the CPU, includes the lit under-floor pixels, and
nothing else changes (section 3.17.8 item 1: no depth attachment, no
16-bit texture, no new binding). A refresh whose images do not fit the
atlas is refused and redrawn by the reference path, as today.
`[Must-match]` for the canvas, `[May-improve]` for how the image is built

### 4.7 Memory

A decoded chunk at S = 256 grows by `w × h` bytes with the plane: 64 KiB
colour, 128 KiB depth, 8 KiB fade and 64 KiB under-floor, 264 KiB in all
instead of 200 KiB. The default 64 MiB cache then holds about 248 such
chunks instead of about 320; the cache policy and its setting
(`backdrop_cache_mib`) are unchanged and never change a canvas byte.
`[May-improve]` for the policy, `[Must-match]` for the output

## 5. Validation and errors

`BackdropIndex::parse` and `BackdropChunk::parse` return `ParseError` with
format `BKD` or `BKC` and the byte offset, and decode nothing more, for
everything they refuse today, and:

1. a plane byte with bit 3 set and bit 0 clear (refused already: bit 0 is
   always required), or with any of bits 4-7 set; `[Safe rule]`
2. a chunk whose plane byte differs from its elevation record's, bit 3
   included (bit 3 in the record and not in the chunk, or the reverse);
   `[Safe rule]`
3. a payload length in the header that is not exactly section 3.2's, and a
   decoded payload, stored or zlib, that is shorter or longer than it (the
   under-floor plane one byte short, a byte after it); `[Safe rule]`
4. no value of U is refused: any index 0-255 is valid, 0 meaning nothing
   given. `[Safe rule]`

At run time a malformed chunk disables its elevation's backdrop and its
suppression for the session with one log line, as today (section 3.17.8
item 3). No input makes either path panic, read out of bounds or loop
without bound. `[Safe rule]`

## 6. Determinism

1. The canvas is a function of the map data (the plane included), the
   world state, the logged input and the shell clock; decoding and the
   cache never change it. `[Must-match]`
2. A replay digest covers the canvas, so the plane changes the digest of a
   map that ships it only on frames where a foreground pixel over a
   nonzero U fades or is removed by the peek, identically on both paths.
   A map without bit 3 keeps every existing digest and gallery image.
   `[Must-match]`
3. Decoding stays off the simulation step; a chunk not yet decoded when a
   refresh needs it is decoded synchronously, never skipped. `[Must-match]`

## 7. Edge cases

- U not 0 under a D = 0 pixel, or under colour 0: ignored (rule 4.1 item
  4); the floor pixel or the floor tile shows as today.
- U under a foreground pixel whose group hex is not greater than the
  player's hex: that pixel is drawn opaque, so U never shows there.
- The mask art missing: foreground pixels draw opaque (section 3.17.6 item
  3), so U never shows.
- Bit 3 on an elevation without the fade plane (bit 2) or without the
  depth plane (bit 1): valid, and no pixel is an under-floor pixel, so the
  canvas is today's (question 2).
- A chunk with bit 3 whose under-floor bytes are all 0: valid; it draws as
  without the plane.
- Two elevations, one with bit 3 and one without.
- A translucent object drawn after the floor pass and before a faded
  pixel's group blends with U there, as it blends with a floor tile today.
- A painted elevation that also ships real floor tiles: U draws over the
  tile at an under-floor pixel; elsewhere the tile shows as today.
- Palette cycling: an animated index in U (229-255) cycles as it does in a
  floor pixel.

## 8. Synthetic test vectors

### 8.1 Exact bytes

One elevation (0), stored chunks, S = 64, palette hash `01 23 45 67 89 AB
CD EF`, a 4 by 1 image with origin hex 20100 (`00 00 4E 84`) and origin
pixel (0, 0), no suppression. Colour `07 07 07 07`; depth `0000 0000 501D
501D` (D = 20509, group hex 20508, on pixels 2 and 3); fade on pixels 2 and
3 (`30`); under-floor `00 00 05 05`.

The `.bkd`, 57 bytes:

```text
56 42 4B 44 00 01 01 00 00 40 00 00 00 00 00 00   header: VBKD, version 1, mask 01, stored, S 64
01 23 45 67 89 AB CD EF                           palette hash
00 0F 00 00 00 00 4E 84 00 00 00 00 00 00 00 00   record: elevation 0, planes 0F, origin hex, origin X
00 00 00 04 00 00 00 01 00 01 00 01 00 00 00 00   W 4, H 1, chunks 1 by 1, PID count 0
01                                                presence table
```

The `.bkc` of chunk (0, 0), 33 bytes:

```text
56 42 4B 43 00 01 00 0F 00 00 00 00 00 00 00 11   header: VBKC, version 1, elevation 0, planes 0F, payload 17
07 07 07 07                                       colour
00 00 00 00 50 1D 50 1D                           depth
30                                                fade
00 00 05 05                                       under-floor colour
```

The same backdrop without the plane is today's file: the record's plane
byte (offset 25 of the `.bkd`) is `07`; the chunk's plane byte is `07`, its
payload length `00 00 00 0D`, and it ends after the fade byte (29 bytes).

Refused: the `.bkc` above with its last byte removed (payload one byte
short of 17), or with the length `00 00 00 10`, or with one byte appended;
the `.bkc` above with plane byte `07` against the record's `0F`, and the
reverse; a record plane byte `0E` (colour bit clear) or `1F` (bit 4).

### 8.2 Drawing

With a palette whose intensity and mix tables leave indexes 5, 7 and 9
unchanged at the levels used, ambient light 65536 and no light source, the
vector backdrop of 8.1 at canvas pixels (100, 100) to (103, 100), and blank
floor tiles under it (index 0 before the floor pass):

| Case | Setting | Canvas, pixels 0 to 3 |
| --- | --- | --- |
| A | No fade (player on hex 20600, above the group hex) | `07 07 07 07`, with or without the plane |
| B | Player on hex 20100, its sprite `09 09` on pixels 0-1, the mask over all four with weight 1 | `09 09 X5 X5`, where `X5 = mix[intensity[07][1]][intensity[05][127]]`; without the plane `09 09 X0 X0`, `X0 = mix[intensity[07][1]][intensity[00][127]]` |
| C | As B, the under-floor byte of pixel 3 is `00` | `09 09 X5 X0` |
| D | As B, and an upright object on hex 20300 whose sprite `09` covers pixel 3 | `09 09 X5 X9`, `X9 = mix[intensity[07][1]][intensity[09][127]]`: the object, not the floor, shows through |
| E | Enhanced preset, a roof peek centred on hex 20100 whose disc and dither remove pixels 2 and 3, no mask over them | `07 07 05 05`; without the plane `07 07 00 00` |
| F | As E with ambient 32768 and no light source | `intensity[07][64]` twice, then `intensity[05][64]` twice: U is lit at the level a D = 0 pixel at those points gets |

Case A also pins that a pixel drawn opaque never lets U through, and case
D that U lies under the objects, not over them.

## 9. Open questions for the owner

1. **Version.** Keep version 1 with an optional plane bit, or move to
   version 2? Recommended: version 1, as the depth and fade planes are;
   an older parser already refuses an unknown plane bit with a stated
   error, so a file with bit 3 never misdraws on an older engine.
2. **Bit 3 without depth or fade.** Refuse bit 3 when bit 1 or bit 2 is
   clear, since no pixel can then be an under-floor pixel? Recommended:
   accept, as a fade plane without a depth plane is accepted today; it
   draws as without the plane.
3. **Holes.** Should U also show where the painting has colour 0 (no
   group, a hole)? Recommended: no, in this revision; a hole shows the
   floor tiles as today, and the plane stays a property of foreground
   pixels.
4. **Light.** Per-hex light like a D = 0 pixel (section 4.4), or the
   interpolated floor light of SPEC-022 section 3.9? Recommended: per-hex,
   the same as the D = 0 pixels beside it, so the two never disagree at a
   wall's foot.
5. **Where to draw it.** In the floor pass (this brief), or as the
   destination of the mask formula only? Recommended: the floor pass; as a
   destination only, it would erase the player and every object standing
   between the floor and a faded wall.

## 10. Out of scope

- A per-pixel fade weight, or a depth for U: U is always floor.
- Under-floor colour for pixels that are not foreground pixels.
- Animated or multi-layer under-floor images, roof backdrops.
- Changing the fade selection, the mask, the peek or the pick test.
- Authoring tools that produce the plane.
