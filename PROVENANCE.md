# Provenance

Vault Engine was built under a strict two-team clean-room process until
2026-11-01, when the owner ended the Team A/B split ("The split ended" below). This
document records where every kind of material in the repository comes from, and
how compatibility is checked without copying protected expression.

## The two teams

| | Research side (`research-vault`) | Implementation side (`vault-engine`, this repository) |
| --- | --- | --- |
| Role | Studies the reference behavior and writes behavioral and binary-layout specifications | Implements the engine from approved specifications only |
| May consult | Reference material, the user's own locally installed game data, research tooling | `specs/approved/SPEC-*.md`, `oracle/SPEC-*/`, and the synthetic fixtures committed here |
| Never hands over | Source code, decompilations, disassembly, research tools, or game assets | — |
| Produces | Approved specs and oracle vectors | Rust code, synthetic fixtures, and tests |

The two sides work in separate repositories with separate agent sessions.
Implementation sessions cannot read the research repository. Communication
across the wall is one-way, through approved hand-off material. When a spec is
incomplete, the implementation side asks for a revision. It never investigates
the reference itself.

## What crosses the wall

Only two kinds of material cross:

1. **Approved specifications** (`specs/approved/`). These are prose
   descriptions of formats, formulas, opcodes, and state machines. Each
   behavior is classified as `[Must-match]` (gameplay-visible behavior and
   binary layouts that must be reproduced exactly) or `[May-improve]`
   (reference memory-safety defects and undefined behavior, which this engine
   replaces with explicit errors or stated safe rules). Specs cite their
   evidence only as reference revision `R1`, never as a repository path or
   commit hash.
2. **Oracle vectors** (`oracle/SPEC-*/`). These are hashes, counts, header
   values, short sample excerpts, and hand-designed synthetic streams. Each
   oracle directory's README describes what it holds. The research-side
   generators that produce them stay behind the wall, and their READMEs say so.

Nothing else crosses: no source listings, no decompiler or disassembler output,
no research scripts, and no original game assets.

## The quarantine barrier

Before hand-off, every spec passes the research vault's `spec_lint.py`
quarantine check. The linter fails a spec that contains:

- a reference identifier: an internal symbol name of the reference revision.
  Public SSL opcode and procedure names, and public file-format and
  `fallout.cfg` key literals that happen to coincide with such a symbol, pass
  only through the linter's allowlist; plain English words that match a
  symbol are reported as warnings for human review;
- a file path under a `src/` directory; or
- a raw 40-character git commit hash.

Each approved spec records its linter result in its verification notes: zero
errors, the reviewed warnings, and any allowlisted literals. A spec that fails
the check is quarantined on the research side, not delivered. On this side,
the ingestion rule in `CLAUDE.md` repeats the check. A builder must reject any
incoming spec that contains:

- file paths under a `src/` directory,
- 40-character git commit hashes, or
- raw C decompilation listings.

A rejected spec is not redacted or sanitized on the builder host. The builder
fails fast and asks the research vault for a sanitized revision.

### Recorded exception: commit `40718af`

The repository history does not fully meet this rule:

- Before commit `40718af`, SPEC-001 to SPEC-012 in `specs/approved/` each cited
  the reference revision by its raw 40-character commit hash. The blobs of
  those earlier commits still contain that hash.
- Commit `40718af` replaced the hash with `R1` by editing the specs on the
  builder host. That was a local sanitization, which the ingestion rule added
  to `CLAUDE.md` in the same commit now forbids.
- The history has **not** been rewritten. The affected commits are reachable
  from every branch, including `main` and the `origin` remote.

