# SPEC-026: Playthroughs and the Main Screen

**Status:** approved by the owner, 2026-12-21 (the plan) and 2026-12-24 (the screens). Revision 1.

**Provenance:** an owner decision, on the owner's request of December 2026 for a main screen that shows both games and lets each player shape their own playthrough, with the owner's answers on the screen, the styles and the options, the owner's approval of the drawn screens, and the owner's request of 2026-12-24 for cards that play the save. The implementing side wrote it with the code. Its sources are those answers, SPEC-020, SPEC-023 and the engine's own code. No decompilation, disassembly or re-implementation source was used, and no game asset was read.

**Tags** compare an implementation with this text. `[Must-match]` is reproduced exactly, `[May-improve]` may change with no new revision, and `[Safe rule]` is how a state nobody expects is handled.

## 1. Goal & Scope

A playthrough is one character's game: a world, a style with its rules, its mods and its own saves. The main screen lists them, makes them and starts them. No game rule changes here: section 3's rules are chosen and stored, and SPEC-027 will define what they do.

## 2. The playthrough

1. **Its folder.** `playthroughs/<id>/` under the per-user data folder (SPEC-023 section 3.9), or under the working directory when the host has no such folder. The id is the name in lower-case ASCII letters, digits and `-`, with `-2`, `-3` and so on when it is taken. Ids that begin `profile-` are kept for rule 4. `[Must-match]`
2. **Its file.** `playthrough.toml`: `version = 1`, `name`, `game`, `profile` (its world: a settings profile, SPEC-020 section 2.7), `style`, `saves`, `created`, `last_played`, `hidden`, `own_mods`, one `[[mods]]` table per mod (`path`, `name`, `version`) and `[rules]` with every rule. A key it does not know is ignored. A value it cannot take is an error that names its line; the file is then left alone, and the main screen names it. `[Must-match]`
3. **Its saves.** With `saves = "own"`, `SAVEGAME/` in its folder. With `saves = "profile"`, the profile's save root (SPEC-020 Decision D-41). `[Must-match]`
4. **Older saves.** A profile whose save root holds a save of its own game, and which no playthrough points at, is listed as `profile-<name>`, named after the character. Its file is written when it is first played or changed. No save is ever moved, copied or rewritten by this. `[Must-match]`
5. **Its mods.** Without `own_mods`, the load order of its world. With it, the listed layers, lowest first, and none when the list is empty. `[Must-match]`
6. **Which saves count.** `SLOT01` to `SLOT10` and `QUICKSAV`, whose header is one of its game. The newest is the one written last, and Continue loads it, without the splash or the opening movies. `[Must-match]`
7. **Copy** gives a new playthrough its own copy of the saves, with their times. **Remove** moves the folder to `playthroughs-removed/`, beside anything already there, and hides a playthrough whose saves are its profile's. Neither deletes a save. `[Must-match]`

## 3. Styles and rules

Sixteen rules. Fourteen are percentages from 25, 50, 75, 90, 100, 125, 150, 200 and 300; `one_life` and `time_limits` are true or false. The original game is 100 everywhere, `one_life = false` and `time_limits = true`. `[Must-match]`

| Group | Keys |
| --- | --- |
| Survival | `damage_dealt`, `damage_taken`, `enemy_health`, `healing`, `carry_weight`, `one_life` |
| Economy | `buy_prices`, `sell_prices`, `starting_money`, `loot`, `ammo` |
| Progression | `experience`, `skill_points` |
| World | `encounters`, `travel_speed`, `time_limits` |

| Style | What it sets |
| --- | --- |
| `original` | Nothing |
| `story` | `damage_taken` 50, `experience` 150, `time_limits` false |
| `survivor` | `damage_taken` 150, `healing` 75, `carry_weight` 75 |
| `scavenger` | `loot` 50, `ammo` 50, `buy_prices` 150, `sell_prices` 75, `starting_money` 50 |
| `wild-wasteland` | `encounters` 200, `enemy_health` 125, `loot` 150 |

