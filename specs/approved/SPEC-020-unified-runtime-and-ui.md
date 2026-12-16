# SPEC-020: Unified Session Runtime and Core UI Authority

**Status:** approved by the owner, 2026-10-27. Revision 1, 2026-10-27, by the coordinator at the owner's request: module paths replace file paths, two module references in the draft are corrected, and tags and a Decisions section are added. Revision 2 (Team A, 2026-11-01), on the owner's brief of the same day, adds rule 5 of section 2.1 and the gallery note in section 3. Revision 3 (Team A, 2026-11-01), on the owner's brief of the same day, adds Phase L1: sections 2.4 to 2.6. Revision 4 (Team A, 2026-11-01) adds the preset toggle, Setup and the `Hotkey hints` launcher row. Revision 5 (2026-11-01), by the implementing side as an owner instruction, on the owner's brief for Phase B, adds sections 2.7 and 2.8 and records Wave 1 to Wave 3's profiles, launcher and storage rules. See "Provenance of Revision 5". Revision 6 (2026-11-24), by the implementing side as an owner decision, on the owner's brief `docs/camera-follow-toggle.md`, adds the `Home: Center view` hint to section 2.6 and section 2.9, the camera follow controls. See "Provenance of Revision 6". Revision 7 (2026-12-01), by the implementing side as an owner decision, on the owner's brief `docs/terminal-and-note-modal.md`, adds the document and terminal reader to section 2.1's authority (rule 6) and section 2.10. See "Provenance of Revision 7". Revision 8 (2026-12-15), by the implementing side as an owner instruction, adds section 2.10.7, the character editor a script opens (SPEC-024a Revision 9).

**Provenance:** drafted by the project owner on 2026-10-27 as the contract for Wave 1. Revised the same day by the coordinator. Source categories:

- the owner's draft and brief;
- the project's approved specifications and `AGENTS.md`;
- the names of the workspace's own crates and modules (not their behavior).

No decompilation, disassembly or re-implementation source was consulted, and no game asset was read (`PROVENANCE.md`). This is an architecture specification: it fixes where state and logic live, and it changes no game rule that SPEC-001 to SPEC-019 define.

**Provenance of Revision 5.** The owner ended the Team A/B split on 2026-11-01, and this revision is an owner instruction, on the owner's brief for Phase B of that date. The implementing side wrote it, after reading the engine's code, so where an earlier revision says Team A read no engine code, that does not hold for this one. It states what the code does and invents no behavior. Its sources are the owner's brief, `docs/wave-2-brief.md`, `docs/wave-3-brief.md`, this spec, SPEC-014, SPEC-023 and SPEC-024b, and the engine's own code. No decompilation, disassembly or re-implementation source was used, and no game asset was read. Its changes are decisions D-37 to D-43.

**Provenance of Revision 6.** An owner decision of 2026-11-24, on the owner's brief `docs/camera-follow-toggle.md` (a camera follow setting), with the owner's answers to that brief's open questions 1, 2, 6 and 7 and the owner's scope for this revision. There is no Team A/B split. The implementing side wrote it, after reading the engine's code. Its sources are that brief, this spec, SPEC-014 and the engine's own code. No decompilation, disassembly or re-implementation source was used, and no game asset was read. The brief's `camera` replay record, its F9 place-camera action and its `--replay-frames` and `--replay-frame-every` options are deferred by the owner and are not part of this revision. Its changes are decisions D-44 to D-49.

**Provenance of Revision 7.** An owner decision of 2026-12-01, on the owner's brief `docs/terminal-and-note-modal.md` (a data-driven document and terminal reader), with every recommended answer of its section 8 taken. There is no Team A/B split. The implementing side wrote it, after building the reader in the engine. Its sources are that brief, this spec, SPEC-024a Revision 7 (which holds the reader's data, words and rules) and the engine's own code. No decompilation, disassembly or re-implementation source was used, and no game asset was read. Its changes are decisions D-50 to D-55. Section 2.10.6, the platform's drawing and input routing, is left for the platform's implementer to fill.

## 1. Goal & Scope

Consolidate the split execution paths in `vault_platform::game`, `vault_platform::preview` and `vault_platform::map_preview`. Eliminate the duplicated modal state and hit-test logic between `vault_core::ui` and `vault_platform::map_preview`. All changes are clean-room architectural refactors governed by `PROVENANCE.md` and `AGENTS.md`.

**Notation.** Modules are named by their Rust paths: `vault_core::ui::flow` is the `flow` module of the `vault-core` crate. Crate names keep their hyphens in prose. The game edition is `vault_core::GameProfile`, with the variants `Fallout1` and `Fallout2`.

**Compatibility tags.** Every rule carries one tag. In this specification they compare the engine with **its own behavior before the refactor**, not with the original game.

- `[Must-match]`: what a player, a replay or a snapshot can observe stays exactly as it was before the refactor.
- `[May-improve]`: a place where the paths disagree today. The refactor may settle it on the `vault-core` side, but only as section 3.4 allows.
- `[Safe rule]`: how the unified code handles a state or input that one path does not expect. It refuses or clamps; it never panics or reads out of bounds.

**Phase L1 (Revision 3).** Sections 2.4 to 2.6 add three pre-multiplayer conveniences: a boot selector, a warm switch between editions, and hotkey toasts. They add new behavior, so in those three sections the tags compare an implementation with **this text**, not with the engine before the refactor. A `[Must-match]` there must be reproduced exactly. SPEC-014's main menu does not change: each of the three happens outside it. `[Must-match]` Sections 2.7 and 2.8 (Revision 5), section 2.9 (Revision 6) and section 2.10 (Revision 7) are tagged in the same way.

## 2. Architectural Invariants

### 2.1 Single UI state and hit-test authority (`vault_core::ui`)

