# SPEC-020 Phase L1 fixtures

Synthetic. Team A computed or wrote these from SPEC-020 sections 2.4 to 2.6. They hold
no game data.

- `boot-decision.tsv` (rewritten for Revision 9 by the implementing side): section 2.4's
  outcomes, which depend only on whether the settings parse.
- `switch-cases.tsv`: section 2.5's cases. `world_changed` says whether any world
  state changed, and `no` includes every hash, checkpoint and log.
- `switch-cases-rev4.tsv` (Revision 4): the preset toggle and Setup, cases S14 to S25.
- `hotkey-hints.tsv`: section 2.6's hints, in order, with their exact text.
