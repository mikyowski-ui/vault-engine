# SPEC-024a: Engine Hooks and Mod Scripts

**Status:** approved by the Spec-Author sub-agent (Team A), 2026-10-31, under AGENTS.md "Spec Authoring (Team A)". Revisions 2 and 3 (Team A, 2026-10-31), Revision 4 (2026-11-01, by the implementing side as an owner instruction), Revision 5 (2026-11-27, by the implementing side as owner decisions), Revision 6 (2026-12-01, by the implementing side on the owner brief `docs/manifest-script-dialogue-msg.md`), Revision 7 (2026-12-01, by the implementing side on the owner brief `docs/terminal-and-note-modal.md`), Revision 8 (2026-12-03, by the implementing side on the owner's brief of that date for registered talking heads with fidget counts), Revision 9 (2026-12-15, by the implementing side as an owner instruction: a word that opens the character editor), and Revision 10 (2026-12-20, by the implementing side as an owner instruction: voiced barks, positioned sounds and karma); see "Revision history".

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

**Provenance of Revision 7.** Owner decisions of 2026-12-01 on the owner brief `docs/terminal-and-note-modal.md` (a data-driven document and terminal reader), with every recommended answer of its section 8 taken, written by the implementing side; the owner ended the Team A/B split on 2026-11-01. Sources: that brief, this spec, SPEC-002, SPEC-005, SPEC-006, SPEC-008, SPEC-013, SPEC-014, SPEC-018, SPEC-020, SPEC-024b, and the engine this side builds. No decompilation, disassembly, re-implementation source or game asset was used.

**Provenance of Revision 9.** Owner instruction of 2026-12-15, given in the engine chat on the converter's beta plan (its work list item 2): a script word that opens the character editor as a modal screen (name, S.P.E.C.I.A.L., tag skills, traits), the calling program waiting until it closes as it does for `mod_reader_open`. There is no separate brief file. Written by the implementing side; the owner ended the Team A/B split on 2026-11-01. Sources: that instruction, this spec (Revision 7's reader word as the model), SPEC-014 sections 3.8 to 3.11 (the creation-mode editor), SPEC-020 section 2.10, SPEC-024b section 4.11 and the engine this side builds. No decompilation, disassembly, re-implementation source or game asset was used.

**Provenance of Revision 10.** Implementing side, 2026-12-20, as an owner instruction from the owner's parity plan for the converter (its engine list items "`.ogg` playback for mods (voice, narration, music)" and "`PlaySound3D`", and the karma gap it calls "gap K"). There is no separate brief file. Sources: the project's own specs (this spec's section 7, SPEC-010 sections 3.9 to 3.13 and 6.13 and its Revision 3 section 7, SPEC-014 and SPEC-019 section 3.9 for the Karma folder) and public format documents. No decompilation, disassembly, re-implementation source or game asset was used.

**Provenance of Revision 11.** Implementing side, 2026-12-20, on the owner's brief "sleeping critters" (owner decision of 2026-12-20), with the choices the brief marks "proposed" made by the owner's lead on the same day. Sources: the project's own approved specs (this spec's section 7, SPEC-007 sections 2.2, 3.3, 3.5, 3.10.6 and 3.11.5, SPEC-009 sections 3.2, 3.3 and 3.14, SPEC-013 sections 3.9 and 3.16, SPEC-021 sections 2.3 and 3.14) and the owner's brief. No decompilation, disassembly, re-implementation source or game asset was used.