1. These modules own modal state transitions, button hit-testing, and widescreen-aware layout rectangles: `vault_core::ui::flow`, `vault_core::ui::inventory` (inventory, loot, use-on and the barter window), `vault_core::ui::character`, `vault_core::ui::pipboy`, `vault_core::ui::saveload`, `vault_core::ui::options`, `vault_core::ui::called`, `vault_core::ui::talk` and `vault_core::ui::fallout2`. Barter's trade rules stay in `vault_core::barter`; only its window state and hit-testing are in `vault_core::ui::inventory` (Decision D-2). `[Must-match]`
2. The other `vault_core::ui` modules (`automap`, `bar`, `cursor`, `editor`, `endgame` and `sheet`) are under the same authority (Decision D-5). `[Must-match]`
3. Platform adapters in `vault-platform` keep no shadow copies of inventory lists, barter tables, Pip-Boy tabs, or character-sheet edits. They read that state from `vault_core::ui`, and send input to it. `[Must-match]`
4. An adapter that receives an input the current modal state does not accept passes it to `vault_core::ui` unchanged, and acts only on the returned result. It never guesses the outcome locally. `[Safe rule]`
5. The loot window's rectangles, under both editions, are hit-tested in `vault_core::ui::inventory`, from SPEC-019 section 3.7 and SPEC-013 section 3.16. An adapter draws from them and keeps no copy. `[Must-match]`
6. **The reader (Revision 7).** `vault_core::ui::reader` is under the same authority: it owns the document and terminal reader's state, phases, text grid, input rules and results (section 2.10). The open reader lives in the host (`WorldHost::open_reader`), as SPEC-024b's message box does. An adapter draws the reader's grid, maps a pointer press to a grid cell, and sends every key and press to `WorldHost::reader_input`; it keeps no copy of the reader's state and never decides a result. `[Must-match]`

### 2.2 Unified world and viewport stepping

1. Simulation stepping, camera clamping, HUD bar layout, roof X-ray state and touch-bar routing share a single code path for both editions, parameterized by `GameProfile`. The modules are:
   - camera: `vault_platform::map_preview::camera` (Decision D-3);
   - HUD bar layout: `vault_platform::map_preview::hud`;
   - touch-bar routing: `vault_platform::map_preview::touchbar`;
   - the Fallout 1 and Fallout 2 world views: `vault_platform::map_preview::world` and `vault_platform::map_preview::world2` (Decision D-4).

   `[Must-match]`
2. The scripted camera commands and the roam region stay in `vault_core::camera`. The single viewport path reads the roam region from there and does not compute its own. `[Must-match]`
3. Code that differs by edition branches on `GameProfile` in one place. It does not use separate copies of the stepping or layout code. A profile value that a code path does not handle is refused with an error at session start, never handled by a default branch. `[Safe rule]`

### 2.3 Single platform session façade (`vault-platform`)

1. `vault_platform::game`, `vault_platform::preview` and `vault_platform::map_preview` all route through a single `SessionRuntime` pipeline. A session started from the launcher (`vault_platform::launcher`), from command-line flags (`vault_platform` `main`), or from replay tests (`vault_platform::replay`) runs the same simulation, UI and rendering code. `[Must-match]`
2. Each entry point differs only in how it builds the session's configuration and inputs. After that, it runs the same steps in the same order. `[Must-match]`

### 2.4 Zero-argument start and the boot selector

**Zero-argument start.** A desktop start with none of `--game-profile`, `--profile` (Revision 5), `--launcher`, `--game`, `--preview-*`, `--play-movie`, `--smoke-test`, `--replay-inputs`, `--master-dat`, `--critter-dat` or `--corpus-dir`. Display flags, such as `--scaling` or `--preset`, do not stop it from being one. There is no `--edition` flag: `--game-profile` is that flag (Decision D-11). `[Must-match]`

**Discovery.** For each of the two editions, the engine looks at its paths in `vault-engine.toml`, then at the existing default install locations, and validates what it finds as it does today: only directory tables are read, and a folder counts for an edition only when its `MASTER.DAT` opens in that edition's archive format. Writing a new `vault-engine.toml` stays as it is. `[Must-match]`

**Mod layers.** The enabled layers of the `mod_list` of the profile each edition runs under (section 2.7, Revision 5) are counted, and the selector shows the count. Discovery lists layers with `find_layers` (SPEC-023 section 3.12) but never enables or mounts one. `[Safe rule]`

**What happens.** `[Must-match]`, in this order; `tests/fixtures/spec020/boot-decision.tsv` holds every combination:

| Condition | Result |
| --- | --- |
| `vault-engine.toml` does not parse | The launcher, as today |
| Neither edition found | The launcher, as today |
| One edition found | That edition boots at once, as today, with no selector and no banner |
| Both found, and `last_played` names one of them | The countdown banner |
| Both found, and `last_played` is absent or anything else | The selector, which waits with no timeout |

**Selector.** A pre-boot screen, not a game screen. It uses the launcher's font and palette and no game art, in the same 640-by-480 frame, so it works before any game data is mounted. `[Must-match]`

- Its title is exactly `Found Fallout 1 and Fallout 2. Pick one.` Over a running session it reads `Switch game. Unsaved progress is lost.` instead. `[Must-match]`
- It has two rows, `1  Fallout 1` and `2  Fallout 2`, each with its enabled-mod count when above 0. A row whose edition was not found is disabled, and says `not found`. `[Must-match]`
- `1` or `2`, or a click on a row, chooses that row at once. Up, Down, Left and Right move the highlight, and Enter chooses it. A pointer over a row highlights it. `[Must-match]`
- The highlight starts on `last_played`, else on the `game` setting, else on Fallout 1. `[Safe rule]`
- **Preset (Revision 4).** A row below the editions reads `P  Preset: Vanilla` or `P  Preset: Enhanced`, starting on the preset the next boot would have. `P`, or a click on the row, toggles it. A toggle is held by the selector, and takes effect only when an edition is chosen: it then wins over the settings file, manifests and `--preset` for that boot, and sets `preset` in the same commit as `game` and `last_played`. With no toggle, `preset` is not written. At a later start the usual order applies, so a manifest's `[enhanced]` key can win again. `[Must-match]`
- **Setup (Revision 4).** A row reads `S  Setup`. `S`, `Tab`, or a click on the row opens the launcher on its `Paths & Mods` pill, with the highlighted edition in its Game row. That pill is where a mod stack is chosen. Each profile has its own load order (section 2.7, Decision D-37, which replaces D-31), and the launcher's Game row and sidebar change the profile. `[Must-match]`
- **The launcher from Setup (Revision 4).** Its Quit button reads `Back`, and returns to the selector, which runs discovery again. Save works as it does today. Play counts as a choice, and also sets `last_played`. Over a session, the session stays stopped as section 2.5 says, Save leaves it alone, and Play goes through section 2.5's switch. `[Must-match]`
- Esc, and a closed window, end the process when no session is running. F11, Alt+Enter and Alt+S work as in the launcher. `[Safe rule]`
- Choosing an edition sets `game` and `last_played` in one commit (SPEC-023 section 3.10), then boots it through the same path as the launcher's Play. A failed boot opens the launcher, showing why, as Play does today. `[Must-match]`

