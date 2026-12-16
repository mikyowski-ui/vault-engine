# SPEC-025: Seamless Map Edges and Neighbour Prefetch

**Status:** approved by the implementing side, Revision 1, 2026-12-15, on the owner's brief `docs/seamless-overland-edges.md` of 2026-12-15. It adds a manifest row, a seamless form of SPEC-013 section 3.22's exit-grid transition, a parsed-map cache, and map-count checks. It changes no file format, save byte, word, hook, or hash.

**Provenance.** Author: the implementing side (no Team A/B split since the owner's instruction of 2026-11-01), 2026-12-15. Sources: the owner's brief `docs/seamless-overland-edges.md` of 2026-12-15 and the lead's task notes for it; the project's approved specs (SPEC-003 hex geometry and section 2.10, SPEC-005, SPEC-006 section 3.5, SPEC-008, SPEC-013 section 3.22, SPEC-014 sections 3.29 and 3.35, SPEC-018, SPEC-021, SPEC-023, SPEC-024a section 2.2); and runs of the engine's own tests on synthetic data. No decompilation, disassembly, re-implementation source, game asset, or research-vault material was used. All vectors are synthetic.

## Revision history

- **Revision 1 (2026-12-15).** First text, with section 8 written from the platform and render work.

## Clean-Room Rules

- Rules are stated as observable behaviour and data layouts. No code, structure, or name from any decompilation or re-implementation is used.
- Every vector is built from synthetic data (`tests/fixtures/seamless/support.rs`).

## 1. Overview & Scope

A mod layer may join adjacent 200-by-200-hex maps so the player walks across their borders on foot. Today a step on an exit grid runs SPEC-013 section 3.22's transition: the map saves and loads, and the player is placed at the grid's hex or the map's entrance. There is no fade (SPEC-013 section 3.22), so the visible seams are the camera's jump to the entrance framing and the time the load takes. This specification removes the first in the simulation (the arrival hex and facing follow the player across the border), gives the presentation layer what it needs for the camera and for drawing the neighbour (sections 3 and 5), and keeps the load synchronous and bit-identical.

**Invariant.** A map, save, replay or test without a `[[seamless_edges]]` row behaves and hashes exactly as before this specification: no `state_hash`, `combat_hash`, `SAVE.DAT`, working `.SAV`, golden, replay digest or checkpoint changes. `[Must-match]`

### 1.1 Tags

| Tag | Meaning here |
| --- | --- |
| `[Must-match]` | The owner's brief states it, or a result that must not change depends on it |
| `[May-improve]` | Implementation freedom that changes no stated result |
| `[Safe rule]` | What the engine does with invalid or absent declarations; deterministic, never undefined |

### 1.2 Terms

**Column** and **row** of a hex `h` (0 to 39999) are `h % 200` and `h / 200` (SPEC-003). The **inside border** is SPEC-014 section 3.29's view-centre border with that section's `[May-improve]` bounds (43 and 155 in mirrored columns): columns 45 to 155 and rows 45 to 154. A **diagnostic** never stops play. The **current map number** is the loaded map header's number as the load set it (SPEC-008 section 3.10; under Fallout 2 SPEC-018's `maps.txt` number).

## 2. Manifest Rows

### 2.1 The row

`vault-mod.toml` gains a top-level array table. `[Must-match]`

```toml
[[seamless_edges]]
from_map = 700
from_elevation = 0
side = "north"          # "north", "south", "east" or "west"
to_map = 701
to_elevation = 0
axis_offset = 0         # optional
arrival_inset = 2       # optional
preload_margin = 18     # optional
skirt_hexes = 12        # optional; 0 draws no skirt
```

| Key | Required | Rule |
| --- | --- | --- |
| `from_map`, `to_map` | Yes | Decimal integer, 0 to 65535 |
| `from_elevation`, `to_elevation` | Yes | Decimal integer, 0 to 2 |
| `side` | Yes | One of `"north"`, `"south"`, `"east"`, `"west"`, exact bytes |
| `axis_offset` | No, default 0 | Decimal integer, -200 to 200: added to the departing coordinate along the shared border |
| `arrival_inset` | No, default 2 | Decimal integer, 0 to 20: hexes inward from the target's opposite border line |
| `preload_margin` | No, default 18 | Decimal integer, 0 to 100: hexes from the border line at which the neighbour is prefetched |
| `skirt_hexes` | No, default 12 | Decimal integer, 0 to 40: hexes of the neighbour drawn beyond the border; 0 draws none |

