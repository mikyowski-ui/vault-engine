# SPEC-024a: Engine Hooks and Mod Scripts

**Status:** approved by the Spec-Author sub-agent (Team A), 2026-10-31, under AGENTS.md "Spec Authoring (Team A)". Revisions 2 and 3 (Team A, 2026-10-31), Revision 4 (2026-11-01, by the implementing side as an owner instruction), Revision 5 (2026-11-27, by the implementing side as owner decisions), and Revision 6 (2026-12-01, by the implementing side on the owner brief `docs/manifest-script-dialogue-msg.md`); see "Revision history".

**Provenance.** Author: the Spec-Author sub-agent (Team A), 2026-10-31. Sources:

- the owner's brief for this spec, 2026-10-31: one engine hook interface for sfall's `hs_*.int` scripts and for mods declared in `vault-mod.toml`; how a manifest attaches `.INT` scripts and how global scripts load; order and determinism; a reserved word range with its first words; and three exclusions;
- the project's approved specs: SPEC-004 (the VM, host-initiated calls), SPEC-005 (registries, section 3.8's player art), SPEC-017 (word sets, the stack model), SPEC-020 (the session), SPEC-021 (hashes, the headless step, checkpoints), SPEC-023 (storage namespaces), and SPEC-024b with `oracle/SPEC-024/` (the hook list and its boundaries);
- `docs/REFERENCE.md`: the mod manifest grammar, what a replay reads, the input-log records, and the known gaps of sfall mode;
- black-box runs of the built tools on synthetic data: `vault-platform --help`, to see which flags a replay has, and `asset-audit --dump-vm-trace` on a copy of the fixture program.

No decompilation, disassembly, re-implementation source, game asset, research-vault material, or engine Rust code was used. No sfall material was consulted: everything said here about sfall's words and hooks comes from SPEC-024b and its oracle. Team A's general knowledge comes from model training data that cannot be audited (`PROVENANCE.md`).

**Provenance of Revision 2.** Author: the Spec-Author sub-agent (Team A), 2026-10-31, on the owner's brief of 2026-10-31. Sources: the owner's brief; this spec's Revision 1 and its fixtures; SPEC-024b Revision 4; SPEC-019 section 3.19.3, for the car's steps; and `docs/REFERENCE.md`, including what the implementer recorded for SPEC-024b Revision 4. The brief put `oracle/` out of bounds, so `oracle/SPEC-024/` was not opened for this revision: the 16 new rows come from SPEC-024b's text, and their types from this fixture's existing rows. No decompilation, disassembly, re-implementation source, game asset, research-vault material, sfall material, or engine Rust code was used.

**Provenance of Revision 3.** Author: the Spec-Author sub-agent (Team A), 2026-10-31, on the owner's brief of 2026-10-31. Sources: the owner's brief; this spec; SPEC-024b Revision 5; the implementer's notes in `docs/REFERENCE.md` and in the message of the commit that implements Revision 2. No engine Rust code was read, and the owner's budget figure in section 5.3 was not measured. No decompilation, disassembly, re-implementation source, game asset, research-vault material, or sfall material was used.

**Provenance of Revision 4.** The owner ended the Team A/B split on 2026-11-01, and this revision is an owner instruction, on the owner's brief for Phase B of that date. The implementing side wrote it. It moves one file's path and changes no rule. No decompilation, disassembly, re-implementation source or game asset was used.

**Provenance of Revision 5.** Owner decisions of 2026-11-27 on the owner brief `docs/extended-art-namespaces.md` (extended art addressing and additive art and prototype rows), written by the implementing side; the owner ended the Team A/B split on 2026-11-01. Sources: that brief, this spec, SPEC-007, SPEC-017, and the engine this side builds. No decompilation, disassembly, re-implementation source or game asset was used.

**Fixtures:** `tests/fixtures/spec024a/`, written by Team A from this spec. They are not in `oracle/`, which is reserved for research-side vectors, with one exception since Revision 4: the hook list is `oracle/SPEC-024/hook-points.tsv` (Decision D-34).

## Revision history

- **Revision 1 (2026-10-31, Team A).** First text. It takes up SPEC-024b Decision D-21, which said section 4.9's global-script rules yield to this document.
- **Revision 2 (2026-10-31, Team A).** On the owner's brief of 2026-10-31, this revision aligns with SPEC-024b Revision 4, which gives 16 more hooks boundary text.
  - **Section 3.1.** The list now holds all 30 tier P1 hooks, and every one runs both blocks.
  - **Section 3.3, replaced.** `HOOK_ADJUSTFID` takes SPEC-024b section 6.19's boundary, a preview of the figure. Revision 1's boundary on the player object, and its limit to the mod block, are withdrawn (Decision D-17).
  - **Section 3.2.** `HOOK_CARTRAVEL` joins `HOOK_ENCOUNTER` as a `fallout2`-only point, and the rest timer's Esc rule is added (Decisions D-28 to D-30).
  - **Sections 1.1, 3.4, and 10.** References move from SPEC-024b section 6.19 to 6.20, and the counts change to match.
  - **Fixtures.** `hook-points.tsv` and `README.md` change. `hook-order-rev4.tsv` is new. Word vectors W20 to W22 are added.
  - **Unchanged.** The chain order, the shared depth counter, the manifest grammar, the words and their numbers, the `mod_stack` record, the program, and both manifests.
- **Revision 3 (2026-10-31, Team A).** On the owner's brief of 2026-10-31, this revision records the implementer's readings.
  - **Section 4.2 and vector N14.** A row whose procedure is absent stays inert until the next setup, even if its script's `start` registers on that point (Decision D-33).
  - **Vectors W10 and N13.** W10 first removes the registration N1's `start` made. N13's "nothing runs" means the row: `start`'s registration on point 2 still runs.
  - **Section 5.3.** A host call's instruction budget is 1,000,000 (Decision D-32).
  - **Section 3.3.** `HOOK_CARTRAVEL`'s arg0 follows SPEC-024b Revision 5 (Decision D-31).
  - No fixture file, word, or chain rule changes.
- **Revision 4 (2026-11-01, the implementing side).** On the owner's brief for Phase B of the same day, as an owner instruction.
  - **Sections 2.2, 3.1, and 9.** `hook-points.tsv` moves to `oracle/SPEC-024/hook-points.tsv`, because the engine's build now reads it (Decision D-34).
  - No row of that file, and no word, chain rule, or vector changes.
- **Revision 5 (2026-11-27, the implementing side).** Owner decisions on the brief `docs/extended-art-namespaces.md`.
  - **New section 2.4.** Manifests gain `[[art]]`, `[[protos]]` and `[[tile_remap]]` rows, with their launch checks (Decisions D-36 to D-45).
  - **Sections 7.1 and 7.3.** Word `0x830A` `mod_art_fid` is defined, in the set only with manifest scripting on, like `0x8300..=0x8309`. The words refused at load are now `0x830B..=0x83FF` (Decision D-35).
  - **Sections 1, 1.1 and 9.4, and `mod-words.tsv`.** Eleven words and dispatch indices 768 to 778. The refused example word of the load-time vectors moves from `0x830A` to `0x830B`, and vectors W23 to W27 are added.
  - **Unchanged.** The hook list, the chain order and every rule of sections 3 to 6, the other ten words and their numbers, and every other vector. A manifest with none of the new rows means what it meant.
- **Revision 6 (2026-12-01, the implementing side).** On the owner brief `docs/manifest-script-dialogue-msg.md`, with its default answers to both open questions.
  - **New section 2.5.** A script row that a manifest registers with `[[scripts]]` finds its dialogue message file as a `scripts.lst` row does (Decisions D-46 to D-50).
  - **New section 9.6.** Vectors D1 to D13.
  - **Section 7.1.** The owner confirmed word `0x830A` for `mod_art_fid` on 2026-12-01 (Decision D-35). Section 2.4's example file name is now 12 bytes.
  - **Unchanged.** Every hook, word, chain rule and earlier vector. A session with no `[[scripts]]` row resolves every program, local count and dialogue file as before, with the same save and replay bytes.

## Clean-Room Rules for Spec Authors

- Document only binary layouts, grammars, word numbers, stack transitions, ordering rules, and observable behavior.
- Do not copy code, struct definitions, function signatures, or internal variable names from any decompilation or re-implementation.
- Public SSL names, public hook names, and public script file names are permitted, as in SPEC-024b.
- Name engine modules by Rust path only.
- Provide synthetic test vectors.

## 1. Overview & Scope

The engine gets one hook interface. A **hook point** is a named place where the engine asks scripts to look at, and perhaps change, a value it has just worked out. Two kinds of mod attach to the same points:

- **sfall scripts**: `hs_*.int` files and procedures that scripts register, as SPEC-024b defines them;
- **manifest mods**: `.INT` scripts that a layer's `vault-mod.toml` declares.

This spec defines:

1. when manifest scripting is on, and the manifest grammar (section 2);
2. the hook points as one list (section 3);
3. how scripts attach, and how global scripts load (section 4);
4. the order of a chain, how returns combine, and what an error does (section 5);
5. the determinism rules (section 6);
6. the reserved word range and its first eleven words (section 7);
7. since Revision 5, the art, prototype and tile-remap rows a manifest registers (section 2.4).

Section 8 records what stays out of scope. The chain and the registry stay in `vault_core::host`, the words in `vault_vm::extensions`, and manifests in `vault_platform::mods`.

**Compatibility tags.** The original game has no such interface, so in this spec the tags compare an implementation with **this spec and its fixtures**, as in SPEC-021.

| Tag | Meaning here |
| --- | --- |
| `[Must-match]` | The word numbers, the grammar, the order, and the vector results must be reproduced exactly |
| `[May-improve]` | An implementation freedom, allowed only if no result of this spec changes |
| `[Safe rule]` | How the engine handles a state this spec does not want: it refuses, ignores, or clamps as stated, and never panics or reads out of bounds |

A tag covers its own table row, bullet, or sentence. A table or list with no tag of its own takes the tag of the sentence that introduces it. A heading statement such as "all of this section" covers everything under that heading unless a line says otherwise. Sentences that give a reason are not requirements. `[Must-match]`

**Invariants.** `[Must-match]`

1. With no scripted mod (section 2.1) enabled, everything is as it was without this spec: no word, file, record, or chain below exists. SPEC-024b's sfall mode behaves as SPEC-024b says.
2. With sfall mode on and no scripted mod, a chain is exactly SPEC-024b's chain.
3. A scripted mod whose members write nothing changes no formula.