**Countdown banner.** A pre-boot screen in the same style. `[Must-match]`

- It reads `Starting Fallout 2 in 3. Press any key to switch.`, with the edition's name and the seconds left, 3, 2 then 1.
- 3000 milliseconds of shell time after its first frame, the edition boots. It writes nothing, because `last_played` already holds that edition.
- A key press or a mouse button stops the countdown and opens the selector. Pointer movement, a lone modifier key and the shell keys F11, Alt+Enter and Alt+S do not.

**Outside the game.** The selector and the banner run before a session exists. They run no simulation, use the wall clock only for the banner, and write nothing to a `--record-inputs` log, which starts when the game does, as it does after the launcher. No replay, smoke test or gallery capture ever shows them. `[Must-match]`

**After the choice.** The session runs SPEC-014 section 3.1, or SPEC-019 section 3.2, from its first step. Nothing is added to the splash, the movies or the main menu. `[Must-match]`

### 2.5 `Alt+L`: the warm switch

**The key.** Alt+L is a shell key, like Alt+S, under both presets and both editions, on every screen of an interactive desktop session. The game never receives it, and it is not logged. It is caught at the next step boundary, so a step always finishes first. `[Must-match]`

**Opening.** It opens the selector of section 2.4 over the session. While the selector is open, no headless step runs, no input record is written, the frame clock stops, and audio pauses. So a session that opens the selector and cancels gives the same log, checkpoint stream and state as one that never opened it. `[Must-match]`

**Closing without a switch.** Esc, Alt+L, or choosing the edition already running with the preset it is running closes the selector, and the session resumes at the same step. A toggle not chosen is forgotten. `[Must-match]`

**Switching.** Choosing the other edition, or the running edition under the other preset (Revision 4): `[Must-match]`

1. **Validate first.** The chosen edition's install is validated, as discovery does, and then its profile's `sfall` and mod stack (Revision 5). Nothing is changed and no mount outlives the check. A failure shows its reason on that row, and the running session stays untouched.
2. **Tear down.** The running `SessionRuntime` ends, as at quit: audio stops, a `--record-inputs` log ends, and pending settings commit. The world, its VM programs, the hook registry, mod sessions, and every cache of decoded assets go with it, and the `Vfs` mount is dropped. Nothing is saved, so unsaved progress is lost, as the selector's title says.
3. **Boot.** A new `SessionRuntime` is built from a zero-argument start's configuration for that edition, with `game` and `last_played` set. Only the window and the renderer's device carry over, and the OS process does not restart. The new session builds its own `StorageBackend`, because a save root belongs to a profile and two profiles do not share one (Revision 5, Decision D-41, SPEC-023 section 3.15).

**Flags.** Command-line flags do not carry over, except display flags. A toggled preset wins over a carried `--preset`. So a session started with `--sfall` or `--master-dat` does not pass them to the other edition: its settings file and manifests decide. `[Safe rule]`

**A clean boot.** No state crosses the switch: a warm-booted session behaves as a cold start of that edition with the same settings. `[Must-match]`

**Where it does nothing.** A session whose `Vfs` came from memory (SPEC-023 section 3.15) has no discovery, so Alt+L writes one diagnostic. In a replay, a smoke test or a gallery capture there is no shell key. `[Safe rule]`

`tests/fixtures/spec020/switch-cases.tsv` and `switch-cases-rev4.tsv` list each case.

### 2.6 Hotkey toasts

**What they are.** Short hints that teach the controls, one at a time, near the top of the window, in an amber plate like the HUD messages of the enhanced preset. They show under both presets and both editions. `[Must-match]`

| Order | Text | Shown when |
| ---: | --- | --- |
| 1 | `F1: Help` | Always |
| 2 | `I: Inventory` | Always |
| 3 | `S: Skilldex` | Always |
| 4 | `P: Pip-Boy` | Always |
| 5 | `Z: Wait (Pip-Boy clock)` | Always |
| 6 | `F9: Debugger` | Always |
| 7 | `Home: Center view` | The session's `camera_follow` is `off` (Revision 6) |
| 8 | `Alt+L: Switch game` | Both editions found |

The texts are exact, and are engine strings, not `.msg` entries. No key's action changes (SPEC-014 section 3.19). `[Must-match]`

**The conditional rows (Revision 6).** Rows 7 and 8 are each shown only under their own condition, independently, and a session's list is the rows whose conditions hold, in the table's order. `Alt+L: Switch game` is therefore always the last row a session shows. `camera_follow` is `off` only under the Enhanced preset (section 2.9), so row 7 never shows under Vanilla. Row 7's condition is read when the row comes up. If the mode leaves `off` (by Alt+C) while row 7 waits for its turn or shows, the row is passed over as if it had shown, and the list goes on. Home ends row 7 as any shown hint's key ends it. `[Must-match]`

**Timing.** `[Safe rule]` for each number.

- The first hint shows 2 seconds after the map screen first appears in a session. Each stays 4 seconds, dissolves over 0.5 seconds as a HUD message does, and is followed by a 1-second gap.
- The timer is shell time, and it stops during combat, dialogue, any window over the map, a movie, and while the F9 panel is open. Hints never show on the main menu or any other screen.
- Pressing the shown hint's key ends that hint at once. A HUD message hides the hint until it has gone.

**The setting.** `hotkey_hints` in `vault-engine.toml` is `once`, the default, `always` or `off`. With `once`, finishing the list sets it to `off`, in one commit. A failed commit is a diagnostic. `[Safe rule]`

**With no settings file (Revision 4).** When no `vault-engine.toml` exists, finishing the list makes no commit, creates no file and writes no diagnostic. The value `off` stays in memory for the process, across a warm switch, and the next commit of the settings writes it. `[Safe rule]`

**Launcher row (Revision 4).** The `Audio & Input` pill (Revision 5, Decision D-40) holds a `Hotkey hints` row, under both presets, which steps through `Once`, `Always` and `Off`. Save writes it like any row. Setting `Once` after `Off` shows the list again at the next map. `[Must-match]`

**Determinism.** `[Must-match]`

- A toast is shell state. It is never world state, so `WorldState::state_hash`, `combat_hash`, the checkpoint stream, saves, the message monitor and the RNG do not change.
- It is drawn by the shell after the frame is composed, so it is not in the frame that an F12 screenshot or a digest reads.
- It writes no input record.
- It never shows in a replay, a smoke test or a gallery capture, so every replay digest and gallery image stays as it is.