### 2.2 Refusals and layers

Each of these is a manifest error naming the line, which stops the launch with `mod_list:` and the folder's name as any malformed manifest does. `[Safe rule]`

- An unknown key in the row, a missing required key, a repeated key, or a value outside its rule (a `side` other than the four, a number out of range, a number with a fraction or exponent, a string where a number goes). The line is the key's, or the row's header line for a missing key.
- A self-loop: `from_map == to_map` and `from_elevation == to_elevation`, at the row's header line. Another elevation of the same map is allowed.
- Two rows of one manifest with the same (`from_map`, `from_elevation`, `side`), at the second row's header line.

The error for an unknown array table now lists `[[seamless_edges]]` among the known tables.

**Across layers** the merged registry keeps one row per (`from_map`, `from_elevation`, `side`): a higher layer's row replaces a lower layer's, whatever their other values. This differs from the other registration rows, which conflict; the launcher's cross-layer conflict check does not list edge rows. `[Must-match]`

**At session setup** (section 7) a row naming a map this session cannot load is one diagnostic and the row is ignored. A map can be loaded when it is a positive number that resolves to a map file as a transition would resolve it: under Fallout 1 SPEC-008 section 3.10's table for 0 to 65 and the registered `[[maps]]` rows from 66; under Fallout 2 SPEC-018's `maps.txt` records (registered `[[maps]]` rows are not used there). A row to or from map 0 is therefore always ignored: a transition to map 0 opens the world map. `[Safe rule]`

### 2.3 Write-back

A manifest written back writes each row's five required keys in the order of section 2.1, then only those optional keys whose values are not their defaults, in table order. A manifest without the rows reads and writes back byte-identically to before. `[Must-match]` The exported `README.txt` lists each row as `seamless edge: map M elevation E <side> side to map T elevation U`.

### 2.4 Vectors

| ID | Input | Result |
| --- | --- | --- |
| M1 | `from_map = 700`, `from_elevation = 0`, `side = "north"`, `to_map = 701`, `to_elevation = 0` | axis_offset 0, arrival_inset 2, preload_margin 18, skirt_hexes 12; written back as the five keys only |
| M2 | M1 with `side = "west"`, `axis_offset = -200`, `arrival_inset = 20`, `preload_margin = 100`, `skirt_hexes = 0` | Accepted; all four optional keys written back |
| M3 | `side = "up"`; `from_map = 65536`; `to_map = 701.5`; `from_elevation = 3`; `axis_offset = 201`; `arrival_inset = 21`; `preload_margin = 101`; `skirt_hexes = 41`; `other = 1`; M1 with `to_map = 700`; M1 twice | Each refused, naming its line |
| M4 | Layer A has M1; layer B has M1 with `to_map = 705`, `axis_offset = 4` | Order A, B: 705 and 4. Order B, A: 701 and 0 |
| M5 | Rows 702 west to 9999, and 702 south to 0, on the vector C1 overland | Two diagnostics at setup; map 702's edges are north and east only |

## 3. Sides and Geometry

### 3.1 Border lines

| Side | Line | Where on screen |
| --- | --- | --- |
| North | Row 45 (the lowest inside-border row) | Top |
| South | Row 154 (the highest) | Bottom |
| East | Column 45 (the lowest inside-border column) | Right |
| West | Column 155 (the highest) | Left |

The screen positions follow SPEC-003's projection, in which a higher column lies further left and a higher row further down. `[Must-match]`

**Vector G1.** With the default grid origin, the centre of hex (column 100, row 100) is at (4000, 620). The centres of the four lines' midpoints are: north (100, 45) at (3120, -40), south (100, 154) at (4864, 1268), east (45, 100) at (5312, 284), west (155, 100) at (2672, 944). North is the topmost of the four, south the bottommost, east the rightmost and west the leftmost.

### 3.2 Border distance