The current specs carry no hash. Whether to rewrite the history (for example by
replacing those blobs with the research vault's sanitized revisions) is a
decision for the repository owner, and it must be made before the repository is
published. Until then, treat the history before `40718af` as containing tainted
text.

## In-session spec authoring (Team A)

From 2026-10-25 the owner authorized a second route for specifications
(`AGENTS.md`, "Spec Authoring (Team A)"). When no research-vault file is
attached, a dedicated Spec-Author sub-agent (Team A) in the builder's own
session drafts and approves the spec.

- **Its sources:** public format standards, the project's approved specs, the
  owner's briefs, and its general knowledge of publicly documented formats.
- **Never:** decompilations, disassembly, re-implementation source,
  proprietary assets, `src/` paths or 40-character hashes.
- **The implementation:** another agent writes it, from the approved spec
  only.

This is a weaker separation than the two-repository process above, and the
specs it produces say so:

- Team A has no access to the reference, and is told not to consult
  re-implementations. Its general knowledge, however, comes from model
  training data whose own sources cannot be audited, so no Team A spec can
  certify that none of its content traces back to reverse-engineered material.
- Each Team A spec therefore carries a **Provenance** line and a
  **Decisions** section. The **Decisions** section separates owner
  instructions from Team A's own defaults.
- Specs from this route are listed here. A later research-vault revision of
  any of them supersedes it.

| Spec | Route | Notes |
| --- | --- | --- |
| SPEC-015 | Coordinator, from the owner's brief and RFC 1950/1951 | The owner confirmed the open points on 2026-10-25 |
| SPEC-016 | Coordinator, from the owner's layout brief; Revision 2 by the coordinator | Revision 2 corrects ladder records and accepts 412-byte critters, measured on the owner's retail install. Revision 3 by Team A, on the owner's brief of 2026-11-01, makes `fallout2` accept version 19 maps as well as version 20. A map's version word chooses its ladder records, which is a Team A default, unmeasured because Team A read no mod map |
| SPEC-017 | Team A; Revisions 2 and 3 by the coordinator; Revision 4 by Team A | Every word number is provisional. Fallout 2 script execution stays off until its §8 audit of a real Fallout 2 install is recorded. Revision 2 (owner's request) revises the audit model from the measured Fallout 1 findings, citing counts, one script name and one word, with no script bytes. Revision 3 records the retail Fallout 2 audit (0 findings) and opens the gate; every host effect stays provisional until confirmed in play. Revision 4 by Team A, from the owner's brief of 2026-10-30, adds the opt-in `FALLOUT2_SFALL` word set that SPEC-024b Decision D-3 asks for. With sfall mode off, no word changes number or meaning. Revision 5 by Team A, from the owner's brief of 2026-11-01, makes `metarule` 49 give 6 during an explosion, from the implementer's report on the Temple of Trials doors. Its vector is in `tests/fixtures/spec013/metarule49-door.tsv` |
| SPEC-018 | Team A, with the owner's archive-role decision; Revisions 2 and 3 by the coordinator; Revision 4 by Team A | Revision 2 corrects the table grammars against the owner's retail install (its R7-R13). Revision 4 gives the 432-byte Fallout 2 character sheet (R17). The coordinator drafted it with the implementation. Team A then authored it after its own independent re-measurement on the same install, without reading the engine's code. The extra word's position and meaning are recorded as unestablished Revision 5 by Team A, from the owner's brief of 2026-10-31, carries in SPEC-024c section 5: the header rule, alias records, split ambient items, quiet 8-item entrances, the 440-byte sheet, and start values that are now defaults. Revision 6 by Team A, on the owner's brief of 2026-11-01, gives `--report-fallout2-install` its rules under `--sfall` and `--mod-layer`, and follows SPEC-016 on version 19 maps |
| SPEC-019 | Team A; Revision 2 by the coordinator; Revision 3 by Team A | Layout numbers and gameplay values marked `[Team A default]` are Team A's own choices. Revision 2 records the retail art audit. Revision 3 places the 592-by-260 premade portraits in the monitor window (D-32). The coordinator drafted it with the implementation. Team A then authored it after its own independent re-measurement of the portraits' fit on the same install, without reading the engine's code Revision 4 by Team A, from the owner's brief of 2026-10-31, makes the main menu's version text, colors and positions defaults, as SPEC-024c section 5 asks. Revision 5 by Team A, on the owner's brief of 2026-11-01, gives the loot window explicit, non-overlapping rectangles under `fallout2`. Team A read no art, so they are unmeasured defaults, inferred from the owner's report and from SPEC-013's own numbers (D-34) |
| SPEC-020 | The owner's draft; Revision 1 by the coordinator | An architecture spec for the Wave 1 refactor: it fixes where UI state and session logic live, and changes no game rule. Its tags compare the engine with its own behavior before the refactor. Revision 1 replaces file paths with module paths and records the module corrections as D-2 to D-7. On 2026-10-30 Team A reworded one checklist line, "a `src/` directory" to "a source directory", so that the repository-wide ingestion grep has no match. That line named no file, and no rule changed. Revision 2 by Team A, on the owner's brief of 2026-11-01, adds a limited gallery authorization, which does not cover replay digests, and names the loot rectangles' authority. Revision 3 by Team A, on the owner's brief of 2026-11-01, adds Phase L1: the boot selector and countdown banner, the Alt+L warm switch, and hotkey toasts. Its fixtures are in `tests/fixtures/spec020/`. Team A read no engine code. Revision 4 by Team A, on the owner's brief of 2026-11-01, adds the selector's preset toggle and Setup, and the `Hotkey hints` launcher row |
| SPEC-021 | Team A, from the owner's brief of 2026-10-27 | An engine-side determinism oracle: an FNV-1a 64 state hash and combat sub-hash over a canonical byte stream, and the VM and combat trace formats. It adds no game rule. Its vectors and VM traces were computed by Team A from the spec, and are kept in `tests/fixtures/spec021/`, not in `oracle/`. The seeded combat golden is recorded by the implementer (D-24). Revision 2 by Team A resolves the implementer's open items 4 and 5: W0 now holds its inventory item as entity `3:1`, and a synthetic one-packet `ai.txt` (with a one-line `combatai.msg`) makes the NPC act in the seeded combat trace. Its vectors are in `tests/fixtures/spec021/rev2/`; the superseded revision 1 files stay until the implementer's follow-up switches the tests, which also re-records the seeded golden with the AI loaded. Revision 3 by Team A fixes the implementer's Wave 4 blocker (the NPC's punch could not register its animation sequence, because the synthetic corpus has no punch art for base `sample`): four identical synthetic 75-byte critter FRMs in `tests/fixtures/spec021/rev2/` (punch, hit flinch, fall back, stand-up), written from SPEC-001 and named by SPEC-007, which T11 installs beside the AI fixture. The shared corpus is unchanged. Revision 4 by Team A, from the owner's brief of 2026-10-30, adds a versioned replay checkpoint stream, one row per headless step, and three replay scenarios on the existing synthetic fixtures. The brief called it revision 3, which was taken, so it is numbered 4, and its files are in `tests/fixtures/spec021/rev3/` as the brief names the folder. Team A confirmed that each scenario can run by running the built `vault-platform` binary as a black box on the synthetic corpus, reading only its digest, diagnostics and frames, and read no engine code. Its goldens are recorded by the implementer. A prose correction on 2026-10-30, by Team A on the owner's brief, gives the trip the implementer measured, 138 pixels to X 963, in place of 160 (D-50). The brief said X 983, and the text follows the committed golden. No rule, vector or golden changed |
| SPEC-022 | Team A, from the owner's brief of 2026-10-27 | A GPU-instanced path for the world canvas, with sort keys, batching, a per-hex light buffer and the roof peek parameters. It must match the existing CPU renderer byte for byte, and it adds no game rule. Its vectors were computed by Team A from the spec, using formula tables instead of a palette, and are kept in `tests/fixtures/spec022/`, not in `oracle/`. Where the spec describes the existing renderer (square order, the roof peek), the existing renderer wins and differences are reported for a revision (D-10, D-16). Revision 2 by Team A adopts the Wave 3 implementer's measurements of the existing renderer, recorded as such: its roof X-ray rule, its square order, per-elevation object lists and whole-view refreshes. It gives the enhanced shroud, ground-item highlights and the unlit-scene cutout a slot or mode, and bounds the blend gray level to 0..=7 (palette gray levels never exceed 7). The owner confirmed D-7 and D-11. Its vectors are in `tests/fixtures/spec022/rev2/`; the superseded revision 1 files stay until the implementer's follow-up switches the tests. Revision 3 by Team A, from the owner's brief of 2026-10-30 and the implementer's renderer notes in `docs/REFERENCE.md`, recorded as measured by the implementer, closes the remaining gaps with the reference path and gives a checklist that lifts the four renderer refusals: the numbering of squares and highlights, the shroud's measured rule, every item's mode in an unlit scene, and the peek's tile rule and safe bounds. The brief called it revision 2, which was taken, so it is numbered 3. Its vectors are in `tests/fixtures/spec022/rev3/`. Revision 4 by Team A, on the owner's brief of 2026-11-01, makes the in-world cursor layer 7, the top layer, on both render paths. Its vector is in `tests/fixtures/spec022/rev4/` |
| SPEC-023 | Team A, from the owner's brief of 2026-10-27 (Wave 4, Part B) | In-memory mounting of version 1 and version 2 archives and loose files from byte buffers in `vault_formats::vfs`, and a portable `StorageBackend` in `vault_platform::storage` for settings, save slots and mod manifests. Its archive rules come from SPEC-008 and SPEC-015 and must match the file-backed readers on the same bytes; on the desktop the engine's files keep their paths and bytes. It adds no game rule. Its tiny synthetic archives and storage scripts were written by Team A and are kept in `tests/fixtures/spec023/`, not in `oracle/`. Revision 2 by Team A, from the owner's brief of 2026-10-30, adds an offline-safe `wasm32-unknown-unknown` compile gate for four crates, with zero new dependencies. The brief asked for the spec to be written, but revision 1 already met its first two items, so it is revised, not replaced. Team A read a dependency listing printed by `cargo metadata` and `cargo tree`, and made one `rustc` measurement, and opened no crate manifest or engine code. The listing shows that `vault-formats` needs `cap-std` behind its `host-fs` feature before the gate can pass. Revision 3 by Team A, from the owner's brief of 2026-10-30, restores the stale `.SAV` cleanup of a slot save. It adopts the implementer's report that revisions 1 and 2 had the earlier behavior wrong, and leaves every file that is not a `.SAV` alone. Revision 4 by Team A, on the owner's brief of 2026-11-01, adds the `last_played` and `hotkey_hints` settings and what a warm switch keeps and drops. Revision 5 by Team A, on the owner's brief of 2026-11-01, adds the `preset` commit and quiet hints with no settings file |
| SPEC-024a | Team A, from the owner's brief of 2026-10-31 | One hook interface for sfall's `hs_*.int` scripts and for `.INT` scripts that a `vault-mod.toml` declares: one list of hook points, one chain order, global-script loading (taking up SPEC-024b's D-21), and the reserved word range `0x8300..=0x83FF` with its first ten words. Team A read SPEC-024b and `oracle/SPEC-024/`, and consulted no sfall material. Team A ran `vault-platform --help` and `asset-audit --dump-vm-trace` on synthetic data as black boxes, and read no engine code. Its vectors were computed by Team A from the spec and are kept in `tests/fixtures/spec024a/`, not in `oracle/`. Revision 2 by Team A, from the owner's brief of 2026-10-31, aligns it with SPEC-024b Revision 4: the list holds all 30 tier P1 hooks, each running both blocks, and Revision 1's own boundary for `HOOK_ADJUSTFID` (D-17) is withdrawn for SPEC-024b's. The brief put `oracle/` out of bounds, so Revision 2 was checked against SPEC-024b's text and the oracle was not opened. The chain order, the depth counter and the words do not change Revision 3 by Team A, from the owner's brief of 2026-10-31, records the implementer's readings of vectors N13, N14 and W10, and sets a host call's instruction budget to 1,000,000 on the owner's figure, which Team A did not measure (D-32) |

Team A also amended research specs on the owner's briefs of 2026-11-01. Each records it in its own revision notes and Decisions table, and a later research-vault revision supersedes these changes.

- **SPEC-011:** section 3.24, an armed explosive's timer across a drop or a transfer, and what it reports to `metarule` 49.
- **SPEC-013 (R1-rev9, R1-rev10):** a timed explosive's blast radius, and the damage type a script receives. R1-rev10 extends both to `fallout1`, Vanilla included, by owner instruction, so that profile deliberately leaves the center-only rule measured from `R1`.
- **SPEC-014 (R1-rev13):** the in-world cursor is the top layer. This is an owner decision against `R1`, not a finding about it.
- **SPEC-007:** one sentence pointing to SPEC-013's blast radius.

- **SPEC-014 (R1-rev14):** one note in section 3.19 pointing to SPEC-020's Phase L1. No rule changes, and the main menu is untouched.

Team A read no map, script, art or engine code for these. Their fixtures are in `tests/fixtures/spec013/`, and are synthetic.

## The split ended: revisions by the implementing side

The owner ended the Team A/B split on 2026-11-01, on the brief for Phase B. From then
on the implementing side may revise a spec on the owner's instruction, and no
separate Spec-Author sub-agent is involved. The clean-room wall is unchanged: no
decompilation, disassembly or re-implementation source, and the ingestion rule in
`CLAUDE.md` still applies to every spec. What changes is the separation in the
section above. These revisions were written by the agents that implement the
engine, after reading its code, so each one describes what the code does.

The first such revisions, of 2026-11-01, record what Waves 1 to 3 built. Each has a
Revision entry, and every change is a Decision marked as an owner instruction. No
game rule changed, and no vector or oracle row changed.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-017 | 6 | The stack model's total step budget and the `step budget` finding (section 8.2) | 51 |
| SPEC-020 | 5 | Per-profile load orders, the built-in `ettu` profile and `--profile`, linked Fallout 1 data, the Studio's pills, a warm switch keeping no storage, and the `H` key for the in-game Enhanced window (sections 2.4 to 2.8) | D-37 to D-43 |
| SPEC-023 | 6 | The config root order, the per-profile save root, the wider settings grammar, and a warm switch keeping no storage (sections 2.4, 3.10, 3.11, 3.15) | D-45 to D-48 |
| SPEC-024a | 4 | `hook-points.tsv` moves to `oracle/SPEC-024/`. No row of it changes | D-34 |
| SPEC-024b | 6 | Per-profile `sfall` (section 3.1), the array total cap (D-60, section 5.4), and the sidecar's refusals (section 5.8) | D-60, D-61, D-62 |

`oracle/` no longer holds only research-side material. It now also keeps tables the
engine's build reads: Team A wrote `oracle/SPEC-024/hook-points.tsv`, and the tables of
`oracle/SPEC-005/`, `oracle/SPEC-007/` and `oracle/SPEC-008/` are transcribed from the
approved specs on this side, as their READMEs say. None of these has a research-side
generator behind it.

Engine Wave 1, of 2026-11-24, was built the same way, from the owner's briefs
`docs/elevation-change-audit.md` and `docs/camera-follow-toggle.md` and the owner's
decisions recorded at the end of each. Its tests use synthetic fixtures only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-006 | (note in section 3.5) | On a load the replaced player records are removed before the new one is created, so a load of a load gives the same script identifier | Owner decision, in the section |
| SPEC-020 | 6 | The `camera_follow` setting and its rows, Alt+C, the `Home: Center view` hint as row 7, and `--camera-follow` (sections 2.6, 2.8, 2.9) | D-44 to D-49 |

No spec changed for the elevation fix: SPEC-003 section 2.10 already gives a held object
the elevation of the tree it is in, and the live world now agrees with a load.

Engine Wave 2A, of 2026-11-27, was built the same way, from the owner's briefs
`docs/prerendered-backdrop-cutaway.md` and `docs/extended-art-namespaces.md`. The
owner took each brief's recommended answer to its open questions; where a brief left a
gap, the implementing side chose a default and marked it as one in the Decisions.
The new file formats (`.bkd`, `.bkc`, `.tlx`) are this project's own, and their tests
and fuzz seeds are synthetic.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-022 | 5 | Pre-rendered map backdrops: the index and chunk files, the depth and fade planes, two added sort keys, the foreground fade, suppression, picking and errors (section 3.17) | D-45 to D-58 |
| SPEC-007 | R1-rev11 | Extended art identifiers and resolved art lists (section 2.1.1), the `VTLX` tile remap sidecar (section 2.1.2), and Fixture K | In the sections |
| SPEC-024a | 5 | The `[[art]]`, `[[protos]]` and `[[tile_remap]]` manifest rows (section 2.4) and the word `mod_art_fid`, `0x830A` | D-35 to D-45 |
| SPEC-017 | 7 | `metarule3` rule 107 with an extended identifier (section 5.2) | 52 |

Engine Wave 2A.5, of 2026-11-27, revised SPEC-022 again the same way. Its brief was
two items the owner gave in the session. The owner delivered the written briefs
afterwards, on 2026-12-01: `docs/backdrop-click-picking.md` and
`docs/backdrop-underfloor-plane.md`. Both were checked against revision 6 as built and
agree with it, and each brief's open questions took its recommended answer.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-022 | 6 | The under-floor colour plane, plane bit 3 of `.bkd` and `.bkc` (section 3.17.10), and picking through a faded backdrop pixel (section 3.17.7) | D-59 to D-63 |

Engine Wave 2B-1, of 2026-12-01, was built the same way, from the owner's brief
`docs/manifest-script-dialogue-msg.md`, taking its default answers to both open
questions. Its tests use synthetic layers, programs and message files only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-024a | 6 | A script row registered by a manifest's `[[scripts]]` table finds its dialogue message file as a `scripts.lst` row does (section 2.5, vectors D1 to D13 in section 9.6) | D-46 to D-50 |

Engine Wave 2B-2a, of 2026-12-02, was built the same way, from the owner's brief
`docs/ogg-audio-streaming.md`, taking the recommended answer to each of its open
questions. The Ogg Vorbis decoder in `vault-formats` was written by hand from the
public format specifications the brief names (RFC 3533 and the Xiph.Org Vorbis I
specification); no existing decoder's source was read and no dependency was added. Its
fixtures are synthetic tones computed for this project and encoded with a stock
encoder (`tests/fixtures/sound/vorbis/`, with the parameters and the command in
`tests/fixtures/sound/vorbis.rs`), and one stream built bit by bit from the format.
Two stock decoders were run on those fixtures as black boxes, for their output only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-010 | 2 | Ogg Vorbis audio in mod layers (section 6): the decoder, the mixer conversion, loop comments, and the platform's lookup, streaming, loop, lip-sync and failure rules (section 6.13) | D-1 to D-29 of section 6 |
| SPEC-024a | 6, one paragraph added to section 2.4 | A talking head from a registered `[[art]]` row of category `heads`, and a pointer to SPEC-010 section 6.13 for layer audio | SPEC-010 D-29 |

Engine Wave 2B-2b, of 2026-12-02, was built the same way, from the owner's brief
`docs/terminal-and-note-modal.md`, taking the recommended answer to each of its open
questions, the word numbers `0x8320..=0x8322` among them. Its tests use synthetic
layers, programs, message files and fonts only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-024a | 7 | `[[readers]]` rows, document and terminal definition files (section 2.6), the words `mod_reader_open`, `mod_reader_last` and `mod_reader_exists`, the refused ranges `0x830B..=0x831F` and `0x8323..=0x83FF`, and the vectors of section 9.7 | D-51 to D-69 |
| SPEC-020 | 7 | The reader under the single UI state (section 2.10), with its drawing and input routing (section 2.10.6) | D-50 to D-58 |

Engine Wave 2B-2c, of 2026-12-03, was built the same way, from the owner's instruction
in the orchestration prompt of that day; there is no separate brief file. It gives a
talking head registered by an `[[art]]` row of category `heads` optional fidget counts,
answering SPEC-010 Decision D-29. The bound of 15 and the fidget file naming are taken
from SPEC-006 section 3.11 (an implementing-side default, Decision D-71). Its tests use
synthetic manifests, layers, head art, programs and speech only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-024a | 8 | `good_fidgets`, `neutral_fidgets` and `bad_fidgets` on an `[[art]]` row of category `heads`, 0 to 15 and 0 when absent, drawn and named as a listed head's (section 2.4.1), and vectors F1 to F12 (section 9.8) | D-70 to D-73 |
| SPEC-010 | 2, Decision D-29's row only | D-29 now points at SPEC-024a section 2.4.1; a row without the keys keeps counts of 0 | SPEC-024a D-70 |

Engine Wave 2B-3, of 2026-12-15, was built the same way, from the owner's brief
`docs/seamless-overland-edges.md`, taking the brief's stated defaults. The brief was
written on the owner's side and checked before use: it holds no source path, no
40-character hash and no code listing. Its tests use synthetic layers, maps and
programs only (`tests/fixtures/seamless/`).

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-025 | 1 (new) | `[[seamless_edges]]` rows, sides and displacement, the seamless crossing from an exit grid, arrival and snapping, the parsed-map cache, map-count headroom and known limits, and the platform's camera continuity, prefetch trigger and border skirt (section 8) | D-1 to D-22 |
| SPEC-013, SPEC-024a | one cross-reference line each | Point at SPEC-025; no rule changes | none |

Engine Wave 2B-4, of 2026-12-15, was built the same way, from the owner's instruction
in the engine chat on the converter's beta plan: a script word that opens the character
editor as a modal screen, the program waiting as for `mod_reader_open`. There is no
separate brief file. Its tests use synthetic sheets, programs and maps only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-024a | 9 | Word `0x830B` `mod_character_editor(mode)`: modes, wait, refusals, result and determinism (section 7.6); the refused runs become `0x830C..=0x831F` and `0x8323..=0x83FF` | D-74 to D-79 |
| SPEC-020 | 8 | Section 2.10.7: the shell opens the new game's editor screen over the world for the request | D-59 |

Engine Wave 2B-5, of 2026-12-16, was built the same way, from the owner's brief "a
replay command that lets the autoplay agent fight", drafted on the converter side for
its played scenarios. The brief was checked before use: it holds no source path, no
40-character hash and no code listing. Its tests use the synthetic campaign maps only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-021 | 5 | Section 3.13: the replay's `bot` command `{"op": "fight"}`, its results, timed logs, checkpoint rows and the report's `fights` rows | D-51 to D-56 |

Its addendum of the same day, "brief addendum 1: the fight command attacks only
hostiles", came from a mod scenario where the bot killed a hostage once the hostiles
were dead. It was checked the same way and is built into the same section.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-021 | 6 | Section 3.13: the bot attacks only critters hostile to the player, asks to end combat when none is left, and `won` reads hostility the same way | D-57, D-58 (D-55's reading of a hostile replaced) |

Engine Wave 2B-6, of 2026-12-20, was built from the owner's parity plan for the
converted Fallout 3 and New Vegas worlds (its engine list: voice for mods,
`PlaySound3D`, the karma display, and save and load in story runs). The plan was
checked before use: it holds no source path, no 40-character hash and no code listing.
The implementing side turned its items into the rules below and recorded each choice
as a decision. Its tests use synthetic fixtures only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-010 | 3 | Section 7: speech without a talking head and voiced barks from mod layers only, and effects positioned at an object | D-30 to D-38 |
| SPEC-024a | 10 | Section 7.7: words `0x830C` `mod_speak`, `0x830D` `mod_play_sfx_at` and `0x830E` `mod_add_karma` | D-80 to D-85 |
| SPEC-021 | 7 | Section 3.14: the replay's `save` and `load` records, `--replay-saves` and the report's `saves` rows | D-59 to D-66 |

Engine Wave 2B-7a, of 2026-12-20, was built from the owner's brief "sleeping
critters" (owner decision of 2026-12-20: non-player critters sleep, because player
perks act on them). The brief was checked before use: it holds no source path, no
40-character hash and no code listing. The choices it left to the engine chat are
recorded as decisions. Its tests use synthetic fixtures only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-024a | 11 | Section 7.8: words `0x830F` `mod_set_sleeping` and `0x8310` `mod_is_sleeping`, the sleeping state, its pose, saving and waking | D-86 to D-101 |
| SPEC-007 | R1-rev12 | Section 3.5 step 8 and section 3.11.7: a sleeping defender gives the knocked-out bonus | D-1 to D-3 |
| SPEC-009 | R1-rev5 | Section 3.20: perception, combat start and joining, waking within 8 hexes, the opening attack on a sleeper | D-1 to D-5 |
| SPEC-013 | R1-rev11 | Section 3.26: steal and clicks on a sleeper | D-14 to D-17 |
| SPEC-021 | 8 | Section 2.9: the sleepers part of the state hash; section 3.15: the replay's `check` record | D-67 to D-70 |

Engine Wave 2B-7b, of 2026-12-20, was built from the owner's brief "five
mod-scripting gaps (after Engine Wave 2B-6)", items 1 to 5. The brief was checked
before use: it holds no source path, no 40-character hash and no code listing. The
engine chat chose the word numbers and the details the brief left open, recorded as
implementing-side decisions; the three `fight` changes of item 5 were decided by the
owner on 2026-12-20 after the measurements. Its tests use synthetic fixtures only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-024a | 12 | Section 7.9: words `0x8311` `mod_request_map_update`, `0x8312` `mod_critter_heal_injury`, `0x8313` `mod_marker_set` and `0x8314` `mod_marker_clear`, and objective markers | D-102 to D-114 |
| SPEC-006 | R1-rev1 | Section 3.7: the requested map update | D-1 and D-2 |
| SPEC-014 | R1-rev15 | Section 3.47: objective markers on the automap and the world map | D-6 to D-8 |
| SPEC-018 | 7 | Section 5.10: `[[quest_log]]` rows and the Pip-Boy quest log | R20 to R28 |
| SPEC-021 | 9 | Section 2.10: the markers part of the state hash | D-71 to D-73 |
| SPEC-021 | 10 | Section 3.13: instant playback during `fight`, a stricter `won`, the team clause reading the player only | D-74 to D-76 |

Engine Wave 2B-8, of 2026-12-21, was built from the owner's brief "chained Ogg
clips and MP3 music in mods" (owner decision of 2026-12-21: the converter stays
copy-only for audio). The brief was checked before use: it holds no source path, no
40-character hash and no code listing. The MP3 decoder in `vault-formats` was written
by hand from the public descriptions of ISO/IEC 11172-3 and 13818-3, and chained Ogg
from RFC 3533; no existing decoder's source was read and no dependency was added. The
MP3 fixtures are synthetic tones computed for this project and encoded with a stock
encoder (`tests/fixtures/sound/mp3/`, with the parameters and the command in
`tests/fixtures/sound/mp3.rs`); a stock decoder was run on them as a black box, for
its output only. The chained-Ogg vectors are the existing Vorbis fixtures joined byte
for byte.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-010 | 4 | Section 8: MP3 in mod layers (decoder, lookup beside `.acm` names, safe rules); section 6.14: chained Ogg Vorbis streams | D-39 to D-56 (MP3), D-57 to D-64 (chains) |

Engine Wave 2B-9, of 2026-12-21, was built from request B of the owner's engine report
of 2026-12-21 ("make replays tell the truth"). The report was checked before use: it
holds no source path, no 40-character hash and no code listing. No dependency was added.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-021 | 11 | Section 3.16: a log line for every `bot` record's outcome and for the end of every accepted walk and talk; a hidden object is refused as a target | D-77 to D-81 |

**Which text is canonical (owner instruction, 2026-12-01).** Since the Team A/B split
ended on 2026-11-01, the specs in `specs/approved/` of this repository are the canonical
ones. A research-vault revision no longer supersedes them by arriving: it replaces a
spec here only when the owner explicitly says so and it is ingested under the rule in
`CLAUDE.md`. The sentences above that say a later research-vault revision supersedes
Team A's or the coordinator's changes describe the process before that date.

**`mod_art_fid` is `0x830A` (owner approval, 2026-12-01).** The implementing side
picked the number in Wave 2A, where the brief left it to the owner. The owner has now
confirmed it: it is contiguous with `0x8300..=0x8309` in SPEC-024a section 7.1. It is
no longer provisional, and mod tools may emit it.

Engine Wave 0 of the playthrough plan, of 2026-12-24, was built the same way, from
requests the converter project made of the engine and the owner's approval of the plan.
Each decision is `D-W0-n`. Its tests are synthetic.

| Spec | What it records | Decisions |
| --- | --- | --- |
| SPEC-005 | The figure takes the code of a weapon a script puts in the hand, and loses it when a script takes the weapon out; `get_critter_stat` 35 to 37 | D-W0-1 |
| SPEC-006 | A dismissed companion's script record goes back to its map | D-W0-2 |
| SPEC-009 | `combat_p_proc` fixed parameter 2 is sent | D-W0-3 |
| SPEC-011, SPEC-024a | Perk description numbers, Friendly Foe under Fallout 2, `money_item` | D-W0-4 to D-W0-6 |
| SPEC-013 | Skills on oneself; the loot window waits for the pickup script | D-W0-7, D-W0-8 |
| SPEC-021 | Teleport to a mod's map; the bot does not walk behind an open reader | D-W0-9, D-W0-10 |

One request was declined. It asked for a `critter_injure` flag whose only evidence was
a disassembly of the game's scripts, and that is not a source this project may use.

Playthroughs and the main screen, of 2026-12-24, were built the same way, from the
owner's request and answers in the session and the plan the owner approved. There is no
separate brief file. The tests use synthetic installs, saves and maps only.

| Spec | Revision | What it records | Decisions |
| --- | --- | --- | --- |
| SPEC-026 | 1 (new) | Playthroughs and their folders, the styles and rules a player chooses, the main screen, and the cards that play a copy of a save | D-1 to D-8 |
| SPEC-020 | 9 | A zero-argument start shows SPEC-026's main screen; the pre-boot selector and the countdown banner go (section 2.4) | D-60 |

## Research hand-off: SPEC-024b

`specs/approved/SPEC-024b-sfall-opcodes-arrays-and-hooks.md` and
`oracle/SPEC-024/` came from the research vault on 2026-10-30, by the
two-repository route above and not from Team A.

- **Sources.** The published sfall scripting documentation at tag v4.5.1
  (reference revision `S1`): the opcode list, function reference and notes, hook
  reference, arrays and compiler guides, and public script headers. The research
  side states that it did not read sfall's implementation code, and that nothing
  was checked against a running sfall (the spec's Decision D-1). A `[Must-match]`
  tag there means "as documented", except the sidecar migration rules, which
  carry the tag by owner instruction (D-32).
- **Ingestion check, 2026-10-30.** Neither the spec nor any oracle file contains
  a `src/` path or a 40-character hexadecimal string, and the spec has no code
  listing. The builder side cannot run `spec_lint.py`. The spec's checklist
  records zero errors.
- **Revision 3, ingested 2026-10-30.** It came from the research vault by the same
  route. Its sources are the `S1` documents and headers as bundled with *Fallout
  Et Tu* 2.0.3911, compiled `.int` scripts and script source from Et Tu and from
  *Restoration Project Updated* 2.4.34, and the approved specs. The research side
  states that no script text is reproduced, and that sfall's implementation code
  was still not read. This audit closes Decision D-26, and Revision 3 promotes 25
  behaviors and six hooks to tier P1.
  - **Oracle files.** It changes `README.md`, `sfall-opcodes.tsv`,
    `sfall-hooks.tsv` and `sfall-array-vectors.tsv`, and adds
    `mod-opcode-usage.tsv`, the audit's ranked results in numbers and public
    names. That table is evidence, not a test input.
  - **D-46** supersedes D-T1's operand-class narrowing: the value operands of
    `scan_array` and `set_sfall_arg` are class `A`. D-T1's ruling on `ret_class`
    stands.
  - **D-32** makes the sidecar format revision 2, and a revision 1 sidecar now
    migrates on load instead of being refused (vectors MG1 and MG2).
  - **Check.** The same grep finds nothing, and the diff has no code listing. The
    builder side cannot run `spec_lint.py`, and the spec's checklist records no
    linter run for the Revision 3 text.
- **Revision 4, ingested 2026-10-31.** It came from the research vault by the same
  route. Its sources are the `S1` documents and headers, Et Tu 2.0.3911's scripts
  and script list, the approved specs in the research vault, and the owner's
  measurements of an installed Et Tu (the owner's brief of 2026-10-31). The research
  side states that sfall's implementation code was still not read. Revision 4
  promotes 33 behaviors (35 table rows) and 16 hooks to tier P1, so
  `sfall-opcodes.tsv` holds 193 P1 rows and `sfall-hooks.tsv` holds 30 P1 hooks. It
  adds decisions D-47 to D-59, and rewords D-40 and D-41.
  - **Oracle files.** It changes `README.md`, `sfall-opcodes.tsv`,
    `sfall-hooks.tsv` and `sfall-array-vectors.tsv`. In the two tier tables only
    the `tier` column changes. `sfall-array-vectors.tsv` gains 189 rows (W1 to W30
    and H18 to H33), giving 371, and no existing row changes.
    `mod-opcode-usage.tsv` does not change.
  - **Check.** The same grep finds nothing, and the diff has no code listing. The
    word and hook tables of its new sections agree with the oracle. The builder
    side cannot run `spec_lint.py`, and the spec's checklist has no linter line
    for the Revision 4 text, although D-59 reports what the linter refuses.
  - **D-58's ingestion check, 2026-10-31.** D-58 leaves these anchors to ingestion,
    and the spec's checklist line stays unticked because the file is not edited on
    this side. `remove_wm_town_names` (SPEC-019 section 3.12.2),
    `npc_engine_level_up` (section 3.17) and `car_gas_amount` (section 3.19.1) hold.
    Three do not, and Revision 5 below records the outcome:
    - `encounter_detection`: SPEC-018 section 5.6 has no Outdoorsman check, and says
      that no encounter can be avoided, so the setting has nothing to skip.
    - `HOOK_CARTRAVEL`: arg0 is declared as 3 to 8 steps, but SPEC-019 section
      3.19.3 gives `max(1, trunc(4 / d))` for d from 1 to 10, which is 1, 2 or 4. Its
      fuel use is known only after the steps, and the hook runs before they apply.
    - `set_fo1_hit_chance`: no approved spec has a Fallout 2 hit-chance term.
      SPEC-007 section 3.5 serves both profiles, so the setting changes nothing.
  - **SPEC-024a.** Revision 4's `HOOK_ADJUSTFID` boundary, its promotions and its
    move of section 6.19 to 6.20 left SPEC-024a out of date. SPEC-024a Revision 2
    reconciles it.
- **Revision 5, 2026-10-31.** Team A wrote it on the owner's brief of 2026-10-31.
  Section 1 takes SPEC-024c's `ddraw.ini` keys into scope. `encounter_detection`,
  `set_fo1_hit_chance` and `set_car_intface_art` are stored only, until the subsystem
  each needs exists. `set_terrain_name` takes cell coordinates, `get_terrain_name`
  takes world pixels, and `HOOK_CARTRAVEL`'s arg0 is SPEC-019's step count. D-58
  records the ingestion check. No oracle file changed, so vector H26 keeps its
  synthetic arg0 of 5.
- **A linter note the hand-off discloses.** Its README says that eleven public
  names in `sfall-opcodes.tsv` also occur as identifiers in reference revision
  `R1`, so the linter flags them if pointed at that table. They are public names
  from sfall's script headers, and the spec text avoids them.
- **What stays behind the wall.** The oracle's generator stays research-side.
  Implementers work from the spec and the vectors only, and sfall's own source
  stays forbidden by `CLAUDE.md`.
- **Vectors.** They are synthetic, and they encode the spec's own rules. They
  prove the spec is self-consistent, and do not prove agreement with sfall.
- **Amended on this side.** Team A wrote Revision 2 on the owner's brief of
  2026-10-30. It approves Decision D-3 as an owner instruction, amends SPEC-017 to
  match, corrects the list of shadowed enhanced words, defines the manifest key
  and a replay flag, and separates its sidecar delete from SPEC-023's stale `.SAV`
  sweep (D-27 to D-29). No oracle file changed. Revision 3 builds on this text.
- **Prose correction, 2026-10-30.** Team A, on the owner's brief of 2026-10-30 and
  from the implementer's report in `05608f9`, aligned sections 4.1, 5.4, 6.4 and
  6.5 with `sfall-opcodes.tsv` (D-T1). No oracle file changed. Revision 3 merges
  this correction, apart from the two classes D-46 reverses.

## Research hand-off: SPEC-024c

`specs/approved/SPEC-024c-mod-premade-startmap-and-city-rules.md` and
`oracle/SPEC-024c/` came from the research vault on 2026-10-31, by the
two-repository route above and not from Team A.

- **Sources.** *Fallout Et Tu* 2.0.3911's own data, the option comments and notes it
  bundles from sfall v4.5.1, *Restoration Project Updated* 2.4.34's tables as a
  comparison, and the approved specs of both repositories. The research side states
  that sfall's implementation code was not read, and that nothing was checked against
  a running sfall or the engine.
- **A disclosure in the hand-off.** During inspection, one name search of the shipped
  `ddraw.dll` returned option names and nothing else. The spec says no rule rests on
  it and it was not repeated. The ingestion rule does not cover this, so it is
  recorded here.
- **Ingestion check, 2026-10-31.** Neither the spec nor any oracle file contains a
  `src/` path or a 40-character hexadecimal string, and neither has a code listing.
  The builder side cannot run `spec_lint.py`. The spec's checklist records zero errors.
- **Owner approval.** Decisions D-1 and D-3 are marked "Owner approved (2026-10-31)".
- **Vectors.** They are synthetic and encode the spec's own rules, except
  `table-measured.tsv`, which holds counts. The research side did not run them in the
  engine. On this side, a small reader written from SPEC-018's amended text gave the
  fixtures' expected table results, and the five sheets matched their lengths, hashes
  and words. The generator stays research-side.
- **Amendments.** SPEC-018 Revision 5, SPEC-019 Revision 4 and SPEC-024b Revision 5
  carry in every row of its section 5.
- **Not carried in.** Two rules change other text that section 5 does not list:
  SPEC-005's jumpsuit scan (section 3.8) and SPEC-019's first world-map view (section
  3.7). SPEC-024c stays their full text.

## Hash-only oracle verification

Compatibility with the original data is verified without committing it:

- The oracle tables hold SHA-256 digests (or digest prefixes) of corpus files
  and of decoded outputs: ACM samples, MVE frames, palettes, and PCM. They also
  hold counts and header fields, but no corpus pixels or text. The only decoded
  corpus audio values are short sample excerpts: `oracle/SPEC-010/acm-corpus.tsv`
  lists the first 8 and last 4 decoded samples of each ACM file, and
  `acm-wrap.tsv` the individual samples that wrap.
- `asset-audit` decodes the user's own locally installed corpus and compares
  each result with the oracle row. A match proves bit-exact behavior. The
  repository never contains the bytes being compared, only their digests.
- `--validate-dat` checks every `MASTER.DAT`/`CRITTER.DAT` member against the
  SHA-256 of the matching loose file in the same way.

## Fixtures and game data

- Everything under `tests/fixtures/` and `oracle/SPEC-*/synthetic/` was written
  for this project. None of it is original game data (see
  `tests/fixtures/README.md`).
- Original game data is supplied by each user from their own installation and
  is never committed. The local corpus path (`/corpus/`) is gitignored, and so
  are the save slots local runs write (`SAVEGAME/`), because a slot holds maps
  and state derived from the corpus. Fuzz corpora are generated locally from
  the synthetic fixtures and are not committed (see `fuzz/README.md`).

## Contributor obligations

Every contributor certifies clean-room compliance for each change; see
`CONTRIBUTING.md`.