### 2.7 Profiles and the launcher (Revision 5)

**What a profile is.** A profile is a named set of settings that one edition runs under. Each edition has its own, named `fallout1` and `fallout2`. A custom profile is any other table `[profiles.<name>]`, with `edition` naming the edition it belongs to. The `profile` key names the custom profile its edition runs under, and the other edition keeps its own. SPEC-023 section 3.10 gives the keys. `[Must-match]`

**What it scopes.** `[Must-match]`

- `sfall` (SPEC-024b section 3.1);
- `mod_list`, its own load order, so one edition's mod stack never reaches the other's;
- `install_dir`: the folder its data is found in, by name. When that folder holds the edition's data, it wins over the edition's paths at a launch;
- `secondary_dat_dirs`: linked data, below;
- its Enhanced settings, which win over the top-level keys when it runs;
- its save root (SPEC-023 section 2.4).

A custom profile inherits nothing from its edition but the path keys, which it shares until it has an `install_dir`. Discovery (section 2.4) reads the edition's path keys only, and not `install_dir`.

**`--profile NAME`.** It runs that profile for this one start, in a copy, and writes nothing to the settings. It conflicts with `--replay-inputs` and `--game-profile`, and a start that has it is not a zero-argument start. With `--game` the game starts. A name the settings do not have opens the launcher, saying so. `[Must-match]`

**The built-in `ettu` profile.** `[Must-match]`

- It is a custom profile named `ettu`, with `edition = "fallout2"`. Nothing else about it is built in.
- The launcher adds it when it opens, unless the settings already hold it, so its card is always there, titled `Fallout: Et Tu`. Saving from the launcher writes its table. Until then the settings do not have it, so `--profile ettu` opens the launcher with the message above.
- The installed desktop entry's `Launch Et Tu` action is `--profile ettu --game`.

**Auto-Detect.** It looks at names only, in any case: `master.dat`, `critter.dat`, `data`, `mods`, `ddraw.ini`, and `fallout1in2` or `fallout1in2.dat` in the folder or in its `mods`. It opens no mod, no `ddraw.ini`, and no `sfall.dat`, `ddraw.dll` or `f2_res.*`. The two databases' directory tables say which edition the folder holds. `[Must-match]`

- `fallout1in2` makes the folder Et Tu's: the `ettu` card becomes active, and the newest remembered Fallout 1 folder holding both databases, other than the folder itself, goes in `secondary_dat_dirs`. If there is none the notes say so, and nothing is linked.
- Under Fallout 2, `sfall` follows `ddraw.ini` standing there.
- A `mods` folder joins the load order as one layer.

**Linked data.** Each folder of `secondary_dat_dirs` has its Fallout 1 databases mounted beneath the running game's own data and beneath its mod layers, in the order listed. A read that the game's own data answers never reaches them, so nothing linked overrides the running game: a member of the linked data serves only a path the game's own data lacks. A bounded read of a file that is there but too large is an answer, and does not fall through. A listing shows each path once. The linked mount counts no mod layer. A linked folder that holds no Fallout 1 data stops the start with an error naming the folder, because the game would otherwise run with data missing. `[Must-match]`

**The launcher's pills.** Its window is the Studio, titled `Vault Engine Studio`. The sidebar shows one card per profile, the two editions first, each with its own `Play`, `Autoplay Test` and `Resume Last Save`. The pane has four pills, in this order: `[Must-match]`

| Pill | Shows |
| --- | --- |
| `Paths & Mods` | The Game data and Mods tabs of earlier revisions, together |
| `Enhanced & Visuals` | The presets, and the display and Enhanced rows |
| `Audio & Input` | Audio, Touch UI and `Hotkey hints` |
| `Debug & Replays` | The debug overlay row |

Where earlier text names the Game data, Mods or Display & audio tab, it means these. The bottom bar holds Save, Play, `Launch with Debug` and Quit, which reads `Back` from Setup.

### 2.8 In-game Enhanced options (Revision 5)

Under the `enhanced` preset with its presentation on, the options menu page gains one button below its plate, and `H` presses it. Both open the Enhanced window. `E` stays Exit Game: SPEC-014 section 3.17's keys keep their meaning, so this window takes the next letter of the word. Under Vanilla the button is not drawn and neither it nor `H` takes input, so SPEC-014's windows are as they were. `[Must-match]`

A click in the window applies at once to the session, and its clicks are logged input, as a preferences change is. The Vanilla or Enhanced rules cannot change there: that row only names what the next launch runs. Save writes the active profile's table of `vault-engine.toml` and nothing else. A headless or replay session writes nothing, and a file whose active profile is another game's is refused. `[Safe rule]`

**Camera rows (Revision 6).** The window's rows are, top to bottom: `Viewport`, `Default zoom`, `Smooth camera`, `Camera follow`, `Recentre margin`, `Roof peek`, `Interface scale`, `Game speed`, `Tactical overlay` and `Game rules`. The two camera rows are section 2.9's, and they act in the fixed view as in the unlocked one. `[Must-match]`

### 2.9 Camera follow controls (Revision 6)

**The setting.** `camera_follow` says how the view follows the player under the Enhanced preset: `off`, `step` or `smooth`. `camera_recenter_margin` is the `off` mode's margin, in view pixels at zoom 1, where 0 turns it off. A configuration that names neither gets `off` and 96. The Vanilla preset always uses `step`, and it cannot be set there. What the three modes and the margin do to the view is the brief's, `docs/camera-follow-toggle.md`, sections 3.1 and 3.2, and is not restated here. `[Must-match]`

**Launcher rows.** The `Enhanced & Visuals` pill's Enhanced rows gain two, after `Smooth camera`, and they show with those rows only, under the Enhanced preset. `[Must-match]`

| Row | Steps through | Writes |
| --- | --- | --- |
| `Camera follow` | `Off`, `Step`, `Smooth`, then `Off` again; backwards the other way | `camera_follow` |
| `Recentre margin` | 0 (shown `Off`), 48, 96, 144 and 192, wrapping; a click on its track takes the stop under it | `camera_recenter_margin` |

A value from the file between two stops moves from the nearest one. Both rows write the active profile's table, as the other Enhanced rows do. `[Safe rule]`

