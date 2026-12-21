# SPEC-024a engine hook and mod script fixtures

Every file here is synthetic. The Spec-Author sub-agent (Team A) wrote or
computed each one from SPEC-024a alone. No manifest, script or table holds game
data. See SPEC-024a section 9. These vectors live here, not in `oracle/`. The one
table the engine compiles in, `hook-points.tsv`, is the exception, as the last
entry below says.

Text formats: TSV files have one header row. A `-` means "not used".

- `vault-mod.toml` (264 bytes): vector N1. A tiny manifest whose global script
  registers its own hook.
- `vault-mod-row.toml`: vector N2. The same mod, with a `[[hooks]]` row that
  attaches the same procedure. Its result equals N1's.
- `gl_cheapap.int.hex` (250 bytes, as `OFFSET: bytes` lines of 16 bytes, the form
  of `tests/fixtures/vm/program.int.hex`): a complete SPEC-004 program. `start`
  registers procedure `ap_cost` on `HOOK_CALCAPCOST`, and `ap_cost` sets ret0 to
  the `ap_cost` setting. SPEC-024a section 9.1 walks it line by line.
- `hook-order.tsv`: vectors O1 to O11 of section 9.2, one row per member's turn,
  for two mods and one sfall script on one hook point.
- `hook-order-rev4.tsv` (Revision 2): vectors O12 to O15 of section 9.2, on points
  SPEC-024b Revision 4 added, with a `hook` column and no arg3 columns.
- `mod-words.tsv`: the words of section 7.3, with the `pops` and `push` columns
  the stack model reads and the operand classes of SPEC-024b section 4.1. Revision 5
  (written by the implementing side on the owner's decisions of 2026-11-27) adds
  the eleventh row, `0x830A` `mod_art_fid`. Revision 7 (implementing side, on the
  owner's brief of 2026-12-01) adds the rows `0x8320` to `0x8322`, the reader words.
  Revision 12 (implementing side, on the owner's brief "five mod-scripting gaps" of
  2026-12-20) adds the rows `0x8311` to `0x8314`: the map-update, heal-injury and
  objective-marker words.
- `reader.rs` (Revision 7): the synthetic reader data of section 9.7, compiled as
  `vault_fixtures::reader`: the two message files, a terminal and a document
  definition, a manifest builder and a small opening script.
- `hook-points.tsv` is now `oracle/SPEC-024/hook-points.tsv`, because `vault-formats`
  compiles it in and a crate should not read a test directory. Team A wrote it the
  same way as the files here, and its bytes did not change in the move. It is the
  hook list of section 3 with every row of `oracle/SPEC-024/sfall-hooks.tsv`:
  whether the point fires (`yes` for the 30 tier P1 hooks of SPEC-024b Revision 4,
  else `no`), under which profiles, its types, the native result it overrides, and
  where its boundary text is.
