# Owner brief: seamless map-border transitions and neighbor preloading

Basis: `vault-engine` at revision `73a02a7`. Modules: `vault_formats::mod_manifest`
(`ModManifest`, `ModRegistry`), `vault_formats::map` (`MapFile`, exit-grid objects),
`vault_core::world` (map transitions, player/party placement, deterministic tick loop),
`vault_render` (camera clamping, map tile/backdrop upload), `vault_platform` (map loading
and session loop). Specifications: SPEC-003 §2.10 "Per-elevation object streams",
SPEC-005 (map entry/exit script hooks `map_enter_p_proc`, `map_exit_p_proc`),
SPEC-008 (map save files `*.sav` and `SAVE.DAT`), SPEC-014 (world map and map transitions),
SPEC-024a §2.2 "Manifest additions" and §6 "Determinism".

Tags: `[Must-match]` must be exactly as stated, and every existing map transition keeps
its vanilla behaviour; `[May-improve]` implementation freedom that changes no stated
result; `[Safe rule]` what the engine does with invalid or absent declarations.

---

## 1. Purpose

Large open-world mod layers want to tile a contiguous overland region into adjacent
`200×200`-hex maps so the player can walk across borders on foot without opening the
world map, without a fade-to-black interruption, and without camera or movement stutter.

Today, stepping onto an exit grid that targets another map performs a full synchronous
map transition: fade out, save current map, load target map from disk/VFS, reset camera
framing, clear active movement, and fade back in. That is right for interior doors and
district jumps, but creates a visible seam when walking across contiguous overland tiles.

This brief adds an **opt-in**, manifest-driven seamless border transition mechanism and a
read-only neighbor preloader. Maps that do not opt in behave identically to vanilla.

---

## 2. Manifest schema (`vault-mod.toml`)

A mod layer may declare cardinal neighbor links for any registered map using optional
`[[maps.edges]]` tables (or top-level `[[seamless_edges]]` rows referencing map numbers):

```toml
[[seamless_edges]]
from_map = 700
from_elevation = 0
side = "north"              # "north" | "south" | "east" | "west"
to_map = 701
to_elevation = 0
# Optional linear hex-axis alignment along the shared border:
# target_coord = clamp(source_coord + axis_offset, min_coord, max_coord)
axis_offset = 0
# Optional arrival row/column inset from the target border (default: 2 hexes).
arrival_inset = 2
# Optional preload trigger distance in hexes from the border (default: 18).
preload_margin = 18
```

### Validation (`[Safe rule]`)
- `side` must be one of `"north"`, `"south"`, `"east"`, `"west"`; any other value is a
  manifest error.
- `from_map` and `to_map` must be valid registered map numbers (`0..=65535`); a reference
  to an unregistered map logs a diagnostic and is ignored rather than crashing.
- Duplicate `(from_map, from_elevation, side)` declarations in the same layer are a
  manifest error; a higher layer in `load_order.toml` overrides a lower layer's row for
  the same `(from_map, from_elevation, side)`.
- `from_map == to_map` with `from_elevation == to_elevation` is rejected as a manifest
  error.
- Maps without any `[[seamless_edges]]` rows incur zero overhead and keep 100% vanilla
  behaviour. `[Must-match]`

---

## 3. Seamless transition semantics (`[Must-match]`)

When the player steps onto an exit grid whose destination `(to_map, to_elevation)` matches
an active `[[seamless_edges]]` row for `(cur_map, cur_elevation)`:

1. **No fade-to-black / no modal interruption.** The transition executes without a
   screen fade, loading curtain, or world-map open.
2. **Exact script and save semantics preserved.** `map_exit_p_proc` runs on the departing
   map, the departing map's working `.sav` state is written as usual (SPEC-008), the
   target map (and its `.sav` if previously visited) becomes active, and
   `map_enter_p_proc` runs on the target map before the next simulation tick.
3. **Coordinate & facing preservation.**
   - If the exit grid itself specifies a valid target hex, that hex is used; if the exit
     grid's target hex is `0` (sentinel "use edge alignment"), the engine computes the
     arrival hex from the player's departing border coordinate plus `axis_offset`, inset
     by `arrival_inset` hexes on the opposite border, snapped to the nearest walkable
     unoccupied hex within 4 steps.
   - The player's facing orientation is preserved across the crossing.