**`Alt+C`.** Under the Enhanced preset only, Alt+C is a shell key, as Alt+V and Alt+F are. It sets `camera_follow` to `smooth` from `off`, and to `off` from `smooth` or `step` (`step` is reached only from the settings). The change applies to the running session at once, is logged as an `enhanced` record as Alt+V's change is (never as a key), and the HUD names the new mode, as Alt+F does for the game speed. While the selector is open over a session, Alt+C does nothing (Decision D-21). Under Vanilla, its touch camera included, Alt+C is not the shell's and reaches the game exactly as it did before this revision. `[Must-match]`

**Home.** Home stays the recentre key under both presets (SPEC-014 section 3.29). The launcher's `KEYS IN PLAY` table names it, with Alt+C. `[Must-match]`

**`--camera-follow off|step|smooth`.** It wins over the settings, the manifests and the launcher for that start, under the Enhanced preset. Any other value is a usage error, as for the other value flags. Under Vanilla a value other than `step` is refused with a diagnostic and ignored, and `step` applies. The Vanilla touch camera keeps its own follow. Like `--viewport` and `--zoom`, the launcher shows the flag as its choice, Play drops it, and a warm switch keeps it. `[Safe rule]`

**Determinism.** None of these changes `state_hash`, `combat_hash`, the checkpoint stream or the RNG. A log whose `enhanced` records name no `camera_follow` replays as before. The gallery films with the legacy `smooth`, so its images keep their bytes. `[Must-match]`

### 2.10 Document and terminal reader (Revision 7)

SPEC-024a section 2.6 defines the reader's data, its words, its layout and its results; this section says where its state lives and how a shell drives it. In this section `[Must-match]` compares an implementation with this text and SPEC-024a's vectors.

#### 2.10.1 State

`vault_core::ui::reader::ReaderState` is the open reader. `[Must-match]`

| Field | Meaning |
| --- | --- |
| `id` | The registered reader id |
| `kind` | `ReaderKind::Document` or `ReaderKind::Terminal` |
| `style` | `ReaderStyle::Paper` or `ReaderStyle::Terminal`: how the shell draws the grid, never how text is laid out |
| `grid` | `TextGrid`: 64 columns by 24 rows of bytes, always the current screen |
| `page`, `pages` | The page shown, from 0, and the page count of a document or a terminal entry's page |
| `menu` | The terminal menu shown: `""` the top menu, else a menu entry's id |
| `selected` | The selected row among the shown entries, or among the lock screen's two choices |
| `password` | The typed password, at most 16 bytes |
| `phase` | `ReaderPhase::Locked`, `Password`, `Menu`, `Page` or `LockedOut` |

`selected_row()` is the grid row a shell highlights (none on a page or with every entry hidden), `indicator_columns()` the page indicator's columns on row 23, and `copy_offered()` whether `[C]` shows. `reader::open(&ReaderData, &WorldState)` and `reader::input(&mut ReaderState, ReaderKey, &mut WorldState)` are the pure state machine; the host wraps them. `[Must-match]`

#### 2.10.2 Phases

A document opens on `Page`. A terminal opens on `LockedOut` when its attempts are spent, else on `Menu` when its `unlocked_gvar` is 1, else on `Locked` with a skill lock, else on `Password` with a password, else on `Menu` (SPEC-024a section 2.6.5 item 4). `Locked` goes to `Password` or `Menu` on a success, and to `LockedOut` when the attempts run out; `Password` likewise; `Menu` and `Page` go back and forth on an entry's `page` action and Enter or Esc. `[Must-match]`

#### 2.10.3 Input

`ReaderKey` is the input: `Up`, `Down`, `Left`, `Right`, `PageUp`, `PageDown`, `Enter`, `Escape`, `Backspace`, `Digit(1..=9)`, `Char(byte)`, and `Click { column, row, button }` with `ReaderButton::Left` or `Right`. The shell maps keys, and maps a pointer press to the grid cell under it; touch taps arrive as the pointer records they become. `WorldHost::reader_input(key)` returns `ReaderOutcome`: `Ignored` (swallowed while modal, rule 4 of section 2.1), `Changed`, `Chose`, or `Closed { result, chose }`. `[Must-match]`

#### 2.10.4 Results and the program

When `reader_input` returns `Closed`, the reader is gone, `mod_reader_last` has the last entry acted on, and the program that opened it has its result on its stack and goes on, as a closed message box's program does (SPEC-024b section 4.11). `ReaderOutcome::sound()` is true for each choice, and the shell then plays `ib1p1xx1` (SPEC-024a Decision D-55). `[Must-match]`

#### 2.10.5 Determinism

The reader is UI state: never saved, outside `state_hash`, `combat_hash`, the checkpoint stream and the RNG except for the lock's skill check, which draws from the world's generator at the choice step. Its input comes from the logged key and pointer records, so a replay gives the same screens and results with no new record kind. While it is open the world does not advance, a combat turn does not advance, and the game's own hotkeys do nothing. Pagination never depends on the window, `ui_scale` or the text scale. A session without readers is unchanged. `[Must-match]`

#### 2.10.6 Drawing and input routing (platform)