The **border distance** of a hex to a side is the number of rows or columns from the hex to that side's line, positive inside the border: north `row - 45`, south `154 - row`, east `column - 45`, west `155 - column`. A hex off the grid is at distance `2^31 - 1`. `[Must-match]`

**Vector G2.** Hex (100, 100): north 55, south 54, east 55, west 55. Hexes (100, 44), (100, 155), (44, 100) and (156, 100): -1 to north, south, east and west respectively.

### 3.3 Displacement

An edge's **displacement** (columns, rows) places its neighbour: a hex of the neighbour map plus the displacement is that hex's place in this map's coordinates. `[Must-match]`

| Side | Displacement |
| --- | --- |
| North | (-axis_offset, -110) |
| South | (-axis_offset, 110) |
| East | (-112, -axis_offset) |
| West | (112, -axis_offset) |

North and south shift by the inside border's height, 110 rows, so the neighbour's opposite line lies one row beyond ours. East and west shift by 112 columns, not the width 111, because only an even column shift keeps the hex lattice's column parity (SPEC-003's neighbour offsets depend on it) and the 2-by-2-hex floor squares aligned: the neighbour's opposite line lies two columns beyond ours. For the same reason an odd `axis_offset` on a north or south edge cannot be drawn without a half-hex jog at the seam; it is accepted, and the arrival rule below is exact for any value. `[Safe rule]`

**Vector G3.** With `axis_offset` 0: north (0, -110), south (0, 110), east (-112, 0), west (112, 0). With `axis_offset` 6: (-6, -110), (-6, 110), (-112, -6), (112, -6).

## 4. The Crossing

### 4.1 When a crossing is seamless

A transition is seamless when both hold: `[Must-match]`

1. **An exit grid under the player made the request.** SPEC-013 section 3.22's exit-grid check (the player moved onto the grid's hex, by any placement) made the pending request, and no other request replaced it. A request made any other way is never seamless: a script's `load_map`, an elevator, a debug teleport, a world-map or town-map entry, and any request through the transition-request operation, even with a grid's own values.
2. **A row matches.** The current map number and current elevation have a merged, loadable edge row (section 2.2) whose `to_map` and `to_elevation` equal the request's map and elevation. With several such rows, the one whose side has the smallest absolute border distance from the player's hex wins, then the first in north, south, east, west order.

The fact in item 1 is kept beside the pending request and is neither saved nor hashed. Everything else is an ordinary transition, exactly as SPEC-013 section 3.22.

### 4.2 Steps

A seamless crossing is processed where and when an ordinary transition is: in the main loop, out of combat, on the same tick. `[Must-match]`

1. Keep the player's hex (the **departing hex**) and facing.
2. Load the destination as SPEC-013 section 3.22 step 1 and SPEC-014 section 3.35 do: the leaving map's exit requests (`map_exit_p_proc`) and its save into the working map set, the destination from its working `.SAV` or its map file, the entrance placement, the new map's entry requests (one `map_enter_p_proc` request to the map script, which as on every load is that script's first request, SPEC-006 section 3.5), timers, and the town move of step 3.
3. Place the player (section 4.3) on `to_elevation` with the kept facing, by the same placement as step 2 of SPEC-013 section 3.22; the party follows that placement by the ordinary party rule. With no placement the player stays at the entrance where the load put it.
4. Set the player's facing to the kept facing again (the grid's facing is not used).
5. Emit the presentation effect **SeamlessCrossing** with the leaving map number, the destination map number, the crossed side, and the edge's displacement. It is neither saved nor hashed. It is not emitted when the load fails.

Requests made during the load are cleared, as SPEC-013 section 3.22 says, and so is the grid fact of section 4.1. `[Must-match]`

### 4.3 Arrival

The exit grid's destination hex decides the placement. `[Must-match]`

- **0** ("use edge alignment"): the arrival hex below, snapped.
- **1 to 39999:** that hex, as given.
- **-1, or a hex off the grid:** no placement; the map's entrance, as today.

**Arrival hex.** Along the shared border, the departing coordinate plus `axis_offset`, clamped to the inside border (columns 45 to 155 for north and south, rows 45 to 154 for east and west). Across it, the target's opposite border line moved `arrival_inset` hexes inward: north edge row `154 - inset`, south edge row `45 + inset`, east edge column `155 - inset`, west edge column `45 + inset`.

