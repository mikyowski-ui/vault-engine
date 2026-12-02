# Owner brief: clicking objects through a dissolved backdrop wall

Basis: `vault-engine` at revision `a84701f` (Engine Wave 2A). Modules:
`vault_render::map` (`pick_candidates_backdrop`,
`pick_candidates_cut_backdrop`, the backdrop view's `group_at`, the
suppression rule `Suppress::hides`), the map preview's pointer code
(`MapPreview::object_at`, which hands the backdrop the refresh draws to
the pick) and its foreground fade (the player mask and the cursor peek).
Specifications: SPEC-022 section 3.17 (the backdrop as built) and
`docs/prerendered-backdrop-cutaway.md` sections 3.6 "Foreground fade",
3.8 "Blocking, roofs and interaction" (items 5 and 6) and 10 "Owner
decisions and what was built"; SPEC-014 section 3.27 (the pointer's
candidates) and section 3.37 (the player's see-through mask).

Tags: `[Must-match]` must be exactly as stated, and changes nothing for a
map without a backdrop or a frame without a fade; `[May-improve]` an
implementation freedom that changes no stated result; `[Safe rule]` what
the engine does with data it cannot honour.

## 1. Purpose

A map with a painted backdrop keeps its doors, containers, items,
terminals and critters as ordinary objects, and the backdrop's upright
pixels carry the hex they stand on. Near the player the engine dissolves
foreground pixels through the see-through mask, so an object behind a
painted wall in front of the player shows through the wall. Today the
player cannot click it there: the pick test counts the dissolved pixels as
covering it. The player sees a container, a person or a door and the
click goes to nothing (or to the floor). This brief asks that a pixel the
refresh draws dissolved at the pointer not stop the pick.

## 2. What happens today (`a84701f`)

1. **Drawing.** Upright objects draw by hex; the backdrop's group of hex B
   draws after the objects of hexes up to B and before later ones
   (section 3.5). A flat object draws before every group.
2. **Fade.** A foreground pixel (fade bit set, depth at least 1) whose
   group hex B is greater than the player's hex, inside the `egg.frm`
   rectangle placed as SPEC-014 section 3.37 places it, is drawn through
   the mask with weight m at that pixel (section 3.6 item 2); under the
   `enhanced` preset the cursor peek dissolves more (item 3).
3. **Pick.** `pick_candidates_backdrop` takes the backdrop group at the
   pointer (`group_at`: colour not 0, depth at least 1) and skips a sprite
   pixel of an object on hex h when the group's hex is at least h, and
   every pixel of a flat object under any group (section 10: "at or
   past"). The fade is not read: section 3.8 item 5 reads the final canvas
   only for which group covers, and the brief's tests pin that fading
   never uncovers a pixel.
4. **Result.** Inside the mask the object is visible on screen and is not
   a candidate, so `object_at` returns nothing there, or the next object
   behind the pointer.

## 3. Minimal synthetic reproduction

All values are default-grid map pixels (`HexGrid::default()`); the map is
one elevation with a backdrop of one chunk.

- The player stands on hex 20,300 (column 100, row 101).
- A container stands on hex 20,100 (column 100, row 100), its 30 by 20
  sprite a solid rectangle whose bottom centre is the hex centre.
- The backdrop paints a wall on hex 20,500 (column 100, row 102): every
  pixel of the rectangle from 40 pixels left to 40 pixels right of that
  hex's centre and from 90 pixels above it to its centre has colour 50,
  depth 20,501 and the fade bit; every other pixel is colour 0.
- The pointer rests on the container's sprite centre (12 pixels above hex
  20,100's centre), which lies inside the player's mask rectangle with a
  mask weight above zero.

Today: the refresh shows the container through the dissolved wall
pixels; `pick_candidates_backdrop` returns no candidate at the pointer
(the group 20,500 is past hex 20,100), so a left click in command mode
does not use the container. Moving the player so that the wall pixel is
outside the mask (or the mask weight there is 0) leaves the pick as it is
and the container hidden, which is right.

## 4. Proposed behaviour

1. A backdrop group pixel at the pointer that the current refresh draws
   through the player's mask with weight m greater than 0 (section 3.6
   item 2), or dissolves through the cursor peek (item 3), does not cover
   a sprite pixel in the pick test. `[Safe rule]`
2. Every other covering rule stays: an opaque group pixel at or past the
   object's hex covers it, and any group pixel covers a flat object.
   `[Must-match]`
3. The weight read is the one of the frame the pointer's view drew: the
   pick and the screen never disagree. `[Must-match]`
4. Suppressed objects stay out of the candidates. `[Must-match]`
5. A map without a backdrop, a frame with the fade off, and a pixel
   without the fade bit pick exactly as today. `[Must-match]`
6. An implementation may treat any m greater than 0 as dissolved, or a
   threshold of its own, as long as a pixel drawn fully see-through never
   covers. `[May-improve]`

## 5. Synthetic test vectors

With the layout of section 3:

| Case | Player hex | Pointer | Expected candidate |
|---|---|---|---|
| A | 20,300 | container centre, mask weight above 0 | the container |
| B | 20,700 (row 103: wall group 20,500 is not past it, no fade) | container centre | none |
| C | 20,300, fade off (no `egg.frm`) | container centre | none |
| D | 20,300, the container flagged flat | container centre | the container |
| E | 20,300, the wall pixel without the fade bit | container centre | none |

Case B also checks that a wall behind the player is never dissolved.

## 6. Open questions for the owner

1. Should a dissolved pixel stop covering only for the player's mask, or
   for the `enhanced` cursor peek too (section 4 item 1 takes both)?
2. Should the hover outline and the hover text follow the same rule?
   This brief assumes yes, as they read the same candidates.

## 7. Out of scope

Drawing, the fade itself, blocking, sight and line of fire are unchanged.
A mod can still avoid wrong covers on its own side (a pixel of the
object's own support carrying a later hex than the object), which this
brief does not change.