4. **Party and follower continuity.** Active party members follow the player onto the
   target map using standard party placement around the arrival hex (preserving relative
   offsets where walkable).
5. **Camera continuity.** The camera preserves its zoom level and smoothly preserves its
   screen-space offset relative to the player's hex (no jump to map default start hex).
6. **Movement continuity (`[May-improve]`).** If the player was executing a continuous
   walk or run command toward the border, the engine may continue walking `arrival_inset`
   hexes into the new map (or preserve held directional input) so the crossing feels
   uninterrupted.
7. **Combat guard (`[Safe rule]`).** While combat is active, seamless border crossings
   follow the same combat-exit restrictions as vanilla exit grids (never silently
   bypassing active combat).

---

## 4. Background neighbor preloading (`[May-improve]` with `[Must-match]` determinism)

To keep border crossings within a single frame (<16 ms):

1. **Bounded read-only cache.** Maintain a bounded LRU cache (default capacity: 5 maps —
   current map plus up to 4 cardinal neighbors) holding parsed `MapFile` data, resolved
   tile/prototype references, and decoded static backdrop/tile textures.
2. **Preload trigger.** When the player moves within `preload_margin` hexes of a declared
   seamless edge whose `to_map` is not yet in the cache, schedule a read-only background
   preload of `to_map` (reading from `LayeredVfs` and decoding static assets only; never
   mutating live world state or running scripts).
3. **Synchronous deterministic commit (`[Must-match]`).**
   - The actual map switch always commits synchronously on the exact deterministic tick
     where the player enters the border exit grid.
   - If the background preload has finished, the switch consumes the preloaded entry
     immediately; if it is still in flight, the switch waits for it (or loads
     synchronously) with identical resulting world state.
   - **Determinism:** `state_hash`, `combat_hash`, `SAVE.DAT`, working `.sav` files, and
     headless replay outcomes must be bit-identical whether preloading is enabled,
     disabled, fast, or slow. `[Must-match]`

---

## 5. Optional visual seam elimination (`[May-improve]`)

1. **Border skirt / neighbor peek:** When the camera viewport approaches a declared
   seamless edge, optionally render the adjacent preloaded map's bordering floor tiles
   and static backdrop strips (up to `skirt_hexes`, default `12`, read-only from the
   neighbor cache) aligned across the border seam so no black void appears beyond the
   edge prior to crossing.
2. **Opt-in and fallback:** If a neighbor is not yet preloaded or `skirt_hexes = 0`, the
   renderer falls back cleanly to standard edge clamping without error.

---

## 6. Map count & world-map headroom checks

1. Verify that `ModRegistry` map numbers (`66..=65535`) and runtime map/save indexing
   handle layers with **1,000+ registered maps** cleanly (no fixed 256- or 512-entry
   array caps in map lookup, automap, or `SAVE.DAT` visited-map tables). `[Must-match]`
2. Verify that large multi-tile world-map layouts (`art/intrface/wrldmp*.frm` and
   `data/worldmap.txt` with expanded tile grids and encounter tables) load and scroll
   cleanly without hardcoded tile-count caps. `[Must-match]`

---

## 7. Verification vectors

1. **Vanilla invariance:** A replay on maps with no `[[seamless_edges]]` produces
   bit-identical `state_hash` and `SAVE.DAT` bytes before and after this change.
2. **2×2 seamless walk:** Four synthetic `200×200` maps linked in a 2×2 grid via
   `[[seamless_edges]]`. Walking across N, E, S, W borders completes a full loop back to
   the origin map with:
   - zero fade transitions,
   - preserved facing and camera zoom,
   - `map_exit_p_proc` and `map_enter_p_proc` firing once per crossing,
   - departing `.sav` state preserved on return,
   - bit-identical `state_hash` with preloading on vs. off (`preload = false`).
3. **Combat guard:** Attempting to cross a seamless border while combat is active is
   refused identically to a vanilla exit grid.
4. **Invalid manifest safety:** Unknown `side`, self-loop `(M, e) -> (M, e)`, and
   unregistered `to_map` are handled per §2 without panicking.
5. **1,000-map registry test:** Loading a manifest registering 1,200 maps succeeds,
   transitions cleanly to map 1,199, and round-trips through `SAVE.DAT`.