1. The numbers of the styles may be tuned. The file holds every rule's value, so a tuned style changes no playthrough already made. `[May-improve]`
2. Choosing a style sets every rule but `one_life`. `[Must-match]`
3. `one_life` can be turned off at any time, and on only before the playthrough has been played. `[Must-match]`
4. Until SPEC-027 is implemented the rules have no effect, and the screens say so. `[Must-match]`

## 4. The main screen

1. A zero-argument start (SPEC-020 section 2.4) shows it, whatever is installed. It is drawn in the launcher's font and palette in the 640-by-480 frame, and works with no game data. `[Must-match]`
2. **Two cards**, Fallout and Fallout 2. Et Tu's world, once it is set up, is under Fallout, and any other world is under the game it runs on. A card's first button continues its last played playthrough, else begins one, else looks for the game again. The second begins one, else opens the game-data settings. `[Must-match]`
3. **The list** has every playthrough, the last played first. Play continues the newest save, or opens the game's menu when there is none. `[Must-match]`
4. **New playthrough** is one page: the world, the style, one life, the mods, the rules and the name. Its Play button has the focus, so two presses of Enter start the original game. `[Must-match]`
5. Every widget can be reached with Tab, with the arrows used as directions, and with the pointer. Escape goes back a page, and quits from the first. A held key repeats, but never chooses. `[May-improve]`
6. Removing asks first, and the focus is on the answer that keeps it. `[Must-match]`
7. **Starting** checks everything first, as a warm switch does (SPEC-020 section 2.5): the world's data, its `sfall` and its mods. When something fails the screen stays and says why. When it starts, `game`, `last_played` and the active profile are committed to the settings. The playthrough's own mods are not. `[Must-match]`
8. A warm switch back to the same world keeps the playthrough's saves and mods. `[Must-match]`

## 5. Live pictures

1. A card whose playthrough has a save shows the game playing itself: a session of its own, on a thread of its own, that loads a copy of the newest save, with the autoplay bot as the player. The picture is the map around the player, at half size. `[Must-match]`
2. **It is only a picture.** The session is headless and silent. Its slots are in memory. It reads and writes no preferences, no settings and no input log, and it is given no folder of the player's. The real save, its times and `last_played` stay as they were. `[Must-match]`
3. It shows at most 12 pictures a second and rests at least as long as it works. It stands still while another page shows or the window has no focus, and ends when a game starts or the settings open. After two minutes, or when the scene ends, it starts again from the save. `[May-improve]`
4. While it loads, and whenever it cannot run, the card shows a drawn scene. `[Safe rule]`
5. The settings key `live_pictures` turns it off (unset: on), and so does the switch on the main screen. `[Must-match]`
6. Each picture's colours are the game's palette brought down to 120 entries, above the launcher's own. `[May-improve]`

## 6. Verification Criteria

1. Reading back a written file gives the same playthrough, and each bad value is refused with its line.
2. Listing, playing, hiding and copying leave every byte and time under a profile's save root unchanged.
3. Each page's widgets lie inside the frame, apart from one another, and Tab reaches them all.
4. A live picture changes over time, and leaves every byte and time of the save's folder unchanged. A broken save gives no picture and no failure.

Every test uses synthetic data.

## 7. Decisions

| ID | Decision | Class |
| --- | --- | --- |
| D-1 | Two cards for the two games, five styles and sixteen rules | Owner instruction |
| D-2 | Rules may change during a playthrough; one life may only be turned off | Owner instruction |
| D-3 | The main screen replaces the boot selector and the countdown at a plain start | Owner instruction (the approved plan) |
| D-4 | Older saves are pointed at, never moved | Owner instruction (the approved plan) |
| D-5 | The cards play their saves, for looks only | Owner instruction (2026-12-24) |
| D-6 | The picture plays a copy in memory, so that nothing it does can reach a save | Implementing-side default |
| D-7 | Remove keeps the folder, and deleting it is left to the player | Implementing-side default |
| D-8 | Quick saves count for Continue, which skips the opening movies | Implementing-side default |