**Notation.** `arg0` and `ret0` are as in SPEC-024b. "Lowest layer" means first in the load order. "Member" means one attached procedure in a chain.

### 1.1 What this changes in other specs

These amendments apply only while manifest scripting is on. SPEC-024b and SPEC-017 keep their text, and this table states the difference.

| Text | Change |
| --- | --- |
| SPEC-024b section 4.9, global scripts | Yields to section 4.3, by SPEC-024b's Decision D-21. Its rules still hold for `gl*` scripts under sfall mode |
| SPEC-024b section 6.1, setup | Gains step 4 (section 4.4) |
| SPEC-024b section 6.2, `register_hook_proc_spec` | "The end of the chain" means the end of the sfall block (section 5.1) |
| SPEC-024b section 6.2, who may register | A manifest script counts as a global script |
| SPEC-024b section 6.20 and Decision D-24 | No change: the 20 tier P2 hooks stay inert in both blocks. Revision 1's exception for `HOOK_ADJUSTFID` is gone, because SPEC-024b Revision 4 gives that hook a boundary |
| SPEC-024b section 1, invariant | With sfall mode off, a hook point can run for manifest members. `hs_*.int`, sfall's words, arrays, and the sidecar still do not exist |
| SPEC-017 section 2.1 and SPEC-024b section 3.2 | Dispatch indices 768 to 778 are registered slots (section 7.1). Every other index those sections call unregistered stays so |
| SPEC-007 sections 2.1.1 and 2.1.2 (Revision 5) | Not limited to manifest scripting: a layer's `[[art]]` rows extend the resolved art lists, and a `[[tile_remap]]` row gives a map its `VTLX` sidecar, whenever the layer is enabled (section 2.4) |
| SPEC-017 section 5.2 rule 107 (Revision 5) | Its extended-identifier case (SPEC-017 Revision 7, Decision 52) applies in any session with a list past 4,096 rows |

## 2. Manifests and Activation

### 2.1 Manifest scripting

A layer is **scripted** when its `vault-mod.toml` has at least one `[[hooks]]` or `[[global_scripts]]` row. `[Must-match]`

- **Manifest scripting** is on exactly when at least one enabled layer is scripted. Enabling the layer is the opt-in, and there is no separate switch. `[Safe rule]`
- It is fixed when the session is built. Loading a save does not change it. `[Safe rule]`
- It works under `fallout1` and `fallout2`, under either preset, and with sfall mode on or off. `[Safe rule]`
- A disabled layer counts for nothing, and its rows are not read for conflicts. `[Must-match]`

### 2.2 Manifest additions

`vault-mod.toml` keeps its grammar and its rule that an unknown key or table is an error. These keys and tables join it. `[Must-match]`

```toml
name = "Cheap AP"
id = "cheap-ap"
api = 1

[settings]
ap_cost = 1

[[global_scripts]]
file = "gl_cheapap.int"
repeat = 0
type = 0

[[hooks]]
point = "HOOK_CALCAPCOST"
file = "gl_cheapap.int"
procedure = "ap_cost"
```

| Key | Where | Required | Rule |
| --- | --- | --- | --- |
| `id` | Top level | With any table below | `[a-z0-9_-]`, 1 to 32 bytes. Unique across enabled layers |
| `api` | Top level | With any table below | Decimal integer. The word API the mod needs: 1 in this revision |
| `<key>` | `[settings]` | No | Section 7.4 |
| `file` | `[[global_scripts]]`, `[[hooks]]` | Yes | A base name under `scripts/`: `[A-Za-z0-9_-]`, 1 to 32 bytes, then `.int` in any case |
| `repeat` | `[[global_scripts]]` | No, default 0 | Decimal integer, at least 0. As `set_global_script_repeat`: runs `start` every n steps, and 0 never |
| `type` | `[[global_scripts]]` | No, default 0 | 0 to 3, as `set_global_script_type` |
| `point` | `[[hooks]]` | Yes | A `hook_name` of `oracle/SPEC-024/hook-points.tsv`, as exact bytes |
| `procedure` | `[[hooks]]` | No, default `start` | `[A-Za-z0-9_]`, 1 to 31 bytes |

Each of these stops the launch, with `mod_list:` and the folder's name, as a malformed manifest does today. The launcher shows the same error on the layer. `[Safe rule]`

- A key or row outside the table above, or a value outside its rule.
- `api` above 1, so a mod never runs against an engine that lacks its words.
- A `file` absent from `scripts/` in the manifest's own layer.
- A `file` whose lowercased name begins with `hs_`. Those names belong to SPEC-024b's discovery.
- Two rows of one manifest with the same `file` and `point`, or two `[[global_scripts]]` rows with the same `file`.
- Two enabled layers with the same `id`, or naming the same `file` (compared lowercased). The message names both, as the existing conflicts do.

A `file` is read through the `Vfs` layers, so a higher layer may replace it, and that is an ordinary file override. The row still belongs to the mod that declared it. Every script passes the mod-script check of `docs/REFERENCE.md`, with section 7's words in its table. `[Must-match]`

A manifest with `[settings]` and no script row is valid, is not scripted, and has no effect. `[Safe rule]`

### 2.4 Art, prototype and tile-remap rows (Revision 5)

A manifest may register rows past the base list files, without replacing those files. These rows do not make a layer scripted (section 2.1), and they work in every session the layer is enabled in. `[Must-match]` for the grammar.

```toml
[[art]]
category = "scenery"         # an art directory name of SPEC-007 section 2.1
file = "tc_rock1.frm"        # a list name, under art/scenery/
index = 5000                 # the resolved list row

[[protos]]
category = "items"           # a SPEC-003 section 2.1 prototype category name
file = "00005000.pro"        # under proto/items/
index = 5000                 # the one-based entry number

[[tile_remap]]
map = "tc_hall.map"          # under maps/
file = "maps/tc_hall.tlx"    # the VTLX sidecar of SPEC-007 section 2.1.2
```

| Key | Table | Required | Rule |
| --- | --- | --- | --- |
| `category` | `[[art]]` | Yes | One of `items`, `critters`, `scenery`, `walls`, `tiles`, `misc`, `intrface`, `inven`, `heads`, `backgrnd`, `skilldex` (categories 0 to 10) |
| `file` | `[[art]]` | Yes | One list name, 1 to 12 ASCII bytes, with no space, comma, semicolon, TAB, other control byte or folder. Kept lowercased |
| `index` | `[[art]]` | Yes | Decimal integer 0 to 16,777,215; 0 to 4095 for `critters` and `heads` |
| `category` | `[[protos]]` | Yes | One of `items`, `critters`, `scenery`, `walls`, `tiles`, `misc` (categories 0 to 5) |
| `file` | `[[protos]]` | Yes | A `.pro` file name with no folder and no space. Kept lowercased |
| `index` | `[[protos]]` | Yes | Decimal integer 1 to 16,777,215: the PID's one-based entry number |
| `map` | `[[tile_remap]]` | Yes | A `.map` file name with no folder. Kept lowercased |
| `file` | `[[tile_remap]]` | Yes | A layer-relative VFS path |

**What they do.** `[Safe rule]`

- An `[[art]]` row is row `index` of its category's **resolved list** (SPEC-007 section 2.1.1): the list file the VFS serves, then the registered rows at their indexes, with empty rows between. A row past 4095 is reached by an extended identifier; `mod_art_fid` (section 7.3) gives it.
- A `[[protos]]` row answers PID `category << 24 | index` when the served prototype list has no such entry: that PID reads `proto/<category>/<file>`, for prototypes, for map parsing, and for saves. Without rows, prototypes resolve as before.
- A `[[tile_remap]]` row gives map `maps/<map>` the sidecar `file` (SPEC-007 section 2.1.2).
- Every registered file is read through the VFS layers, so a higher layer may replace it as an ordinary file override. Rows apply on top of a layer that replaces a list file whole.
- Numbering is explicit and nothing is numbered by listing order, hash order or time. Registration runs once, when the session is built, and adds no value to `state_hash`, `combat_hash` or the checkpoint stream. No slot records the rows (section 6 item 10).

**Refused.** Each of these stops the launch. `[Safe rule]`