**Snap.** The first hex, in this order, that is inside the border and on which nothing blocks the player by SPEC-007's movement-blocker rule (the rule the placement uses): the arrival hex, then rings 1 to 4 around it. Ring k starts k steps from the arrival hex in direction 4 and walks k steps in each of directions 0 to 5, in that order; hexes off the grid are skipped. With none, the player stays at the map's entrance and one diagnostic says so; the facing is still kept. `[Safe rule]`

**Vector A1** (arrival before the snap; edge, departing hex as (column, row), result):

| Edge | Departing | Arrival |
| --- | --- | --- |
| North, offset 0, inset 2 | (100, 44) | (100, 152) |
| North, offset 10, inset 2 | (100, 44) | (110, 152) |
| North, offset -60, inset 0 | (100, 44) | (45, 154) |
| North, offset 0, inset 2 | (30, 44) | (45, 152) |
| South, offset 0, inset 2 | (100, 155) | (100, 47) |
| South, offset 0, inset 20 | (170, 155) | (155, 65) |
| East, offset 0, inset 2 | (44, 100) | (153, 100) |
| East, offset -3, inset 5 | (44, 100) | (150, 97) |
| West, offset 0, inset 2 | (156, 100) | (47, 100) |
| West, offset 200, inset 2 | (156, 100) | (47, 154) |

**Vector A2.** Around (100, 152) the snap order has 61 distinct hexes: the hex itself, then for each k from 1 to 4 a ring of 6k hexes that starts k steps in direction 4 and whose every hex is at lattice distance k.

### 4.4 Combat

A grid stepped on in combat requests combat's end as SPEC-013 section 3.22 says, and the crossing waits until combat is over, exactly as for any exit grid; it is still seamless then. `[Must-match]`

### 4.5 Vectors

The overland fixture: maps 700 (north-west), 701 (north-east), 702 (south-west) and 703 (south-east), each entered at (100, 100), registered by `[[maps]]` rows and joined both ways by eight edge rows with default optional keys; exit-grid lines lie one hex beyond each joined side's line, over the line's whole length, with destination hex 0 and facing 5. A map script counts its `map_exit_p_proc` and `map_enter_p_proc` runs in globals.