**Provenance of Revision 8.** Owner instruction of 2026-12-03 (the brief of 2026-12-03), given in the orchestration prompt of Engine Wave 2B-2c with no separate brief file: optional fidget counts on a registered `[[art]]` row of category `heads`, answering SPEC-010 Decision D-29. Written by the implementing side; the owner ended the Team A/B split on 2026-11-01. Sources: that brief, this spec, SPEC-006 section 3.11 (the head list's count columns, the packed head identifier, the fidget file names and the fidget draw), SPEC-010 section 6.13 and its Decision D-29, and the engine this side builds. No decompilation, disassembly, re-implementation source or game asset was used.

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
- **Revision 7 (2026-12-01, the implementing side).** Owner decisions on the brief `docs/terminal-and-note-modal.md`, with its recommended answers to all nine open questions.
  - **New section 2.6.** Manifests gain `[[readers]]` rows, which make a layer scripted, and reader definition files with their launch checks (Decisions D-51 to D-69).
  - **Sections 1, 1.1, 2.1, 7.1 and 7.3, and `mod-words.tsv`.** Words `0x8320` `mod_reader_open`, `0x8321` `mod_reader_last` and `0x8322` `mod_reader_exists`, dispatch indices 800 to 802, in the set only with manifest scripting on. The words refused at load are now `0x830B..=0x831F` and `0x8323..=0x83FF`.
  - **Sections 9 and 10.** `tests/fixtures/spec024a/reader.rs`, load-time vectors for the new words and both refused runs, and reader vectors R1 to R14 (section 9.7).
  - **Unchanged.** Every hook, chain rule, earlier word and earlier vector. A session with no `[[readers]]` row has no new word, file, screen, record or hashed value, and its saves and replays keep their bytes.
- **Revision 8 (2026-12-03, the implementing side).** Owner instruction, on the owner's brief of that date, answering SPEC-010 Decision D-29.
  - **Section 2.4.** An `[[art]]` row of category `heads` may carry `good_fidgets`, `neutral_fidgets` and `bad_fidgets`, each 0 to 15 and 0 when absent; a registered head with a count above 0 draws and names its fidgets exactly as a listed head does (Decisions D-70 to D-73).
  - **New section 9.8 and section 10 item 18.** Vectors F1 to F12.
  - **Unchanged.** Every hook, word, chain rule and earlier vector. A manifest without the three keys parses to the same rows and is written back with the same bytes, and its registered head behaves as Revision 7 says, with the same single diagnostic.

- **Revision 9 (2026-12-15, the implementing side).** Owner instruction: a word that opens the character editor from a script.
  - **Sections 7.1 and 7.3, and `mod-words.tsv`.** Word `0x830B` `mod_character_editor`, dispatch index 779, in the set only with manifest scripting on. The words refused at load are now `0x830C..=0x831F` and `0x8323..=0x83FF`, and the refused example word of the load-time vectors moves from `0x830B` to `0x830C`.
  - **New section 7.6.** The editor's opening, refusals, result and determinism (Decisions D-74 to D-79).
  - **Section 10 item 19.** Its required tests.
  - **Unchanged.** Every hook, chain rule, earlier word and vector, manifest grammar and saved or hashed value. A session that never calls the word behaves exactly as before.
- **Revision 10 (2026-12-20, the implementing side).** Owner instruction from the converter's parity plan: a voiced bark, a sound positioned at an object, and a karma word.
  - **Sections 7.1 and 7.3, and `mod-words.tsv`.** Words `0x830C` `mod_speak`, `0x830D` `mod_play_sfx_at` and `0x830E` `mod_add_karma`, dispatch indices 780 to 782, in the set only with manifest scripting on. The words refused at load are now `0x830F..=0x831F` and `0x8323..=0x83FF`, and the refused example word of the load-time vectors is `0x830F`.
  - **New section 7.7.** The three words' rules (Decisions D-80 to D-85). The two sound words follow SPEC-010 Revision 3 section 7.
  - **Sections 9.4 and 10.** Vectors W28 to W40 and item 20.
  - **Unchanged.** Every hook, chain rule, earlier word and vector, and the manifest grammar. A session that never calls the words behaves exactly as before; the sound words are presentation only, and `mod_add_karma` writes only values that were already saved.
- **Revision 11 (2026-12-20, the implementing side).** The owner's brief "sleeping critters" (owner decision of 2026-12-20).
  - **Sections 7.1 and 7.3, and `mod-words.tsv`.** Words `0x830F` `mod_set_sleeping` and `0x8310` `mod_is_sleeping`, dispatch indices 783 and 784, in the set only with manifest scripting on. The words refused at load are now `0x8311..=0x831F` and `0x8323..=0x83FF`, and the refused example word of the load-time vectors is `0x8311`.
  - **New section 7.8.** The sleeping state: the words, the lying pose, where the state is kept, and what it changes in SPEC-007 R1-rev12, SPEC-009 R1-rev5, SPEC-013 R1-rev11 and SPEC-021 Revision 8 (Decisions D-86 to D-101).
  - **Section 6, items 5 and 10.** A sleeper adds SPEC-021 Revision 8's `SLEP` part to the world stream, and a slot with a sleeper keeps it in the `[sleeping]` table of `VAULTENG.TOML`. With no sleeper, neither exists.
  - **Sections 9.4 and 10.** Vectors W41 to W53 and item 21.
  - **Unchanged.** Every hook, chain rule, earlier word and vector, and the manifest grammar. A game in which no critter sleeps hashes, saves and replays exactly as before.
- **Revision 12 (2026-12-20, the implementing side).** The owner's brief "five mod-scripting gaps (after Engine Wave 2B-6)", items 1, 2 and 4, with the word numbers, the marker limit and the set membership decided by the engine coordinator as the brief allows. Provenance: the implementing side, 2026-12-20. Sources: the project's own approved specs and the owner's brief. No source path, no 40-character hexadecimal string and no code listing.
  - **Sections 7.1 and 7.3, and `mod-words.tsv`.** Words `0x8311` `mod_request_map_update`, `0x8312` `mod_critter_heal_injury`, `0x8313` `mod_marker_set` and `0x8314` `mod_marker_clear`, dispatch indices 785 to 788, in the set only with manifest scripting on. The words refused at load are now `0x8315..=0x831F` and `0x8323..=0x83FF`, and the refused example word of the load-time vectors is `0x8315`.
  - **New section 7.9.** The requested map update (with SPEC-006 R1-rev1), healing an injury, and the objective markers with their automap and world-map marks (SPEC-014 R1-rev15) and their `MARK` hash part (SPEC-021 Revision 9). Decisions D-102 to D-114.
  - **Section 6, items 5 and 10.** A marker adds SPEC-021 Revision 9's `MARK` part to the world stream, and a slot with a marker keeps it in the `[objective_markers]` table of `VAULTENG.TOML`. With no marker, neither exists.
  - **Sections 9.4 and 10.** Vectors W54 to W66 and item 22.
  - **Unchanged.** Every hook, chain rule, earlier word and vector, the manifest grammar and section 2. A game with no marker hashes, saves and replays exactly as before, and the scheduled map-update event keeps its times.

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
6. the reserved word range and its twenty words (section 7);
7. since Revision 5, the art, prototype and tile-remap rows a manifest registers (section 2.4);
8. since Revision 7, the document and terminal readers a manifest registers (section 2.6).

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
| SPEC-017 section 2.1 and SPEC-024b section 3.2 | Dispatch indices 768 to 778, (Revision 9) 779, (Revision 10) 780 to 782, (Revision 11) 783 and 784, (Revision 12) 785 to 788 and (Revision 7) 800 to 802 are registered slots (section 7.1). Every other index those sections call unregistered stays so |
| SPEC-007 sections 2.1.1 and 2.1.2 (Revision 5) | Not limited to manifest scripting: a layer's `[[art]]` rows extend the resolved art lists, and a `[[tile_remap]]` row gives a map its `VTLX` sidecar, whenever the layer is enabled (section 2.4) |
| SPEC-017 section 5.2 rule 107 (Revision 5) | Its extended-identifier case (SPEC-017 Revision 7, Decision 52) applies in any session with a list past 4,096 rows |

## 2. Manifests and Activation

### 2.1 Manifest scripting

A layer is **scripted** when its `vault-mod.toml` has at least one `[[hooks]]`, `[[global_scripts]]` or (Revision 7) `[[readers]]` row. `[Must-match]`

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
| `money_item` | Top level | No | Decimal integer, 1 to 16777215: the item PID that is money in this world, in place of 41 (SPEC-011 §3.16). It needs no `id`, `api` or scripting. Two enabled layers may name the same PID; two different ones stop the launch |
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

The `[[seamless_edges]]` rows, and their rules across layers, are SPEC-025 section 2's.

**Quest-log rows (pointer, Revision 12).** A manifest may also carry `[[quest_log]]` rows, which add per-quest log lines to the Pip-Boy. Their keys, validation, layering order and display are specified in SPEC-018 section 5.10 (Revision 7), not here. A row does not make its layer scripted. `[Must-match]`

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
| `good_fidgets`, `neutral_fidgets`, `bad_fidgets` | `[[art]]` | No, default 0 | (Revision 8.) Decimal integer 0 to 15, allowed only on a row whose `category` is `heads`: the head's fidget count for that mood (section 2.4.1) |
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

- In one manifest, with `mod_list:` and the folder's name, as a malformed manifest does today: an unknown key, a missing key, or a value outside the table above; an `[[art]]` `index` above 4095 for `critters` or `heads`; (Revision 8) a fidget key on an `[[art]]` row of any category but `heads`, whatever its value, or a fidget count below 0 or above 15 (section 2.4.1); two rows of one table with the same (category, index), or two `[[tile_remap]]` rows for one map.
- Across enabled layers, as a script conflict is: two layers registering one art (category, index), one prototype (category, index), or one map's remap. The message names both mods.
- Against the served files, with `mod registration: "<mod name>":` and the row:
  - an `[[art]]` `index` below the row count of the list file the VFS serves for its category: `[[art]] <category> row <index> is inside art/<category>/<category>.lst's <count> rows`;
  - a `[[protos]]` `index` at or below the served prototype list's entry count: `[[protos]] <category> prototype <index> is at or inside proto/<category>/<category>.lst's <count> entries`, or a `file` the VFS does not serve: `... <path> is not served`;
  - a `[[tile_remap]]` whose map or sidecar the VFS does not serve, or whose sidecar breaks SPEC-007 section 2.1.2: `[[tile_remap]] of map <map>: ...`.
- An `[[art]]` `file` that no layer serves is **not** refused: the row has a name and no file, and an object with that art is logged and not drawn (Decision D-44).

**Talking heads and layer audio (added with SPEC-010 Revision 2).** A talking-head index resolves through the resolved `heads` list: the served `art/heads/heads.lst` first (base data, or a layer that replaces it whole), then a layer's registered `[[art]]` row of category `heads` at that index, whose `file` is the head's stem. A row that no list or registration supplies, including an empty gap row, is a missing head as before (SPEC-006 section 3.11 safe rule). `[Must-match]` for rows of the served list. A registered `heads` row takes its fidget counts from its own `good_fidgets`, `neutral_fidgets` and `bad_fidgets` keys (section 2.4.1, Revision 8). A mood whose count is 0, which is every mood of a row without those keys, has no fidget: the session-start draw and the idle-wait draws are made as SPEC-006 section 3.11 gives for a count of 0, and the head shows only its speech frames in that mood, with that section's safe-rule diagnostic (SPEC-010 Decision D-29). `[Safe rule]` A layer may ship a head's speech as `.acm` or Ogg Vorbis `.ogg` files beside its `.LIP` files; which file a request reads is SPEC-010 section 6.13.

#### 2.4.1 Fidget counts of a registered head (Revision 8)

```toml
[[art]]
category = "heads"
file = "modhd"               # the head's stem: art/heads/modhd<suffix>.frm
index = 1
neutral_fidgets = 1          # art/heads/modhdnf1.frm
```

1. **The keys.** `good_fidgets`, `neutral_fidgets` and `bad_fidgets` are the counts for moods good, neutral and bad, in that order, the same three a served head list row spells as `stem,good-count,neutral-count,bad-count` (SPEC-006 section 3.11). Each is optional and 0 when absent. Each is a decimal integer from 0 to 15. `[Must-match]`
2. **Only on heads.** A fidget key on an `[[art]]` row whose `category` is not `heads` stops the launch, even with the value 0, because no other category has fidgets. The keys may come in any order within the row, before or after `category`. The message names the line of the row's first fidget key: `` `<key>` is only for `[[art]]` rows of category "heads", not "<category>" ``. `[Safe rule]`
3. **The bound.** A count below 0 or above 15 stops the launch with the key's line and `` `<key>` is a whole number from 0 to 15, not <value> ``; a fraction or exponent gives the existing `is a decimal integer` message. 15 is the largest count a listed head can use without aliasing: a count of 4 or more selects that count itself as the variant (SPEC-006 section 3.11, the count-retaining fallback), and the packed head identifier keeps the variant modulo 16 in its bits 12-15, which is also the number the fidget file name carries, so a count of 16 or more would name variant (count modulo 16) instead. `[Safe rule]` (Decision D-71.)
4. **The draw and the files.** A registered head's counts feed the same lookup as a listed head's: the mood's count goes to SPEC-006 section 3.11's fidget draw unchanged, with its thresholds, idle-counter reset and count-retaining fallback, and the chosen variant v of mood good, neutral or bad names `art/heads/<file>gf<v>.frm`, `<file>nf<v>.frm` or `<file>bf<v>.frm`, with the packed identifier `0x08000000 + selector x 65536 + (v modulo 16) x 4096 + index`. There is no new draw rule, no extra random draw, and no other naming. `[Must-match]`
5. **No probing.** A registered head's counts are used as written; the engine does not check its fidget files when the head is looked up. SPEC-006 section 3.11's column safe rule, which keeps a listed head's first-column count when a fidget file is missing, does not apply: a registered row has no first column to fall back to. A fidget file that no layer serves is SPEC-006 section 3.11's missing-art safe rule at the tick that needs it: the current frame stays and one `talking-head art unavailable` diagnostic is written. This is the head-art path every head shares; no vector of section 9.8 covers it for a registered head. `[Safe rule]` (Decision D-72.)
6. **Writing.** The manifest writer writes a fidget key exactly when its count is above 0, after `index`, in the order good, neutral, bad; a count of 0 is the default and is not written. A manifest without the keys is written with the same bytes as before this revision, and a written manifest reads back to the same rows. The writer refuses a row it could not read back: a count above 15, or a count above 0 on a row of another category. An exported setup carries the registered rows with their counts. `[Must-match]` (Decision D-73.) The layer's `README.txt` lists a row with a count above 0 with `(fidgets: good <g>, neutral <n>, bad <b>)` after its path, and a row without counts as before. `[May-improve]`
7. **Nothing else changes.** The counts add no value to `state_hash`, `combat_hash`, a save or a replay record. A row's (category, index) conflicts are as before; two layers registering one head index still stop the launch whatever their counts. `[Must-match]`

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

### 2.6 Document and terminal readers (Revision 7)

A manifest may register **readers**: pages of text and menus of choices, driven by data, opened by a script with `mod_reader_open` (section 7.3), and drawn by the shell as a modal screen under SPEC-020 section 2.10. The owner brief `docs/terminal-and-note-modal.md` is the source; this section is its normative text. `[Must-match]` for the grammar and the vectors of section 9.7.

#### 2.6.1 The manifest row

```toml
[[readers]]
id = "cell_console"                  # [a-z0-9_-], 1-32 bytes, unique across enabled layers
file = "data/readers/cell_console.toml"
```

| Key | Required | Rule |
| --- | --- | --- |
| `id` | Yes | `[a-z0-9_-]`, 1 to 32 bytes. Unique across enabled layers, compared as exact bytes |
| `file` | Yes | A layer-relative VFS path, kept normalized. The file must be in the manifest's own layer |

- A `[[readers]]` row makes its layer scripted (section 2.1, Decision D-52): manifest scripting turns on, the words of section 7 load, the layer's `mod_stack` record is written (section 2.3), and `id` and `api` are required as for any scripted table. `[Must-match]`
- The file is read through the `Vfs` layers, so a higher layer may replace it as an ordinary file override. `[Safe rule]`
- The definitions are read and checked once, when the session's resources are built, and add no value to `state_hash`, `combat_hash`, the checkpoint stream or any save (section 6 item 10). `[Must-match]`

#### 2.6.2 Definition files

A definition file uses the manifest's TOML subset: quoted strings, decimal integers, `#` comments, and the array table `[[entry]]`. A key not listed below for the file's `kind` is an error, and so is any other table. `[Must-match]`

**Document** (`kind = "document"`).

| Key | Required | Default | Rule |
| --- | --- | --- | --- |
| `kind` | Yes | | `"document"` |
| `messages` | Yes | | A message file under `text/<language>/game/`: one path component, no control byte, ending `.msg` in any case |
| `title` | Yes | | The title's message id, 0 or more |
| `first` | Yes | | The first content id, 0 or more; at most 500 ids are read |
| `style` | No | `"paper"` | `"paper"` or `"terminal"` |
| `copy_gvar` | No | -1 | A campaign global "take a copy" sets to 1, or -1 for none |

A document has no `[[entry]]`.

**Terminal** (`kind = "terminal"`).

| Key | Required | Default | Rule |
| --- | --- | --- | --- |
| `kind` | Yes | | `"terminal"` |
| `messages` | Yes | | As a document's |
| `header` | Yes | | The first header message id, 0 or more |
| `header_lines` | No | 1 | 0 to 12 header records, from `header` |
| `footer` | No | -1 | The footer's message id, or -1 for none |
| `style` | No | `"terminal"` | `"paper"` or `"terminal"` |
| `lock_skill` | No | -1 | A SPEC-013 skill index 0 to 17, or -1 for no skill lock |
| `lock_modifier` | No | 0 | Any integer, added to the effective skill |
| `attempts` | No | 3 | 1 to 99 |
| `attempts_gvar` | No | -1 | The global failed attempts are counted in. Required (not -1) with a lock or a password |
| `unlocked_gvar` | No | -1 | The global set to 1 once unlocked, or -1 |
| `password` | No | -1 | The password's message id, or -1 for none |
| `locked_text` | No | -1 | The locked and password screens' message id, or -1 |
| `lockout_text` | No | -1 | The lockout screen's message id, or -1 |

**Entries** (`[[entry]]`, terminals only, in file order).

| Key | Required | Default | Rule |
| --- | --- | --- | --- |
| `id` | Yes | | `[a-z0-9_-]`, 1 to 32 bytes, unique in the file |
| `menu` | No | `""` | `""` for the top menu, or the `id` of an entry whose action is `menu` |
| `text` | Yes | | The entry's line, a message id 0 or more |
| `condition_gvar` | No | -1 | The entry shows only while this global is at least `condition_min`; -1 always shows it |
| `condition_min` | No | 1 | Any integer |
| `action` | Yes | | `page`, `menu`, `set_gvar`, `unlock`, `result` or `close` |
| `page` | With `page` | | The first content id, 0 or more, read as a document's |
| `gvar` | With `set_gvar` | | The global, 0 or more |
| `value` | No | 0 | `set_gvar`'s value |
| `result` | No | 0 | The value `unlock` and `result` close with |

A key an action does not read is allowed and still takes its own rule (Decision D-56). Every global key is -1 or more.

#### 2.6.3 Launch checks

Each of these stops the launch. `[Safe rule]`

1. In the manifest, with `mod_list:` and the layer's name, as a malformed manifest does today: a `[[readers]]` row with a bad or missing `id` or `file`, an unknown key, or two rows of one manifest with one `id`.
2. Across enabled layers: two layers registering one reader `id`, `mod registration: reader "<id>" is registered by both "<lower>" and "<higher>"`. The shell also refuses it with `mod_list:`, as its other cross-layer conflicts.
3. A `file` the layer does not hold, with `mod_list:` (the shell's layer check), and a `file` the VFS does not serve, with `mod registration: "<mod name>": [[readers]] <id>: <file> is not served`.
4. A definition file that is not UTF-8 text or breaks section 2.6.2, with `mod registration: "<mod name>": [[readers]] <id>: <file>: line <n>: <reason>` (line 0 for a whole-file rule): an unknown key or table; a missing required key; a `kind` other than `document` or `terminal`; a bad message file name; a lock or password without `attempts_gvar`; `attempts` outside 1 to 99; a `lock_skill` outside -1 and 0 to 17; a duplicate entry `id`; a `menu` naming no entry of action `menu`; a menu cycle; an unknown `action`; more than 9 entries in one menu; a global below -1.
5. At session start, once the campaign's globals are loaded: a global at or past the campaign's variable count, with `mod registration: "<mod name>": [[readers]] <id>: <file>:`, the key, and `names global <n>, outside the campaign's <count> variables`. The engine writes the same line as a diagnostic at session setup, and a reader whose global is out of range does not open (Decision D-64).
6. Under `fallout1`, a reader with `copy_gvar` gets one diagnostic at setup naming it: "take a copy" sets its global only, and no holodisk lists the copy (Decision D-54). It does not stop the launch.

#### 2.6.4 Text grid and pages

All of this section is `[Safe rule]`, and pagination is `[Must-match]` for the vectors.

1. Every reader lays out text on a grid of 64 columns by 24 rows of bytes, whatever the window, `ui_scale` or text scale, so pagination is a function of the data alone.
2. Each message record is one paragraph: it starts a new row and wraps at 64 columns at its last space. A run of more than 64 bytes with no space is cut at column 64, and the rest goes on in the next row (Decision D-60). `**END-PAR**` is one blank row, `**END-DISK**` ends the text, and `**END-PAGE**` starts a new page; one at the start of a page makes no empty page. The markers compare as exact bytes.
3. Content ids are read in ascending order from the first id, over at most 500 ids, as SPEC-008 section 3.8 reads a disk. An absent id inside the window shows SPEC-002 section 3.5's placeholder `Error` and does not stop. A missing message file shows the placeholder for every id, with one diagnostic per reader.
4. **Document page.** Row 0 the title's first wrapped row, row 1 blank, rows 2 to 21 the body (20 rows), row 22 blank, row 23 the page indicator `<page>/<pages>` in decimal, right-aligned to column 63. A body that fills row 21 goes on to a new page. A document with no content is one page with the title only. On the last page of a document with `copy_gvar`, row 23 shows `[C]` from column 0 (Decision D-59).
5. **Terminal menu.** Rows 0 onwards the header: records `header` to `header + header_lines - 1`, each wrapped, at most 12 rows in all. Then one blank row, then one row per shown entry, `[n] ` and its text cut at column 64, numbered from 1 in file order among the entries of the current menu whose condition holds. Row 23 the footer's text.
6. **Terminal page.** An entry's `page` action shows its text as a body below the header and its blank row, down to row 21, with the page indicator on row 23 instead of the footer (Decision D-61).
7. **Lock, password and lockout screens.** The header and its blank row, then `locked_text` (or, on the lockout screen, `lockout_text`) wrapped, then a blank row, then `[1] Use skill` and `[2] Leave` (lock) or `> ` and one `*` per typed byte (password). Row 23 the footer (Decision D-58).
8. Bytes are drawn as stored; a byte the font has no glyph for draws as its space.

#### 2.6.5 Input, locks, actions and results

All of this section is `[Safe rule]`, and the results are `[Must-match]` for the vectors.

1. **Keys.** Up and Down move the selection; Enter or the entry's digit 1 to 9 chooses; PageUp, PageDown, Left and Right turn pages, and Enter turns a document's page on; Esc goes back one level (a sub-menu to its parent with the left entry selected, a terminal page to its menu) and closes the reader from the top menu, a document, or the lock or password screen.
2. **Pointer.** The shell maps a press to a grid cell. A left press on an entry row chooses it; on the lock screen's rows it chooses that choice; on the page indicator's left half (its first `floor(w/2)` columns) it turns back and on the rest it turns on; on `[C]` it takes a copy. A right press is Esc. A press on a locked-out terminal closes it.
3. **Opening.** `mod_reader_open` opens a modal screen. The calling program waits at the next instruction and the world does not advance, as for `message_box` (SPEC-024b section 4.11): the same wait, the same release, and a global or hook script's member is resumed as a closed box resumes it. It gives -1 at once, with no screen and one diagnostic, when: no enabled layer registers the id; it is called in a hook member or in session setup; another modal screen is open (a reader, a message box, or a game dialogue, Decision D-63); or a global of the reader is outside the campaign's variables. A failed operand also gives -1 (section 7.2, Decision D-67). A reader asked for while a map loads is shown when the load completes.
4. **Gates** (Decision D-62). On opening, a terminal whose `attempts_gvar` is at least `attempts` shows the lockout screen. Otherwise one whose `unlocked_gvar` is 1 shows its menu. Otherwise a skill lock comes first, then a password, then the menu; `unlocked_gvar` becomes 1 when the last gate is passed.
5. **Lock.** Use the skill makes one SPEC-006 section 3.4 skill check on the player's effective skill `lock_skill` plus `lock_modifier`, with the player's critical chance and the game tick, in the shared generator, at the choice step. Success or critical success passes the gate. Failure adds 1 to `attempts_gvar`; critical failure sets it to `attempts`. Reaching `attempts` shows the lockout screen at once. Leave closes with 0.
6. **Password.** Printable bytes `0x20` to `0x7E` append, at most 16 (a digit key types its digit); Backspace removes one; Enter submits; the typed text shows as `*`. The comparison with the password message's text is exact after ASCII case folding; an absent password message matches nothing, with a diagnostic. A wrong password is a failed attempt and clears the typed text.
7. **Lockout.** Any key or press closes with -2.
8. **Actions.** `page` shows the text; `menu` opens the sub-menu whose entries name this entry in `menu`; `set_gvar` sets the global and the reader stays (shown entries are recomputed); `unlock` unlocks object O as `obj_unlock` does (SPEC-005 section 2.5), then closes with `result`; a null O makes it a diagnostic, and it still closes; `result` closes with `result`; `close` closes with 0.
9. **Results.** A terminal pushes the closing entry's `result`, 0 for Esc and `close`, and -2 for a lockout. A document pushes 1 when closed on its last page, 0 when closed earlier, and 2 when closed by "take a copy", which sets `copy_gvar` to 1. `mod_reader_last` then gives the last entry acted on (`""` after a document).
10. **No experience.** The engine grants no experience for an unlock; a script may, on the pushed result.
11. **Sound.** Each choice (an entry, a lock choice, a password submit, take a copy) plays SPEC-014's button sound `ib1p1xx1`, and nothing else does (Decision D-55).
12. **Hotkeys and combat.** While a reader is open the game's own hotkeys do nothing, and a combat turn does not advance; the shell routes every key and press to the reader.

#### 2.6.6 Determinism

All of this section is `[Must-match]`.

1. Every choice comes from logged key and pointer records, so a replay gives the same screens, results, global writes and draws. No new input record is needed.
2. The only world effects are the global writes the data names, written straight to the campaign array under both profiles (Decision D-65), the object unlock, the lock's draws, and the pushed result. Each reaches `state_hash` only through covered state it changes.
3. Reader state is UI state: not saved, outside every hash and stream. Attempts and unlocks persist only through the globals the data names, so `SAVE.DAT` does not change (section 6 item 10).
4. A session with no `[[readers]]` row has no new file, screen, record, diagnostic or saved or hashed value. With no scripted layer it has no new word either. A session scripted by other rows has the three words, as it has every word of section 7: `mod_reader_exists` gives 0 and `mod_reader_open` gives -1 there, so a script can test for another mod's reader (Decision D-69).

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
5. **Hashes.** `state_hash` stays `VSH1`, `combat_hash` stays `VCH1`, `sfall_hash` stays `VSX1`, and the checkpoint format stays version 1. This spec adds no covered value but two: (Revision 11) a sleeping critter on the loaded map adds SPEC-021 Revision 8's optional `SLEP` part, which is absent when none sleeps (section 7.8); (Revision 12) an objective marker adds SPEC-021 Revision 9's optional `MARK` part, which is absent when none is set (section 7.9). A member's effect reaches a hash only through covered state it changes, as any other script's does.
6. **No new sources of difference.** The hook registry, mod settings, the mod log, a program's stacks and owner, and the `mod_stack` record are outside every stream, as SPEC-021 section 3.1 leaves the VM.
7. **Inputs.** A scripted run depends on the layers and on the setting values. Layers are compared and values taken from the `mod_stack` record (section 2.3), so a replay cannot silently run a different stack.
8. **Bounds count instructions.** The instruction limit and the depth limit count events, not time, so they fall at the same place on every host.
9. **Words.** No word of section 7 reads a clock, a host window, a locale, or a file during a step.
10. **Saves.** `SAVE.DAT`, `VAULTENG.TOML`, and `VAULTSFL.DAT` do not change, but for two additions: (Revision 11) a game with a sleeping critter writes a `[sleeping]` table in `VAULTENG.TOML`, under any preset (section 7.8); (Revision 12) a game with an objective marker writes an `[objective_markers]` table there, under any preset (section 7.9). No slot records a mod list, and loading a slot needs no particular mod (Decision D-15).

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

It collides with neither spec: SPEC-017 stops at `0x82FF`, and `sfall-opcodes.tsv` stops at `0x8281`. The words dispatch on the low ten bits, as SPEC-004 section 3.8 requires, as indices 768 to 788 and 800 to 802.

- `0x8300..=0x830A`, (Revision 9) `0x830B`, (Revision 10) `0x830C..=0x830E`, (Revision 11) `0x830F..=0x8310`, (Revision 12) `0x8311..=0x8314` and (Revision 7) `0x8320..=0x8322` are in the set only with manifest scripting on, under either profile and with sfall mode on or off. Otherwise a program containing one is refused at load, as today. A layer with only section 2.4's rows is not scripted, so these words are not in its set. `[Must-match]`
- `0x8315..=0x831F` and `0x8323..=0x83FF` are refused at load in every session (`0x830B..=0x831F` before Revision 9, `0x830C..=0x831F` before Revision 10, `0x830F..=0x831F` before Revision 11, `0x8311..=0x831F` before Revision 12). A script using a word this engine does not have takes the mod-script check's refused path, rather than failing partway through. `[Safe rule]`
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
| `0x830B` | `mod_character_editor` | mode I | I | Revision 9. Opens the character editor over the world as a modal screen, on the player's sheet (mode 0) or on a blank sheet (mode 1); the program waits at the next instruction and gets 1 when the player leaves with Done and 0 with Cancel (section 7.6). -1 at once, with one diagnostic, when it cannot open, and for a failed operand |
| `0x830C` | `mod_speak` | sound S, object O | I | Revision 10. Plays a voiced bark, `sound/speech/<sound>` from the mod layers only, on the effect channel at object O's effect volume (section 7.7). 1 when the request is issued; 0 with one diagnostic when refused, and for a failed operand |
| `0x830D` | `mod_play_sfx_at` | name S, object O | I | Revision 10. Plays the sound effect `name`, read as `play_sfx` (`0x80A3`) reads its name, on the effect channel at object O's effect volume (section 7.7). 1 when issued; 0 with one diagnostic when refused, and for a failed operand |
| `0x830E` | `mod_add_karma` | amount I | I | Revision 10. Adds `amount` to the karma the character screen shows, saturating within the int range with no floor, and pushes the new value; 0 with one diagnostic when there is nowhere to add it, and for a failed operand (section 7.7) |
| `0x830F` | `mod_set_sleeping` | on I, critter O | I | Revision 11. `on` nonzero puts the critter to sleep, 0 wakes it (section 7.8). 1 when the state changed, 0 when it was already so; 0 with one diagnostic when refused, and for a failed operand |
| `0x8310` | `mod_is_sleeping` | critter O | I | Revision 11. 1 when the critter sleeps, else 0, including for anything that cannot sleep (section 7.8) |
| `0x8311` | `mod_request_map_update` | none | I | Revision 12. Asks for one `map_update_p_proc` broadcast at the start of the next frame (section 7.9). 1 when taken, 0 with no map loaded |
| `0x8312` | `mod_critter_heal_injury` | mask I, critter O | I | Revision 12. Clears `mask & 0x7C` of the critter's combat-result flags and pushes the bits it cleared (section 7.9). 0 with one diagnostic for a null, gone, dead or non-critter object, and for a failed operand |
| `0x8313` | `mod_marker_set` | hex I, elevation I, map I, id I | I | Revision 12. Sets objective marker `id` at `hex` of `elevation` of map number `map`, or moves it there (section 7.9). 1 when set; 0 with one diagnostic when refused, and for a failed operand |
| `0x8314` | `mod_marker_clear` | id I | I | Revision 12. Removes objective marker `id`: 1 when there was one, else 0 (section 7.9) |
| `0x8320` | `mod_reader_open` | object O, id S | I | Revision 7. Opens reader `id` (section 2.6) as a modal screen on object O (null allowed); the program waits at the next instruction and gets the reader's result when it closes (section 2.6.5). -1 at once, with one diagnostic, when it cannot open, and for a failed operand |
| `0x8321` | `mod_reader_last` | none | S | Revision 7. The id of the last entry acted on in the most recent reader to close, or `""` |
| `0x8322` | `mod_reader_exists` | id S | I | Revision 7. 1 when an enabled layer registers reader `id` (exact bytes), else 0 |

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

### 7.6 The character editor word (Revision 9)

`mod_character_editor(mode)` lets a script run character creation in the middle of a game, for example from the opening quest of a converted campaign that starts without the new-game screens. `[Must-match]` unless tagged otherwise.

1. **Modes.** 0 opens SPEC-014 sections 3.8 to 3.11's creation-mode editor on a copy of the player's sheet, with that sheet's own unspent character points and its empty tag slots, as the new game's Modify opens a premade. 1 opens it on the blank sheet with 5 character points, 3 tag picks and no traits, as the new game's Create does. Any other mode gives -1 with one diagnostic naming the value (Decisions D-74 and D-75).
2. **Opening.** The calling program waits at the next instruction and the world does not advance, as for `mod_reader_open` (section 2.6, item 3): the same wait, the same release, and a hook member is resumed as a closed message box resumes it. The shell shows the editor on the first frame composed after the step that called the word (SPEC-020 section 2.10.7).
3. **Refusals.** -1 at once, with no screen and one diagnostic beginning `mod_character_editor:`, when: the mode is not 0 or 1; it is called in a hook member or in session setup; another modal screen is open (an editor, a reader, a message box or a game dialogue); combat is running; or the player has no sheet. A failed operand also gives -1 (section 7.2, as Decision D-67 for the reader). While an editor is open, `mod_reader_open` refuses too (Decision D-76).
4. **Done.** The editor's own Done validation applies (SPEC-014 section 3.9): unspent points, unpicked tags or a statistic above 10 keep it open with the refusal box. On Done the finished sheet replaces the player's, as the editor's exit commit leaves it (recomputed, healed to its maximum, the level-up flag cleared); the player's hit points follow the sheet; when the sex changed, SPEC-024c section 3.8's start model is applied (it does nothing without sfall's start models); and the program gets 1 (Decision D-77).
5. **Cancel.** Cancel, or Esc, leaves the player's sheet untouched, and the program gets 0.
6. **What it never does.** The options dialog's SAVE, LOAD and PRINT TO FILE do nothing, and the quit confirmation is not offered, so a script's editor writes no file and cannot leave the game. `[Safe rule]` (Decision D-78.)
7. **Teardown.** A map teardown, a load and a new game drop an open editor with no result, as they drop a reader (Decision D-68); the shell closes its screen on the next frame. `[Safe rule]`
8. **Determinism.** The open editor is UI state: never saved, outside `state_hash`, `combat_hash` and the checkpoint stream, and it draws nothing from any generator. Its input comes from the logged key and pointer records, so a replay gives the same screens and the same sheet with no new record kind. The sheet written on Done is the player's ordinary sheet, saved and hashed as any change to it is. A session that never calls the word is unchanged (Decision D-79).

### 7.7 Voiced barks, positioned sounds and karma (Revision 10)

The converter turns a source game's spoken barks, its `PlaySound3D` and its karma rewards into these words; it pairs `mod_speak` with `float_msg` and `mod_add_karma` with `display_msg` for the text, since neither word prints anything. `[Must-match]` unless tagged otherwise.

1. **Operands.** In script order the sound words are `mod_speak(object, sound)` and `mod_play_sfx_at(object, name)`; `mod_add_karma(amount)` takes one int. A failed operand (a text where the object goes, a non-text name, a non-int amount) follows section 7.2: every operand is popped, one diagnostic, and int 0 is pushed. An object operand naming no live object is read as null with SPEC-024b section 4.1's diagnostic, and the word then refuses it (Decision D-80).
2. **`mod_speak`.** The name is checked and resolved by SPEC-010 Revision 3 section 7.2: `sound/speech/<sound>`, with `.acm` appended unless the name ends `.acm` or `.ogg`, served by a mod layer only. It pushes 1 and issues the sound when O is a live object and a layer serves the file. It pushes 0 with one diagnostic beginning `mod_speak:` for a null or dead object, a refused name, or no layer holding the file. The sound plays as SPEC-010 Revision 3 section 7.4 says: on the effect channel, at O's section 3.11 effect volume, under the four-effect limit, never interrupting dialogue speech (Decision D-81).
3. **`mod_play_sfx_at`.** The name is checked by the same name rule, then read as `play_sfx` (`0x80A3`) reads its name: SPEC-010 section 3.9's lookup with no owning object, each stem found in the data or as a layer's same-stem `.ogg` (SPEC-010 section 6.13 rules 1 and 2); a name ending `.ogg` is read as named from the layers only (rule 3). It pushes 1 and issues the sound when O is live and a file is found; 0 with one diagnostic beginning `mod_play_sfx_at:` otherwise. The sound plays as SPEC-010 Revision 3 section 7.5 says (Decision D-82).
4. **Sound words' determinism.** The two sound words are presentation only: they add nothing to world state, are never saved, are outside `state_hash`, `combat_hash` and the checkpoint stream, and draw no random number. 1 means the request was issued; the mixer may still drop it (a fifth effect, a silent output) without telling the program. `[Must-match]`
5. **`mod_add_karma`, Fallout 2.** Under the `fallout2` profile, `amount` is added to the player sheet's karma (player statistic 4, which SPEC-019 section 3.9's Karma folder shows), saturating within the int range, with no floor at 0 and no ceiling but the int range; the word pushes the new karma (Decision D-83).
6. **`mod_add_karma`, Fallout 1.** Under the `fallout1` profile, `amount` is added to campaign variable 155, the general reputation that profile's Karma folder reads (SPEC-014), saturating within the int range with no clamp; the word pushes the new value (Decision D-84).
7. **Refusal.** With no player sheet (`fallout2`), or no campaign variables or fewer than 156 (`fallout1`), the word changes nothing, pushes 0 and writes one diagnostic beginning `mod_add_karma:`. `[Safe rule]`
8. **What `mod_add_karma` is not.** It does not go through the player-statistic setter's lower bound of 0 (SPEC-005 `set_pc_stat`), which keeps its own bounds unchanged, and it prints nothing. Its write is ordinary saved state, as any write to the sheet or a campaign variable is; it is part of every hash that covers those values. `[Must-match]` (Decision D-85.)