1. **Frame.** An open reader is a full-screen modal window, drawn over the 640 by 480 interface frame in place of whatever screen is in front. Drawing reads only `WorldHost::open_reader()`: its grid, `style`, `phase` and `selected_row()`. The shell keeps no copy of reader state. `[Must-match]`
2. **Styles.** `paper` fills the frame with a plain panel and draws font 101, falling back to the terminal font. `terminal` fills the frame with black and draws a one-colour font, the lowest loaded `.fon`, falling back to font 101; an antialiased font in this style draws coverage of 4 or more in the one ink colour. `selected_row()` is drawn as a 64-cell band behind its text. A byte with no glyph draws as the font's space. `[Safe rule]` The colours are the palette's nearest entries to fixed targets, outside index 0 and the cycling range: paper has panel (208, 192, 152), ink (40, 32, 24) and band (160, 136, 96); terminal has panel (0, 0, 0), ink (0, 224, 0) and band (0, 88, 0). `[May-improve]`
3. **Cells.** Every cell has the same size: the font's widest advance over bytes `0x20` to `0x7E` plus its letter spacing, by its height plus 2, cut to the frame's share of 10 by 20 pixels. A glyph is cut to its cell, centred in the cell's width and aligned to the bottom of the font height. With no font the cell is 8 by 12. The grid of 64 by 24 cells is centred in the frame. `[Safe rule]`
4. **`reader_text_scale`.** The setting accepts 1 or 2 (default 1). Each cell and glyph pixel becomes an s-by-s block when 64 by 24 cells at that scale fit the 640 by 480 frame; otherwise the scale used is 1. It never changes the grid or the pagination. `[Safe rule]` At scale 2 a cell may be at most 5 by 10 pixels, so with a font whose cell is larger the scale used is 1 (Decision D-56).
5. **Enhanced unlocked view.** The same 640 by 480 frame, framed by the bezel as the Pip-Boy is. The shell scales the frame to the window, so the grid and the pixel-to-cell map are the same as in the classic view. `[Safe rule]`
6. **Keys.** Each key goes to `reader_input`. Arrows are Up, Down, Left and Right; PageUp, PageDown, Enter (and keypad Enter), Esc and Backspace are their own keys; number-row and keypad 1 to 9 are `Digit(n)`; any other printable byte is `Char(byte)` with Shift applied. In the `Password` phase every printable byte `0x20` to `0x7E`, digits included, is `Char`. In `LockedOut` a key with no mapping is sent as Escape, so any key closes. Keys reach the reader before the movie, the dialog box, the debugger and the game's hotkeys, so those hotkeys do nothing while a reader is open. `[Safe rule]` Key repeat is SPEC-014 section 3.29's engine repeat. `[Must-match]`
7. **Pointer.** A left press is mapped to the cell under it through the layout the drawing uses and sent as `Click { column, row, Left }`; a left press outside the grid is swallowed. A right press anywhere is sent as a right click on the nearest cell, which is Esc. Releases are swallowed. In the unlocked view presses route as interface pixels. Touch arrives as pointer records. `[Safe rule]`
8. **Modality.** While a reader is open the world does not step: no script runs, and game time and the combat turn do not advance. There is no map hover, press or edge scroll, the cursor is the arrow, and the autoplay agent sees input as closed. `[Must-match]`
9. **Sound.** When `outcome.sound()` is true the shell plays `ib1p1xx1` through the existing effect path, and nothing else. `[Safe rule]`
10. **Map load.** A reader asked for during a map load is drawn on the first frame composed after the load returns; a fade that is running still holds the frame. `[Safe rule]`
11. **Replay.** There is no new record kind. The `scaling` record carries `reader_text_scale` only when it is not 1, and a replay applies it; a log without it reads as 1, so every earlier log keeps its bytes. `[Must-match]`
12. **Launch.** The shell calls `check_readers()` once the campaign's globals are loaded, and an error stops the launch. `mod_list:` refuses a reader file missing from its own layer and an id registered by two layers. `[Safe rule]`

13. **Autoplay agent (added 2026-12-03, owner instruction).** While a reader is open the autoplay agent sees the reader as the screen in front, with input open, and never sees a dialog box behind it. On first seeing an opening, the object that opened the reader counts as used. If its first action falls on a terminal menu, the agent chooses one shown entry, drawn from its own seeded stream and pressed as that entry's number key; it never draws from the world's generator. After that, and on a document or a lock, password or locked-out screen, it only presses Esc until the reader closes: it never types, never takes a copy and never uses the skill, so the lock's check is never rolled. Esc goes out as the reader changes for 16 actions, then once every 8 decisions. Every action is an ordinary logged `bot` record, and a session without readers decides exactly as before. This replaces the last clause of item 8 ("the autoplay agent sees input as closed"). `[Safe rule]`

#### 2.10.7 The character editor a script opens (Revision 8)

SPEC-024a section 7.6's `mod_character_editor` opens SPEC-014 sections 3.8 to 3.11's creation-mode editor over the world. The host holds the request and the waiting program (`WorldHost::character_editor`), and gives the editor to open (`WorldHost::character_editor_start`); the shell runs the new game's editor screen on it and hands the result to `WorldHost::close_character_editor`. Owner instruction of 2026-12-15.