| ID | Scenario | Result |
| --- | --- | --- |
| C1 | From 702, walk to (100, 100), then N onto (100, 44); on each new map walk to (100, 100), then E onto (44, 100), S onto (100, 155), W onto (156, 100) | Arrivals (100, 152) on 700, (153, 100) on 701, (100, 47) on 703, (47, 100) on 702. Each crossing: one `map_exit_p_proc` run, one `map_enter_p_proc` request, the facing of the last step kept, the companion beside the player, one SeamlessCrossing effect with the edge's displacement, no world map. On return to 702 a crate moved before leaving is where it was moved. The hashes after every walk and crossing, and the final slot files, are identical with prefetching on and off |
| C2 | C1's first grid stepped on in combat | Combat's end is requested; nothing loads until combat is over; then the crossing is seamless |
| C3 | From 702, requests through the transition-request operation to map 700 elevation 0: hex (105, 100) facing 2 (an elevator's shape), hex 0 facing 5, hex -1 elevation -1 facing -1; and a grid's request replaced by an identical requested one | Ordinary each time: (105, 100) facing 2; the entrance facing 5; the entrance facing 0; the entrance. No SeamlessCrossing |
| C4 | C1's first crossing with walls on every hex within 4 of (100, 152) | The entrance, with the kept facing, and one diagnostic. With the last ring-4 hex freed, that hex |
| C5 | A grid on 703 to 700, which no row of 703 names | Ordinary: the entrance, facing 5 |
| C6 | The campaign fixture's first grid, with and without the overland layer mounted | Identical hashes and arrival; no SeamlessCrossing |

## 5. The Parsed-Map Cache

### 5.1 What it holds

The assets keep a bounded least-recently-used cache of parsed map files, by canonical VFS path, holding at most 5 entries (the current map and four neighbours). Each entry holds the file's bytes and its parse. It is filled only by a prefetch; an ordinary load reads through it but never adds to it. `[May-improve]`

### 5.2 Use

- **Prefetch** of a map number resolves it as a transition would, reads and parses the file into the cache, and reports whether the cache holds it. It changes no world state, runs no script, draws no random number, and writes no diagnostic: a failure only reports false, and the caller decides whether to log it, since world diagnostics are on-screen text and would make frames differ with prefetching on and off. A failed path is not tried again until the cache is emptied (at most 1,024 are remembered). `[Must-match]`
- **A load** of a map file reads its bytes; when the cache holds that path with the same bytes, it hands out a copy of the cached parse, which equals a fresh parse of those bytes. Otherwise it parses as before. `[Must-match]`
- **The cached parse** of a map number is available read-only, for drawing a neighbour. It is the map file as stored, never the working `.SAV` copy. `[May-improve]`
- **The edges here**: the merged, loadable rows leaving the current map number and elevation, in side order; none while no map is loaded.

### 5.3 Emptying

A change of the served files (a session virtual file, SPEC-024b section 4.11) and a change of the game profile empty the cache and its failures. Since a load compares bytes, a file that changes underneath the cache in any other way is still parsed afresh. `[Must-match]`

### 5.4 Determinism

`state_hash`, `combat_hash`, `SAVE.DAT`, working `.SAV` files and replay outcomes are bit-identical whether prefetching is used, unused, early or late (vector C1). `[Must-match]`

**Vector P1.** A prefetched map's parse, and a load served from it, equal a fresh parse (field by field, and written back byte for byte). After prefetching six distinct maps, touching the first again in between, the second is gone. A missing file fails once, then is reported as not cached. Through the host, a broken or unresolvable neighbour prefetches as false and leaves the world's effects and hash untouched (vector P2). A virtual file and a profile change each empty the cache. A map file rewritten after its prefetch loads with its new entrance.

## 6. Map-Count Headroom and Known Limits

1. **Registered maps.** Registered map numbers are 66 to 65535 and are held in ordered maps with no fixed-size table; map lookup by number is logarithmic and by name linear in the registered rows. A layer registering 1,200 maps builds, a transition reaches the highest, and a save and load through a slot folder restores it (vector H1). `SAVE.DAT`'s map list allows 100,000 names. `[Must-match]`
2. **Save names.** A working `.SAV` name is at most 12 bytes (8.3), so a game on a registered map whose file stem is longer than 8 bytes, or not a plain save name, cannot be saved. The row is not refused, since layers that load today must keep loading: one diagnostic at setup names it (vector H2), and a save on that map fails as before. `[Safe rule]`
3. **Slot folders.** A save reads its slot folder's entries once for all its files, keeping each existing file's spelling (SPEC-023 section 3.8 rule 4), so a slot of many saved maps is not one folder scan per file. `[May-improve]`
4. **Automap.** Fallout 1's `AUTOMAP.DB` has a fixed table of 66 maps and its layout is must-match (SPEC-008); other numbers are skipped, so registered maps have no automap. Known limit.
5. **World map.** Fallout 1's world-map grid is fixed by its format at 28 by 30 cells and is not changed here. Fallout 2's tile grid and encounter tables come from `worldmap.txt` (SPEC-018). Known limit.
6. **Under Fallout 2** registered `[[maps]]` rows are not used; edge rows name `maps.txt` numbers (section 2.2).

**Vector H1.** A layer with `[[maps]]` rows `m66.map` to `m1265.map`, numbers 66 to 1265: 1,200 rows; map 1265's path `maps/m1265.map`; the name `M1265.SAV` gives 1265. From map 66, a transition to 1265 hex 20500 arrives there; a save writes `SAVE.DAT`, `M66.SAV` and `M1265.SAV`; a load restores map 1265, working file `M1265.SAV`, hex 20500; a save and load of that load hashes the same.

**Vector H2.** A `[[maps]]` row `longname1.map`, number 66: the map loads; one diagnostic names `mod map 66 (maps/longname1.map)`; a save fails. A stem of 8 bytes gives no diagnostic.

## 7. Session Setup

Once per session, on the first tick, after the profile is known: section 6 item 2's diagnostics (Fallout 1 only) and section 2.2's, one line per row. A session without registered maps or edge rows does nothing here. `[Safe rule]`

## 8. Platform: camera continuity, prefetch trigger and border skirt

### 8.1 Camera continuity

1. `[Must-match]` Vanilla preset: the view is centred on the camera hex, which the core sets to the player's hex on every step, the crossing included. Nothing changes for it.
2. `[Must-match]` Enhanced unlocked view: when the map or elevation changes and a `SeamlessCrossing` effect for the current map waits to be drained in that frame, the camera moves with the player. With `delta` the player's new drawn point minus the drawn point the camera saw on the last tick, the centre, the target, the remembered player position, a running pan's start and goal, and an anchored zoom's centre and anchor are shifted by `delta`; zoom, follow, tracking and smoothing are kept. The region's soft clamp applies on the next tick, as on any map entry.
3. `[Must-match]` Every other map change still snaps the camera to the player, as before.
4. `[May-improve]` The kept dimmed canvas of the enhanced view is dropped on a crossing, as it shows the old map (Decision D-18).
5. `[Safe rule]` If the camera never saw the player, it snaps to the player.

### 8.2 Prefetch trigger

1. `[Must-match]` The setting `seamless_preload` (true or false, default true) in `vault-engine.toml`. A replay reads it only from the log's `scaling` record, which carries `"seamless_preload":false` when it is off and nothing when it is on, so every earlier log keeps its bytes. It has no launcher row.
2. `[Must-match]` On each frame of the map screen, right after the world step, the first edge of the current map and elevation whose border distance from the player is at most `preload_margin`, whose `to_map` is not cached and which has not failed before, is prefetched (section 5) synchronously, at most one map per frame, with no worker thread; then the neighbour's floor art is bound, which decodes its tile frames into the art cache.
3. `[Safe rule]` A failed prefetch or art binding is logged once in the host log, not in the world; that neighbour is not retried and gets no skirt.
4. `[Must-match]` Prefetching changes no world state: `state_hash`, `combat_hash`, the checkpoint stream, `SAVE.DAT` and the working `.SAV` files are identical with the setting on and off.

### 8.3 Border skirt

1. `[May-improve]` For each edge of the current map and elevation with `skirt_hexes` above 0, while prefetching is on and the neighbour is cached and bound, the neighbour's `to_elevation` floor is drawn unlit, displaced by the pixel offset of `displacement(edge)`, for the neighbour squares that hold a hex whose border distance from the opposite side is in `0..skirt_hexes`.
2. `[Must-match]` The skirt is drawn into the refresh's starting canvas, before the current map's floor, so everything of the current map draws over it. It therefore shows only where the current map's own squares beyond its border are blank (Decision D-19).
3. `[Must-match]` The reference path and the instanced path start from the same skirted canvas, so the pixels are identical on every render path (SPEC-022). The skirt is not a draw record or an instance, so record order parity is unchanged.
4. `[Must-match]` With prefetching off, `skirt_hexes` 0, or no cached neighbour, a refresh is drawn exactly as before.
5. Pixel offset of a displacement: the SPEC-003 hex projection extended past the grid, `x = 48 * floor(h / 2) + 32 * (h mod 2) + 16 * row` and `y = -12 * floor(h / 2) + 12 * row`, with `h = 199 - column`. It is exact for an even column displacement; with an odd `axis_offset` on a north or south edge the squares cannot line up, and the offset for the even column below is used (Decision D-20).

### 8.4 Export

`--export-mod` carries the merged `[[seamless_edges]]` rows, a higher layer's row replacing a lower one's. `[Safe rule]`

## 9. Fixtures and Required Tests

`tests/fixtures/seamless/support.rs` writes the overland of section 4.5 (with an option for vector C4's walls and for extra manifest rows) and the many-maps layer of vector H1, over the synthetic corpus and campaign. Required:

1. Manifest vectors M1 to M4, and a manifest without rows writing back unchanged.
2. Geometry vectors G1 to G3, A1 and A2.
3. Crossing vectors C1 to C6, M5, P1, P2, H1 and H2.
4. An exported setup carries the merged rows, a later setup's row replaces an earlier one's with the same key, and the written manifest reads back with them.
5. Every existing test, golden, replay digest and checkpoint unchanged.

## 10. Clean-Room Verification Checklist

- [x] Every normative rule tagged `[Must-match]`, `[May-improve]` or `[Safe rule]`
- [x] Vectors are synthetic and computed by the engine's tests
- [x] No decompilation, re-implementation source, or game data consulted
- [x] No source paths, commit hashes or code listings in this text
- [ ] Section 8 written by the lead

## 11. Decisions

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-1 | The rows are top-level `[[seamless_edges]]`; `[[maps.edges]]` is not offered | Owner instruction (brief of 2026-12-15) | The brief allows either; one form keeps the grammar flat |
| D-2 | A higher layer's row replaces a lower layer's row with the same key | Owner instruction (brief of 2026-12-15) | Stated in the brief's section 2 |
| D-3 | Ranges: `axis_offset` -200 to 200, `arrival_inset` 0 to 20, `preload_margin` 0 to 100, `skirt_hexes` 0 to 40 | Implementing-side default | Wider than any inside-border span would make no sense; narrow enough to keep arrivals inside the border |
| D-4 | North, south, east, west are rows 45, 154 and columns 45, 155, by vector G1 | Owner instruction (brief of 2026-12-15) for "north is the screen top"; the mapping is an implementing-side default | SPEC-003's projection puts those lines extreme in those screen directions |
| D-5 | East and west neighbours shift by 112 columns, not 111 | Implementing-side default | An odd column shift breaks the lattice's parity and the floor squares |
| D-6 | Only a request an exit grid under the player made can be seamless | Owner instruction (brief of 2026-12-15) | Scripts, elevators and debug moves keep their meaning |
| D-7 | With several matching rows, the nearest side wins, then side order | Implementing-side default | Deterministic and matches where the player stands |
| D-8 | Hex 0 uses the edge's arrival; 1 to 39999 is used as given; -1 keeps the entrance; the facing is always kept | Owner instruction (brief of 2026-12-15) | As the brief's section 3 item 3 |
| D-9 | Snap rings start in direction 4 and walk directions 0 to 5 | Implementing-side default | A fixed, documented order |
| D-10 | No free hex within 4: the entrance and one diagnostic | Owner instruction (brief of 2026-12-15) | A crossing must not fail on a crowded border |
| D-11 | Rows to or from map 0, or from or to a map that does not resolve, are ignored with a diagnostic | Implementing-side default for map 0 and for `from_map`; owner instruction for `to_map` | Map 0 is the world map in a transition |
| D-12 | The cache is filled only by prefetch, compares bytes on use, and holds the stored map, not the working copy | Implementing-side default | No result can depend on it, even if files change underneath |
| D-13 | A long map stem is a diagnostic, not a refusal | Owner instruction (brief of 2026-12-15) | Refusing would break layers that load today |
| D-14 | Setup diagnostics are written on the first tick | Implementing-side default | The game profile is known by then; nothing hashed depends on it |
| D-15 | A save reads its slot folder once | Implementing-side default | Removes a scan per file, which grows with the square of the saved maps |
| D-16 | `AUTOMAP.DB` and Fallout 1's 28-by-30 world-map grid are unchanged | Owner instruction (brief of 2026-12-15) | Both layouts are must-match |
| D-17 | The crossing's `map_enter_p_proc` request is the new map script's first, as on every load | Implementing-side default, from SPEC-006 section 3.5 | Scripts behave exactly as on any transition |
| D-18 | The enhanced view's kept dimmed canvas is dropped on a crossing | Implementing-side default | It shows the old map |
| D-19 | The skirt draws under the current map's floor, filling only blank squares beyond the border | Implementing-side default | It never hides anything the map's author placed; replacing the margin instead would be a later owner decision |
| D-20 | An odd `axis_offset` on a north or south edge uses the pixel offset of the even column below | Implementing-side default | Staggered hex columns cannot line up at an odd column shift; mod authors should use even offsets |
| D-21 | Prefetching is synchronous, on the first frame the player is within `preload_margin`, one map per frame | Implementing-side default | A worker thread would make the skirt depend on timing, and frames and replay digests would differ between runs |
| D-22 | Movement continuity (the brief's section 3.6) is not built | Implementing-side default | It is `[May-improve]`; a walk ends at the exit grid as on any transition |