### 7.8 Sleeping critters (Revision 11)

A manifest mod puts a non-player critter to bed and reads whether it sleeps, so that its schedules, perks and dialogue can act on a sleeper. `[Must-match]` unless tagged otherwise.

1. **Operands.** In script order the words are `mod_set_sleeping(critter, on)` and `mod_is_sleeping(critter)`. A failed operand follows section 7.2: every operand is popped, one diagnostic, and int 0 is pushed. An object operand naming no live object is read as null with SPEC-024b section 4.1's diagnostic, and the word then refuses it (Decision D-86).
2. **`mod_set_sleeping`.** It pushes 1 when the state changed and 0 when it was already so, with no diagnostic. It pushes 0 with one diagnostic beginning `mod_set_sleeping:`, and changes nothing, for a null or gone object, an object that is not a critter (by PID type and its map record's critter block), the player, or a dead critter, whatever `on` is, and, when `on` is nonzero, for a critter in the combat list while combat runs. Waking a critter in combat is allowed (Decision D-87).
3. **`mod_is_sleeping`.** 1 for a sleeper, 0 for anything else: an awake critter, a dead one, a null or gone object, a non-critter.
4. **Death.** A dead critter is never sleeping. Death, by lethal damage or by any kill word, clears the state at once, with no animation (Decision D-88).
5. **The lying pose.** Going to sleep stops the critter's own current sequence (SPEC-007 section 3.10.1's cancel) and registers animation 20, the fall back (`ba`), whose last frame is held when it ends, as a knocked-out critter lies (SPEC-007 section 3.10.6). When that sequence cannot register, the critter is set on the fall back's last frame at once. Waking a critter that lies on animation 20 registers animation 37, back to standing (`cj`), and it then stands as any sequence's end leaves a critter; when that art is missing or the sequence cannot register, it stands at once. The animation codes are SPEC-007 section 2.2's (Decision D-89). `[Safe rule]`: a critter whose art lacks animation 20 keeps its standing frame and still sleeps, and waking it plays nothing.
6. **Where the state is kept.** The state is a set of stable keys, each the map's working `.SAV` name (SPEC-008 section 3.10), the critter's map object identifier (SPEC-003) and its PID, as the `enhanced` preset keeps the doors the player opened by hand. So a sleeper stays asleep while the player is on another map and when the player comes back, with nothing in its map record. A party member that leaves a map with the player wakes, standing, as it leaves: the state belongs to a map (Decision D-90).
7. **Saves.** A slot of a game with at least one sleeper holds a `[sleeping]` table in `VAULTENG.TOML`, one `"<map>:<object id>" = <PID>` line per sleeper in ascending key order, after the `enhanced` tables when those are written, or after a single comment line when they are not. It is written and read under any preset. A slot without the table, or without the file, loads with no sleeper. `SAVE.DAT` and every working `.SAV` keep SPEC-008's layout, and a game with no sleeper writes no table, so its slot is byte-identical to one written before this revision (Decision D-91).
8. **Hash.** A sleeper on the loaded map is covered by SPEC-021 Revision 8's optional `SLEP` part. With no sleeper, the world stream, `state_hash`, `combat_hash`, every checkpoint stream and every replay digest are unchanged (Decision D-92).
9. **Furniture.** SPEC-005's `move_to` (`0x80B6`) never tests the target hex for blockers, so a script may put a critter on a hex that blocking scenery (a bed) holds; this revision changes nothing there. A sleeper may lie on a blocked hex. Going to sleep inserts the critter again in its hex's object list (SPEC-014 section 3.44), and so does the import of a map holding a sleeper, so it draws after the scenery on its hex. On waking, a critter whose hex has a movement blocker other than itself (SPEC-007 section 3.1) moves at once to the first free hex of a breadth-first search from its hex, through the neighbours in direction order 0 to 5, at most 8 steps out; with none free it stays (Decision D-93). `[May-improve]` for how the step is made.
10. **Play.** A sleeper perceives nothing, starts and joins no combat, and wakes when damaged, when combat starts near it, or once an attack on it completes; combat start spares the attack's own defender, which the opening attack hits asleep (SPEC-009 R1-rev5); it gives the attacker the knocked-out to-hit bonus (SPEC-007 R1-rev12); it is robbed with the knocked-down steal bonus, wakes when the thief is caught, and is never looted by a click (SPEC-013 R1-rev11). It does not idle-fidget (SPEC-007 section 3.11.2). It does not wake with time: only those rules and the word wake it (Decision D-94).
11. **Draws.** Nothing in this section draws a random number. Steal, to-hit and joining draw as they always do (Decision D-95).
12. **Checks.** A replay's `check` record reads the state (SPEC-021 Revision 8 section 3.15), and the debug inspector shows it as each critter's `sleeping` field and the role `asleep` (Decision D-96).