1. **Opening.** On the first frame that sees a request after the world step, the shell opens the editor screen. A request that goes away without the shell (a load, a map teardown) closes the screen on the next frame. `[Must-match]`
2. **Frame.** The editor is a full-screen modal window over the 640 by 480 interface frame, drawn in place of whatever screen is in front, exactly as the new game draws it, and framed by the bezel in the enhanced unlocked view as a reader is. `[Must-match]`
3. **Input.** Every key goes to the editor before the reader, the movie, the dialog box, the debugger and the game's hotkeys, as the new game's editor takes it. A left press presses its buttons and a release over a pressed button acts; a right press and its release are swallowed (as G-31 on the new game's editor). The held step buttons repeat as there. `[Must-match]`
4. **Modality.** While it is open the world does not step, there is no map hover, the cursor is the arrow, and the autoplay agent sees a screen to close: its `CloseScreen` sends Esc, which cancels. `[Must-match]`
5. **Result.** Done gives the finished sheet to the host and Cancel gives nothing; the screen closes at once. `[Must-match]`
6. **Sound.** The editor's own interface sounds play through the existing effect path. `[Safe rule]`

## 3. Verification Criteria

1. `cargo test --workspace` passes with zero regressions, including `vault_core::ui::tests` and `vault_platform::map_preview::interface_tests`. `[Must-match]`
2. The headless gallery (`vault_platform::gallery`, captured by `cargo xtask capture-gallery`) and the replay logs of `vault_platform::replay` stay bit-identical. `[Must-match]`
3. No existing test is deleted or weakened to make a criterion pass. A test may move only when it moves with the code it tests. `[Must-match]`
4. **Allowed changes in output.** A `[May-improve]` change that alters a snapshot or a replay is allowed only when both of these hold. `[May-improve]`
   - The paths disagree today, and the change keeps the behavior of the `vault-core` side, or the behavior that an approved spec states.
   - The commit names each re-recorded snapshot or log and the rule that justifies it.

   Any other change in output is a regression.

   **Gallery authorization (Revision 2).** `cargo xtask capture-gallery` may re-record a gallery image if and only if an existing gallery scene visibly changes because of the Fallout 2 loot layout (SPEC-019 section 3.7) or the cursor layer order (SPEC-014 section 3.27). The commit names each re-recorded file and which of the two causes changed it. Any other gallery change stays a regression. This note covers gallery images only: a replay digest that changes is not authorized here, and goes back to the owner (Decision D-9). `[Must-match]`

5. **Phase L1.** Every row of `tests/fixtures/spec020/boot-decision.tsv`, `switch-cases.tsv` and `switch-cases-rev4.tsv`. A warm switch from each edition to the other, then a cold start of it with the same settings and seed, give the same SPEC-021 checkpoint stream. With toasts on and off, a session gives the same `state_hash` values, replay digests and screenshots. Every test here runs headless, by driving the selector's state directly. `[Must-match]`

## 4. Decisions

Every point that the draft left open, or that it named wrongly, is resolved here.

- **D-1 (owner instruction).** Scope, the three invariants and the verification criteria are as the owner drafted them, for Wave 1.
- **D-2 (coordinator correction).** The draft listed a `barter` module under `vault_core::ui`, but no such module exists. The barter window's state and hit-testing are in `vault_core::ui::inventory`, which already holds the barter layout. The trade rules are in `vault_core::barter` (SPEC-011 §3.17-3.19). The spec names those two modules. A new `vault_core::ui::barter` module may be split out of `vault_core::ui::inventory` later, if one module still owns the barter window.
- **D-3 (coordinator correction).** The draft's bare `camera` was ambiguous: there are two camera modules.
  - `vault_platform::map_preview::camera` is the presentation camera: view center, zoom and clamping.
  - `vault_core::camera` holds the scripted camera commands and the roam region, and never changes the simulation.

  Invariant 2.2 is about viewport stepping, so it means the platform one. The core one stays where it is, as the source of the roam region (section 2.2, rule 2).
- **D-4 (coordinator default).** The draft's bare `world` names two modules too: `vault_core::world` (the simulation state) and `vault_platform::map_preview::world` (the Fallout 1 world view). Invariant 2.2 pairs it with `world2`, which exists only as `vault_platform::map_preview::world2`, so it means the platform view. `vault_core::world` is not part of this refactor.
- **D-5 (coordinator default).** The draft listed nine `vault_core::ui` modules. The six it left out (`automap`, `bar`, `cursor`, `editor`, `endgame` and `sheet`) come under the same authority, so that no platform shadow state remains for them either.
- **D-6 (coordinator default).** The draft's `gallery/` directory does not exist at the workspace root. The gallery is `vault_platform::gallery`, with its `demos` and `encode` submodules, and its output is whatever `cargo xtask capture-gallery` writes.
- **D-7 (coordinator default).** The edition parameter is the existing `vault_core::GameProfile`, re-exported from `vault-formats`. No new edition type is introduced.

- **D-8 (owner instruction, brief of 2026-11-01).** The gallery authorization of section 3, in its stated limits.
- **D-9 (Team A default).** The note does not extend to replay digests, because the brief names only the gallery. Moving the cursor to the top layer changes every frame where a sprite covered it, so a pinned digest of such a frame needs the owner's decision.
- **D-10 (Team A default).** The loot rectangles are named in section 2.1, because this spec owns where hit-testing lives.

### Phase L1 decisions (Revision 3)

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-11 | The brief's `--edition` is the existing `--game-profile`, and no new flag is added | Team A default | One flag already does this, and two names for it would drift |
| D-12 | Boot selector, 3-second banner, keyboard and mouse choice, and the exact title | Owner instruction (brief of 2026-11-01) | The brief's requirement |
| D-13 | Alt+L opens the selector and warm-boots the chosen edition, tearing down the session and `Vfs` without restarting the process | Owner instruction | The brief's requirement |
| D-14 | Toasts for the seven listed keys, leaving `state_hash` unchanged | Owner instruction | The brief's requirement |
| D-15 | SPEC-014's main menu is not touched | Owner instruction | The brief's requirement |
| D-16 | With one edition found, the start stays as it is today, with no banner | Team A default | There is nothing to switch to, and a delay would only slow every start |
| D-17 | A new `last_played` key records a real choice, separate from `game` | Team A default | First-run discovery writes `game` by itself, so `game` cannot show that a player chose. An existing user with both editions therefore sees the selector once |
| D-18 | Any key or click on the banner opens the selector, Enter included | Team A default | The brief says any key switches. Waiting out the 3 seconds is how to accept |
| D-19 | `1` and `2` boot at once | Team A default | A second key press adds nothing on a two-row screen |
| D-20 | Mod layers are counted and listed, never enabled by discovery | Team A default | Enabling a found mod would change a game the player did not ask to change |
| D-21 | While the selector is open over a session, nothing runs, is logged or is timed | Team A default | Otherwise a cancelled Alt+L would change a recorded log |
| D-22 | There is no autosave and no second prompt. The title warns about unsaved progress | Team A default | The switch already takes two deliberate actions, and an autosave would overwrite a slot nobody chose |
| D-23 | Choosing the running edition resumes it and does not reboot it, unless the preset was toggled (Revision 4) | Team A default | A reboot would throw away progress for no gain |
| D-24 | The install is validated before teardown | Team A default | A failed switch must not cost the running session |
| D-25 | Only display flags carry over a switch | Team A default | `--sfall` is refused under `fallout1`, and `--master-dat` names one edition's data |
| D-26 | A log ends at a switch, and the new session is not recorded | Team A default | A log holds one session, and replaying across a switch would need a new record kind |
| D-27 | Toasts are a shell overlay, not message-monitor lines | Team A default | The monitor is part of the frame a digest covers, and Vanilla's digests must not move |
| D-28 | `hotkey_hints` defaults to `once`, with no game menu entry. Revision 4 adds a launcher row (D-33) | Team A default | Hints should teach once and then stop. No SPEC-014 window changes |
| D-29 | The hint order and the timing numbers | Team A default | The brief gives the keys only. The order follows the brief's list |

### Phase L1 polish decisions (Revision 4)

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-30 | The selector toggles the preset and opens Setup with `S` or `Tab` | Owner instruction (brief of 2026-11-01) | Players can switch between Vanilla and Enhanced without editing the settings file |
| D-31 | **Superseded by D-37 (Revision 5).** "Mod profile" means the launcher's Mods tab, reached through Setup | Team A default | The brief allows Setup in its place, and no spec defines a named profile: there is one load order per settings file |
| D-32 | `P` toggles the preset, and a toggle commits only with a choice | Team A default | A toggle that wrote at once could not be cancelled with Esc |
| D-33 | `Hotkey hints` is a launcher row on the Display & audio tab, now the `Audio & Input` pill (D-40) | Owner instruction | The brief's requirement. It steps all three values, because a plain on and off could not reach `always` |
| D-34 | With no settings file, finishing the hints is silent and stays in memory | Owner instruction | The brief's requirement. Creating a file would be a side effect nobody asked for |
| D-35 | The launcher from Setup reads `Back`, not `Quit` | Team A default | Quit over a stopped session would throw the session away with one click |
| D-36 | Launcher Play from Setup sets `last_played` | Team A default | It is the same choice as the selector's |

### Phase B decisions (Revision 5)

The implementing side wrote these, on the owner's brief for Phase B of 2026-11-01. Each one records what Waves 1 to 3 built.

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-37 | Each profile has its own load order, `sfall`, data and Enhanced settings. This replaces "one load order for each settings file" and D-31 | Owner instruction (brief for Phase B, 2026-11-01) | A mod stack for one edition must never reach the other, and Et Tu needs a stack of its own beside plain Fallout 2 |
| D-38 | The built-in `ettu` profile, with its card and `--profile` | Owner instruction | One start, or one desktop action, can name a profile without changing the settings |
| D-39 | Linked Fallout 1 data is read beneath a game's own data, through `secondary_dat_dirs` | Owner instruction | Et Tu plays Fallout 1's data on Fallout 2's engine, and nothing linked may override the running game |
| D-40 | The Studio's four pills replace the launcher's tabs, and `Hotkey hints` moves to `Audio & Input` | Owner instruction | The `[Must-match]` lines of sections 2.4 and 2.6 named tabs that no longer exist. The rows and what they do are unchanged |
| D-41 | A warm switch carries no `StorageBackend`. Revision 3's step 3 said it did | Owner instruction | Each session's backend is rooted at its profile's save root, so keeping the old one would write into the other profile's slots |
| D-42 | `H` opens the in-game Enhanced window, and `E` stays Exit Game | Owner instruction | SPEC-014 section 3.17's `E` is `[Must-match]`, so the window takes another letter |
| D-43 | A warm switch's first step also validates the chosen profile | Owner instruction | The code does this, so that a bad mod stack cannot cost the running session |

### Camera follow decisions (Revision 6)

The implementing side wrote these, as an owner decision of 2026-11-24, on the owner's brief `docs/camera-follow-toggle.md`.

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-44 | The Enhanced preset defaults to `camera_follow = "off"`, with a margin of 96 | Owner instruction (brief's question 1) | A view that recentres at every step makes long walks hard to watch, and the margin keeps the player in view |
| D-45 | The Vanilla preset keeps `step`, and it cannot be set. `--camera-follow` other than `step` is refused there and ignored | Owner instruction (brief's question 2) | SPEC-005, SPEC-013, SPEC-014 and the SPEC-021 scenarios rely on per-step recentring |
| D-46 | A hint `Home: Center view`, row 7 of section 2.6, shown under `off` only. `Alt+L` becomes row 8, still last. This revises a `[Must-match]` table, and D-14's seven keys become eight | Owner instruction (brief's question 7) | Under `off` the view stays put, so the recentre key is the one a player needs first |
| D-47 | Alt+C toggles `off` and `smooth` under the Enhanced preset, and is logged as an `enhanced` record | Owner instruction (brief's question 6) | One key away from the old behavior. Alt+C was free under Enhanced, and Vanilla keeps C for the game |
| D-48 | The margin rows step through 0, 48, 96, 144 and 192 | Implementing-side default | Half and whole steps of the default, up to twice it. Other values stay reachable in the file |
| D-49 | The brief's `camera` record, F9 place-camera action, `--replay-frames` and `--replay-frame-every` are deferred | Owner instruction | The owner's scope for this revision |

### Script editor decision (Revision 8)

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-59 | A script's character editor is held by the shell beside the screen in front, as the reader is drawn over it, rather than as a screen of its own; the new game's editor screen is reused unchanged | Implementing-side default, on the owner's instruction of 2026-12-15 | One editor screen for both paths; modal over every screen as the reader is |

### Reader decisions (Revision 7)

The implementing side wrote these, as an owner decision of 2026-12-01, on the owner's brief `docs/terminal-and-note-modal.md`.

| ID | Decision | Class | Why |
| --- | --- | --- | --- |
| D-50 | The reader is `vault_core::ui::reader`, under section 2.1's authority, with the state, phases, input and results of section 2.10 | Owner instruction (the brief's section 2.5) | One place owns modal state; no platform copy |
| D-51 | A 64 by 24 grid of bytes under every layout and setting | Owner instruction (question 6) | Pagination is a function of the data alone |
| D-52 | The button sound `ib1p1xx1` on each choice, signalled by `ReaderOutcome::sound()` | Owner instruction (question 8) | The shell owns audio; the UI module names the cue, as other screens' controls do |
| D-53 | The open reader lives in the host, beside the message box, and the program waits on the message box's wait | Implementing-side default | The reader resumes a program, which only the host can do; one wait mechanism serves both screens |
| D-54 | Pointer input reaches the reader as grid cells, and a right press is Esc | Implementing-side default | Hit-testing by cell keeps every rectangle out of the platform, whatever the cell size or scale |
| D-55 | Section 2.10.6 was written by the lead from the platform work, after the engine side | Implementing-side default | The engine side does not build the platform's drawing |
| D-56 | `reader_text_scale` 2 applies only where 64 by 24 cells at that scale fit the 640 by 480 frame; with a font whose cell is above 5 by 10 pixels the scale used is 1 | Implementing-side default | The brief asks for the scale "where the frame has room"; a larger reader layer than the interface frame would be a change to how the shell presents frames |
| D-57 | The reader's colours, the 10 by 20 cell cap and the 8 by 12 cell with no font | Implementing-side default | The brief names a plain panel and a one-colour font and leaves the values open |
| D-58 | `reader_text_scale` has no launcher or options row | Implementing-side default | A new row would change the documentation gallery's images |

## 5. Verification Checklist

- [x] Module paths only; no file path under a source directory, and no 40-character hash.
- [x] Every rule tagged `[Must-match]`, `[May-improve]` or `[Safe rule]`.
- [x] Every module named here exists in the workspace as of 2026-10-27, except `SessionRuntime`, which this refactor introduces.
- [x] Decisions record each correction to the draft and whether it is an owner instruction or a coordinator default.
- [x] Revision 5: `cargo xtask clean-room-check` finds no source path and no 40-character hash. Every rule it adds was read from the code as it stood on 2026-11-01. Team A did not review it, because that split has ended.
- [x] Revision 6: no source path and no 40-character hash. Every rule it adds is the owner's brief `docs/camera-follow-toggle.md` as the owner decided it, written as the code implements it on 2026-11-24.
- [x] Revision 7: no source path and no 40-character hash. Every rule it adds is the owner's brief `docs/terminal-and-note-modal.md` with its recommended answers, written as the engine implements it on 2026-12-01. Section 2.10.6 was filled from the platform work on 2026-12-02.