- In one manifest, with `mod_list:` and the folder's name, as a malformed manifest does today: an unknown key, a missing key, or a value outside the table above; an `[[art]]` `index` above 4095 for `critters` or `heads`; two rows of one table with the same (category, index), or two `[[tile_remap]]` rows for one map.
- Across enabled layers, as a script conflict is: two layers registering one art (category, index), one prototype (category, index), or one map's remap. The message names both mods.
- Against the served files, with `mod registration: "<mod name>":` and the row:
  - an `[[art]]` `index` below the row count of the list file the VFS serves for its category: `[[art]] <category> row <index> is inside art/<category>/<category>.lst's <count> rows`;
  - a `[[protos]]` `index` at or below the served prototype list's entry count: `[[protos]] <category> prototype <index> is at or inside proto/<category>/<category>.lst's <count> entries`, or a `file` the VFS does not serve: `... <path> is not served`;
  - a `[[tile_remap]]` whose map or sidecar the VFS does not serve, or whose sidecar breaks SPEC-007 section 2.1.2: `[[tile_remap]] of map <map>: ...`.
- An `[[art]]` `file` that no layer serves is **not** refused: the row has a name and no file, and an object with that art is logged and not drawn (Decision D-44).

### 2.5 Dialogue files of registered script rows (Revision 6)

A manifest's `[[scripts]]` table registers a script row past the served `scripts/scripts.lst` (`docs/REFERENCE.md`, the mod manifest): `file` (a name ending in `.int`, stored lowercase), `index` (0 to `0x00FFFFFF`) and an optional `local_vars` (0 to 1,000,000, default 0). Such a row does not make a layer scripted (section 2.1). This section says how a row's name is resolved, and so where its dialogue lines come from.

1. **One resolver.** For a script-file index i, the row is resolved one field at a time. `[Must-match]`
   - The file name is the name on row i of the served `scripts.lst` when that row exists; otherwise the `file` of the registration with index i; otherwise there is none.
   - The local-variable count is row i's `local_vars` when the row has one from 0 to 1,000,000; otherwise the registration's.
   - A negative i is an error (`negative script-file index`). A `scripts.lst` that cannot be read is that read error.
2. **Its three users.** Loading a program, counting a script's local variables and finding a dialogue file all use item 1. The first two give exactly what they gave before this revision. When no `scripts.lst` can be read, a program does not load, the local count is still the registration's, and there is no dialogue file. `[Must-match]`
3. **The dialogue file.** A message-list number L (SPEC-005 section 3.3) names row L - 1. For L of 1 or more whose row has a file name, the stem is that name without its final `.int`, and the file is `text/<language>/dialog/<stem>.msg`, with the session's language only (SPEC-002 section 1). For L of 0 or less there is no file. `[Must-match]`
4. **Same words, same answers.** `message_str`, `gsay_reply`, `gsay_option`, `gsay_message`, `giq_option`, the review history and the Ask About lookup (SPEC-006 section 3.9) read the file of item 3. A registered row gets the text a `scripts.lst` row with that file name would get. `[Must-match]`
5. **Layers.** The row comes from the layer that registered it, and the file is read through the layered `Vfs`: the highest enabled layer that has the path serves the whole file, and records of a lower layer's file are not merged in. This holds for every order of enabled layers, and for a layer in memory as for a folder (SPEC-023 section 3.4). A layer needs no `scripts.lst` to register a row. `[Must-match]`
6. **One owner per row.** Unchanged: two enabled layers registering one index stop the launch with `mod registration: script index N is registered by both "<lower layer's name>" and "<higher layer's name>"`, and a registered index that is a row of the served `scripts.lst` stops it with `mod registration: script index N is a scripts.lst row`. If both sources ever hold one row while a session runs, item 1 reads `scripts.lst` first. `[Must-match]`
7. **A file that cannot be used.** When the file is absent or unreadable, every text read from it is `Error`, the program goes on, and nothing panics. A file that stops early keeps the records before the failure (SPEC-002 section 3.5) and gives `Error` for the rest. `[Safe rule]`
8. **Diagnostic.** For a registered row only, an absent or unreadable file writes one line, once per path: `<path>: message file of registered script row <row> is missing or unreadable`. A `scripts.lst` row's missing file stays silent, as before. The line is a session diagnostic: it is in no hash, save or replay record. `[May-improve]`
9. **Nothing else changes.** No cache key, hash input or save field changes. A session with no `[[scripts]]` row takes the same path and gives the same bytes in saves and replays. `[Must-match]`

### 2.3 Replays

A replay reads neither `vault-engine.toml` nor a manifest's `[enhanced]` and `[scripting]` keys, and that stays true. It therefore needs to be told the layers. `[Safe rule]`

- `--mod-list PATH` names a load order, as a `mod_list` file does. It wins over the settings file in a live session, and it is how a replay mounts layers.
- A session with manifest scripting on writes one `mod_stack` record to its input log, after the leading records `docs/REFERENCE.md` lists and before the first `tick`:

```json
{"command_id":7,"kind":"mod_stack","api":1,"mods":[{"id":"cheap-ap","version":"1.0.0","manifest":"EE7C38513A262548","settings":{"ap_cost":"i:1"}}]}
```

| Field | Content |
| --- | --- |
| `api` | The engine's word API |
| `mods` | Every scripted enabled layer, lowest first |
| `id`, `version` | From the manifest; `version` is `""` when absent |
| `manifest` | `fnv1a64` (SPEC-021 section 2.1) of the manifest's bytes, 16 uppercase hexadecimal digits |
| `settings` | Every declared key's value at session start, ascending by key bytes: `i:` and decimal, `f:` and the eight uppercase hexadecimal digits of the binary32 bits, or `s:` and the text |

- A replay compares its scripted layers with the record: the same `id`s in the same order, with the same `version` and `manifest`. A difference is refused before the first step, as a usage error, with `mod stack mismatch:` and the first `id` that differs. A log with no record means no scripted layer.
- A replay takes every setting from the record and reads no settings file. Its `mod_set_setting` writes change the session's table and commit nothing.
- The record exists only with manifest scripting on, so no existing log or digest changes.

`input_index` counts every line of a log (SPEC-021 section 3.10), so this record moves it by one against a log without the record. Two runs of one log still give identical streams. `[Must-match]`

## 3. Hook Points

### 3.1 The list

This is the one list: the 30 tier P1 hooks of SPEC-024b sections 6.8 to 6.19, and each runs both blocks. `oracle/SPEC-024/hook-points.tsv` holds it with all 51 rows of `sfall-hooks.tsv`. IDs and names are SPEC-024b's. `[Must-match]`

The Boundary column says where each point's exact text is. SPEC-024b's sections stay normative for their points, and if this table and those sections ever differ, those sections win. `[Must-match]`

| ID | Hook | Point | Arguments | Returns | Native result it can override | Boundary |
| ---: | --- | --- | --- | --- | --- | --- |
| 0 | `HOOK_TOHIT` | To-hit | 0 chance after the cap; 1 attacker; 2 target; 3 body part; 4 source hex; 5 attack type; 6 range-aware; 7 chance before the cap | ret0 chance, -99 to 999 | The hit chance | SPEC-024b 6.8 |
| 1 | `HOOK_AFTERHITROLL` | After the hit roll | 0 roll; 1 attacker; 2 target; 3 body part; 4 hit chance | ret0 roll, 0 to 3; ret1 body part, 0 to 8; ret2 a live critter | The roll, the body part, the target | SPEC-024b 6.9 |
| 2 | `HOOK_CALCAPCOST` | AP cost | 0 critter; 1 attack type; 2 aimed; 3 default cost; 4 weapon | ret0 cost; negative becomes 0 | An item action's AP cost | SPEC-024b 6.10 |
| 4 | `HOOK_DEATHANIM2` | Death animation | 0 weapon PID; 1 attacker; 2 target; 3 damage; 4 death animation chosen | ret0 death animation | The death animation | SPEC-024b 6.19 |
| 5 | `HOOK_COMBATDAMAGE` | Damage | 0 target; 1 attacker; 2 target damage; 3 attacker damage; 4 target flags; 5 attacker flags; 6 weapon; 7 body part; 8 multiplier; 9 rounds; 10 knockback; 11 attack type; 12 int 0 | ret0 target damage; ret1 attacker damage; ret2 target flags; ret3 attacker flags; ret4 knockback | Damage and special-effect flags of target and attacker, and knockback | SPEC-024b 6.11 |
| 8 | `HOOK_USEOBJON` | Use an item on a critter | 0 target; 1 user; 2 item | ret0 0 keep, 1 destroy, -1 or unset engine | Whether the use proceeds, and whether the item is destroyed | SPEC-024b 6.15 |
| 10 | `HOOK_BARTERPRICE` | Barter price | 0 player side; 1 other side; 2 price; 3 merchant offer table; 4 caps on it; 5 its value; 6 player offer table; 7 its value; 8 offer pressed; 9 party member | ret0 price, -1 unchanged; ret1 offer value | Price, and the value of the player's offer | SPEC-024b 6.12 |
| 11 | `HOOK_MOVECOST` | Movement cost | 0 critter; 1 hexes; 2 original cost | ret0 cost; negative becomes 0 | The AP cost of the hexes | SPEC-024b 6.13 |
| 17 | `HOOK_AMMOCOST` | Ammunition cost | 0 weapon; 1 rounds; 2 ammunition spent; 3 hook type | ret0 ammunition; negative is invalid | The ammunition an attack spends | SPEC-024b 6.19 |
| 18 | `HOOK_USEOBJ` | Use an object | 0 user; 1 object | ret0 as `HOOK_USEOBJON` | Whether the use proceeds, and whether the item is destroyed | SPEC-024b 6.15 |
| 19 | `HOOK_KEYPRESS` | Key press | 0 pressed; 1 scan code; 2 virtual-key code | ret0 scan code; 0 no override | The logical key the game sees | SPEC-024b 6.13 |
| 20 | `HOOK_MOUSECLICK` | Mouse click | 0 pressed; 1 button | None | None: a notice | SPEC-024b 6.19 |
| 22 | `HOOK_STEAL` | Steal | 0 thief; 1 victim; 2 item; 3 planting; 4 quantity | ret0 1 success, 0 failure, 2 failure with the window open, -1 engine; ret1 experience | The steal check's result, and the item's experience | SPEC-024b 6.19 |
| 23 | `HOOK_WITHINPERCEPTION` | Perception | 0 watcher; 1 target; 2 in range; 3 hook type | ret0 0 no, 1 yes, 2 forced | The perception result | SPEC-024b 6.19 |
| 24 | `HOOK_INVENTORYMOVE` | Inventory move | 0 target; 1 item; 2 item replaced, or 0 | ret0 -1 or unset engine; any other value prevents | Whether the move is allowed | SPEC-024b 6.13 |
| 25 | `HOOK_INVENWIELD` | Wield or unwield | 0 critter; 1 item; 2 slot; 3 wielding; 4 being removed | ret0 -1 engine; any other value skips it | Whether the engine's handler runs | SPEC-024b 6.19 |
| 26 | `HOOK_ADJUSTFID` | Art change | 0 FID from base art, armor, and weapon; 1 modified FID, equal to arg0 | ret0 FID; one with no art leaves arg0's | The art ID of the inventory and barter figure | SPEC-024b 6.19 |
| 27 | `HOOK_COMBATTURN` | Combat turn | 0 event; 1 critter; 2 after a load | ret0 1 skips at the start, -1 ends combat at the end | Whether the turn runs, and whether combat ends | SPEC-024b 6.19 |
| 28 | `HOOK_CARTRAVEL` | Car travel | 0 car speed in steps; 1 fuel use | ret0 speed, -1 keeps it; ret1 fuel use | The car's steps and fuel use for the iteration | SPEC-024b 6.19 |
| 29 | `HOOK_SETGLOBALVAR` | Global variable write | 0 index; 1 value | ret0 value | The value stored | SPEC-024b 6.18 |
| 30 | `HOOK_RESTTIMER` | Rest timer | 0 game time; 1 end state; 2 hours; 3 minutes | ret0 1 stops, 0 continues | Whether the rest goes on | SPEC-024b 6.19 |
| 31 | `HOOK_GAMEMODECHANGE` | Game mode change | 0 exiting; 1 previous mode | None | None: a notice | SPEC-024b 6.14 |
| 32 | `HOOK_USEANIMOBJ` | Use animation | 0 critter; 1 object; 2 animation | ret0 animation; -1 skips it | The animation of the use | SPEC-024b 6.19 |
| 34 | `HOOK_DESCRIPTIONOBJ` | Description | 0 object | ret0 text | The description text | SPEC-024b 6.19 |
| 35 | `HOOK_USESKILLON` | Skill use | 0 user; 1 target; 2 skill | ret0 user, -1 cancels, 0 skips; ret1 1 passes the combat refusal | The skill's user, whether the request goes on, and the combat refusal | SPEC-024b 6.19 |
| 38 | `HOOK_SETLIGHTING` | Light change | 0 object, or -1; 1 intensity; 2 radius, or -1 | ret0 intensity, 0 to 65536; ret1 radius, 0 to 8 | The intensity and the radius | SPEC-024b 6.19 |
| 40 | `HOOK_STDPROCEDURE` | Standard procedure | 0 event; 1 owner; 2 caller; 3 int 0; 4 object acted on; 5 fixed parameter | ret0 -1 cancels | Whether the procedure runs | SPEC-024b 6.16 |
| 43 | `HOOK_ENCOUNTER` | Encounter | 0 event type; 1 map; 2 Special entry; 3 table; 4 entry | ret0 map, -1 cancels event 0; ret1 1 loads with no groups | The map that loads, or whether the encounter happens | SPEC-024b 6.17 |
| 45 | `HOOK_ADJUSTRADS` | Radiation change | 0 critter; 1 amount | ret0 amount | The radiation added or removed | SPEC-024b 6.19 |
| 48 | `HOOK_CANUSEWEAPON` | Weapon usability | 0 critter; 1 item; 2 attack type; 3 can use | ret0 result | Whether the critter can use the weapon | SPEC-024b 6.19 |

### 3.2 Rules for every point

- SPEC-024b sections 6.4 to 6.7 apply to every point, whichever kind of mod a member belongs to: the context, the composition rules, the phases and previews, and the numbering. `[Must-match]`
- Under `fallout1`, `HOOK_ENCOUNTER` and `HOOK_CARTRAVEL` have no boundary, because their text anchors on SPEC-018 and SPEC-019. A row or registration for either is kept and never runs. Every other point fires under both profiles (Decision D-28). `[Safe rule]`
- A boundary that names a word the session lacks has no such path. With sfall mode off, `unwield_slot` cannot run `HOOK_INVENWIELD`, and the point's other paths still do (Decision D-30). `[Safe rule]`
- With sfall mode off, a preview query still runs (SPEC-024b section 6.6). So does the once-per-step comparison of `HOOK_GAMEMODECHANGE`, on the same bit set as `get_game_mode` (section 7.3). `[Safe rule]`
- With sfall mode off, Esc stops a rest at once unless `HOOK_RESTTIMER` has a member. With a member, it stops at the rest's next step, as `docs/REFERENCE.md` records for sfall mode, so the member sees it (Decision D-29). `[Safe rule]`
- An empty chain costs nothing and changes nothing. `[Must-match]`

### 3.3 Points from SPEC-024b Revision 4

SPEC-024b section 6.19 gives these 16 points their boundaries, and both blocks run on them.

- **`HOOK_ADJUSTFID` is a preview.** It runs when the figure's FID on the inventory or barter screen is recalculated, in phase 2, and presentation reads the stored result. It never changes the player object's art, and no point in this list does. `[Must-match]`
- **`HOOK_CANUSEWEAPON`** is a preview for the player's active item slots, and an ordinary query for AI. `[Must-match]`
- **`HOOK_AMMOCOST` type 1 and `HOOK_WITHINPERCEPTION` type 2** never run, for either block, by SPEC-024b Decision D-53. `[Must-match]`
- **`HOOK_DESCRIPTIONOBJ`** returns a string, so `mod_set_hook_return` converts its value by class `S`, as SPEC-024b section 6.5 says. A number leaves that return as it was (Decision D-26). `[Must-match]`
- **`HOOK_CARTRAVEL`'s arg0** is the steps the engine works out by SPEC-019 section 3.19.3: 1, 2, or 4 (SPEC-024b section 6.19, Decision D-31). `[Must-match]`

### 3.4 The other points

The other 20 hooks have no boundary text. Their scripts load and register, and no chain runs, as SPEC-024b section 6.20 says. A manifest row may name one: it is kept, runs nothing, and writes one diagnostic at setup. IDs 49 to 60 are reserved. `[Must-match]`

## 4. Attaching Scripts

### 4.1 Mods and owners

A manifest script's **owner** is the mod whose manifest declares it. A program's owner is fixed when it loads. A program no manifest declares has no owner, even when a mod's layer served its file. `[Must-match]`

A manifest script is one program instance for the session, whichever rows name it. It outlives a map and keeps its state between runs, as a hook script does (SPEC-024b section 6.1). `[Must-match]`

### 4.2 Hook rows and registration

There are three routes onto a point. `[Must-match]`

| Route | Who | Block (section 5.1) |
| --- | --- | --- |
| A `[[hooks]]` row | A manifest | Mod block |
| `mod_register_hook` (section 7.3) | A program with an owner | Mod block |
| `register_hook`, `register_hook_proc`, `register_hook_proc_spec` | Any global or hook script, under sfall mode | Sfall block, by SPEC-024b section 6.2 |

- The word chooses the block, not the script. So an sfall mod packaged with a manifest keeps its SPEC-024b order. `[Must-match]`
- A `[[hooks]]` row names a procedure, and the host finds it by SPEC-004 section 3.7's name lookup. An absent name leaves the row inert until the next setup, with one diagnostic at setup. That holds even if the script's `start` registers on the same point: `mod_register_hook` does not revive the row, so nothing runs there (Decision D-33). The fallback to procedure index 1 does not apply to a member. `[Safe rule]`
- Inside the mod block, a program has at most one registration per point. Registering again changes its procedure and keeps its position. Procedure 0 removes it, a manifest row's included, until the next setup. `[Safe rule]`
- `mod_register_hook` from a program with no owner is ignored, with a diagnostic. A hook ID without a row in `hook-points.tsv`, or in 49 to 60, is ignored, with a diagnostic. `[Safe rule]`
- Registration is not saved. Setup rebuilds it (section 4.4). `[Must-match]`

### 4.3 Global scripts

This section is what SPEC-024b section 4.9 yields to.

**What a global script is.** `[Must-match]`

- Under sfall mode, a `.INT` under `scripts/` whose base name begins with `gl`, without case, as SPEC-024b says.
- With manifest scripting on, a file a `[[global_scripts]]` row names, whatever its name.
- A file that matches both is a manifest script only. It loads once and runs once, in the manifest's place. `[Safe rule]`

A global script has no attached object. `[Must-match]`

**Order.** Wherever global scripts run in turn, sfall's come first, ascending by lowercased base name, compared as bytes. Then come manifest global scripts, lowest layer first, each layer in row order. `[Must-match]`

**Events.** `[Must-match]`

- `start` runs once in setup (section 4.4).
- `map_enter_p_proc`, `map_exit_p_proc`, and `map_update_p_proc` run at those events, in that order. A script without the procedure is skipped, with no fallback.
- `repeat` and `type` work as `set_global_script_repeat` and `set_global_script_type` do, and those words change them under sfall mode. Repeating scripts run in phase 2 of the step, in that order. `[Safe rule]`

A repeating script's `start` is called by the host, so it must leave a result or placeholder, as SPEC-004 section 3.6 requires of any host-called procedure. `[Must-match]`

### 4.4 Session setup

SPEC-024b section 6.1's setup gains one step, and runs when sfall mode or manifest scripting is on. It runs after a new game or a slot load finishes, and before the first phase 2 that follows. `[Must-match]`

1. Clear the hook registry.
2. Under sfall mode: for each hook ID ascending, load its `hs_` file if it exists and run `start`, with `init_hook` giving 1.
3. Under sfall mode: for each sfall global script, in order, run `start`.
4. With manifest scripting on, for each scripted enabled layer, lowest first:
   1. attach its `[[hooks]]` rows, in row order;
   2. load each script its `[[global_scripts]]` rows name, in row order, then each other script its `[[hooks]]` rows name, in the order of first appearance. Loading one runs its `start`, with `init_hook` giving 1.

A row's position comes from its order in the manifest, not from when its program loaded. A word registration in a `start` falls after every row of its mod (section 5.1). `[Must-match]`

A script the mod-script check refuses takes SPEC-006 section 3.7's cannot-load path, and none of its rows runs until the next setup. `[Safe rule]`

## 5. Order and Composition

### 5.1 The chain

One point has one chain, in this order: `[Must-match]`

| Block | Members | Order |
| --- | --- | --- |
| Sfall | Everything SPEC-024b section 6.3 lists | `register_hook` and `register_hook_proc`, newest first; the `hs_` script's `start`; `register_hook_proc_spec`, oldest first |
| Mod | `[[hooks]]` rows and `mod_register_hook` registrations | Lowest layer first. Inside a layer, rows in manifest order, then word registrations in call order |

Sfall scripts run first, so manifest mods have the last word, and the highest layer has the last word of all. That matches a layer winning a file or a key. There is no priority key (Decision D-9). `[Must-match]`

With sfall mode off, the sfall block is empty. With manifest scripting off, the mod block is empty. `[Must-match]`

### 5.2 How returns combine

SPEC-024b section 6.5 applies across both blocks with no change. `[Must-match]`

- Each member starts with its argument and return cursors at 0.
- `set_sfall_arg` and `mod_set_hook_arg` change what later members read.
- A return stays set until a later member writes that index, so the last writer wins, index by index.
- Only returns reach the engine. An unset return leaves the native value.
- The point's limits (section 3.1) apply once, to the final value, after the last member.

Both word families work on one context. A return one family writes is a return the other can overwrite. Writing by index moves no cursor. `[Must-match]`

### 5.3 Errors

`[Must-match]`, from SPEC-024b section 6.5 and its Decision D-19, for both blocks.

- A member that ends in a VM error leaves **every** chain of both blocks until the next setup. Its writes up to that point stay, and the chain goes on with the next member.
- That covers the 1,000,000-instruction budget of a host call: running out of it is a VM error (Decision D-32).
- A member of a program that ended in a VM error anywhere else, such as a repeating global script, has left its chains the same way.
- A word that would suspend a member ends that member, with a diagnostic. Its writes stay. It is not unloaded, and it runs on the next query.
- A return that cannot convert leaves that index as it was, with a diagnostic. It does not undo an earlier member's write (Decision D-26).
- One mod's failure never stops the session or another mod. No failure above changes the stack contract of the word that caused the chain.

### 5.4 Depth and re-entry

- **Depth.** One counter covers all chains, of either block and any point. Past **8 nested chains**, a chain is skipped with a diagnostic and the native values stand. `[Must-match]`, from SPEC-024b Decision D-20.
- **Membership.** A chain's members are fixed when its query starts. A registration made during a chain counts from the next query. A member that left its chains during this one is skipped when its turn comes. `[Safe rule]`
- **Re-entry.** A member whose program is already running on an outer chain is skipped with a diagnostic, and the chain goes on. The one exception is SPEC-024b section 6.18: a member reached from that program's own `set_global_var` runs. This is the rule `docs/REFERENCE.md` records under "Known gaps". `[Safe rule]`

## 6. Determinism

All of this section is `[Must-match]`.

1. **Phases.** A chain runs only in phase 1 (Input), in phase 2 (Simulation), or in setup. It never runs in phase 3 (Checkpoint) or phase 4 (Presentation), so hooks never run while drawing. A value that is only displayed comes from a preview query in phase 2 (SPEC-024b section 6.6).
2. **Close of a session.** `signal_close_game`'s `HOOK_GAMEMODECHANGE` run is the last thing in phase 2 of that step, so it obeys rule 1 (Decision D-19).
3. **Once per query.** A chain runs once per engine query, and queries come in the host specs' order. A member's random draws are part of the deterministic sequence.
4. **Order comes from data.** Chain order comes from the load order's list, a manifest's row order, and byte comparisons of lowercased names. It never comes from a folder listing, a hash map's iteration, an address, a clock, or a locale.
5. **Hashes.** `state_hash` stays `VSH1`, `combat_hash` stays `VCH1`, `sfall_hash` stays `VSX1`, and the checkpoint format stays version 1. This spec adds no covered value. A member's effect reaches a hash only through covered state it changes, as any other script's does.
6. **No new sources of difference.** The hook registry, mod settings, the mod log, a program's stacks and owner, and the `mod_stack` record are outside every stream, as SPEC-021 section 3.1 leaves the VM.
7. **Inputs.** A scripted run depends on the layers and on the setting values. Layers are compared and values taken from the `mod_stack` record (section 2.3), so a replay cannot silently run a different stack.
8. **Bounds count instructions.** The instruction limit and the depth limit count events, not time, so they fall at the same place on every host.
9. **Words.** No word of section 7 reads a clock, a host window, a locale, or a file during a step.
10. **Saves.** `SAVE.DAT`, `VAULTENG.TOML`, and `VAULTSFL.DAT` do not change. No slot records a mod list, and loading a slot needs no particular mod (Decision D-15).

So two runs of one log, with the same layers, give identical checkpoint streams on every platform. A mod whose members write nothing and draw nothing leaves the `state_hash` and `combat_hash` columns as they are with no mod.

## 7. Extension Words

### 7.1 The reserved range

**`0x8300..=0x83FF` is reserved for this spec.** `[Must-match]`

| Range | Owner | Under this spec |
| --- | --- | --- |
| `0x8000..=0x8183` | SPEC-004, SPEC-005, SPEC-017 | Unchanged |
| `0x8156..=0x8281` | SPEC-024b, under sfall mode | Unchanged |
| `0x8200..=0x82FF` | The enhanced range (SPEC-017 section 2.2) | Unchanged |
| `0x8300..=0x83FF` | **This spec** | New |
| `0x8400` and up | None | Bits 10 to 14 set: refused at load unless a slot-1 push (SPEC-004 section 2.5), unchanged |

It collides with neither spec: SPEC-017 stops at `0x82FF`, and `sfall-opcodes.tsv` stops at `0x8281`. The words dispatch on the low ten bits, as SPEC-004 section 3.8 requires, as indices 768 to 778.

- `0x8300..=0x830A` are in the set only with manifest scripting on, under either profile and with sfall mode on or off. Otherwise a program containing one is refused at load, as today. A layer with only section 2.4's rows is not scripted, so these words are not in its set. `[Must-match]`
- `0x830B..=0x83FF` are refused at load in every session. A script using a word this engine does not have takes the mod-script check's refused path, rather than failing partway through. `[Safe rule]`
- `opcode_exists` gives 0 for these words, because it reports P1 rows of SPEC-024b only. `[Safe rule]`
- `engine_api_version` (`0x8200`) stays as it is. This range has its own version. `[Safe rule]`

### 7.2 Operands

SPEC-024b section 4.1 applies to these words whether sfall mode is on or off: its value model, its operand classes, and its failed-operand rule. A failed operand pops every operand, has no effect, writes a diagnostic, and pushes the default. It is not a VM error. Stack underflow stays a VM error. `[Safe rule]`

The mod-script check's stack model (SPEC-017 section 8.2) reads the `pops` and `push` columns of `tests/fixtures/spec024a/mod-words.tsv`. `[Must-match]`

### 7.3 The words

Numbers, pop order, and pushes are `[Must-match]`. Pop order is first popped to last popped.

| Word | Mnemonic | Pop order | Push | Effect |
| --- | --- | --- | --- | --- |
| `0x8300` | `mod_api_version` | none | I | 1 |
| `0x8301` | `mod_get_setting` | default A, key S | A | The caller's mod's setting, or the default (section 7.4) |
| `0x8302` | `mod_set_setting` | value A, key S | none | Writes the caller's mod's setting (section 7.4) |
| `0x8303` | `mod_log` | text S | none | One line in the mod log (section 7.5) |
| `0x8304` | `mod_register_hook` | procedure P, hook I | none | Registers the procedure in the mod block (section 4.2) |
| `0x8305` | `mod_hook_id` | none | I | The innermost chain's hook ID, or -1 outside a chain |
| `0x8306` | `mod_get_hook_arg` | index I | A | That argument, or int 0 out of range or outside a chain. It moves no cursor |
| `0x8307` | `mod_set_hook_arg` | value A, index I | none | As `set_sfall_arg`. Ignored out of range or outside a chain |
| `0x8308` | `mod_set_hook_return` | value A, index I | none | Sets return `index`, converted by the point's return type. Ignored out of range or outside a chain |
| `0x8309` | `mod_game_mode` | none | I | The bit set of SPEC-024b section 4.4 |
| `0x830A` | `mod_art_fid` | row I, category I | I | Revision 5. The canonical art identifier (SPEC-007 section 2.1.1 item 5) of row `row` of art category `category`'s resolved list: the plain identifier below 4096, the extended one above. -1 when no identifier addresses the row: a category outside 0 to 10, a negative row, a `critters` or `heads` row above 4095, or a row at or past the resolved list's end |

`mod_art_fid` lets a script carry an art identifier as a plain integer, as `obj_art_fid` returns it, without assembling bit 31 by hand. `[Safe rule]`

The words give a manifest mod what `get_sfall_arg_at`, `set_sfall_arg`, `set_sfall_return`, and `get_game_mode` give an sfall script, because those do not exist with sfall mode off. Under `fallout1`, the bits for screens that profile lacks are never set. `[Safe rule]`

### 7.4 Settings

A mod's settings are its `[settings]` keys. All of this section is `[Safe rule]`.

- **Keys.** `[A-Za-z0-9_]`, 1 to 31 bytes, case-sensitive, at most 64 per mod.
- **Values and types.** A TOML integer is int, a decimal with a fraction or exponent is float, and a quoted string is string, of at most 255 bytes. `true` and `false` are ints 1 and 0. A decimal rounds to the nearest binary32, ties to even. Another value is a manifest error. A key's type never changes.
- **Reading.** `mod_get_setting` gives the value. An undeclared key, or a caller with no owner, gives the default operand, with one diagnostic per program. A key that is not a string is a failed operand and pushes int 0.
- **Writing.** `mod_set_setting` takes effect at once. The value converts to the key's type: int by class `I`, float by class `F`, and string only from a string. A value that cannot convert, an undeclared key, or a caller with no owner changes nothing, with one diagnostic.
- **Another mod's settings** cannot be read or written.
- **Storage.** A key changed from its manifest default is kept in the `config` namespace (SPEC-023 section 2.4) under `mod-settings-<id>.toml`, as `key = value` lines ascending by key bytes, with the manifest's value grammar.
- **Session start.** Each key takes its stored value, else its manifest default. A stored key the manifest does not declare, or a value of the wrong type, is dropped, with a diagnostic.
- **Commit.** At the end of phase 2 of a step that changed a setting, each changed mod's file is written in one batch. A failed commit is a diagnostic. The session's table stays as written, and nothing about the world changes. A replay never commits.
- **New game and load.** Neither changes a setting.

Settings are not per-save. A value a mod needs to keep with a save belongs in covered state, or under sfall mode in the sidecar.

### 7.5 The mod log

All of this section is `[Safe rule]`.

- `mod_log` appends one line, `<id>: <text>`, or `-: <text>` for a caller with no owner. Text is cut to 200 bytes, and bytes outside 32 to 126 become `?`.
- The log holds the newest 256 lines for the session.
- Each line also goes to the debug log, under the target `vault_debug`, like a diagnostic.
- The F9 overlay shows it on a read-only **Mod log** page, between Camera and Renderer. The page appears only with manifest scripting on. Like the Renderer page, it passes every key but F8 and F9 to the world.
- The word draws nothing in a step's world, is never saved, and is outside every hash. It may be called from any phase a script runs in.

## 8. Out of Scope in Revision 1

| Item | Decision |
| --- | --- |
| Lua or Wasm scripting | Not in this revision. Mods are `.INT` scripts. Either would add large dependencies (Decision D-5) |
| Custom HUD drawing | Not in this revision. Hooks never draw, and no word here draws (Decision D-6) |
| Networked mods | Not in this revision. No word or manifest key reaches a network (Decision D-7) |

## 9. Synthetic Test Fixtures

All data is synthetic. Everything is in `tests/fixtures/spec024a/`, except `hook-points.tsv`, which is in `oracle/SPEC-024/` (Decision D-34). The folder's `README.md` explains each file.

| File | Coverage |
| --- | --- |
| `vault-mod.toml` | Vector N1: a mod whose script registers itself |
| `vault-mod-row.toml` | Vector N2: the same mod with a `[[hooks]]` row |
| `gl_cheapap.int.hex` | Section 9.1's program, as `OFFSET: bytes` lines |
| `hook-order.tsv` | Section 9.2's order vectors O1 to O11 |
| `hook-order-rev4.tsv` | Section 9.2's vectors O12 to O15, on points from SPEC-024b Revision 4 |
| `oracle/SPEC-024/hook-points.tsv` | Section 3's list, with every row of `sfall-hooks.tsv`. Its `fires` column is `yes` for the 30 points, else `no` |
| `mod-words.tsv` | Section 7.3's table, for the stack model |

### 9.1 The program

`gl_cheapap.int` registers one hook and overrides AP cost. It is 250 bytes, with no omitted range.

```text
0000: 80 02 C0 01 00 00 00 12 80 0D C0 01 00 00 00 AA
0010: 80 04 80 10 80 1A 80 20 80 1A 80 21 80 1A 80 22
0020: 80 1A 80 23 80 24 80 25 80 26 00 00 00 03 00 00
0030: 00 06 00 00 00 00 00 00 00 00 00 00 00 00 00 00
0040: 00 BC 00 00 00 00 00 00 00 0E 00 00 00 00 00 00
0050: 00 00 00 00 00 00 00 00 00 BC 00 00 00 00 00 00
0060: 00 16 00 00 00 00 00 00 00 00 00 00 00 00 00 00
0070: 00 D2 00 00 00 00 00 00 00 1A 00 06 6D 61 69 6E
0080: 00 00 00 06 73 74 61 72 74 00 00 08 61 70 5F 63
0090: 6F 73 74 00 FF FF FF FF 00 00 00 0A 00 08 61 70
00A0: 5F 63 6F 73 74 00 FF FF FF FF 80 2C C0 01 00 00
00B0: 00 00 80 03 C0 01 00 00 00 BC 80 04 80 2B C0 01
00C0: 00 00 00 02 C0 01 00 00 00 02 83 04 80 2A 80 29
00D0: 80 1C 80 2B C0 01 00 00 00 00 90 01 00 00 00 06
00E0: C0 01 00 00 00 01 83 01 83 08 C0 01 00 00 00 00
00F0: 80 0D 80 2A 80 0C 80 29 80 1C
```

| Item | Value |
| --- | --- |
| Procedure count N | 3, so I = 46 + 24 x 3 = `0x76` |
| Record 0 at `0x2E` | Name offset 6, `main`; body `0xBC` |
| Record 1 at `0x46` | Name offset 14, `start`; body `0xBC`. Index 0 shares the body, as SPEC-004 section 2.2 says of the corpus |
| Record 2 at `0x5E` | Name offset 22, `ap_cost`; body `0xD2` |
| Identifier payload A | 26, so the terminator is at `0x94` and T is `0x98` |
| Literal payload | 10: `ap_cost` at T + 6, so its terminator is at `0xA6` |
| Initial stream | `0xAA` |

| Offset | Bytes | Meaning |
| --- | --- | --- |
| `0xAA` | `80 2C`, push 0, `80 03`, push `0xBC`, `80 04` | SPEC-004 section 2.2's shape: no globals, root count 0, jump to `start` |
| `0xBC` | `80 2B` | `start`: frame |
| `0xBE` | push 2, push 2, `83 04` | `mod_register_hook(HOOK_CALCAPCOST, 2)`: the hook ID below, procedure index 2 on top |
| `0xCC` | `80 2A 80 29 80 1C` | Cleanup, and return to offset 18 |
| `0xD2` | `80 2B` | `ap_cost`: frame |
| `0xD4` | push 0, push static string offset 6, push 1 | Index 0, key `ap_cost`, default 1 |
| `0xE6` | `83 01` | `mod_get_setting`: pops the default and the key, pushes the value |
| `0xE8` | `83 08` | `mod_set_hook_return`: pops the value and index 0 |
| `0xEA` | push 0, `80 0D 80 2A 80 0C 80 29 80 1C` | The placeholder result, and SPEC-004 section 4.1's result-preserving epilogue |

**Result.** Loading it with vector N1's manifest registers procedure 2 on point 2, in the mod block of `cheap-ap`, and leaves both stacks empty with F at -1. A query with default cost 5 then gives ret0 1, and the action costs 1. With `ap_cost` set to 3, it costs 3.

**Stack model.** SPEC-017 section 8.2 gives no finding over the initial stream and both bodies, with section 7's words in the table.

### 9.2 Order vectors

`hook-order.tsv` runs `HOOK_CALCAPCOST` with native cost 5, args `[101, 0, 0, 5, 0]`, on `hs_calcapcost.int` and two mods: `alpha`, the lower layer, and `beta`, the higher. One row is one member's turn. Sfall global scripts `gl_a` to `gl_d` join in O9 and O11.

| Column | Meaning |
| --- | --- |
| `case` | The vector |
| `sfall` | Sfall mode |
| `order`, `member`, `block` | Turn number, member, and block |
| `outcome` | `ok`, `vm-error`, `suspended`, `skipped` (unloaded by an earlier vector), or `return-unconverted` |
| `arg3_read`, `arg3_after` | arg3 when the member starts, and after it |
| `ret0_after` | ret0 after the member, or `unset` |
| `native`, `result` | The native cost, and on the last row the cost the engine uses |

| Case | Shows |
| --- | --- |
| O1 | Sfall first, then lower, then higher: result 5. The reverse order would give 4 |
| O2 | A member that writes nothing leaves the last write: 8 |
| O3 | No write: the native 5 |
| O4 | Sfall mode off: 6 |
| O5a, O5b | A VM error keeps the write, and unloads the member for the next query: 5, then 4 |
| O6a, O6b | A suspending word ends the member without unloading it: 8, then 10 |
| O7 | A negative final return becomes 0 |
| O8 | A return that cannot convert leaves the earlier write: 10 |
| O9 | The full order of seven members: 52134567 |
| O10 | Rows, then a word registration, inside a mod: 512345 |
| O11 | No manifest member: SPEC-024b's order, 512 |

`hook-order-rev4.tsv` has the same idea with a `hook` column and no arg3 columns. Every art ID in O12 and O13 has art, except `0x0100FFFF`.

| Case | Hook | Shows |
| --- | --- | --- |
| O12 | `HOOK_ADJUSTFID` | Both blocks run, and the higher layer's FID wins: `0x0100000E` |
| O13 | `HOOK_ADJUSTFID` | The last write has no art. The limit applies once, to the final value, so arg0's figure stands, not an earlier member's |
| O14 | `HOOK_DESCRIPTIONOBJ` | Sfall mode off. A number does not convert to a string, so alpha's text stands: `Old` |
| O15 | `HOOK_COMBATTURN` | The sfall block asks to skip the turn, and the higher layer's 0 overwrites it, so the turn runs |

### 9.3 Depth vector

D1 uses a chain on `HOOK_SETGLOBALVAR` whose one member calls `set_global_var` on the next global, reached from its own call, so section 5.4's exception applies. An ordinary script writes global 0.

| Write | Chain depth | Chain | Value |
| --- | ---: | --- | --- |
| Global 0 to global 7 | 1 to 8 | Runs | Stored |
| Global 8 | 9 | Skipped, with one diagnostic | Still stored (SPEC-024b section 6.18) |

Eight chains run, nine writes store, and global 9 is unchanged.

### 9.4 Word vectors

Run each with N1's mod loaded and `ap_cost` at 1, unless a row says otherwise. Stacks have the top on the right.

| Vector | Stack before | Word | Stack after | Rule |
| --- | --- | --- | --- | --- |
| W1 | empty | `0x8300` | `I:1` | The API version |
| W2 | `"ap_cost", I:9` | `0x8301` | `I:1` | A declared key |
| W3 | `"absent", I:9` | `0x8301` | `I:9` | An undeclared key gives the default, with a diagnostic |
| W4 | `I:7, I:9` | `0x8301` | `I:0` | The key is not a string: failed, 2 pops |
| W5 | `"ap_cost", I:9`, no owner | `0x8301` | `I:9` | No owner gives the default |
| W6 | `"ap_cost", I:3` | `0x8302` | empty | Stored, and W2 now gives `I:3` |
| W7 | `"ap_cost", F:2.5` | `0x8302` | empty | Truncated by class `I`, and W2 now gives `I:2` |
| W8 | `"ap_cost", "x"` | `0x8302` | empty | Cannot convert: unchanged, with a diagnostic |
| W9 | `"hi"` | `0x8303` | empty | The log's newest line is `cheap-ap: hi` |
| W10 | `I:2, I:0`, after removing N1's registration on point 2 | `0x8304` | empty | Procedure 0 with nothing registered: no effect. N1's `start` registers on that point, so a test removes that registration first |
| W11 | `I:50, I:2` | `0x8304` | empty | A reserved hook ID: ignored, with a diagnostic |
| W12 | empty | `0x8305` | `I:-1` | Outside a chain |
| W13 | `I:3` | `0x8306` | `I:0` | Outside a chain |
| W14 | `I:3`, in O1's chain, first member | `0x8306` | `I:5` | arg3 |
| W15 | `I:3, I:4`, in O1's chain | `0x8307` | empty | arg3 is now 4 |
| W16 | `I:0, I:2`, in O1's chain | `0x8308` | empty | ret0 is 2 |
| W17 | `I:1, I:2`, in O1's chain | `0x8308` | empty | The point has one return: ignored |
| W18 | empty, on a local map | `0x8309` | `I:2` | The bit `0x2` |
| W19 | empty stack | `0x8303` | VM error | Underflow stays a VM error |
| W20 | `I:0, "Old"`, in O14's chain | `0x8308` | empty | ret0 is `"Old"`, by class `S` |
| W21 | `I:0, I:7`, in O14's chain, after W20 | `0x8308` | empty | ret0 stays `"Old"`, with a diagnostic |
| W22 | empty, in O12's chain | `0x8305` | `I:26` | The innermost chain's hook ID |
| W23 | `I:0, I:4100`, over SPEC-007 Fixture K vector C | `0x830A` | `I:0x80001004` | A registered row past 4095: its extended identifier |
| W24 | `I:0, I:2`, over vector C | `0x830A` | `I:0x00000002` | A row below 4096: the plain identifier |
| W25 | `I:0, I:4101`, over vector C | `0x830A` | `I:-1` | Past the resolved list |
| W26 | `I:1, I:4096`, over vector C | `0x830A` | `I:-1` | Critters stay capped |
| W27 | `I:11, I:0` | `0x830A` | `I:-1` | No such category |

**Load-time vectors.** Build minimal programs as SPEC-017 section 7.1 does.

| Word | Manifest scripting off | Manifest scripting on | On, with sfall mode |
| --- | --- | --- | --- |
| `0x8300` | Refused at load | Loads | Loads |
| `0x8309` | Refused at load | Loads | Loads |
| `0x830A` | Refused at load | Loads | Loads |
| `0x830B` | Refused at load | Refused at load | Refused at load |
| `0x83FF` | Refused at load | Refused at load | Refused at load |
| `0x8281` | As SPEC-017 Vector P | As SPEC-017 Vector P | Loads |

### 9.5 Manifest vectors

| Vector | Manifest | Result |
| --- | --- | --- |
| N1 | `vault-mod.toml` | Accepted, scripted. One member, in `cheap-ap`'s block, after `start` runs |
| N2 | `vault-mod-row.toml` | Accepted, scripted. One member: `start`'s `mod_register_hook` finds the row and keeps its position, so N2's result equals N1's |
| N3 | N1 without `id` | Stops the launch |
| N4 | N1 without `api` | Stops the launch |
| N5 | N1 with `api = 2` | Stops the launch |
| N6 | N2 with `point = "HOOK_CALCAPCOSTS"` | Stops the launch |
| N7 | N1 with `file = "hs_tohit.int"` | Stops the launch |
| N8 | N1 naming a file absent from `scripts/` | Stops the launch |
| N9 | N2 with its row repeated | Stops the launch |
| N10 | N1 enabled in two layers | Stops the launch, naming both |
| N11 | N1 in a disabled layer | Accepted, not scripted, no word in the set |
| N12 | N1 without its script rows, keeping `[settings]` | Accepted, not scripted |
| N13 | N2 with `point = "HOOK_ONDEATH"` | Accepted. One diagnostic at setup, and the row runs nothing. `start`'s own registration on point 2 still runs |
| N14 | N2 with `procedure = "absent"` | Accepted. One diagnostic at setup, and nothing runs: the row stays inert until the next setup, although `start` registers on its point |

The `mod_stack` record of N1 is section 2.3's example: `EE7C38513A262548` is the FNV-1a 64 of `vault-mod.toml`'s 264 bytes.

### 9.6 Dialogue file vectors (Revision 6)

All synthetic. The base `scripts.lst` has four rows; row 3 is `synth_base.int` with `local_vars=3`, and `text/english/dialog/synth_base.msg` holds `{100}{}{Base one.}` and `{101}{}{Base two.}`. Layer `alpha` ("Alpha") registers `file = "synth_a.int"`, `index = 4096`, with `text/english/dialog/synth_a.msg` holding `{100}{}{Line one.}` and `{101}{}{Line two.}`. Its program's `talk_p_proc` opens a dialogue, replies with (list, 100) and offers (list, 101) as an option. Layer `beta` registers `synth_b.int` at 4097, with `synth_b.msg` holding `{100}{}{Other one.}` and `{101}{}{Other two.}`. The session language is `english`. Every vector holds for folder layers and for layers in memory.

| Vector | Setup | Action | Result |
| --- | --- | --- | --- |
| D1 | `alpha` | Talk to an object whose script is row 4096 | Reply `Line one.`, one option `Line two.`, review history entry (4097, 100); the row resolves to `synth_a.int`, registered, 0 local variables |
| D2 | `alpha` | `message_str(4097, 101)` | `Line two.` |
| D3 | `alpha` | `message_str(4097, 102)` | `Error` |
| D4 | `alpha` below `beta` | Reply (4097, 100); reply (4098, 100) | `Line one.`; `Other one.` |
| D5 | `beta` below `alpha` | The same | The same |
| D6 | D4 or D5, and `beta` also ships `synth_a.msg` holding only `{100}{}{Shadowed.}` | Reply (4097, 100); `message_str(4097, 101)` | `Shadowed.` and `Error` when `beta` is the higher layer; `Line one.` and `Line two.` when `alpha` is |
| D7 | `alpha` without `synth_a.msg` | Talk; `message_str(4097, 100)` | Reply `Error`, option `Error`, `Error`; the option's procedure still runs when chosen; one line `text/english/dialog/synth_a.msg: message file of registered script row 4096 is missing or unreadable`, and none on a second lookup |
| D8 | Layer `gamma` registers `synth_c.int` at 4096; `synth_c.msg` is `{100}{}{Kept.}`, a line break, then `{101}{}{Unclosed` | `message_str(4097, 100)`; `message_str(4097, 101)` | `Kept.`; `Error`; the stopped-early line of SPEC-002 section 3.5, with 1 record kept |
| D9 | `alpha` below a layer "Delta" that also registers 4096 | Build the session | `mod registration: script index 4096 is registered by both "Alpha" and "Delta"`; with the order reversed, `"Delta" and "Alpha"` |
| D10 | `alpha` registering index 0, or index 3 | Build the session | `mod registration: script index 0 is a scripts.lst row` (or `3`) |
| D11 | No `[[scripts]]` row | `message_str(4, 100)`; the local count of rows 3, 1, 4096 and -1; loading row 4096 | `Base one.`; 3, 0, 0 and 0; `script index 4096 missing`; no diagnostic |
| D12 | `alpha`, with `{1000}{}{ping}` and `{1100}{}{pong}` added to `synth_a.msg` | Ask About `PING`, and `well, ping.` | `pong` both times |
| D13 | `alpha`, with `synth_a.msg` under `text/french/dialog/` only | `message_str(4097, 100)` | `Error` in an `english` session; `Line one.` in a `french` one |

Also: lists 0, -1 and the least integer give `Error`; a manifest name `SYNTH_A.INT` is stored as `synth_a.int` and finds the file; with no `scripts.lst` served at all, a registered row's program does not load, its local count is the registration's, and its texts are `Error`.

## 10. Required Tests

1. Every row of `hook-order.tsv` and `hook-order-rev4.tsv`, on the engine's chain: the turn order, the outcome, ret0 after each turn, and the result.
2. Section 9.1's program, through the loader and the chain, on N1 and N2: the registration, ret0 1, and ret0 3 with the setting changed. SPEC-017 section 8.2's model gives no finding.
3. Vector D1.
4. Every W vector, the load-time vectors, and every N vector.
5. With no scripted mod enabled, every SPEC-021 golden, every SPEC-024b vector, and every replay digest is unchanged.
6. With sfall mode on and no scripted mod, SPEC-024b's vectors H1 to H17 are unchanged.
7. A scripted mod on all 30 points whose members return nothing and draw nothing leaves the `state_hash` and `combat_hash` columns of a checkpoint stream as they are with no mod.
8. Two runs of one log, with a member that draws random numbers, give identical checkpoint streams on two platforms.
9. A test double that fails when a chain starts in phase 3 or phase 4, run over a replay with every point attached.
10. A replay with a changed manifest byte, a changed layer order, or a missing layer is refused before the first step, naming the first `id` that differs.
11. A log recorded with a changed setting replays to the same stream with no settings file present, and writes no file.
12. `HOOK_ADJUSTFID`, with members in both blocks: the figure takes the final FID, the chain runs in phase 2 and only when the figure's inputs change, and the player object's art does not change. `HOOK_AMMOCOST` type 1 and `HOOK_WITHINPERCEPTION` type 2 run neither block.
13. Re-entry, membership, and error rules of sections 5.3 and 5.4, including a member that registers another member during a chain.
14. `hook-points.tsv` has every row of `sfall-hooks.tsv`, with the same IDs, names, and types, and its `fires` column is `yes` exactly for tier P1.
15. With sfall mode off, Esc stops a rest at once with no `HOOK_RESTTIMER` member, and at the next step with one. Under `fallout1`, a row on `HOOK_CARTRAVEL` or `HOOK_ENCOUNTER` runs nothing.
16. Revision 5: vectors W23 to W27; every refusal of section 2.4; a registered art row and prototype resolving from the layer, through a map, a slot save and a load of a load with the identifier kept bit for bit; the same save in a session without the layer; and a session with none of section 2.4's rows unchanged.

## 11. Decisions

Each decision is marked as an owner instruction or a Team A default.

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-1 | One hook interface serves `hs_*.int` scripts and manifest mods, with one list of points | Owner instruction (brief of 2026-10-31) | Two mechanisms would drift |
| D-2 | This spec defines how a manifest attaches scripts and how global scripts load, taking up SPEC-024b Decision D-21 | Owner instruction | SPEC-024b says its rules yield here |
| D-3 | Order, return combination, errors, and the depth limit keep SPEC-021's state hash and checkpoint stream identical across runs and platforms, and hooks never run while drawing | Owner instruction | The brief's requirement |
| D-4 | A word range is reserved, colliding with neither SPEC-017 nor SPEC-024b, with first words for settings and the debug overlay | Owner instruction | The brief's requirement |
| D-5 | Lua or Wasm scripting is out of scope in revision 1 | Owner instruction | Large dependencies |
| D-6 | Custom HUD drawing is out of scope in revision 1 | Owner instruction | The brief's exclusion. It also keeps hooks out of Presentation |
| D-7 | Networked mods are out of scope in revision 1 | Owner instruction | The brief's exclusion. SPEC-021 leaves lockstep to SPEC-025 |
| D-8 | The sfall block runs first, then manifest mods, lowest layer first | Team A default | The last writer wins, so this gives the highest layer the last word, as it wins a file. A session with no manifest keeps SPEC-024b's order. The cost is that `register_hook_proc_spec` no longer runs last in the whole chain |
| D-9 | There is no priority key. Load order is the only control | Team A default | One rule the player can already see and change in the launcher |
| D-10 | The word used to register chooses the block, not the owner of the script | Team A default | An sfall mod packaged with a manifest keeps SPEC-024b's order |
| D-11 | Composition, error handling, and depth reuse SPEC-024b's rules, and one depth counter covers both blocks | Team A default | Two limits could multiply to 64 |
| D-12 | The range is `0x8300..=0x83FF`, the top of what dispatch can reach | Team A default | Words at `0x8400` and up are refused at load. `0x8282..=0x82FF` is enhanced range, and is where a later revision of SPEC-024b's table would grow |
| D-13 | Ten words are defined: the brief's settings and log words, plus the version, registration, three context words, a hook ID, and the game mode | Team A default | With sfall mode off, a mod has no other way to read an argument, write a return, or read the new mode in `HOOK_GAMEMODECHANGE` |
| D-14 | The rest of the range is refused at load. These words take SPEC-024b's failed-operand rule, even with sfall mode off | Team A default | A missing word then fails at the check, not partway through a script. Mod scripts should not stop on a bad operand, for SPEC-024b's reason |
| D-15 | No slot records a mod list, and a mod has no per-save data of its own | Team A default | Saves stay unchanged. A later revision can add a sidecar |
| D-16 | Manifest scripting turns on from the rows themselves, under both profiles, under either preset | Team A default | Enabling the layer is already an opt-in. The hook boundaries anchor on specs both profiles share, except the two of Decision D-28 |
| D-17 | **Withdrawn by Revision 2.** Revision 1 fired `HOOK_ADJUSTFID` for the mod block only, on the player object, with its own boundary. It now follows SPEC-024b section 6.19 in both blocks (Decision D-27) | Team A default; withdrawn on the owner's brief of 2026-10-31 | SPEC-024b Revision 4 gives the hook a boundary, so nothing is left for this spec to supply. No point overrides the player object's stored art |
| D-18 | Manifests add `id` and `api`. `point` uses the public hook names. `hs_` file names are refused, and one script has one owner | Team A default | `name` is free text and cannot key storage. Public names keep one list. The other two rules stop one file running in two roles |
| D-19 | `signal_close_game`'s `HOOK_GAMEMODECHANGE` run is the last thing in phase 2 | Team A default | SPEC-024b section 4.11 says it runs after the Simulation phase, and section 6.6 forbids a chain in phases 3 and 4 |
| D-20 | Settings are declared and typed, kept in `config` as `mod-settings-<id>.toml`, and committed at the end of phase 2. There is no launcher page in this revision | Team A default | A typed table cannot be poisoned by a bad write. `config` already holds per-host choices. Settings are options, not save data |
| D-21 | Replays get `--mod-list` and a `mod_stack` record, compared before the first step | Team A default | A replay had no way to mount layers, and a different stack would diverge silently |
| D-22 | The mod log is a 256-line ring, on a read-only overlay page, outside every hash | Team A default | Bounded, and it cannot affect a run |
| D-23 | A chain's members are fixed at the query, and a member already running is skipped, except SPEC-024b section 6.18's case | Team A default | Both make the outcome independent of when a registration lands. The re-entry rule is what `docs/REFERENCE.md` records |
| D-24 | The limits of a point apply once, to the final value | Team A default | SPEC-024b section 6.5's last-writer rule implies it, and vectors O7 and O13 pin it |
| D-25 | `[[global_scripts]]` carries `repeat` and `type` | Team A default | `set_global_script_repeat` does not exist with sfall mode off |
| D-26 | A return that cannot convert leaves an earlier member's write standing. Vector O8 pins it | Team A default | SPEC-024b section 6.5 says such a value "leaves that return unset", which could also mean clearing it. Its rule that a return is overridden only by writing that index points to this reading |
| D-27 | SPEC-024a follows SPEC-024b Revision 4's 30 tier P1 hooks, and each runs both blocks, with no exception | Owner instruction (brief of 2026-10-31) | One list of points, with SPEC-024b's boundaries |
| D-28 | `HOOK_CARTRAVEL` fires only under `fallout2`, as `HOOK_ENCOUNTER` does | Team A default | SPEC-019's car is its only anchor |
| D-29 | With sfall mode off, Esc's later stop applies only while `HOOK_RESTTIMER` has a member | Team A default | The hook must see Esc at the rest's next step, as `docs/REFERENCE.md` records. With no member, an empty chain must change nothing |
| D-30 | A boundary that names a word the session lacks has no such path, and the point's other paths still run | Team A default | Sfall's words do not exist with sfall mode off, and the point stays useful without them |
| D-31 | `HOOK_CARTRAVEL`'s arg0 is the engine's step count, 1, 2, or 4, by SPEC-019 section 3.19.3 | Owner instruction (brief of 2026-10-31); Team A default in Revision 2 | SPEC-024b declared 3 to 8, and its Revision 5 follows SPEC-019 |
| D-32 | A host call's instruction budget is 1,000,000, and running out of it is a VM error | Owner instruction (brief of 2026-10-31) | The brief gives this as the engine's normal per-call budget. Team A did not measure it. `docs/REFERENCE.md` gives a 100,000-instruction hard limit for a critical invocation, which Revision 2 cited here, and a host call is not necessarily critical |
| D-33 | A `[[hooks]]` row whose procedure is absent stays inert until the next setup, and `mod_register_hook` does not revive it | Owner instruction (brief of 2026-10-31), from the implementer's reading | Vector N14 says nothing runs, although the fixture's `start` registers on that point |
| D-34 | `hook-points.tsv` moves to `oracle/SPEC-024/hook-points.tsv`. Team A wrote it and it stays synthetic, so `oracle/`'s rule that it holds research-side vectors has this one exception | Owner instruction (brief for Phase B, 2026-11-01) | The engine's build reads this table, and a build must not depend on `tests/fixtures/`. It sits beside `sfall-hooks.tsv`, whose rows it repeats |
| D-35 | (Confirmed by the owner on 2026-12-01.) `mod_art_fid` is word `0x830A`, pushes the canonical identifier or -1, and like `0x8300..=0x8309` is in the set only with manifest scripting on. The refused range becomes `0x830B..=0x83FF`, and the load-time vectors' refused example moves to `0x830B` | Owner decision (2026-11-27, brief `docs/extended-art-namespaces.md`, question 7) | The next free number. Scripts never assemble extended identifiers by hand |
| D-36 | Extended identifiers use bit 31 plus bits 12-23 as a 24-bit row, session-wide (the brief's option D) | Owner decision (2026-11-27, question 1) | No layout changes anywhere, and one meaning per session |
| D-37 | Bit 31 counts only when the category's resolved list has more than 4,096 rows | Owner decision (2026-11-27, question 2) | No existing data changes meaning in an ordinary session |
| D-38 | Critter and head lists stay capped at 4,096 addressable rows | Owner decision (2026-11-27, question 3) | Their bits 12-23 are taken, and there is no known need |
| D-39 | `index` is required on `[[art]]` and `[[protos]]`; there is no implicit numbering | Owner decision (2026-11-27, question 4) | A mod's own maps stay valid when other mods are added, as for `[[scripts]]` |
| D-40 | No published index ranges per mod | Owner decision (2026-11-27, question 5) | A conflict is already a launch error naming both mods |
| D-41 | `[[protos]]` registers no name or description messages; message files stay whole-file layer data | Owner decision (2026-11-27, question 6) | Keeps this revision to rows |
| D-42 | `asset-audit --validate-art-ids` reports unreachable rows without changing its exit status | Owner decision (2026-11-27, question 8) | A report, not a gate |
| D-43 | `metarule3` rule 107 takes an extended identifier's full row for a non-player, non-critter object, under exactly SPEC-007 section 2.1.1 item 1, and every other call keeps its low-12-bit result (SPEC-017 Decision 52) | Owner decision (2026-11-27, question 9) | Every existing call keeps its `[Must-match]` result |
| D-44 | A registered `[[art]]` file that no layer serves is not a launch error: the row has a name and no file, and its objects are logged and not drawn | Owner decision (2026-11-27), overriding the brief's section 4 item 1 | The brief's own edge case of a higher layer deleting the file, and art can be added later without breaking a launch |
| D-45 | The checks against served files run when the session's resources are built and stop the launch with `mod registration: "<mod name>":` and the row, as the existing script-index check does. A `[[protos]]` file the VFS does not serve is refused (the brief's section 4 item 3). The resolved art lists' diagnostics are logged once by the shell, never as a world effect. `mod_art_fid` gives -1 for a row below 4096 that is past the resolved list | Implementing-side default | The manifest-only checks keep `mod_list:`; a served-file check needs the mounted layers, where the existing `mod registration` check already runs. -1 marks every row no file can answer |
| D-46 | A `[[scripts]]` row finds its dialogue message file through the same row-to-name step as its program: `scripts.lst` first, the registration second (section 2.5) | Owner instruction (2026-12-01, brief `docs/manifest-script-dialogue-msg.md`, section 4) | A layer adds dialogue scripts without replacing `scripts.lst`, so two layers can both do it |
| D-47 | With no readable `scripts.lst`, programs still do not load and there is no dialogue file; a manifest name is used lowercase | Owner instruction (the brief's defaults for questions 1 and 2) | A layer-only install is not asked for |
| D-48 | The fallback is per field, not per row: a `scripts.lst` row without a usable `local_vars` takes the registration's count | Implementing-side default | It is what loading and counting did before; the two sources cannot share a row at launch |
| D-49 | The missing-file line is written for registered rows only, with one wording for absent and unreadable | Implementing-side default, on the brief's `[May-improve]` | A base row's missing file was silent and stays so, so no existing session gains a line |
| D-50 | A higher layer's dialogue file replaces a lower layer's whole file; records are not merged | Implementing-side default | It is how every other file layers |

## 12. Clean-Room Verification Checklist

- [x] No file path under a source directory, no 40-character hexadecimal string, and no decompiled or disassembled code
- [x] Modules named by Rust path only
- [x] Every normative rule tagged `[Must-match]`, `[May-improve]`, or `[Safe rule]`
- [x] A Provenance line, a revision history, and a Decisions section that marks owner instructions and Team A defaults
- [x] Synthetic vectors only
- [x] No research-vault material, decompilation, re-implementation source, sfall document, or game asset consulted, and no engine Rust code read
- [x] Revision 1: `hook-points.tsv` was checked row by row against `sfall-hooks.tsv`
- [x] Revision 2: section 3.1 and `hook-points.tsv` were checked against the argument and return tables of SPEC-024b sections 6.8 to 6.19. `oracle/` was out of bounds, so `fires` was not compared with the oracle's tier column here. Section 10's test 14 does that
- [x] Section 9.1's program was computed from SPEC-004's layout and stepped through both procedures by a small interpreter written from SPEC-004. The built `asset-audit --dump-vm-trace` accepted a copy with its three mod words swapped for words it knows, and traced it to `ended`
- [x] `hook-order.tsv` was computed by a small model of section 5 and checked by hand
- [x] Revision 3: the ingestion patterns were rechecked by search, and no fixture file changed
- [x] Revision 4: `cargo xtask clean-room-check` finds no source path and no 40-character hexadecimal string. Engine Rust code was read for this revision only to find where the table is used
- [x] Revision 5: written by the implementing side from the owner's decisions and the engine it builds. Vectors W23 to W27 are the engine's `mod_art_fid` test. No source path and no 40-character hexadecimal string was added
- [x] Revision 6: written by the implementing side from the owner's brief and the engine it builds. Vectors D1 to D13 are the engine's tests, on synthetic data. No source path and no 40-character hexadecimal string
- [ ] The research linter was not run: Team A has no access to it
**Talking heads and layer audio (added with SPEC-010 Revision 2).** A talking-head index resolves through the resolved `heads` list: the served `art/heads/heads.lst` first (base data, or a layer that replaces it whole), then a layer's registered `[[art]]` row of category `heads` at that index, whose `file` is the head's stem. A row that no list or registration supplies, including an empty gap row, is a missing head as before (SPEC-006 section 3.11 safe rule). `[Must-match]` for rows of the served list. A registered `heads` row carries no fidget counts, so its head has none: the counts are 0 for every mood, with no probing of fidget files; the session-start draw and the idle-wait draws are made as SPEC-006 section 3.11 gives for a count of 0, and the head shows only its speech frames, with that section's safe-rule diagnostic (SPEC-010 Decision D-29). `[Safe rule]` A layer may ship a head's speech as `.acm` or Ogg Vorbis `.ogg` files beside its `.LIP` files; which file a request reads is SPEC-010 section 6.13.