### 7.9 Map update, healing and objective markers (Revision 12)

Three gaps a manifest mod met: a group it shows or hides mid-map waited up to a minute for the scheduled map update; nothing healed a crippled limb or blindness; and nothing marked where a quest objective is. `[Must-match]` unless tagged otherwise.

1. **Operands.** In script order the words are `mod_request_map_update()`, `mod_critter_heal_injury(critter, mask)`, `mod_marker_set(id, map, elevation, hex)` and `mod_marker_clear(id)`. A failed operand follows section 7.2: every operand is popped, one diagnostic, and int 0 is pushed. An object operand naming no live object is read as null with SPEC-024b section 4.1's diagnostic (Decision D-102).
2. **Frames.** A frame is one background pass (SPEC-006 section 3.7): the host's step that runs the VM's time slice, the critter-script cycle step and the clock checker once. A script that runs outside any pass (session setup, a hook member run by an input, a dialogue reply chosen between passes) is outside a frame (Decision D-103).
3. **`mod_request_map_update`.** With a map loaded it pushes 1 and marks one requested broadcast pending; with none it pushes 0 and marks nothing, with no diagnostic. Any number of requests before the broadcast runs give one broadcast. The broadcast runs at the start of the next frame, before every step of that frame that can run a script; so it always runs after the calling procedure has returned, and before the next frame's scripts. It is SPEC-006 section 3.5 step 9's broadcast, run as the scheduled map-update event runs it: the map script first, then present named entries on the other scripts in stored order, with spatial checks disabled around it, and SPEC-024b's global `map_update_p_proc` event after it (SPEC-006 R1-rev1). It never runs inside another broadcast: a request made while any `map_update_p_proc` broadcast runs (a requested one, the scheduled one, or a map load's step 9) is served at the start of the next frame, so at most one requested broadcast runs per frame (Decision D-104). The scheduled map-update event and the clock checker's update are not moved, added or removed (Decision D-105).
4. **When it waits.** A pending request waits, frame after frame, while scripts or map background processing are off or a dialogue is open, as the clock checker's update waits. A map load drops it (its step 9 runs the new map's own broadcast), and so does a game load. It is not saved (Decision D-105).
5. **`mod_critter_heal_injury`.** For a living critter it clears `mask & 0x7C` (both legs `0x04` `0x08`, both arms `0x10` `0x20`, blindness `0x40`) of the critter's combat-result flags and pushes the bits that were set and are now clear, 0 when none were, with no diagnostic. Every other bit, knocked out and down included, is untouched. It pushes 0 with one diagnostic beginning `mod_critter_heal_injury:`, and changes nothing, for a null or gone object, an object that is not a critter, or a dead critter. `[Safe rule]` for the refusal (Decision D-106).
6. **The display.** As after `critter_injure` (SPEC-005 `0x8127`), the player's item slot (SPEC-014 section 3.23) and every other reader of these bits (to-hit, movement, perception, the AI) take the flags as they are at their next use, so the interface shows the healed arm on the next frame and nothing else needs refreshing (Decision D-106).
7. **`mod_marker_set`.** At most 32 objective markers exist at once, each under an integer `id` chosen by the script. The word sets marker `id` at `hex` of `elevation` of map number `map` and pushes 1; a marker with that `id` already set is moved. It pushes 0 with one diagnostic beginning `mod_marker_set:`, and changes nothing, when `map` is not a map number of the game (a record of `maps.txt` under Fallout 2, a row of SPEC-008 section 3.10's map table under Fallout 1), `elevation` is outside 0 to 2, `hex` is outside 0 to 39999, or `id` is new and 32 markers are set (Decision D-107).
8. **`mod_marker_clear`.** It removes marker `id` and pushes 1, or pushes 0 when there was none, with no diagnostic.
9. **The automap.** The automap window (SPEC-014 section 3.33) draws, after its objects, the mark of every marker on the loaded map and the elevation it shows. The mark is SPEC-014 R1-rev15's default mark at the hex's pixel (Decisions D-110, D-113).
10. **The world map.** The world map (SPEC-014 section 3.39, SPEC-019 section 3.12) draws the mark of every marker, at the place that holds its map: under Fallout 2 the current position of the area whose circle holds the map (the lowest-numbered area with an entrance to it, SPEC-018 section 5.2), under Fallout 1 the centre of the cell of the map's town (SPEC-008 section 3.10). A map in no area draws nowhere on it. Several markers at one place draw one mark (Decision D-111).
11. **Unseen maps.** A marker on a map the player has not seen draws on the world map only. A map is seen when it is the loaded map, or under Fallout 2 when its visited flag is set (SPEC-018 section 5.2), or under Fallout 1 when its working `.SAV` copy exists (SPEC-014 section 3.35) (Decision D-112).
12. **Saves.** A slot of a game with at least one marker holds an `[objective_markers]` table in `VAULTENG.TOML`, one `"<id>" = "<map>:<elevation>:<hex>"` line per marker in ascending `id`, after the `[sleeping]` table, or after a single comment line when no other table is written. It is written and read under any preset. A slot without the table, or without the file, loads with no marker. A game with no marker writes no table, so its slot is byte-identical to one written before this revision (Decision D-108).
13. **Hash.** The markers are covered by SPEC-021 Revision 9's optional `MARK` part. With no marker, the world stream, `state_hash`, `combat_hash`, every checkpoint stream and every replay digest are unchanged. A pending map-update request is not covered: it is served before the next frame's scripts (Decision D-109).
14. **Draws.** None of the four words draws a random number. The requested broadcast's scripts draw as they always do (Decision D-114).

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
| `reader.rs` | Revision 7: section 9.7's message files, terminal and document definitions, a manifest builder, a layer's files and an opening script (`vault_fixtures::reader`) |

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
| W28 | `O:abel, "bark"`, a layer holding `sound/speech/bark.acm` | `0x830C` | `I:1` | An object sound `sound/speech/bark.acm` at `abel` |
| W29 | `O:abel, "fnv/goodsprings/0012ab_1"`, a layer holding its `.ogg` | `0x830C` | `I:1` | Subfolders, and a layer's same-stem Ogg |
| W30 | `I:0, "bark"` | `0x830C` | `I:0` | Null object, with a diagnostic |
| W31 | `O:abel, "../bark"`, `"a\bark"`, `"/bark"`, `""` | `0x830C` | `I:0` | Each name refused, with one diagnostic |
| W32 | `O:abel, "basegame"`, only the base data holding it | `0x830C` | `I:0` | No layer holds the file |
| W33 | `"abel", "bark"` | `0x830C` | `I:0` | A text for the object: a failed operand |
| W34 | `O:abel, "WAE1XXX1"`, the data holding `sound/sfx/WAE1XXX1.ACM` | `0x830D` | `I:1` | An object sound at that path |
| W35 | `O:abel, "fnv/door.ogg"`, a layer holding it | `0x830D` | `I:1` | Read as named |
| W36 | `O:abel, "MISSING"` or `"gone.ogg"`; `I:0, "WAE1XXX1"` | `0x830D` | `I:0` | No file; null object |
| W37 | `I:20`, `fallout2`, karma 5 | `0x830E` | `I:25` | The sheet's karma is 25 |
| W38 | `I:-40`, after W37 | `0x830E` | `I:-15` | No floor |
| W39 | `I:-10`, `fallout1`, variable 155 at 3 | `0x830E` | `I:-7` | Variable 155 is -7; the sheet is unchanged |
| W40 | `I:10`, `fallout1` with no campaign variables | `0x830E` | `I:0` | Nothing changes, one diagnostic |
| W41 | `I:c`, `I:1`; `c` an awake critter | `0x830F` | `I:1` | `c` sleeps; it lies on animation 20's last frame |
| W42 | `I:c`, `I:5`, after W41 | `0x830F` | `I:0` | Already sleeping; no diagnostic |
| W43 | `I:c`, after W41 | `0x8310` | `I:1` | - |
| W44 | `I:c`, `I:0`, after W41 | `0x830F` | `I:1` | `c` wakes and plays animation 37 |
| W45 | `I:0`, `I:1` | `0x830F` | `I:0` | One diagnostic |
| W46 | `I:` a scenery object, `I:1` | `0x830F` | `I:0` | One diagnostic |
| W47 | `I:` the player, `I:1` | `0x830F` | `I:0` | One diagnostic |
| W48 | `I:` a dead critter, `I:1` | `0x830F` | `I:0` | One diagnostic; `0x8310` on it gives `I:0` |
| W49 | `I:c`, `I:1`, `c` in the combat list | `0x830F` | `I:0` | One diagnostic; a sleeper in the list is woken by `I:0` with `I:1` |
| W50 | `S:"guard"`, `I:1` | `0x830F` | `I:0` | Failed operand |
| W51 | `I:c`, `I:1`, `c`'s art without animation 20 | `0x830F` | `I:1` | The standing frame is kept; `0x8310` gives `I:1` |
| W52 | `I:c` on a bed's hex, then `I:0` | `0x830F` | `I:1` | `c` moves to the bed hex's neighbour in direction 0 and plays animation 37 |

**Vector W53 (the opening attack).** Sleepers `g` 1 hex from the player, `n` 5 hexes away and `f` 9 hexes from `g` and 10 from the player. The player's attack on `g` starts combat: `n` wakes, `f` and `g` sleep on, `g` is in the combat list and `f` is not. The hit chance on `g` is 40 above its awake value. The attack misses (a single draw of 100); `g` is then awake and `f` still sleeps.

**Revision 12 vectors.** On a loaded map whose map script and two critters define `map_update_p_proc`, unless a row says otherwise.

| Vector | Stack before | Word | Stack after | Rule |
| --- | --- | --- | --- | --- |
| W54 | empty, twice, outside a frame | `0x8311` | `I:1` each | One broadcast at the start of the next frame: the map script, then the two critters in stored order; the frame after runs none |
| W55 | empty, no map loaded | `0x8311` | `I:0` | Nothing pending, no diagnostic |
| W56 | empty, from the map script's `map_update_p_proc` | `0x8311` | `I:1` | The running broadcast is not re-entered; one broadcast at the start of the next frame, and one per frame while the script keeps asking |
| W57 | empty, map background processing off | `0x8311` | `I:1` | The broadcast waits for the first frame with processing on; the scheduled map-update event keeps its due time |
| W58 | `I:c`, `I:0x7FFFFFBF`; `c` holds `0x02`, `0x04`, `0x20`, `0x40`, `0x400` | `0x8312` | `I:0x24` | `c` holds `0x02`, `0x40`, `0x400` |
| W59 | `I:c`, `I:0x42`, after W58 | `0x8312` | `I:0x40` | Knocked down is kept |
| W60 | `I:0`, `I:0x7C`; or a dead critter, or scenery | `0x8312` | `I:0` | One diagnostic each; nothing changes |
| W61 | `I:c`, `"eyes"` | `0x8312` | `I:0` | Failed operand |
| W62 | `I:-5`, `I:7`, `I:1`, `I:12345`, `fallout1` | `0x8313` | `I:1` | Marker -5 at hex 12345 of elevation 1 of map 7 |
| W63 | `I:-5`, `I:8`, `I:0`, `I:100`, after W62 | `0x8313` | `I:1` | Moved; one marker |
| W64 | map 66 or -1, elevation 3 or -1, hex 40000 or -1 | `0x8313` | `I:0` | One diagnostic each; nothing changes |
| W65 | a new `id` with 32 markers set | `0x8313` | `I:0` | One diagnostic; a set `id` still moves |
| W66 | `I:-5`, after W63; then again | `0x8314` | `I:1`, then `I:0` | No diagnostic |

**Load-time vectors.** Build minimal programs as SPEC-017 section 7.1 does.

| Word | Manifest scripting off | Manifest scripting on | On, with sfall mode |
| --- | --- | --- | --- |
| `0x8300` | Refused at load | Loads | Loads |
| `0x8309` | Refused at load | Loads | Loads |
| `0x830A` | Refused at load | Loads | Loads |
| `0x830B` | Refused at load | Loads | Loads |
| `0x830C`, `0x830D`, `0x830E` | Refused at load | Loads | Loads |
| `0x830F`, `0x8310` | Refused at load | Loads | Loads |
| `0x8311` to `0x8314` | Refused at load | Loads | Loads |
| `0x8315` | Refused at load | Refused at load | Refused at load |
| `0x831F` | Refused at load | Refused at load | Refused at load |
| `0x8320`, `0x8321`, `0x8322` | Refused at load | Loads | Loads |
| `0x8323` | Refused at load | Refused at load | Refused at load |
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

### 9.7 Reader vectors (Revision 7)

All synthetic, from `tests/fixtures/spec024a/reader.rs`. `tc_term.msg` holds 100 `SECURITY CONSOLE 7`, 101 `WELCOME, OPERATOR`, 102 `ESC: LOG OFF`, 110 `ACCESS LOCKED`, 111 `TERMINAL LOCKED OUT`, 120 `Kestrel`, 200 `Read duty log`, 201 `Open cell door`, 300 `Day 1. Quiet.` and 301 `**END-DISK**`. `tc_docs.msg` holds 900 `DUTY LOG`, 1000 `Day 1. Quiet.`, 1001 `**END-PAGE**`, 1002 `Day 2. The door jammed.` and 1003 `**END-DISK**`. Terminal A has header 100 with two lines, footer 102, `locked_text` 110, `lockout_text` 111, entry `log` (`page = 300`) and entry `door` (`unlock`, result 2). Document B has title 900 and first 1000. Rows not listed are 64 spaces.

| Vector | Setup | Input | Result |
| --- | --- | --- | --- |
| R1 (A) | Terminal A | Open | Rows 0 `SECURITY CONSOLE 7`, 1 `WELCOME, OPERATOR`, 3 `[1] Read duty log`, 4 `[2] Open cell door`, 23 `ESC: LOG OFF` |
| R2 (A) | R1 | `Digit1`, then `Escape` | Rows 0-1 the header, 3 `Day 1. Quiet.`, 23 `1/1` in columns 61-63; then R1's grid |
| R3 (A) | R1, on a locked door | `Digit2` | The door unlocks, the reader closes, the program gets 2, and `mod_reader_last` gives `door` |
| R4 (B) | Document B | Open, `PageDown`, `Escape` | Row 0 `DUTY LOG`, row 2 `Day 1. Quiet.`, row 23 `1/2` in columns 61-63; then row 2 `Day 2. The door jammed.` and `2/2`; then result 1. `Escape` on page 1 gives 0 |
| R5 (C) | A with `lock_skill = 12`, `attempts_gvar = 640`, global 640 at 0, tick below 864000, effective Science 40 | `Digit1` with a next 1-100 draw of 41, then of 40 | Margin -1 fails: global 640 is 1 and the lock screen stays (rows 3 `ACCESS LOCKED`, 5 `[1] Use skill`, 6 `[2] Leave`); then R1's grid |
| R6 (C) | R5 with global 640 at 3 | Open, any key | Row 3 `TERMINAL LOCKED OUT`; result -2 |
| R7 | A with `password = 120`, `attempts_gvar = 640` | Type `kEsTrEL`, `Enter` | Row 5 `> *******`; R1's grid. Three wrong passwords set global 640 to 3 and lock out |
| R8 | Nested menus | Into a sub-menu of a sub-menu, then `Escape` three times | Back one level each time, with the left entry selected; the third closes with 0 |
| R9 | Entry `b` with `condition_gvar = 5`, `condition_min = 2`, entry `c` setting global 5 to 2 | `Digit2` | `c` sets the global and the reader stays; `b` now shows as `[2]` and `c` moves to `[3]`. With every entry hidden only the header and footer show, and `Escape` closes with 0 |
| R10 | Terminal A, object 0 | `Digit2` | One diagnostic; closes with 2 |
| R11 | B with `copy_gvar = 77` | `PageDown`, `C` | Row 23 `[C]` from column 0; result 2; global 77 is 1 |
| R12 | A document of a 64-byte word, a 65-byte word, `**END-PAR**`, and 69 bytes of words | Open | One row of 64 bytes; 64 bytes then 1; one blank row; a row cut at the last space, then the rest |
| R13 | Each of vector D's files (`id = "Cell Console"`, an entry with `menu = "nowhere"`, `password = 120` with `attempts_gvar = -1`, ten entries in one menu) | Build the session | Refused, as section 2.6.3 says |
| R14 | No `[[readers]]` row | Build and set up a session | No diagnostic and the same `state_hash`; without a scripted layer, no word `0x8320..=0x8322` in its set |

### 9.8 Fidget count vectors (Revision 8)

All synthetic. Each manifest is `name = "a"` followed by one `[[art]]` row; the base row is `category = "heads"`, `file = "modhd"`, `index = 1`. The session vectors use a layer "Voices" over the synthetic corpus, whose `heads.lst` has one row, so row 1 is the registration. The layer ships `art/heads/modhd<suffix>.frm` for `gf1`, `nf1`, `bf1`, the six reaction suffixes (two frames each) and `gp`, `np`, `bp` (nine frames each), a talk script whose `start_gdialog` opens head 1 and whose reply 100 has sound field `hello`, and `sound/speech/modhd/hello.ogg` with `hello.lip` (four phonemes). The critter's reaction gives the neutral mood.

| Vector | Row | Result |
| --- | --- | --- |
| F1 | The base row with `neutral_fidgets = 1` | Accepted; counts (0, 1, 0) |
| F2 | The base row alone | Accepted; counts (0, 0, 0); written back as `[[art]]`, `category = "heads"`, `file = "modhd"`, `index = 1` and nothing more for the row, the same bytes as before Revision 8 |
| F3 | `bad_fidgets = 15`, `good_fidgets = 3`, then the base row's keys, then `neutral_fidgets = 0` | Accepted; counts (3, 0, 15); written back with `good_fidgets = 3` then `bad_fidgets = 15` after `index` and no `neutral_fidgets`, and read back to the same row |
| F4 | `category = "scenery"`, `file = "a.frm"`, `index = 5000`, `neutral_fidgets = 1` | Refused at the `neutral_fidgets` line: `` `neutral_fidgets` is only for `[[art]]` rows of category "heads", not "scenery" `` |
| F5 | F4 with `neutral_fidgets = 0` | Refused as F4 |
| F6 | `bad_fidgets = 0`, then `category = "critters"`, `file = "a"`, `index = 1` | Refused at the `bad_fidgets` line, naming `bad_fidgets` and `"critters"` |
| F7 | The base row with `neutral_fidgets = -1` | Refused at that key's line: `` `neutral_fidgets` is a whole number from 0 to 15, not -1 `` |
| F8 | The base row with `bad_fidgets = 16` | Refused at that key's line: `` `bad_fidgets` is a whole number from 0 to 15, not 16 `` |
| F9 | The base row with `good_fidgets = 1.5` | Refused at that key's line: `` `good_fidgets` is a decimal integer, not 1.5 `` |
| F10 | Session: "Voices" registers F1; talk to the critter | At open, before any speech frame, the session-start draw has chosen selector 4 (neutral fidget) variant 1, `art/heads/modhdnf1.frm`, and nothing is drawn yet (SPEC-006 section 3.11). While the speech plays, each tick shows the speech frame (selector 10) of the `.lip` phoneme at the speech position. At the normal end the head shows speech frame 0 and waits. When the time since the retained timestamp, still zero, reaches the current threshold (10 seconds at program start), that tick makes the threshold draw and the fidget draw and shows selector 4 variant 1 frame 0 (`art/heads/modhdnf1.frm`); the fidget plays its second frame and returns to frame 0, waiting, and the dialogue view's image changes from the speech frame to the fidget. No line `has no fidget art to select` or `selects no fidget` is written. The same holds for a folder layer and a layer in memory, with `.acm` speech in place of `.ogg` |
| F11 | Session: "Voices" registers F2 | As Revision 7: at open the head waits on selector 10; after the speech, the first idle tick writes exactly `head 1 has no fidget art to select` and keeps speech frame 0. The same for both layer kinds and both codecs |
| F12 | Two layers over the synthetic corpus (base row `synth,3,2,1` with every fidget file): one serves `heads.lst` with row 1 `listed,1,2,3` and `listedgf1`, `listednf1`, `listednf2`, `listedbf1`, `listedbf2`, `listedbf3`; the other registers `modhd` at 2 with counts (1, 2, 3) and `basehd` at 3 with (3, 2, 1). In each mood and for seeds 1, 7 and 12345, open the head, end a speech at 2.5 s, react with 49 at 30 s, and tick every 100 ms for a minute with two-frame art at 10 fps | Head 2's counts equal head 1's, (1, 2, 3); head 3's equal head 0's, (3, 2, 1). Each pair makes the same random draws and shows the same frames, phases, variants and idle values at every tick, with no diagnostic; the session-start draw is the only one at open, and a fidget is chosen |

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
17. Revision 7: vectors R1 to R14; the three words through synthetic programs, including -1 from session setup, from a hook member, with another modal open and for a failed operand, and `mod_reader_exists` 1 and 0; the load-time vectors of both refused runs; every refusal of section 2.6.3; a slot image that is the same after using a reader and differs only through the named global after a `set_gvar`; and a session without readers that hashes as before.
19. Revision 9: `mod_character_editor` through synthetic programs: the wait and the result 1 after Done with the sheet written back, and 0 after Cancel with the sheet and the state hash unchanged; each mode's starting sheet, points and picks; -1 with one diagnostic for a bad mode, a failed operand, an open dialogue, running combat, an editor already open, session setup and a hook member; a reader refused while an editor is open; the word refused at load without manifest scripting. On the shell: the editor opening on the next frame, the world holding while it is open, keys, presses and releases reaching it, Done and Esc, the autoplay agent's Esc cancelling it, and the screen closing when its request goes.
20. Revision 10: vectors W28 to W40; the three words refused at load without manifest scripting and `0x830F` refused with it; a headless dialogue reply voiced from a layer, a name only the base data holds playing nothing, a session with no layer emitting nothing, a talking head keeping its own path, and refused names (SPEC-010 Revision 3 section 7.7); on the shell, an object sound at the level an effect owned by the same object gets, near and far, and the four-effect limit.
21. Revision 11: vectors W41 to W53; both words refused at load without manifest scripting and `0x8311` refused with it; death clearing the state; the state kept through a map change and through a save and a load, and a slot with no sleeper byte-identical; the hash unchanged with no sleeper and changed with one (SPEC-021 Revision 8 section 2.9); no perception, combat start or joining while asleep; waking on damage and when combat starts within 8 hexes, and not at 9; the opening attack's sleeping defender kept asleep at combat start, given the +40, and awake after a miss; the +40 to-hit and +20 steal bonuses; a caught thief waking the sleeper; a click talking without waking, a sleeper with no `talk_p_proc` waking, and no click looting a sleeper; the replay's `check` record; and the inspector's field.
22. Revision 12: vectors W54 to W66; the four words refused at load without manifest scripting and `0x8315` refused with it; a request dropped by a map load; the markers saved and loaded, a slot with no marker byte-identical, and the hash unchanged with no marker and changed by exactly the `MARK` part with one (SPEC-021 Revision 9 section 2.10); the automap mark at its hex and nowhere else, and no mark on another elevation; the world-map mark at the town or area that holds the map under both profiles, for an unseen map too; an unseen map drawing on the world map only; and the item slot enabled again on the frame after an arm is healed.
18. Revision 8: vectors F1 to F12; a manifest of section 2.4's rows without the keys written back with unchanged bytes; counts reaching the head for folder and in-memory layers in either layer order; the export carrying non-zero counts and leaving out zero ones; and F11's single diagnostic unchanged.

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
| D-51 | Readers: `[[readers]]` rows, definition files, and words `0x8320` `mod_reader_open`, `0x8321` `mod_reader_last` and `0x8322` `mod_reader_exists`, in the set only with manifest scripting on. `0x830A` being taken, the refused runs are `0x830B..=0x831F` and `0x8323..=0x83FF` | Owner instruction (brief `docs/terminal-and-note-modal.md` of 2026-12-01, question 1) | The brief's numbers, leaving `0x830B..=0x831F` for other pending requests |
| D-52 | A `[[readers]]` row makes its layer scripted, so the words load and the `mod_stack` record names the layer | Owner instruction (question 2) | Replays compare the layers that define the readers |
| D-53 | No entry runs a procedure of the opening script, and no reader opens from an object's use by PID | Owner instruction (questions 3 and 4) | The pushed result lets a script call its own procedure, with no re-entry rules; scripts open readers from `use_p_proc` |
| D-54 | Until an amendment of SPEC-008 section 3.8, `copy_gvar` under `fallout1` sets the global only, with one diagnostic at launch | Owner instruction (question 5) | Fallout 1's holodisks are a fixed table |
| D-55 | A 64 by 24 grid; text scale 1 or 2 (the shell's); SPEC-014's button sound `ib1p1xx1` on each choice and no other sound; script windows stay undrawn | Owner instruction (questions 6 to 9) | The brief's recommended answers |
| D-56 | Required keys and defaults as section 2.6.2. Message ids are 0 or more where required and -1 or more where -1 means none. `style` is allowed on a terminal too, default `terminal`. A key an action does not read is allowed and checked by its own rule. `set_gvar` needs `gvar` 0 or more | Implementing-side default | The brief's examples show the defaults; its first entry example carries every key whatever its action |
| D-57 | `header_lines` is 0 to 12, and the header takes at most 12 rows after wrapping. Entry ids follow the reader id rule | Implementing-side default | A blank row, nine entries and the footer must fit below the header |
| D-58 | The lock screen's choices are the engine texts `[1] Use skill` and `[2] Leave`; the password screen shows `locked_text`, then `> ` and one `*` per byte | Implementing-side default | The brief gives the choices and the masking but no message ids for them. A later revision may add keys for translated labels |
| D-59 | "Take a copy" shows as `[C]` at row 23 from column 0 on a document's last page; `C` or `c`, or a press on those three columns, takes it | Implementing-side default | The brief names the key and the page, not the place |
| D-60 | A run of more than 64 bytes with no space is cut at column 64 and the rest continues on the next row | Implementing-side default | The brief's "cut" could also mean dropped; keeping the bytes loses no text and keeps a 64-byte word on one row |
| D-61 | A terminal page puts its body below the header to row 21 and the page indicator on row 23 instead of the footer. Enter also turns a document's page on; Esc closes a document | Implementing-side default | The brief's vector A pins rows 0 to 3 only; Esc and Enter go back from a terminal page |
| D-62 | Gates: lockout first (when `attempts_gvar` is set), then `unlocked_gvar` at 1 opens the menu, then the lock, then the password; `unlocked_gvar` becomes 1 after the last gate; reaching `attempts` during a session locks out at once; an absent password message matches nothing | Implementing-side default | The brief orders the password after the lock and says each unlocks; setting the global after the last gate keeps a lock-and-password terminal from skipping the password next time |
| D-63 | "Another modal screen" is an open reader, an open message box, or an open game dialogue in the host | Implementing-side default | The shell's own screens stop the world, so no script runs a reader under them |
| D-64 | Checks against the served files and the session's globals stop the launch with `mod registration: "<mod name>":` as D-45's do; manifest-only checks keep `mod_list:`. The global check is `WorldHost::check_readers`, called once the campaign is loaded, and session setup writes the same line as a diagnostic | Implementing-side default | The registry is built where the existing `mod registration` checks run; the variable count is known only at session start |
| D-65 | A reader's global writes go straight to the campaign array under both profiles, with no `HOOK_SETGLOBALVAR` chain | Implementing-side default | They are data-named UI effects, not script words; SPEC-018 section 6.2 is about the engine's own writes |
| D-66 | The page indicator's left half is its first `floor(w/2)` columns; `**END-PAGE**` at the start of a page makes no empty page | Implementing-side default | Odd widths need a rule; an empty page would show nothing |
| D-67 | `mod_reader_open`'s failed operand pushes -1 (the brief's section 4 item 8), not section 7.2's int 0. `mod_reader_last` is cleared when a reader opens and set when it closes; a document leaves it `""` | Implementing-side default | -1 is the word's "did not open" result |
| D-68 | A map teardown drops an open reader | Implementing-side default | Its program, if a map program, is freed with the map; the world does not advance while a reader is open, so this happens only when the shell itself ends the map |
| D-69 | The reader words are in the set whenever manifest scripting is on, as every word of section 7 is, not only when some layer registers a reader | Implementing-side default, on the brief's section 2.1 ("so the words load") and the owner's instruction that they load as the other mod words do | `mod_reader_exists` exists to test for a reader another layer may not register; a session without scripted layers keeps its word set |
| D-70 | A registered `[[art]]` row of category `heads` may carry `good_fidgets`, `neutral_fidgets` and `bad_fidgets`, each 0 when absent; any other category, a negative count and a count above the bound are refused; a manifest without them parses and writes as before; a count above 0 uses a listed head's fidget draw and file names (section 2.4.1). This answers SPEC-010 Decision D-29 | Owner instruction (brief of 2026-12-03) | A mod head can idle like a listed head without replacing `heads.lst`, which only one layer can do |
| D-71 | The bound is 15 | Implementing-side default, on the brief's instruction to take the bound from the existing head rules | SPEC-006 section 3.11: a count of 4 or more is kept as the variant, and the packed identifier and the file name carry the variant modulo 16, so 15 is the largest count that names its own file. Listed heads' list text allows any integer, but no larger count selects a distinct fidget |
| D-72 | A registered head's counts are used as written, without probing its fidget files; a missing file is SPEC-006 section 3.11's missing-art safe rule | Implementing-side default | The column probe exists to correct the reference's first-column reading of a list row, which a registered row does not have; the counts are the mod author's own declaration |
| D-74 | The word is `0x830B` `mod_character_editor(mode)`, the first of the run Revision 7 left for pending requests, and pushes 1, 0 or -1 | Owner instruction (2026-12-15) for the word and the wait; the number, name and results are implementing-side defaults | The reader word's shape, so a converter emits both the same way |
| D-75 | Two modes: 0 the player's sheet (Modify), 1 the blank sheet (Create) | Implementing-side default | They are the new game's two ways into the editor; mode 0 lets a converted premade be adjusted, mode 1 lets a campaign start from nothing |
| D-76 | Refused in combat, with another modal open, in a hook member or setup, and with no player sheet; a reader is refused while an editor is open | Implementing-side default | One modal at a time, as for the reader; editing statistics during a combat turn would change its arithmetic mid-turn |
| D-77 | Done writes the sheet as the editor's exit commit leaves it, heals to the maximum, and applies the start model on a sex change | Implementing-side default | The new game's hand-off does the same with the same sheet |
| D-78 | No sheet files and no quit confirmation in a script's editor | Implementing-side default | A script's screen should not write files into the player's folder or end the session |
| D-79 | The open editor is UI state, held in the host as the open reader is; the shell runs SPEC-014's editor screen over it | Implementing-side default | The same authority split as SPEC-020 section 2.10, and the same editor screen the new game uses |
| D-80 | Word numbers `0x830C` to `0x830E`, the next free in the run Revision 7 left, with names `mod_speak`, `mod_play_sfx_at` and `mod_add_karma`; the sound words take the object first in script order, as `mod_reader_open` does, so their text pops first | Owner instruction (2026-12-20) for the words, numbers and pop orders; the names of the diagnostics are implementing-side defaults | The converter emits the three as it emits the reader word |
| D-81 | `mod_speak` searches the mod layers only, plays on the effect channel under the four-effect limit and never on the speech channel | Owner instruction (2026-12-20) | A bark must not cut dialogue speech, and the base games have no such files |
| D-82 | `mod_play_sfx_at` reads its name as `play_sfx` does (no owner, so no gender alias) and positions only the volume | Owner instruction (2026-12-20) for reading it as the library's effect word reads its name; implementing-side default that this is `play_sfx` (`0x80A3`), the effect word SPEC-010 names, rather than the library's `soundplay` (`0x8098`), whose names are whole paths | The converter hands it the names it hands `play_sfx`. SPEC-010 section 3.13 gives a positioned effect its volume and nothing else, and the mixer is mono |
| D-83 | Under `fallout2` the karma has no floor at 0 | Owner instruction (2026-12-20) | `genrep.txt` titles have negative ranges and the source games' karma goes negative; the player-statistic setter's floor would make every negative title unreachable |
| D-84 | Under `fallout1` the word adds to campaign variable 155 with no clamp to -100..100 | Owner instruction (2026-12-20) for variable 155 and saturation within the int range; implementing-side reading that no other clamp applies | It is what that profile's Karma folder reads. The engine's own end-of-game reputation change keeps its own clamp, which this word does not use |
| D-85 | The word bypasses `set_pc_stat` and leaves its bounds as they are | Owner instruction (2026-12-20) | Those bounds are `[Must-match]` for the script word that uses them |
| D-86 | Word numbers `0x830F` `mod_set_sleeping` (pop order on, critter) and `0x8310` `mod_is_sleeping` (pop order critter), the next free in the run Revision 7 left, in the manifest-scripting set only, as `0x830C` to `0x830E` | Owner instruction (2026-12-20) | The brief proposed them; the converter emits them as it emits the other mod words |
| D-87 | The push and refusal rules of the brief, with "a critter in combat" read as one in the combat list while combat runs, and "not a critter" as an object without a critter PID and critter map block | Owner instruction (2026-12-20) for the rules; implementing-side reading of the two terms | A critter outside the combat list is not a combatant, and the state has no meaning for an object without critter state |
| D-88 | Death clears the state at once, with no stand-up, on every path that kills | Owner instruction (2026-12-20) | The brief's rule; a corpse has nothing to wake from |
| D-89 | The pose is animation 20 (fall back, `ba`) held on its last frame, and waking plays 37 (back to standing, `cj`); SPEC-007 section 2.2 numbers them so, and section 3.10.6 pairs 37 with 20, as the brief proposed | Owner instruction (2026-12-20), checked against SPEC-007 | The numbering in the approved spec matches the brief's "20" |
| D-90 | The state is kept as stable keys (working `.SAV` name, object identifier, PID), like the `enhanced` preset's opened doors, not in the critter's map record; a departing party member wakes | Implementing-side default | Every map and save layout is `[Must-match]` and no spec defines an engine-owned bit in a critter's record; the opened-doors set is the engine's existing precedent for per-object extension state that must survive map changes and saves. A party member's key names the map it leaves, so keeping it would put it back to sleep when it returned there |
| D-91 | The `[sleeping]` table of `VAULTENG.TOML`, written and read under any preset, and only when a critter sleeps | Implementing-side default | `VAULTENG.TOML` is the slot's existing extension sidecar beside an unchanged `SAVE.DAT`; writing it only for a sleeper keeps every other slot's bytes. Its other tables keep their Enhanced-only rules |
| D-92 | The hash covers a sleeper through an optional trailing part of the world stream, absent with no sleeper | Implementing-side default | No earlier mod-only state is in `state_hash` (SPEC-024b keeps its state in the separate `sfall_hash`, and Revisions 5 to 10 of this spec add no covered value); the brief requires `state_hash` itself to change with a sleeper and every existing value to stay. See SPEC-021 Decision D-67 |
| D-93 | `move_to` is unchanged; on waking on a blocked hex, the first free hex of a breadth-first search in direction order 0 to 5, up to 8 steps, reached at once | Owner instruction (2026-12-20) for the rule needing no new operand; implementing-side default for the search | `move_to` already places a critter on any hex. 8 is the wake distance; a teleport keeps the step deterministic with no route search |
| D-94 | A sleeper does not idle-fidget | Implementing-side default | A fidget plays the standing animation, which would stand a lying sleeper up for a moment |
| D-95 | The words and the wake rules draw nothing | Owner instruction (2026-12-20) | The brief's section 2.4 item 4 |
| D-96 | A replay's `check` record and the inspector's `sleeping` field are how a scenario reads the state | Implementing-side default | The replay report had no per-critter row and the log no assertion record; a record that reads one value, reports it and optionally fails on a mismatch is the smallest addition, and old logs are unchanged |
| D-97 | Combat start's wake distance is a named constant of 8 hexes, measured by SPEC-007 tile distance from each of the initiating attacker and defender and the player. The initiating defender does not wake at combat start: the opening attack hits it asleep, and it is awake once that attack completes (SPEC-009 R1-rev5 D-3) | Owner brief's proposal (2026-12-20) for the distance; implementing-side default for the opening-attack exception | A sleeper must be attackable unaware |
| D-98 | To-hit: a sleeping defender counts as knocked out (+40) | Owner instruction (2026-12-20) | The brief's section 2.3 item 3 |
| D-99 | Steal: +20, the knocked-down bonus; a caught thief wakes it before the existing failed-steal reaction; steal mode is kept | Owner instruction (2026-12-20) | The brief's section 2.3 item 4 |
| D-100 | A click on a sleeper runs its `talk_p_proc` without waking it; with no script, or a loaded program without `talk_p_proc`, it wakes instead; a use click on a sleeper is a talk, never a loot, and in combat it is refused. A script whose program is not loaded yet takes the talk, which loads it | Owner instruction (2026-12-20) for the rule; implementing-side default for the unloaded program and the use click | The engine cannot know a program's procedures before it loads; SPEC-013's click picks Use for a critter it cannot talk to, which would loot |
| D-101 | Waking on damage happens for any positive damage that leaves the critter alive, in or out of combat, and plays the stand-up at once | Owner instruction (2026-12-20) for waking; implementing-side default for the stand-up | Standing up only on its turn would leave a woken critter lying until then, and cost it the knocked-down AP |
| D-102 | Word numbers `0x8311` `mod_request_map_update` (no operand), `0x8312` `mod_critter_heal_injury` (pop order mask, critter), `0x8313` `mod_marker_set` (pop order hex, elevation, map, id) and `0x8314` `mod_marker_clear` (pop order id), each pushing an int, in the manifest-scripting set only; `0x8315..=0x831F` stay refused | Owner instruction (2026-12-20; the numbers chosen by the engine coordinator, as the brief leaves them to the engine) | The next free words of the run Revision 11 left, in the same set as `0x830C` to `0x8310` |
| D-103 | A frame is one background pass; a script running outside a pass (setup, an input's hook, a dialogue reply between passes) is served at the start of the next pass | Implementing-side default | The brief's "before the next frame's scripts" needs a frame boundary that every caller reaches |
| D-104 | The broadcast runs at the start of the next pass, once however many requests came before it; a request made during any `map_update_p_proc` broadcast is deferred to the next pass, never dropped and never run inside it | Owner instruction (2026-12-20) for one broadcast per frame and no re-entry; implementing-side default for deferring | A script that changes its groups inside its own update still gets a full broadcast that starts after the change; a script that always asks costs one broadcast per frame and cannot hang the pass |
| D-105 | The scheduled map-update event and the clock checker's update keep their times; a pending request waits while scripts, map background processing or dialogue would stop the clock checker's update, is dropped by a map or game load, and is not saved | Owner instruction (2026-12-20) for the unmoved event; implementing-side default for the rest | The brief keeps the schedule; a new map's step 9 already broadcasts, and saving a request the next pass serves would change every slot layout |
| D-106 | The heal clears `mask & 0x7C` of a living critter and pushes the bits cleared; a null, gone, dead or non-critter object gives 0 with one diagnostic; nothing besides the flags is refreshed | Owner instruction (2026-12-20) for the rule and the null and dead cases; implementing-side default for the diagnostic and for refreshing nothing else | The engine keeps no cache of these bits: the item slot, to-hit, movement, perception and the AI read them at use, as they do after `critter_injure`, so a healed arm or eye takes effect at its next use |
| D-107 | 32 markers, a named constant; any integer `id`; a set `id` moves; a new `id` past the limit, an unknown map number, an elevation outside 0 to 2 or a hex outside 0 to 39999 pushes 0 with one diagnostic; a clear pushes 1 or 0 | Owner instruction (2026-12-20) | The brief's proposed limit and the coordinator's push rules |
| D-108 | The `[objective_markers]` table of `VAULTENG.TOML`, written and read under any preset, only when a marker is set | Implementing-side default | As Decision D-91: an unchanged `SAVE.DAT`, and a slot with no marker byte-identical |
| D-109 | The markers reach the hash through an optional trailing `MARK` part, absent with no marker | Implementing-side default | As Decision D-92: every earlier stream, golden and digest keeps its bytes |
| D-110 | The automap window draws markers of the loaded map's shown elevation, over its objects; the Pip-Boy's Automaps page draws none in this revision | Implementing-side default | The window is the town map of the map the player is on; the Pip-Boy page belongs to another wave's files and can apply item 11 later |
| D-111 | The world-map place is the area of SPEC-018 section 5.2's lookup at its current position under Fallout 2, and the town of SPEC-008 section 3.10's table at its cell centre under Fallout 1; a mark is drawn whether or not the area is known | Implementing-side default | The brief's "the area that holds the map"; a mod sets a marker to lead the player somewhere it may not have found |
| D-112 | Seen means loaded now, or visited (Fallout 2's flag `0x02`; Fallout 1's working `.SAV` copy) | Implementing-side default | Fallout 1 keeps no per-map visited flag; the working copy exists exactly for the maps the player has left |
| D-113 | The default mark: no art file; 14 pixels in color key `0x7FE0` (yellow): the hex's two automap pixels (on the world map, the place's pixel and the one to its right) and a diamond outline of radius 3 around the first; on the world map over the party and travel markers, under the frame, clipped to the view | Implementing-side default; `[May-improve]` the art | The brief allows a default mark; existing palette colors only, and none of the automap's other colors |
| D-114 | The words draw nothing | Owner instruction (2026-12-20) | Every item of the brief changes nothing for a game that does not use it |
| D-73 | A fidget key is refused on another category whatever its value, at the line of the row's first fidget key; the writer writes a key only for a count above 0 | Implementing-side default | The brief allows the keys only on heads. 0 is the default, so leaving it out reads back to the same row and keeps every manifest without the keys byte-identical |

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
- [x] Revision 7: written by the implementing side from the owner's brief `docs/terminal-and-note-modal.md` and the engine it builds. Vectors R1 to R14 are the engine's tests, on synthetic data. No source path and no 40-character hexadecimal string
- [x] Revision 8: written by the implementing side from the owner's brief of 2026-12-03 and the engine it builds; the bound and file naming come from SPEC-006 section 3.11. Vectors F1 to F12 are the engine's tests, on synthetic data: F1 to F9 in `vault-formats`, F10 and F11 in `vault-platform`, F12 in `vault-core`. No source path and no 40-character hexadecimal string
- [x] Revision 9: written by the implementing side from the owner's instruction of 2026-12-15 and the engine it builds. Its tests use synthetic sheets, programs and maps only. No source path and no 40-character hexadecimal string
- [x] Revision 10: written by the implementing side from the owner's instruction of 2026-12-20 and the engine it builds. Vectors W28 to W40 are the engine's tests on synthetic programs, messages and layers. No source path and no 40-character hexadecimal string
- [x] Revision 11: written by the implementing side from the owner's brief "sleeping critters" of 2026-12-20 and the engine it builds. Vectors W41 to W53 are the engine's tests on synthetic programs, critters and maps. No source path and no 40-character hexadecimal string
- [x] Revision 12: written by the implementing side from the owner's brief "five mod-scripting gaps (after Engine Wave 2B-6)" and the engine it builds. Vectors W54 to W66 are the engine's tests on synthetic programs, critters, maps and slots. No source path and no 40-character hexadecimal string
- [ ] The research linter was not run: Team A has no access to it

Update notes (2026-12-24, implementing side, on the owner's Wave 0 instruction). No map, script or engine code of the reference was read. Section 2.2 gains the `money_item` key (owner decision D-W0-6, SPEC-011).
