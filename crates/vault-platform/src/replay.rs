//! Headless, deterministic replay of a captured input log (`--replay-inputs`):
//! the JSONL commands the desktop writes to stdout are applied to the same
//! preview the desktop would show, with no window, GPU, or audio device, and
//! the final state is summarized as one SHA-256 digest for regression tests.
//!
//! The desktop logs its window's initial inner size (`surface`, the first
//! record) and every frame's clock (`tick`), so the replay starts from the
//! same picking geometry and ticks the preview at exactly the logged times,
//! between the same commands, with the same engine key repeats (SPEC-014
//! §3.29). A log without a leading `surface` record comes from an older
//! desktop: its time is simulated, one 16 ms frame before each command, on
//! a 960 x 640 surface, and every logged key press applies. Pointer
//! positions map to image pixels through the renderer's own geometry for
//! the logged window size. Movies follow the headless policy: they complete
//! at once instead of playing, so a script's `playmovie` cannot stall the
//! replay.
//!
//! An `enhanced` record selects the enhanced presentation as the desktop's
//! session start or Alt+V did. While the world shows the unlocked viewport,
//! pointer moves, buttons and the wheel are routed through
//! [`EnhancedLayout`] for the logged surface, as the desktop routes them,
//! and the digest covers the enhanced frame in place of the Vanilla one. A
//! log without one replays the Vanilla presentation exactly as before.
//!
//! A replay can write and compare the SPEC-021 §3.10 checkpoint stream,
//! one row per headless step. A step's records apply first, each with the
//! desktop's redraw on input, as they always have; then the frame's clock
//! runs the simulation and the held keys' repeats, the row is written, and
//! the frame is presented. In a log without a leading `surface` record the
//! simulated frame comes before its record, so the row follows both, and
//! that step has no presentation after it.
//!
//! SPEC-021 §3.14: `save` and `load` records write and read save slots, in
//! the `--replay-saves` save root or, without it, the session's in-memory
//! store (see the `saves` child module).
#[cfg(test)]
use crate::input::LoggedCommand;
use crate::{
    AppResult,
    enhanced::{
        EnhancedFrame, EnhancedSettings, GameSpeed, PointerAt, PointerButton, ViewportMode,
    },
    input::{InputCommand, KeyRepeat, ModRecord, WheelUnit},
    map_preview::MapPreview,
    preview::AssetPreview,
    session::{Advance, KeyPress, SessionRuntime},
};
use sha2::{Digest, Sha256};
use std::{io::BufRead, path::PathBuf};
use vault_core::{
    CommandId,
    checkpoints::{CheckpointFailure, CheckpointStream, ExpectedStream},
    host_save::SaveInfo,
    movie::MoviePolicy,
};
use vault_render::EnhancedLayout;
use winit::keyboard::KeyCode;

/// Simulated milliseconds per command in an untimed log: the desktop's
/// idle redraw interval.
pub const FRAME_MS: u64 = 16;
/// The desktop's initial logical window size, for an untimed log until it
/// reports a resize.
pub const INITIAL_SURFACE: [u32; 2] = [960, 640];

/// The interactive world a preview shows, if any: a map preview, or the
/// game's current world.
pub fn interactive_world(preview: &mut AssetPreview) -> Option<&mut MapPreview> {
    match preview {
        AssetPreview::Map(map) => Some(&mut **map),
        AssetPreview::Game(game) => game.world(),
        _ => None,
    }
}

/// The desktop shell's vault-debug hook, run after each input event it
/// handles: every command the F9 overlay committed is logged (`log`, which
/// writes the `debug` record) and then applied, in order. A replay of the
/// log applies those records and discards the overlay's outbox, so each
/// command applies exactly once. A refused command is reported, not fatal.
/// Returns whether anything was applied (the frame should be redrawn).
pub fn drain_debug_commands(
    preview: &mut AssetPreview,
    mut log: impl FnMut(&InputCommand) -> AppResult<()>,
) -> AppResult<bool> {
    let Some(world) = interactive_world(preview) else {
        return Ok(false);
    };
    let commands = world.take_debug_commands();
    for command in &commands {
        log(&InputCommand::Debug {
            command: command.clone(),
        })?;
        // Refusals are reported on the overlay and in the log.
        let _ = world.apply_debug(command);
    }
    Ok(!commands.is_empty())
}

/// The enhanced layout for a `surface`-sized window, while the preview's
/// world shows the enhanced presentation with the unlocked viewport; `None`
/// keeps the Vanilla frame and pointer routing. The desktop and the replay
/// both decide by this.
pub fn enhanced_layout(preview: &mut AssetPreview, surface: [u32; 2]) -> Option<EnhancedLayout> {
    let settings = preview
        .enhanced_settings()
        .filter(|settings| settings.viewport == ViewportMode::Unlocked)?;
    let layout = EnhancedLayout::compute(surface, settings.ui_scale, preview.enhanced_zoom())?;
    // The auto-fit floor: a zoom below it is laid out at it, as the frame
    // raises the camera to it.
    let floor = preview.enhanced_floor(&layout);
    if layout.zoom < floor {
        EnhancedLayout::compute(surface, settings.ui_scale, floor)
    } else {
        Some(layout)
    }
}

/// Where a surface point is in both layers (nowhere without a pointer).
pub fn pointer_at(layout: &EnhancedLayout, point: Option<[f64; 2]>) -> PointerAt {
    match point {
        Some(point) => PointerAt {
            ui: layout.ui_pixel(point),
            world: layout.world_point(point),
            side: layout.in_side_panel(point),
        },
        None => PointerAt {
            ui: None,
            world: None,
            side: false,
        },
    }
}

/// A logged button name as an enhanced pointer button (extra buttons are
/// none).
pub fn pointer_button(name: &str) -> Option<PointerButton> {
    match name {
        "Left" => Some(PointerButton::Left),
        "Right" => Some(PointerButton::Right),
        "Middle" => Some(PointerButton::Middle),
        _ => None,
    }
}

/// A wheel delta in lines: a pixel delta counts 40 pixels a line.
pub fn wheel_lines(y: f64, unit: WheelUnit) -> f64 {
    match unit {
        WheelUnit::Lines => y,
        WheelUnit::Pixels => y / 40.0,
    }
}

/// Alt+V: the settings with the other viewport.
pub fn toggled_viewport(settings: EnhancedSettings) -> EnhancedSettings {
    EnhancedSettings {
        viewport: match settings.viewport {
            ViewportMode::Fixed => ViewportMode::Unlocked,
            ViewportMode::Unlocked => ViewportMode::Fixed,
        },
        ..settings
    }
}

/// The replay's result: what was applied and the final state digest.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReplayReport {
    /// Commands applied, up to and including a quit.
    pub commands: u64,
    /// Simulated time at the end.
    pub elapsed_ms: u64,
    /// SHA-256 of the final state, lowercase hexadecimal.
    pub state_sha256: String,
    /// One row per `fight` command, in log order; left out of the JSON
    /// when the log has none, so other replays print what they did.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fights: Vec<FightReport>,
    /// SPEC-021 §3.14 one row per `save` or `load` record, in log order;
    /// left out of the JSON when the log has none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saves: Vec<SaveReport>,
    /// SPEC-021 Revision 8 §3.15 one row per `check` record, in log order;
    /// left out of the JSON when the log has none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckReport>,
}

/// SPEC-021 §3.10 what a replay does with its checkpoint stream. Without
/// either, no row is computed.
#[derive(Debug, Clone, Default)]
pub struct CheckpointOptions {
    /// `--checkpoints-out`: where the stream goes, created or replaced.
    pub out: Option<PathBuf>,
    /// `--checkpoints-expect`: the stream each row is compared with.
    pub expected: Option<ExpectedStream>,
}

/// A replay stopped by its checkpoint comparison: the report, and status 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointsDiverged(pub String);

impl std::fmt::Display for CheckpointsDiverged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CheckpointsDiverged {}

/// A running replay's checkpoint stream.
struct Checkpoints {
    stream: CheckpointStream,
    out: Option<PathBuf>,
    /// The text so far, written when the run ends.
    text: String,
    /// The comparison's failure; the run stopped there.
    failure: Option<CheckpointFailure>,
}

pub struct Replay {
    session: SessionRuntime,
    surface: [u32; 2],
    image: [u32; 2],
    pointer: Option<[f64; 2]>,
    now: u64,
    commands: u64,
    last: Option<CommandId>,
    stopped: bool,
    /// SPEC-024a §2.3: the layers were compared with the log.
    stack_checked: bool,
    /// The log records its frames (it starts with a `surface` record);
    /// `None` until the first record is read.
    timed: Option<bool>,
    /// SPEC-014 §3.29 the engine key repeat, as on the desktop.
    repeat: KeyRepeat,
    /// The logged display scaling (integer until a `scaling` record).
    scaling: vault_render::ScalingMode,
    /// Alt is held, as the log says.
    alt: bool,
    checkpoints: Option<Checkpoints>,
    /// What every timed `tick` record after a `fight` command is moved on
    /// by: the milliseconds the fights' own frames took.
    shift: u64,
    /// A `fight` command's frames are running: they write no checkpoint row.
    in_fight: bool,
    /// The rows of the `fight` commands so far.
    fights: Vec<FightReport>,
    /// The rows of the `save` and `load` records so far.
    saves: Vec<SaveReport>,
    /// SPEC-021 Revision 8 §3.15: the `check` rows.
    checks: Vec<CheckReport>,
    /// SPEC-021 Revision 11 §3.16: the accepted walk or talk under way.
    approach: Option<outcomes::Approach>,
    /// The lines logged about the `bot` records.
    #[cfg(test)]
    bot_lines: Vec<outcomes::BotLine>,
    /// `--replay-saves`: the save root the session's slots live in; `None`:
    /// the in-memory store (for the failure messages only).
    saves_dir: Option<PathBuf>,
    /// Run after each of a fight's frames, with the frame's number.
    #[cfg(test)]
    fight_hook: Option<fn(&mut MapPreview, u64)>,
    /// The `state_hash` at the start of each step's presentation (T15).
    #[cfg(test)]
    presented: Vec<u64>,
}

impl Replay {
    /// Start from a started session, presented once as the desktop does
    /// when its window opens. A world never waits on movies here.
    #[cfg(test)]
    pub fn new(session: SessionRuntime) -> AppResult<Self> {
        Self::with_checkpoints(session, CheckpointOptions::default())
    }
    /// The screen the session's game shows.
    #[cfg(test)]
    pub fn stage(&self) -> Option<String> {
        self.session.stage()
    }

    /// [`Self::new`] with a checkpoint stream, when `options` asks for one.
    /// Row 0 is written here, once the session is built and before anything
    /// is presented.
    pub fn with_checkpoints(
        mut session: SessionRuntime,
        options: CheckpointOptions,
    ) -> AppResult<Self> {
        if let AssetPreview::Map(map) = &mut *session {
            map.host.movie_policy = MoviePolicy::CompleteImmediately;
        }
        let CheckpointOptions { out, expected } = options;
        let checkpoints = (out.is_some() || expected.is_some()).then(|| Checkpoints {
            stream: CheckpointStream::new(expected),
            out,
            text: String::new(),
            failure: None,
        });
        let mut replay = Self {
            session,
            surface: INITIAL_SURFACE,
            scaling: vault_render::ScalingMode::Integer,
            image: [0; 2],
            pointer: None,
            now: 0,
            commands: 0,
            last: None,
            stopped: false,
            alt: false,
            stack_checked: false,
            timed: None,
            repeat: KeyRepeat::default(),
            checkpoints,
            shift: 0,
            in_fight: false,
            fights: Vec::new(),
            saves: Vec::new(),
            checks: Vec::new(),
            approach: None,
            #[cfg(test)]
            bot_lines: Vec::new(),
            saves_dir: None,
            #[cfg(test)]
            fight_hook: None,
            #[cfg(test)]
            presented: Vec::new(),
        };
        replay.first_checkpoint()?;
        if !replay.stopped {
            replay.present()?;
        }
        Ok(replay)
    }

    /// SPEC-021 §3.14: name the `--replay-saves` save root the session's
    /// slot storage was given, for the failure messages.
    pub fn set_saves_dir(&mut self, dir: Option<PathBuf>) {
        self.saves_dir = dir;
    }

    /// The world the replay has reached, if the session shows one.
    pub fn world(&mut self) -> Option<&mut MapPreview> {
        interactive_world(&mut self.session)
    }

    /// Lines 1 and 2 of the stream, and row 0.
    fn first_checkpoint(&mut self) -> AppResult<()> {
        let Some(checkpoints) = &mut self.checkpoints else {
            return Ok(());
        };
        match checkpoints.stream.head() {
            Ok(head) => checkpoints.text.push_str(&head),
            Err(failure) => {
                checkpoints.failure = Some(failure);
                self.stopped = true;
                return Ok(());
            }
        }
        self.checkpoint(0)
    }

    /// SPEC-021 §3.10 the row of a finished step, `applied` records in. A
    /// comparison failure stops the run here.
    fn checkpoint(&mut self, applied: u64) -> AppResult<()> {
        #[cfg(test)]
        let _phase = OutsideSimulation::enter();
        let Some(checkpoints) = &mut self.checkpoints else {
            return Ok(());
        };
        let world = interactive_world(&mut self.session)
            .ok_or("checkpoints need a session with a world at every step")?;
        match checkpoints.stream.row(&world.host.world, applied) {
            Ok(line) => checkpoints.text.push_str(&line),
            Err((line, failure)) => {
                checkpoints.text.push_str(&line);
                checkpoints.failure = Some(failure);
                self.stopped = true;
            }
        }
        Ok(())
    }

    /// The comparison stopped the run.
    fn diverged(&self) -> bool {
        self.checkpoints
            .as_ref()
            .is_some_and(|checkpoints| checkpoints.failure.is_some())
    }

    /// The run is over: the stream is written where it was asked for, and a
    /// comparison that failed, or that the run ended short of, is the
    /// result.
    fn close_checkpoints(&mut self) -> AppResult<()> {
        let Some(checkpoints) = &mut self.checkpoints else {
            return Ok(());
        };
        if let Some(path) = &checkpoints.out {
            std::fs::write(path, &checkpoints.text)
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        let failure = match checkpoints.failure.take() {
            Some(failure) => Some(failure),
            None => checkpoints.stream.finish().err(),
        };
        match failure {
            Some(failure) => Err(Box::new(CheckpointsDiverged(failure.to_string()))),
            None => Ok(()),
        }
    }

    /// Apply every command of a JSONL log (blank lines are skipped), stopping
    /// at a quit, an Escape a standalone preview does not consume, or the
    /// end of a standalone movie. Command identifiers must increase, and so
    /// must a timed log's frame times.
    pub fn run(&mut self, log: impl BufRead) -> AppResult<()> {
        for (number, line) in log.lines().enumerate() {
            if self.stopped {
                break;
            }
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let (command_id, record) = saves::read_record(&line)
                .map_err(|error| format!("replay line {}: {error}", number + 1))?;
            if self.last.is_some_and(|last| command_id <= last) {
                return Err(format!(
                    "replay line {}: command_id {} does not follow {}",
                    number + 1,
                    command_id.get(),
                    self.last.map_or(0, CommandId::get)
                )
                .into());
            }
            self.last = Some(command_id);
            let timed = *self.timed.get_or_insert(matches!(
                record,
                Record::Input(InputCommand::Surface { .. })
            ));
            // SPEC-024a §2.3: before the first step, the record or its
            // absence is compared with the layers.
            if let Record::Input(InputCommand::ModStack { mods, .. }) = &record {
                self.check_stack(Some(mods))?;
            } else if !timed || matches!(record, Record::Input(InputCommand::Tick { .. })) {
                self.check_stack(None)?;
            }
            if !timed {
                self.frame(self.now + FRAME_MS, false)?;
            }
            if let Record::Input(InputCommand::Tick { now_ms }) = record
                && now_ms + self.shift < self.now
            {
                return Err(format!(
                    "replay line {}: tick at {now_ms} ms is before the last frame at {} ms",
                    number + 1,
                    self.now - self.shift
                )
                .into());
            }
            if !self.stopped {
                match record {
                    Record::Input(command) => self.apply(command)?,
                    Record::Slot { kind, slot } => self.slot_record(kind, slot)?,
                    Record::Check { sleeping, expect } => self.check_record(sleeping, expect)?,
                }
                self.follow_approach();
                self.commands += 1;
                if !timed && !self.stopped {
                    self.checkpoint(self.commands)?;
                }
            }
            // The replayed input may have committed overlay commands; the
            // desktop logged and applied those as their own `debug`
            // records, which this replay applies when it reaches them.
            if let Some(world) = interactive_world(&mut self.session) {
                world.take_debug_commands();
            }
        }
        self.check_stack(None)
    }

    /// SPEC-024a §2.3: this session's scripted layers against the log's
    /// `mod_stack` record, once: the same `id`s in the same order, with the
    /// same `version` and `manifest`. A log with no record means no scripted
    /// layer. Then every setting comes from the record.
    fn check_stack(&mut self, record: Option<&[ModRecord]>) -> AppResult<()> {
        if std::mem::replace(&mut self.stack_checked, true) {
            return Ok(());
        }
        let session = self.session.mod_session();
        let ours: &[vault_core::host_mods::ScriptedMod] =
            session.as_ref().map_or(&[], |session| session.mods());
        let logged = record.unwrap_or_default();
        for index in 0..ours.len().max(logged.len()) {
            let same = match (ours.get(index), logged.get(index)) {
                (Some(ours), Some(logged)) => {
                    ours.id == logged.id
                        && ours.version == logged.version
                        && format!("{:016X}", ours.manifest) == logged.manifest
                }
                _ => false,
            };
            if !same {
                let id = logged
                    .get(index)
                    .map(|one| &one.id)
                    .or_else(|| ours.get(index).map(|one| &one.id));
                let id = id.map_or("", String::as_str);
                return Err(format!("mod stack mismatch: {id}").into());
            }
        }
        if let Some(session) = &session {
            for (index, one) in logged.iter().enumerate() {
                for (key, text) in &one.settings {
                    let value = crate::mods::parse_record_value(text);
                    if !value.is_some_and(|value| session.restore(index, key, value)) {
                        return Err(format!("mod stack mismatch: {}", one.id).into());
                    }
                }
            }
        }
        Ok(())
    }

    /// One desktop frame at `now`. A timed log follows the desktop's
    /// order: the preview ticks, a finished one stops, the held keys repeat,
    /// the checkpoint row is written, and the frame is presented once if
    /// any of that changed it, as the desktop redraws. An untimed log keeps
    /// the order its simulated frames always had.
    fn frame(&mut self, now: u64, timed: bool) -> AppResult<()> {
        self.now = now;
        let stepped = self.step_frame(now, timed);
        self.follow_approach();
        stepped
    }
    /// [`Self::frame`]'s work.
    fn step_frame(&mut self, now: u64, timed: bool) -> AppResult<()> {
        if !timed {
            let changed = self.session.tick(now)?;
            if changed {
                self.present()?;
            }
            self.stopped |= self.session.finished();
            return Ok(());
        }
        // The desktop's frame step, shared through the session.
        match self.session.advance(now, &mut self.repeat)? {
            Advance::Finished => self.stopped = true,
            Advance::Running { changed, due } => {
                let mut redraw = changed;
                for key in due {
                    let exits = self.session.escape_exits();
                    match self.session.press_key(key, exits) {
                        KeyPress::Changed => redraw = true,
                        KeyPress::Exit => self.stopped = true,
                        KeyPress::Ignored => {}
                    }
                }
                if !self.stopped && !self.in_fight {
                    // The tick being applied counts: it opened this row.
                    self.checkpoint(self.commands + 1)?;
                }
                if redraw && !self.diverged() {
                    #[cfg(test)]
                    if let Some(world) = interactive_world(&mut self.session) {
                        let hash = world.host.world.state_hash();
                        self.presented.push(hash);
                    }
                    self.present()?;
                }
            }
        }
        Ok(())
    }

    /// A key press reaches the preview; an Escape it does not consume stops
    /// the replay when `exits` (the desktop's standalone previews, or any
    /// preview for an older desktop).
    fn press_key(&mut self, key: KeyCode, exits: bool) -> AppResult<()> {
        match self.session.press_key(key, exits) {
            KeyPress::Changed => self.present()?,
            KeyPress::Exit => self.stopped = true,
            KeyPress::Ignored => {}
        }
        Ok(())
    }

    /// Compose the presented frame; dialogue choice areas and the picking
    /// geometry follow it, as on the desktop.
    fn present(&mut self) -> AppResult<()> {
        #[cfg(test)]
        let _phase = OutsideSimulation::enter();
        self.compose()?;
        self.hover()
    }
    /// Compose the frame, as the desktop does for its renderer: the
    /// enhanced frame while the world shows one, else the Vanilla frame.
    fn compose(&mut self) -> AppResult<()> {
        if self.enhanced_frame()?.is_some() {
            return Ok(());
        }
        let image = self.session.image()?;
        self.image = [image.width(), image.height()];
        Ok(())
    }
    /// The enhanced layout for the logged surface, while the world shows
    /// the unlocked viewport.
    fn layout(&mut self) -> Option<EnhancedLayout> {
        enhanced_layout(&mut self.session, self.surface)
    }
    /// The enhanced frame for the logged surface, if the world shows one.
    fn enhanced_frame(&mut self) -> AppResult<Option<EnhancedFrame>> {
        let Some(layout) = self.layout() else {
            return Ok(None);
        };
        self.session.enhanced_frame(&layout).transpose()
    }
    /// The pointer in both layers, with the layout, in enhanced routing.
    fn enhanced_pointer(&mut self) -> Option<PointerAt> {
        let layout = self.layout()?;
        Some(pointer_at(&layout, self.pointer))
    }

    /// The pointer's frame pixel through the renderer's viewport for the
    /// logged surface, clamped to the frame as the desktop maps presses,
    /// releases and hover (H3).
    fn pixel(&self) -> Option<[i32; 2]> {
        vault_render::image_position_clamped_with(
            self.surface,
            self.image,
            self.scaling,
            self.pointer?,
        )
    }

    /// Pointer moves reach the preview clamped to the frame, with whether
    /// they are outside it, as on the desktop. In enhanced routing they
    /// reach the world in both layers' coordinates, and a changed frame is
    /// composed again.
    fn hover(&mut self) -> AppResult<()> {
        if let Some(at) = self.enhanced_pointer() {
            if self.pointer.is_some() && self.session.enhanced_pointer(at) {
                self.compose()?;
            }
            return Ok(());
        }
        if let Some(point) = self.pointer.and_then(|point| {
            vault_render::frame_point_with(self.surface, self.image, self.scaling, point)
        }) {
            self.session.pointer_moved(point);
        }
        Ok(())
    }

    /// The desktop shell's handling of one observed command.
    fn apply(&mut self, command: InputCommand) -> AppResult<()> {
        let timed = self.timed == Some(true);
        if let InputCommand::PointerButton { button, pressed } = &command {
            self.session.physical_button(*pressed, button);
        }
        match command {
            InputCommand::Key {
                physical_key,
                pressed,
                repeat,
            } => {
                // Unidentified keys reach neither the preview nor Escape.
                let Ok(key) =
                    serde_json::from_value::<KeyCode>(serde_json::Value::String(physical_key))
                else {
                    return Ok(());
                };
                // SPEC-020 §2.5 case S13: a replay has no shell key, and the
                // desktop never logs this one, so it has no effect here.
                if key == KeyCode::KeyL && self.alt {
                    return Ok(());
                }
                if !timed {
                    // An older desktop applied every press, OS repeats too,
                    // and left at any Escape it did not consume.
                    if pressed {
                        self.press_key(key, true)?;
                    }
                } else if !pressed {
                    let key = self.session.physical_key(false, key);
                    self.repeat.release(key);
                    self.session.key_up(key);
                } else if !repeat {
                    // The desktop ignores the OS repeats; the engine repeats.
                    // The log holds the physical key: the hook runs again.
                    let key = self.session.physical_key(true, key);
                    self.repeat.press(key, self.session.keyboard());
                    self.press_key(key, self.session.escape_exits())?;
                }
            }
            InputCommand::Tick { now_ms } => self.frame(now_ms + self.shift, timed)?,
            InputCommand::Surface { width, height } => {
                self.surface = [width, height];
                // The desktop opening its window again composes the frame
                // (without a hover); the first opening was composed when
                // the replay began.
                if self.commands > 0 {
                    self.compose()?;
                }
            }
            InputCommand::Focus { focused: false } => {
                self.repeat.clear();
                self.session.focus_lost();
            }
            InputCommand::PointerMoved { x, y } => {
                self.pointer = Some([x, y]);
                self.hover()?;
            }
            InputCommand::PointerLeft => {
                self.pointer = None;
                self.session.pointer_left();
            }
            // The desktop's enhanced routing: a movie takes any button,
            // else the world takes the left, right and middle ones.
            InputCommand::PointerButton { button, pressed } if self.layout().is_some() => {
                let Some(button) = pointer_button(&button) else {
                    return Ok(());
                };
                let at = self.enhanced_pointer();
                if self.session.movie_button(pressed)
                    || at.is_some_and(|at| self.session.enhanced_button(at, button, pressed))
                {
                    self.present()?;
                }
            }
            InputCommand::PointerButton { button, pressed } => {
                let right = match button.as_str() {
                    "Left" => false,
                    "Right" => true,
                    _ => return Ok(()),
                };
                let pixel = self.pixel();
                if !pressed && self.session.release(pixel, right) {
                    self.present()?;
                }
                if pressed
                    && let Some(pixel) = self.pixel()
                    && self.session.click(pixel, right)
                {
                    self.present()?;
                }
            }
            InputCommand::Wheel { y, unit, .. } => {
                let changed = match self.enhanced_pointer() {
                    Some(at) => self.session.enhanced_wheel(at, wheel_lines(y, unit)),
                    None => self.session.scroll(y),
                };
                if changed {
                    self.present()?;
                }
            }
            // M-P1: the stored pointer is mapped again in the new viewport.
            InputCommand::Resize { width, height } => {
                self.surface = [width, height];
                self.hover()?;
            }
            InputCommand::Scaling {
                aspect_fit,
                reader_text_scale,
                seamless_preload,
            } => {
                self.session
                    .set_reader_text_scale(reader_text_scale.unwrap_or(1));
                self.session
                    .set_seamless_preload(seamless_preload.unwrap_or(true));
                self.scaling = if aspect_fit {
                    vault_render::ScalingMode::AspectFit
                } else {
                    vault_render::ScalingMode::Integer
                };
                self.hover()?;
            }
            // The desktop applied the settings, then drew the frame.
            InputCommand::Enhanced { settings } => {
                self.session.set_enhanced(Some(settings.into()));
                self.present()?;
            }
            // The desktop showed the touch UI's pill bar from the start.
            InputCommand::TouchUi { enabled } => {
                self.session.set_touch_ui(enabled);
                self.present()?;
            }
            // The desktop applied the session's speed or an Alt+F change,
            // then drew the frame.
            InputCommand::GameSpeed { speed } => {
                let speed = GameSpeed::from_factor(f64::from(speed))
                    .ok_or_else(|| format!("game speed {speed} is not 1.0, 1.5 or 2.0"))?;
                self.session.set_game_speed(speed);
                self.present()?;
            }
            InputCommand::Modifiers {
                shift,
                control,
                alt,
                ..
            } => {
                self.alt = alt;
                self.session.set_modifiers([shift, control, alt]);
            }
            InputCommand::Quit => self.stopped = true,
            // The desktop applied the command right after logging it, then
            // drew the frame.
            InputCommand::Debug { command } => {
                if let Some(world) = interactive_world(&mut self.session) {
                    world.take_debug_commands();
                    if world.apply_debug(&command).is_ok() || world.debug_enabled() {
                        self.compose()?;
                    }
                }
            }
            InputCommand::Bot { action } => self.bot_record(&action)?,
            InputCommand::Autoplay { on } => {
                if let Some(world) = interactive_world(&mut self.session) {
                    world.replay_autoplay(on)?;
                }
            }
            // Focus does not reach the preview; a logged hover is the
            // desktop's output, recomputed here.
            InputCommand::Focus { .. }
            | InputCommand::MapHover { .. }
            | InputCommand::ModStack { .. } => {}
        }
        Ok(())
    }

    /// Digest the final state: for an interactive world (a map preview or
    /// the game's), what a save slot would hold (central save, working saved
    /// maps, automap); then the presented frame and its display palette. Each
    /// part is length-prefixed. With `frame`, the final frame is also written
    /// there as a binary PPM.
    ///
    /// While the world shows the enhanced frame, that frame takes the
    /// Vanilla frame's place: an `enhanced` tag, the world canvas (width,
    /// height, pixels), the interface frame (the same three), its
    /// see-through index (none, or one byte) and the side-panel tile (the
    /// same three, or one empty part); the pointer art is not covered. The
    /// PPM is then the world canvas.
    pub fn finish(mut self, frame: Option<&std::path::Path>) -> AppResult<ReplayReport> {
        self.abandon_approach();
        self.close_checkpoints()?;
        let mut digest = Sha256::new();
        let mut part = |bytes: &[u8]| {
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        };
        let world = match &mut *self.session {
            AssetPreview::Map(map) => Some(&mut **map),
            AssetPreview::Game(game) => game.world(),
            _ => None,
        };
        if let Some(map) = world {
            // Building the save first joins the current map to the working
            // set. A central save the grammar cannot encode (such as a map
            // name too long for the manifest) contributes its error instead.
            let central = map
                .host
                .build_save(&SaveInfo::default())
                .and_then(|save| Ok(save.write()?));
            match central {
                Ok(bytes) => part(&bytes),
                Err(error) => {
                    tracing::warn!(%error, "replay digest without a central save");
                    part(error.to_string().as_bytes());
                }
            }
            let persistence = &map.host.world.persistence;
            for (name, bytes) in &persistence.maps {
                part(name.as_bytes());
                part(bytes);
            }
            part(persistence.automap.bytes());
        }
        let image = match self.enhanced_frame()? {
            Some(frame) => {
                part(b"enhanced");
                image_parts(&mut part, &frame.world);
                image_parts(&mut part, &frame.ui);
                match frame.ui_transparent {
                    Some(index) => part(&[index]),
                    None => part(&[]),
                }
                match &frame.side_panel {
                    Some(panel) => image_parts(&mut part, panel),
                    None => part(&[]),
                }
                if frame.bezel {
                    part(b"bezel");
                }
                frame.world
            }
            None => {
                let image = self.session.image()?;
                image_parts(&mut part, &image);
                image
            }
        };
        let palette = self
            .session
            .display_override()
            .unwrap_or_else(|| self.session.palette().rgba8());
        part(palette.as_flattened());
        if let Some(path) = frame {
            let mut ppm = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            for index in image.pixels() {
                ppm.extend_from_slice(&palette[usize::from(*index)][..3]);
            }
            std::fs::write(path, ppm).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        let state_sha256 = digest
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(ReplayReport {
            commands: self.commands,
            elapsed_ms: self.now,
            state_sha256,
            fights: self.fights,
            saves: self.saves,
            checks: self.checks,
        })
    }
}

/// An image's digest parts: its width, height and pixels.
fn image_parts(part: &mut impl FnMut(&[u8]), image: &vault_render::IndexedImage) {
    part(&image.width().to_le_bytes());
    part(&image.height().to_le_bytes());
    part(image.pixels());
}

/// Replay `log` against `session` and report the final digest.
#[cfg(test)]
pub fn replay(
    session: SessionRuntime,
    log: impl BufRead,
    frame: Option<&std::path::Path>,
) -> AppResult<ReplayReport> {
    replay_with_checkpoints(session, log, frame, CheckpointOptions::default())
}

/// [`replay`] with the checkpoint stream `options` asks for. A comparison
/// that fails ends in [`CheckpointsDiverged`], with no report.
#[cfg(test)]
pub fn replay_with_checkpoints(
    session: SessionRuntime,
    log: impl BufRead,
    frame: Option<&std::path::Path>,
    options: CheckpointOptions,
) -> AppResult<ReplayReport> {
    replay_with_saves(session, log, frame, options, None)
}

/// Replay `log` against `session` with the checkpoint stream `options`
/// asks for (a comparison that fails ends in [`CheckpointsDiverged`], with
/// no report). `saves_dir` is the `--replay-saves` save root the session's
/// slot storage was given (SPEC-021 §3.14).
pub fn replay_with_saves(
    session: SessionRuntime,
    log: impl BufRead,
    frame: Option<&std::path::Path>,
    options: CheckpointOptions,
    saves_dir: Option<PathBuf>,
) -> AppResult<ReplayReport> {
    let mut replay = Replay::with_checkpoints(session, options)?;
    replay.set_saves_dir(saves_dir);
    replay.run(log)?;
    replay.finish(frame)
}

#[cfg(test)]
thread_local! {
    /// SPEC-024a §10 test 9: a checkpoint or a frame is being made.
    static OUTSIDE_SIMULATION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// While it lives, [`OUTSIDE_SIMULATION`] is set.
#[cfg(test)]
struct OutsideSimulation;
#[cfg(test)]
impl OutsideSimulation {
    fn enter() -> Self {
        OUTSIDE_SIMULATION.set(true);
        Self
    }
}
#[cfg(test)]
impl Drop for OutsideSimulation {
    fn drop(&mut self) {
        OUTSIDE_SIMULATION.set(false);
    }
}

#[path = "replay_fight.rs"]
mod fight;
pub use fight::FightReport;
#[cfg(test)]
use fight::FightResult;

#[cfg(test)]
#[path = "replay_fight_tests.rs"]
mod fight_tests;

#[path = "replay_outcomes.rs"]
mod outcomes;
#[cfg(test)]
#[path = "replay_outcomes_tests.rs"]
mod outcomes_tests;

#[path = "replay_saves.rs"]
mod saves;
use saves::Record;
pub use saves::SaveReport;
#[cfg(test)]
use saves::SlotKind;

#[cfg(test)]
#[path = "replay_saves_tests.rs"]
mod saves_tests;

#[path = "replay_checks.rs"]
mod checks;
pub use checks::CheckReport;

#[cfg(test)]
#[path = "replay_checks_tests.rs"]
mod checks_tests;

#[cfg(test)]
#[path = "replay_checkpoint_tests.rs"]
mod checkpoint_tests;

#[cfg(test)]
#[path = "replay_mod_tests.rs"]
mod mod_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{map_preview::test_support::synthetic_corpus, preview::PreviewArgs};

    /// The 960 x 640 window shows the 640 x 480 frame (map and interface
    /// bar) at scale 1, inset 160 x 80. A right-click turns the movement
    /// cursor into the arrow, whose click on the synthetic NPC talks to it;
    /// then its choice is clicked and 1 pressed.
    const DIALOGUE_LOG: &str = r#"{"command_id":1,"kind":"focus","focused":true}
{"command_id":2,"kind":"pointer_moved","x":496.5,"y":250.5}
{"command_id":3,"kind":"pointer_button","button":"Right","pressed":true}
{"command_id":4,"kind":"pointer_button","button":"Right","pressed":false}

{"command_id":5,"kind":"pointer_button","button":"Left","pressed":true}
{"command_id":6,"kind":"pointer_button","button":"Left","pressed":false}
{"command_id":7,"kind":"map_hover","elevation":0,"hex":null,"floor_square":null,"roof_square":null}
{"command_id":8,"kind":"pointer_moved","x":360.5,"y":418.5}
{"command_id":9,"kind":"pointer_button","button":"Left","pressed":true}
{"command_id":10,"kind":"key","physical_key":"Digit1","pressed":true,"repeat":false}
{"command_id":11,"kind":"quit"}
{"command_id":12,"kind":"key","physical_key":"Digit1","pressed":true,"repeat":false}
"#;

    /// A replay's session, started as `--replay-inputs` starts it.
    fn session(args: PreviewArgs) -> SessionRuntime {
        SessionRuntime::start(crate::session::SessionConfig::replay(args))
            .unwrap()
            .unwrap()
    }

    fn args(root: &std::path::Path) -> PreviewArgs {
        PreviewArgs {
            corpus_dir: Some(root.into()),
            preview_map: Some("maps/synthetic.map".into()),
            player_gcd: Some("premade/synthetic.gcd".into()),
            headless: true,
            ..Default::default()
        }
    }

    /// With the Vanilla preset (the default) the dialogue replay and its
    /// idle variant end in the state digests recorded before the Phase 0
    /// shell, debugger and mod work; any change to Vanilla behaviour that
    /// the digest covers fails here. The digests are written in halves.
    #[test]
    fn vanilla_replays_keep_their_recorded_digests() {
        let dir = synthetic_corpus();
        let dialogue = replay_log(dir.path(), DIALOGUE_LOG);
        assert_eq!(
            dialogue.state_sha256,
            concat!(
                "1a641c22334423ebdf4a4304581b843d",
                "db3faf99123d32d6cc33e2be7d11ed2c"
            )
        );
        assert_eq!((dialogue.commands, dialogue.elapsed_ms), (11, 176));
        let idle = DIALOGUE_LOG.replace(r#""button":"Right""#, r#""button":"Middle""#);
        let idle = replay_log(dir.path(), &idle);
        assert_eq!(
            idle.state_sha256,
            concat!(
                "9d63926e7cf5003f5b9b59ec4914d98e",
                "48bb9436aa49c5676adea8ad28b0b8af"
            )
        );
    }

    /// An enhanced session as the desktop logs it: the surface and the
    /// scaling, the session's `enhanced` record (left out for the Vanilla
    /// variant), then a wheel zoom, a middle-button drag across the world,
    /// a right and a left click, and a pixel-wheel zoom back.
    fn enhanced_log(with_record: bool) -> String {
        let record = r#"{"command_id":3,"kind":"enhanced","settings":{"viewport_mode":"unlocked_widescreen","default_zoom":1.0,"smooth_camera":false,"roof_peek":"cursor_xray","ui_scale":null}}"#;
        let mut lines = vec![
            r#"{"command_id":1,"kind":"surface","width":1920,"height":1080}"#,
            r#"{"command_id":2,"kind":"scaling","aspect_fit":true}"#,
        ];
        if with_record {
            lines.push(record);
        }
        lines.extend([
            r#"{"command_id":4,"kind":"tick","now_ms":16}"#,
            r#"{"command_id":5,"kind":"pointer_moved","x":960.5,"y":400.5}"#,
            r#"{"command_id":6,"kind":"wheel","x":0.0,"y":1.0,"unit":"lines"}"#,
            r#"{"command_id":7,"kind":"tick","now_ms":32}"#,
            r#"{"command_id":8,"kind":"pointer_button","button":"Middle","pressed":true}"#,
            r#"{"command_id":9,"kind":"pointer_moved","x":1010.5,"y":430.5}"#,
            r#"{"command_id":10,"kind":"tick","now_ms":48}"#,
            r#"{"command_id":11,"kind":"pointer_moved","x":1100.5,"y":470.5}"#,
            r#"{"command_id":12,"kind":"pointer_button","button":"Middle","pressed":false}"#,
            r#"{"command_id":13,"kind":"tick","now_ms":64}"#,
            r#"{"command_id":14,"kind":"pointer_button","button":"Right","pressed":true}"#,
            r#"{"command_id":15,"kind":"pointer_button","button":"Right","pressed":false}"#,
            r#"{"command_id":16,"kind":"pointer_button","button":"Left","pressed":true}"#,
            r#"{"command_id":17,"kind":"pointer_button","button":"Left","pressed":false}"#,
            r#"{"command_id":18,"kind":"tick","now_ms":80}"#,
            r#"{"command_id":19,"kind":"wheel","x":0.0,"y":-40.0,"unit":"pixels"}"#,
            r#"{"command_id":20,"kind":"tick","now_ms":96}"#,
        ]);
        lines.join("\n") + "\n"
    }

    /// The enhanced log replays to one digest every time. Without its
    /// `enhanced` record the same inputs replay the Vanilla presentation:
    /// the world never selects the enhanced one, routing and the digest
    /// are the Vanilla ones, so the digest is that of a preview that was
    /// never offered it. With the record, the world that takes it shows
    /// the unlocked viewport and its digest covers the enhanced frame.
    /// Vector E (`docs/camera-follow-toggle.md` §7): an enhanced log
    /// written before `camera_follow` existed replays to the digest it
    /// had then (recorded before the change), with the legacy `smooth`
    /// camera; naming `smooth` changes nothing, and a walk under `off`
    /// leaves the view where it was and the digest differs.
    #[test]
    fn enhanced_logs_without_camera_follow_keep_their_digests() {
        let dir = synthetic_corpus();
        let legacy = replay_log(dir.path(), &enhanced_log(true));
        assert_eq!(
            legacy.state_sha256,
            concat!(
                "d915a3b07abf8d9085dd29ffe2e39f8f",
                "f24699f971ccbfe28aabf0641c4888f7"
            )
        );
        let named = enhanced_log(true).replace(
            r#""ui_scale":null}}"#,
            r#""ui_scale":null,"camera_follow":"smooth","camera_recenter_margin":96}}"#,
        );
        assert_ne!(named, enhanced_log(true));
        assert_eq!(replay_log(dir.path(), &named), legacy);
        // A walk of a few hexes: followed without the field, not under
        // `off` (the margin rule does not fire this close).
        let walk = |record: &str| {
            let mut replay = Replay::new(session(args(dir.path()))).unwrap();
            replay
                .run(walk_log(record, 1100.5, 560.5).as_bytes())
                .unwrap();
            let world = interactive_world(&mut replay.session).unwrap();
            let player = world.host.world.get(world.host.world.player).unwrap();
            let hexes = (player.raw.hex, world.host.world.camera_hex);
            (hexes, replay.finish(None).unwrap().state_sha256)
        };
        let (followed, smooth) = walk(ENHANCED_RECORD);
        assert_eq!(followed, (Some(21101), 21101));
        let named = ENHANCED_RECORD.replace(
            r#""ui_scale":null}"#,
            r#""ui_scale":null,"camera_follow":"smooth"}"#,
        );
        assert_eq!(walk(&named).1, smooth);
        let off = ENHANCED_RECORD.replace(
            r#""ui_scale":null}"#,
            r#""ui_scale":null,"camera_follow":"off"}"#,
        );
        let (stayed, digest) = walk(&off);
        assert_eq!(stayed, (Some(21101), 20100));
        assert_ne!(digest, smooth);
        assert_eq!(walk(&off).1, digest, "same log, same digest");
    }

    /// An `enhanced` record as logs before `camera_follow` wrote it.
    const ENHANCED_RECORD: &str = r#"{"command_id":2,"kind":"enhanced","settings":{"viewport_mode":"unlocked_widescreen","default_zoom":1.0,"smooth_camera":false,"roof_peek":"vanilla","ui_scale":null}}"#;

    /// An enhanced session with `record` that clicks the world at `x`, `y`
    /// and walks there for a second.
    fn walk_log(record: &str, x: f64, y: f64) -> String {
        let mut lines = vec![
            r#"{"command_id":1,"kind":"surface","width":1920,"height":1080}"#.to_owned(),
            record.to_owned(),
            r#"{"command_id":3,"kind":"tick","now_ms":16}"#.to_owned(),
            format!(r#"{{"command_id":4,"kind":"pointer_moved","x":{x},"y":{y}}}"#),
            r#"{"command_id":5,"kind":"tick","now_ms":32}"#.to_owned(),
            r#"{"command_id":6,"kind":"pointer_button","button":"Left","pressed":true}"#.to_owned(),
            r#"{"command_id":7,"kind":"pointer_button","button":"Left","pressed":false}"#
                .to_owned(),
        ];
        for (id, now) in (8..).zip((48..=2000).step_by(16)) {
            lines.push(format!(
                r#"{{"command_id":{id},"kind":"tick","now_ms":{now}}}"#
            ));
        }
        lines.join("\n") + "\n"
    }

    #[test]
    fn enhanced_replays_are_deterministic_and_vanilla_without_the_record() {
        let dir = synthetic_corpus();
        let first = replay_log(dir.path(), &enhanced_log(true));
        assert_eq!(first, replay_log(dir.path(), &enhanced_log(true)));
        assert_eq!(first.commands, 20);
        assert_eq!(first.elapsed_ms, 96);
        let vanilla = replay_log(dir.path(), &enhanced_log(false));
        assert_eq!(vanilla.commands, 19);
        assert_eq!(vanilla, replay_log(dir.path(), &enhanced_log(false)));
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(enhanced_log(false).as_bytes()).unwrap();
        assert!(replay.layout().is_none(), "no record: Vanilla routing");
        assert_eq!(replay.pixel(), Some([382, 209]));
        assert!(
            interactive_world(&mut replay.session)
                .unwrap()
                .enhanced()
                .is_none()
        );
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(enhanced_log(true).as_bytes()).unwrap();
        let selected = interactive_world(&mut replay.session).unwrap().enhanced();
        match selected {
            // The world presents the enhanced frame: the routing and the
            // digest follow it, so the digest is not the Vanilla one.
            Some(settings) => {
                assert_eq!(settings.viewport, ViewportMode::Unlocked);
                let layout = replay.layout().expect("the unlocked viewport");
                assert_eq!(layout.surface, [1920, 1080]);
                assert_ne!(first.state_sha256, vanilla.state_sha256);
            }
            // A world without the enhanced presentation keeps Vanilla.
            None => {
                assert!(replay.layout().is_none());
                assert_eq!(first.state_sha256, vanilla.state_sha256);
            }
        }
    }

    /// A touch session's log, as the desktop writes it: each gesture's
    /// actions as the mouse records they are, between frame ticks.
    struct TouchLog {
        out: Vec<u8>,
        ids: vault_core::SequenceIds,
        touch: crate::touch::TouchGestures,
        now: u64,
        /// The context's camera and held-menu flags, as the shell would
        /// read them from the world.
        camera: bool,
        menu: bool,
    }
    impl TouchLog {
        fn empty(camera: bool) -> Self {
            Self {
                out: Vec::new(),
                ids: Default::default(),
                touch: Default::default(),
                now: 0,
                camera,
                menu: false,
            }
        }
        fn new(touch_ui: bool) -> Self {
            let mut log = Self::empty(true);
            log.push(InputCommand::Surface {
                width: 1920,
                height: 1080,
            });
            log.push(InputCommand::Scaling {
                aspect_fit: true,
                reader_text_scale: None,
                seamless_preload: None,
            });
            log.push(InputCommand::Enhanced {
                settings: EnhancedSettings {
                    smooth_camera: false,
                    ..Default::default()
                }
                .into(),
            });
            if touch_ui {
                log.push(InputCommand::TouchUi { enabled: true });
            }
            log.tick();
            log
        }
        fn push(&mut self, command: InputCommand) {
            crate::input::write_command(&mut self.out, &mut self.ids, &command).unwrap();
        }
        fn tick(&mut self) {
            self.now += 16;
            for action in self.touch.poll(self.now) {
                self.push(action.command());
            }
            self.push(InputCommand::Tick { now_ms: self.now });
        }
        fn feed(&mut self, phase: winit::event::TouchPhase, id: u64, at: [f64; 2], button: bool) {
            let context = crate::touch::TouchContext {
                camera: self.camera,
                button,
                menu: self.menu,
            };
            for action in self.touch.feed(phase, id, at, self.now, context) {
                self.push(action.command());
            }
            self.tick();
        }
        fn take(&mut self) -> String {
            String::from_utf8(std::mem::take(&mut self.out)).unwrap()
        }
    }

    /// A one-finger hold is the mouse's press and hold, in the Vanilla
    /// frame: still for `HOLD_PRESS_MS` the left button goes down, the
    /// game's own held-button pulse opens the action menu by
    /// `LONG_PRESS_MS`, the finger slides through it, and the lift picks
    /// an entry, closing it. (The mouse's hold over the same spot is the
    /// action-menu test below.)
    #[test]
    fn a_touch_hold_opens_the_action_menu_and_the_lift_picks() {
        use crate::touch::LONG_PRESS_MS;
        use winit::event::TouchPhase::{Ended, Moved, Started};
        let dir = synthetic_corpus();
        let mut log = TouchLog::empty(false);
        log.push(InputCommand::Surface {
            width: 1920,
            height: 1280,
        });
        log.push(InputCommand::TouchUi { enabled: true });
        log.tick();
        // The arrow cursor first (a right click on the window): the action
        // menu opens in arrow mode.
        let at = [993.0, 501.0];
        log.push(InputCommand::PointerMoved { x: at[0], y: at[1] });
        log.tick();
        for pressed in [true, false] {
            log.push(InputCommand::PointerButton {
                button: "Right".into(),
                pressed,
            });
        }
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        let open =
            |replay: &mut Replay| interactive_world(&mut replay.session).unwrap().menu_open();
        log.feed(Started, 1, at, false);
        let landed = log.now;
        // The press goes out at the frame `HOLD_PRESS_MS` after the
        // landing, and the menu opens within a frame of `LONG_PRESS_MS`.
        while log.now < landed + LONG_PRESS_MS - 64 {
            log.tick();
        }
        replay.run(log.take().as_bytes()).unwrap();
        assert!(!open(&mut replay), "not before the hold's time");
        while log.now < landed + LONG_PRESS_MS + 16 {
            log.tick();
        }
        replay.run(log.take().as_bytes()).unwrap();
        assert_eq!(replay.pixel(), Some([336, 170]));
        assert!(open(&mut replay), "the hold opens the action menu");
        // Sliding through the entries keeps it open; the lift picks.
        log.menu = true;
        log.feed(Moved, 1, [993.0, 541.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        assert!(open(&mut replay));
        log.feed(Ended, 1, [993.0, 541.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        assert!(!open(&mut replay), "the lift picks an entry");
        // A quick tap at the same spot is a click, no menu.
        log.menu = false;
        log.feed(Started, 2, at, false);
        log.feed(Ended, 2, at, false);
        for _ in 0..40 {
            log.tick();
        }
        replay.run(log.take().as_bytes()).unwrap();
        assert!(!open(&mut replay));
    }

    /// Drag, pinch, two-finger tap and a bar button, replayed: the drag
    /// pans, the pinch zooms about its midpoint and clamps at 3.0, the
    /// two-finger tap cycles the cursor, and the INV button opens the
    /// inventory only when the log says the touch UI was on.
    #[test]
    fn touch_gestures_replay_as_the_mouse_records_they_are() {
        use winit::event::TouchPhase::{Ended, Moved, Started};
        let dir = synthetic_corpus();
        fn world(replay: &mut Replay) -> &mut MapPreview {
            interactive_world(&mut replay.session).unwrap()
        }
        let mut log = TouchLog::new(true);
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(log.take().as_bytes()).unwrap();
        let layout = replay.layout().expect("the unlocked viewport");
        let origin = |replay: &mut Replay| world(replay).enhanced_view().unwrap().grid.origin;
        // A drag pans by the finger's motion.
        let before = origin(&mut replay);
        log.feed(Started, 1, [900.0, 400.0], false);
        log.feed(Moved, 1, [960.0, 430.0], false);
        log.feed(Moved, 1, [990.0, 445.0], false);
        log.feed(Ended, 1, [990.0, 445.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        let after = origin(&mut replay);
        let per_world = f64::from(layout.ui_scale * layout.zoom);
        assert_eq!(
            [after[0] - before[0], after[1] - before[1]],
            [
                (90.0 / per_world).round() as i64,
                (45.0 / per_world).round() as i64
            ],
            "{before:?} -> {after:?}"
        );
        // A pinch spreading 3x in one move zooms to the limit about the
        // fingers' midpoint then, and spreading further stays there.
        let mid = [1100.0, 500.0];
        let grid_point = |replay: &mut Replay| {
            let layout = replay.layout().unwrap();
            let world = layout.world_point(mid).unwrap();
            let origin = origin(replay);
            [world[0] - origin[0] as f64, world[1] - origin[1] as f64]
        };
        let anchored = grid_point(&mut replay);
        log.feed(Started, 1, [800.0, 500.0], false);
        log.feed(Started, 2, [1000.0, 500.0], false);
        log.feed(Moved, 2, [1400.0, 500.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        assert!((replay.session.enhanced_zoom() - 3.0).abs() < 1e-4);
        let moved = grid_point(&mut replay);
        for axis in 0..2 {
            assert!(
                (moved[axis] - anchored[axis]).abs() <= 1.5,
                "{anchored:?} -> {moved:?}"
            );
        }
        log.feed(Moved, 1, [400.0, 500.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        assert_eq!(replay.session.enhanced_zoom(), 3.0);
        // Halving the spread from there halves the zoom: the excess was
        // never stored.
        log.feed(Moved, 2, [900.0, 500.0], false);
        log.feed(Ended, 1, [400.0, 500.0], false);
        log.feed(Ended, 2, [900.0, 500.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        assert!((replay.session.enhanced_zoom() - 1.5).abs() < 1e-4);
        // A two-finger tap is a right click: the cursor mode cycles.
        let mode = world(&mut replay).mode_name();
        log.feed(Started, 1, [900.0, 500.0], false);
        log.feed(Started, 2, [1000.0, 500.0], false);
        log.feed(Ended, 2, [1000.0, 500.0], false);
        log.feed(Ended, 1, [900.0, 500.0], false);
        replay.run(log.take().as_bytes()).unwrap();
        assert_ne!(world(&mut replay).mode_name(), mode);
        // The INV button, pressed when the finger lands.
        let layout = replay.layout().unwrap();
        let inventory = world(&mut replay)
            .touch_bar()
            .into_iter()
            .find(|(button, _)| button.label() == "INV")
            .unwrap()
            .1;
        let scale = f64::from(layout.ui_scale);
        let at = [
            f64::from(layout.ui_rect[0]) + (f64::from(inventory.x + 20) + 0.5) * scale,
            f64::from(layout.ui_rect[1]) + (f64::from(inventory.y + 20) + 0.5) * scale,
        ];
        log.feed(Started, 1, at, true);
        log.feed(Ended, 1, at, true);
        let rest = log.take();
        assert!(rest.contains(r#""kind":"pointer_button","button":"Left","pressed":true"#));
        replay.run(rest.as_bytes()).unwrap();
        assert!(world(&mut replay).touch_bar().is_empty());
        // The whole log replays to one digest, and differs without the
        // `touch_ui` record (the bar is not drawn and takes no press).
        let whole = |touch_ui: bool| {
            let mut log = TouchLog::new(touch_ui);
            log.feed(Started, 1, at, touch_ui);
            log.feed(Ended, 1, at, touch_ui);
            replay_log(dir.path(), &log.take())
        };
        assert_eq!(whole(true), whole(true));
        assert_ne!(whole(true).state_sha256, whole(false).state_sha256);
    }

    /// A timed session as the desktop logs it, with an Alt+F change to
    /// `speed` after the second frame when it names one: a movement click
    /// a few hexes from the player, frames every 16 ms for a while (the
    /// walk under way), then one at 30 s.
    fn speed_log(speed: Option<&str>) -> String {
        let mut lines = vec![
            r#"{"command_id":1,"kind":"surface","width":960,"height":640}"#.to_owned(),
            r#"{"command_id":2,"kind":"tick","now_ms":16}"#.to_owned(),
            r#"{"command_id":3,"kind":"tick","now_ms":32}"#.to_owned(),
        ];
        if let Some(speed) = speed {
            lines.push(format!(
                r#"{{"command_id":4,"kind":"game_speed","speed":{speed}}}"#
            ));
        }
        lines.extend([
            r#"{"command_id":5,"kind":"pointer_moved","x":600.5,"y":330.5}"#.to_owned(),
            r#"{"command_id":6,"kind":"tick","now_ms":48}"#.to_owned(),
            r#"{"command_id":7,"kind":"pointer_button","button":"Left","pressed":true}"#.to_owned(),
            r#"{"command_id":8,"kind":"pointer_button","button":"Left","pressed":false}"#
                .to_owned(),
        ]);
        let mut id = 9;
        for now in (64..=1200).step_by(16) {
            lines.push(format!(
                r#"{{"command_id":{id},"kind":"tick","now_ms":{now}}}"#
            ));
            id += 1;
        }
        lines.push(format!(
            r#"{{"command_id":{id},"kind":"tick","now_ms":30000}}"#
        ));
        lines.join("\n") + "\n"
    }
    /// Where the player stands after replaying `log` up to its 240 ms
    /// frame, the walk under way.
    fn player_hex_midway(
        root: &std::path::Path,
        preset: vault_core::EnginePreset,
        log: &str,
    ) -> Option<i32> {
        let midway: String = log
            .lines()
            .take_while(|line| !line.contains(r#""now_ms":256}"#))
            .map(|line| format!("{line}\n"))
            .collect();
        let mut replay = Replay::new(session(speed_args(root, preset))).unwrap();
        replay.run(midway.as_bytes()).unwrap();
        let world = interactive_world(&mut replay.session).unwrap();
        world.host.world.get(world.host.world.player)?.raw.hex
    }
    fn speed_args(root: &std::path::Path, preset: vault_core::EnginePreset) -> PreviewArgs {
        PreviewArgs {
            preset,
            ..args(root)
        }
    }
    /// The world's clock and the digest after replaying `log`.
    fn speed_replay(
        root: &std::path::Path,
        preset: vault_core::EnginePreset,
        log: &str,
    ) -> (u64, ReplayReport) {
        let mut replay = Replay::new(session(speed_args(root, preset))).unwrap();
        replay.run(log.as_bytes()).unwrap();
        let world = interactive_world(&mut replay.session).unwrap();
        let elapsed = world.host.world.elapsed_ms;
        (elapsed, replay.finish(None).unwrap())
    }

    /// The enhanced preset's logged Alt+F change applies where the desktop
    /// made it: the world runs at 2.0x from there, the same way on every
    /// replay, and the state differs from the log without the change.
    /// Under Vanilla the record changes nothing.
    #[test]
    fn logged_game_speed_changes_replay_deterministically() {
        use vault_core::EnginePreset::{Enhanced, Vanilla};
        let dir = synthetic_corpus();
        let root = dir.path();
        let (elapsed, first) = speed_replay(root, Enhanced, &speed_log(Some("2.0")));
        // 32 ms at 1.0x, then 29968 ms at 2.0x.
        assert_eq!(elapsed, 32 + 2 * (30000 - 32));
        assert_eq!(first.elapsed_ms, 30000, "the shell clock");
        assert_eq!(
            first,
            speed_replay(root, Enhanced, &speed_log(Some("2.0"))).1,
            "same log, same digest"
        );
        let (normal, plain) = speed_replay(root, Enhanced, &speed_log(None));
        assert_eq!(normal, 30000);
        // Midway the faster walk is further along; both end on the hex
        // clicked, and both digests repeat.
        let fast_midway = player_hex_midway(root, Enhanced, &speed_log(Some("2.0")));
        let slow_midway = player_hex_midway(root, Enhanced, &speed_log(None));
        assert_ne!(fast_midway, slow_midway, "the 2.0x walk is ahead at 240 ms");
        assert_eq!(plain, speed_replay(root, Enhanced, &speed_log(None)).1);
        // 1.5x, written as a whole or a fraction.
        let (fast, _) = speed_replay(root, Enhanced, &speed_log(Some("1.5")));
        assert_eq!(fast, 32 + 3 * (30000 - 32) / 2);
        // Vanilla: the shell clock, and the digest of the log without it.
        let (vanilla, ignored) = speed_replay(root, Vanilla, &speed_log(Some("2.0")));
        assert_eq!(vanilla, 30000);
        assert_eq!(
            ignored.state_sha256,
            speed_replay(root, Vanilla, &speed_log(None)).1.state_sha256
        );
        assert_eq!(
            player_hex_midway(root, Vanilla, &speed_log(Some("2.0"))),
            player_hex_midway(root, Vanilla, &speed_log(None))
        );
        // A speed the shell never logs is refused.
        let mut replay = Replay::new(session(speed_args(root, Enhanced))).unwrap();
        let error = replay.run(speed_log(Some("3")).as_bytes()).unwrap_err();
        assert!(error.to_string().contains("game speed 3"), "{error}");
    }

    #[test]
    fn the_enhanced_routing_helpers_map_both_layers() {
        let layout = EnhancedLayout::compute([1280, 960], Some(2.0), 1.0).unwrap();
        // The frame spans the window at scale 2: the bar is the bottom 200.
        let at = pointer_at(&layout, Some([101.0, 801.0]));
        assert_eq!(at.ui, Some([50, 400]));
        assert_eq!(at.world, None);
        assert!(!at.side);
        let at = pointer_at(&layout, Some([101.0, 101.0]));
        assert_eq!(at.world, Some([50.5, 50.5]));
        assert_eq!(
            pointer_at(&layout, None),
            PointerAt {
                ui: None,
                world: None,
                side: false
            }
        );
        let wide = EnhancedLayout::compute([1920, 960], Some(2.0), 1.0).unwrap();
        assert!(pointer_at(&wide, Some([10.0, 900.0])).side);
        assert_eq!(pointer_button("Left"), Some(PointerButton::Left));
        assert_eq!(pointer_button("Right"), Some(PointerButton::Right));
        assert_eq!(pointer_button("Middle"), Some(PointerButton::Middle));
        assert_eq!(pointer_button("Back"), None);
        assert_eq!(wheel_lines(-2.0, WheelUnit::Lines), -2.0);
        assert_eq!(wheel_lines(80.0, WheelUnit::Pixels), 2.0);
        let settings = EnhancedSettings::default();
        let fixed = toggled_viewport(settings);
        assert_eq!(fixed.viewport, ViewportMode::Fixed);
        assert_eq!(toggled_viewport(fixed), settings);
    }

    /// A logged `scaling` record maps the pointer through the aspect-fit
    /// viewport (1440 x 1080 at x 240, scale 2.25, on a 1920 x 1080 surface); without
    /// one the replay keeps integer scaling (1280 x 960 at 320, 60).
    #[test]
    fn a_logged_scaling_mode_maps_the_replayed_pointer() {
        let dir = synthetic_corpus();
        let log = |scaling: &str| {
            format!(
                "{{\"command_id\":1,\"kind\":\"surface\",\"width\":1920,\"height\":1080}}\n\
                 {scaling}\
                 {{\"command_id\":3,\"kind\":\"pointer_moved\",\"x\":250.5,\"y\":10.5}}\n"
            )
        };
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay
            .run(log("{\"command_id\":2,\"kind\":\"scaling\",\"aspect_fit\":true}\n").as_bytes())
            .unwrap();
        assert_eq!(replay.pixel(), Some([4, 4]));
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(log("").as_bytes()).unwrap();
        assert_eq!(replay.pixel(), Some([0, 0]));
    }

    #[test]
    fn replays_a_dialogue_log_deterministically_and_stops_at_quit() {
        let dir = synthetic_corpus();
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(DIALOGUE_LOG.as_bytes()).unwrap();
        let AssetPreview::Map(map) = &*replay.session else {
            panic!("map preview expected");
        };
        // The arrow click opened the conversation; the choices closed it.
        assert!(map.selected.is_some());
        assert!(!map.host.world.dialogue.open);
        assert!(map.host.library.palette_cycling);
        assert_eq!(replay.surface, INITIAL_SURFACE);
        let first = replay.finish(None).unwrap();
        assert_eq!((first.commands, first.elapsed_ms), (11, 11 * FRAME_MS));
        assert_eq!(first.state_sha256.len(), 64);
        let again = replay_log(dir.path(), DIALOGUE_LOG);
        assert_eq!(again, first, "same log, same digest");
        // Without the conversation the final state differs.
        let idle = DIALOGUE_LOG.replace(r#""button":"Right""#, r#""button":"Middle""#);
        let idle = replay_log(dir.path(), &idle);
        assert_eq!(idle.commands, first.commands);
        assert_ne!(idle.state_sha256, first.state_sha256);
    }

    fn replay_log(root: &std::path::Path, log: &str) -> ReplayReport {
        replay(session(args(root)), log.as_bytes(), None).unwrap()
    }

    /// The fixture's item prototype (a container).
    const ITEM_PID: u32 = 1;

    fn key(id: u64, key: &str) -> String {
        format!(
            r#"{{"command_id":{id},"kind":"key","physical_key":"{key}","pressed":true,"repeat":false}}"#
        )
    }
    /// What the desktop logs when the overlay's spawner commits one item:
    /// F9 opens the overlay, F8 five times reaches the spawner, the PID
    /// is typed and Enter commits; the shell then logs the committed
    /// command as its own record.
    fn spawn_log(with_record: bool) -> String {
        let mut lines = vec![key(1, "F9")];
        for id in 2..=6 {
            lines.push(key(id, "F8"));
        }
        lines.push(key(7, "Digit1"));
        lines.push(key(8, "Enter"));
        if with_record {
            lines.push(format!(
                r#"{{"command_id":9,"kind":"debug","command":{{"op":"spawn_item","pid":{ITEM_PID},"quantity":1}}}}"#
            ));
        }
        lines.join("\n") + "\n"
    }
    /// The state fixture with its map also saved under an 8.3 name, so a
    /// central save can be built and the digest covers the player's
    /// inventory and the campaign variables.
    fn debug_corpus() -> tempfile::TempDir {
        let dir = synthetic_corpus();
        std::fs::copy(
            dir.path().join("maps/synthetic.map"),
            dir.path().join("maps/synth.map"),
        )
        .unwrap();
        dir
    }
    fn debug_args(root: &std::path::Path) -> PreviewArgs {
        PreviewArgs {
            preview_map: Some("maps/synth.map".into()),
            ..args(root)
        }
    }
    fn debug_replay(root: &std::path::Path, log: &str) -> ReplayReport {
        replay(session(debug_args(root)), log.as_bytes(), None).unwrap()
    }
    fn carried(replay: &mut Replay) -> i32 {
        let world = interactive_world(&mut replay.session).unwrap();
        let player = world.host.world.player;
        world.host.world.inventory_count(player, ITEM_PID)
    }

    #[test]
    fn logged_debug_commands_apply_once_and_replay_identically() {
        let dir = debug_corpus();
        let start = {
            let mut replay = Replay::new(session(debug_args(dir.path()))).unwrap();
            carried(&mut replay)
        };
        // The overlay's own commit in a replay is discarded; only the
        // logged record applies, so the item is created exactly once.
        let mut replay = Replay::new(session(debug_args(dir.path()))).unwrap();
        replay.run(spawn_log(true).as_bytes()).unwrap();
        assert_eq!(carried(&mut replay), start + 1);
        assert!(
            interactive_world(&mut replay.session)
                .unwrap()
                .take_debug_commands()
                .is_empty()
        );
        let first = replay.finish(None).unwrap();
        assert_eq!(first, debug_replay(dir.path(), &spawn_log(true)));
        // Without the record nothing is created, and the digest differs.
        let mut replay = Replay::new(session(debug_args(dir.path()))).unwrap();
        replay.run(spawn_log(false).as_bytes()).unwrap();
        assert_eq!(carried(&mut replay), start);
        assert_ne!(
            replay.finish(None).unwrap().state_sha256,
            first.state_sha256
        );

        // A record applies with the overlay closed too, and a refused one
        // changes nothing.
        let log = [
            r#"{"command_id":1,"kind":"debug","command":{"op":"set_global_var","index":0,"value":4242}}"#,
            r#"{"command_id":2,"kind":"debug","command":{"op":"set_global_var","index":999999,"value":1}}"#,
            r#"{"command_id":3,"kind":"debug","command":{"op":"spawn_item","pid":1,"quantity":2}}"#,
        ]
        .join("\n");
        let mut replay = Replay::new(session(debug_args(dir.path()))).unwrap();
        replay.run(log.as_bytes()).unwrap();
        assert_eq!(carried(&mut replay), start + 2);
        let world = interactive_world(&mut replay.session).unwrap();
        assert_eq!(world.host.world.gvars.as_ref().unwrap()[0], 4242);
        assert!(!world.debug_enabled());
        let once = replay.finish(None).unwrap();
        assert_eq!(once.commands, 3);
        assert_eq!(
            once,
            debug_replay(dir.path(), &log),
            "same log, same digest"
        );
    }

    #[test]
    fn the_desktop_hook_logs_then_applies_and_its_log_replays_the_same_state() {
        let dir = debug_corpus();
        let mut desktop = debug_args(dir.path()).load().unwrap().unwrap();
        let mut ids = vault_core::SequenceIds::default();
        let mut log = Vec::new();
        let mut write = |log: &mut Vec<u8>, command: &InputCommand| {
            crate::input::write_command(log, &mut ids, command)
        };
        let keys = [
            KeyCode::F9,
            KeyCode::F8,
            KeyCode::F8,
            KeyCode::Digit7,
            KeyCode::Enter,
        ];
        for key in keys {
            let physical_key = serde_json::to_value(key)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string();
            write(
                &mut log,
                &InputCommand::Key {
                    physical_key,
                    pressed: true,
                    repeat: false,
                },
            )
            .unwrap();
            desktop.tick(0).unwrap();
            desktop.step(key);
            drain_debug_commands(&mut desktop, |command| write(&mut log, command)).unwrap();
        }
        let text = String::from_utf8(log).unwrap();
        assert!(
            text.contains(
                r#""kind":"debug","command":{"op":"set_global_var","index":0,"value":7}"#
            ),
            "{text}"
        );
        let world = interactive_world(&mut desktop).unwrap();
        assert_eq!(world.host.world.gvars.as_ref().unwrap()[0], 7);
        assert!(world.take_debug_commands().is_empty(), "drained");
        let mut replay = Replay::new(session(debug_args(dir.path()))).unwrap();
        replay.run(text.as_bytes()).unwrap();
        let world = interactive_world(&mut replay.session).unwrap();
        assert_eq!(world.host.world.gvars.as_ref().unwrap()[0], 7);
        assert!(world.debug_enabled());
    }

    #[test]
    fn resizes_move_the_picking_geometry_and_bad_logs_fail() {
        let dir = synthetic_corpus();
        // At 1920 x 1280 the frame is drawn at scale 2, inset 320 x 160: the
        // NPC's window position moves accordingly.
        let log = r#"{"command_id":1,"kind":"resize","width":1920,"height":1280}
{"command_id":2,"kind":"pointer_moved","x":993.0,"y":501.0}
{"command_id":3,"kind":"pointer_button","button":"Right","pressed":true}
{"command_id":4,"kind":"pointer_button","button":"Left","pressed":true}
{"command_id":5,"kind":"pointer_button","button":"Left","pressed":false}
"#;
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(log.as_bytes()).unwrap();
        assert_eq!(replay.pixel(), Some([336, 170]));
        let AssetPreview::Map(map) = &*replay.session else {
            panic!("map preview expected");
        };
        assert!(map.selected.is_some());
        // H3: presses in the letterbox map to the nearest frame pixel, as
        // hover does.
        replay.pointer = Some([10.0, 1270.0]);
        assert_eq!(replay.pixel(), Some([0, 479]));
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        // Identifiers must increase: a repeated one is a merged or edited log.
        let repeated = r#"{"command_id":2,"kind":"focus","focused":true}
{"command_id":2,"kind":"focus","focused":false}
"#;
        let error = replay.run(repeated.as_bytes()).unwrap_err();
        assert!(error.to_string().contains("line 2"), "{error}");
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        assert!(
            replay
                .run(&b"{\"command_id\":1,\"kind\":\"jump\"}\n"[..])
                .is_err()
        );
    }

    #[test]
    fn timed_logs_replay_their_surface_frames_and_key_repeats() {
        let dir = synthetic_corpus();
        // D-11: the log opens with the physical surface (a HiDPI window of
        // 1920 x 1280 draws the frame at scale 2, inset 320 x 160), and its
        // ticks are the only clock. A right-click turns the cursor into the
        // arrow over the NPC and the left button goes down at 32 ms; the
        // action menu opens on the first frame more than 250 ms later
        // (SPEC-014 §3.28).
        let hold = |last: u64| {
            format!(
                r#"{{"command_id":1,"kind":"surface","width":1920,"height":1280}}
{{"command_id":2,"kind":"tick","now_ms":16}}
{{"command_id":3,"kind":"pointer_moved","x":993.0,"y":501.0}}
{{"command_id":4,"kind":"tick","now_ms":32}}
{{"command_id":5,"kind":"pointer_button","button":"Right","pressed":true}}
{{"command_id":6,"kind":"pointer_button","button":"Left","pressed":true}}
{{"command_id":7,"kind":"tick","now_ms":{last}}}
"#
            )
        };
        let menu = |last: u64| {
            let mut replay = Replay::new(session(args(dir.path()))).unwrap();
            replay.run(hold(last).as_bytes()).unwrap();
            assert_eq!(replay.pixel(), Some([336, 170]));
            assert_eq!((replay.now, replay.commands), (last, 7));
            let AssetPreview::Map(map) = &*replay.session else {
                panic!("map preview expected");
            };
            map.menu_open()
        };
        assert!(!menu(282), "250 ms is not more than 250");
        assert!(menu(283));
        // SPEC-014 §3.29: a held arrow repeats on the logged frames, more
        // than 500 ms after the frame that saw the press (32 ms), while the
        // OS repeat is ignored: two scroll steps in all.
        let keys = r#"{"command_id":1,"kind":"surface","width":960,"height":640}
{"command_id":2,"kind":"tick","now_ms":16}
{"command_id":3,"kind":"key","physical_key":"ArrowRight","pressed":true,"repeat":false}
{"command_id":4,"kind":"tick","now_ms":32}
{"command_id":5,"kind":"tick","now_ms":532}
{"command_id":6,"kind":"key","physical_key":"ArrowRight","pressed":true,"repeat":true}
{"command_id":7,"kind":"tick","now_ms":548}
{"command_id":8,"kind":"tick","now_ms":564}
{"command_id":9,"kind":"key","physical_key":"ArrowRight","pressed":false,"repeat":false}
{"command_id":10,"kind":"tick","now_ms":2000}
"#;
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        replay.run(keys.as_bytes()).unwrap();
        let AssetPreview::Map(map) = &*replay.session else {
            panic!("map preview expected");
        };
        let Some(AssetPreview::Map(mut desktop)) = args(dir.path()).load().unwrap() else {
            panic!("map preview expected");
        };
        let start = desktop.host.world.camera_hex;
        for now in [16, 548] {
            desktop.tick(now).unwrap();
            assert!(desktop.step(KeyCode::ArrowRight));
        }
        assert_ne!(desktop.host.world.camera_hex, start);
        assert_eq!(map.host.world.camera_hex, desktop.host.world.camera_hex);
        assert_eq!(replay.now, 2000);
        // Frame times must not go back.
        let mut replay = Replay::new(session(args(dir.path()))).unwrap();
        let back = r#"{"command_id":1,"kind":"surface","width":960,"height":640}
{"command_id":2,"kind":"tick","now_ms":50}
{"command_id":3,"kind":"tick","now_ms":40}
"#;
        let error = replay.run(back.as_bytes()).unwrap_err();
        assert!(error.to_string().contains("line 3"), "{error}");
    }

    #[test]
    fn headless_worlds_complete_movies_instead_of_waiting_for_them() {
        let dir = synthetic_corpus();
        crate::movie::tests::movie_corpus(dir.path());
        let mut desktop = args(dir.path());
        desktop.startup_movies = true;
        desktop.headless = false;
        let Some(AssetPreview::Map(map)) = desktop.load().unwrap() else {
            panic!("map preview expected");
        };
        assert!(map.movie_active(), "the desktop presents the intro");
        assert_eq!(map.host.movie_policy, MoviePolicy::WaitUntilFinished);
        desktop.headless = true;
        let Some(AssetPreview::Map(mut map)) = desktop.load().unwrap() else {
            panic!("map preview expected");
        };
        assert!(!map.movie_active(), "headless: nothing to wait for");
        assert_eq!(
            map.host.world.persistence.movies[vault_core::movie::INTRO],
            1
        );
        // Later requests complete too, and the world keeps running.
        assert!(map.host.play_game_movie(vault_core::movie::INTRO, 0));
        let ticks = map.host.world.clock.ticks;
        map.tick(1000).unwrap();
        assert!(!map.movie_active());
        assert!(map.host.world.clock.ticks > ticks);
    }

    /// A replay of `log` from `args` whose worlds draw through `renderer`:
    /// after each record, the composed frame (the enhanced frame's world
    /// canvas and interface while the world shows one, else the Vanilla
    /// frame), then the final report.
    fn render_path_replay(
        args: PreviewArgs,
        renderer: crate::map_preview::SharedRenderer,
        log: &str,
    ) -> (Vec<Vec<u8>>, ReplayReport) {
        let mut session = session(args);
        interactive_world(&mut session)
            .unwrap()
            .set_scene_renderer(renderer);
        let mut replay = Replay::new(session).unwrap();
        let mut frames = Vec::new();
        for line in log.lines() {
            replay.run(format!("{line}\n").as_bytes()).unwrap();
            let frame = match replay.enhanced_frame().unwrap() {
                Some(frame) => [frame.world.pixels(), frame.ui.pixels()].concat(),
                None => replay.session.image().unwrap().pixels().to_vec(),
            };
            frames.push(frame);
        }
        (frames, replay.finish(None).unwrap())
    }

    /// SPEC-022 §3.13 rule 2 and §4 T13: a log replays to the same frames
    /// and the same digest on both render paths. The instanced path (here
    /// on `instanced`) drew the supported frames itself, and the frames it
    /// refused were drawn by the reference path, so they are equal too.
    /// Returns the instanced session's refreshes and refusal causes.
    fn assert_replays_match(
        args: &PreviewArgs,
        log: &str,
        instanced: crate::map_preview::SharedRenderer,
    ) -> (vault_debug::FrameRender, Vec<&'static str>) {
        let reference = crate::map_preview::SharedRenderer::default();
        let (expected, expected_report) = render_path_replay(args.clone(), reference.clone(), log);
        let (frames, report) = render_path_replay(args.clone(), instanced.clone(), log);
        assert_eq!(expected.len(), frames.len());
        for (index, (expected, frame)) in expected.iter().zip(&frames).enumerate() {
            assert!(
                expected == frame,
                "record {} differs between the paths",
                index + 1
            );
        }
        assert_eq!(report, expected_report);
        // A plain replay (no extra compositions) also ends in that digest.
        let plain = |renderer: crate::map_preview::SharedRenderer| {
            let mut session = session(args.clone());
            interactive_world(&mut session)
                .unwrap()
                .set_scene_renderer(renderer);
            replay(session, log.as_bytes(), None).unwrap()
        };
        assert_eq!(plain(instanced.clone()), plain(reference.clone()));
        let totals = reference.session_totals();
        assert_eq!(totals.refreshes(), totals.reference, "{totals:?}");
        assert!(reference.logged_causes().is_empty());
        (instanced.session_totals(), instanced.logged_causes())
    }

    /// The Vanilla dialogue log: every refresh is supported (no shroud, no
    /// roof peek) and drawn by the instanced path, on the CPU executor.
    #[test]
    fn a_vanilla_replay_is_the_same_on_both_render_paths() {
        let dir = synthetic_corpus();
        let renderer = crate::map_preview::test_support::cpu_renderer();
        let (totals, causes) = assert_replays_match(&args(dir.path()), DIALOGUE_LOG, renderer);
        assert!(totals.instanced > 0, "{totals:?}");
        assert_eq!(totals.refused, 0, "{totals:?} {causes:?}");
        assert_eq!(totals.reference, 0, "{totals:?}");
        assert!(totals.draws < totals.instances, "{totals:?}");
    }

    /// The enhanced log: its unlocked world canvas has the shroud past the
    /// grid, which the instanced path draws in layer 3 (SPEC-022 §3.3), so
    /// no refresh falls back; the frames and the digest are the reference's.
    #[test]
    fn an_enhanced_replay_draws_instanced_and_matches() {
        let dir = synthetic_corpus();
        let args = PreviewArgs {
            preset: vault_core::EnginePreset::Enhanced,
            ..args(dir.path())
        };
        let renderer = crate::map_preview::test_support::cpu_renderer();
        let (totals, causes) = assert_replays_match(&args, &enhanced_log(true), renderer.clone());
        assert!(totals.instanced > 0, "{totals:?}");
        assert_eq!(totals.refused, 0, "{totals:?} {causes:?}");
        assert!(causes.is_empty(), "{causes:?}");
        // The record without the enhanced presentation: Vanilla frames,
        // drawn instanced.
        let renderer = crate::map_preview::test_support::cpu_renderer();
        let (totals, _) = assert_replays_match(&args, &enhanced_log(false), renderer);
        assert!(totals.instanced > 0, "{totals:?}");
    }

    /// SPEC-022 §4 T11/T13 on the GPU: both logs replay to the reference's
    /// frames and digests (a GPU test: it skips without an adapter unless
    /// `VAULT_REQUIRE_GPU=1`).
    #[test]
    fn replays_on_the_gpu_match_the_reference() {
        use crate::map_preview::{SharedRenderer, test_support};
        let _gpu = test_support::gpu_lock();
        let Some(gpu) = test_support::gpu_renderer() else {
            return;
        };
        let renderer = SharedRenderer::from_renderer(gpu);
        let dir = synthetic_corpus();
        let (vanilla, causes) =
            assert_replays_match(&args(dir.path()), DIALOGUE_LOG, renderer.clone());
        if causes.is_empty() {
            assert!(vanilla.instanced > 0 && vanilla.refused == 0, "{vanilla:?}");
        }
        let enhanced = PreviewArgs {
            preset: vault_core::EnginePreset::Enhanced,
            ..args(dir.path())
        };
        let (totals, causes) = assert_replays_match(&enhanced, &enhanced_log(true), renderer);
        println!("GPU replays: {vanilla:?} then {totals:?}, fallbacks {causes:?}");
        assert_eq!(totals.refused, 0, "{totals:?} {causes:?}");
    }

    /// `--render-path instanced` as the shell passes it (`PreviewArgs`):
    /// the replay's worlds draw on the instanced path (on the GPU, or on
    /// the reference after a "no device" refusal without one), and the
    /// digest is the reference path's. The setting adds no log record.
    #[test]
    fn the_render_path_setting_reaches_the_replayed_world() {
        let _gpu = crate::map_preview::test_support::gpu_lock();
        let dir = synthetic_corpus();
        let instanced = PreviewArgs {
            render_path: vault_render::RenderPath::Instanced,
            ..args(dir.path())
        };
        let mut started = session(instanced.clone());
        let world = interactive_world(&mut started).unwrap();
        assert_eq!(
            world.scene_renderer().path(),
            vault_render::RenderPath::Instanced
        );
        drop(started);
        let report = replay(session(instanced), DIALOGUE_LOG.as_bytes(), None).unwrap();
        assert_eq!(report, replay_log(dir.path(), DIALOGUE_LOG));
        assert_eq!(report.commands, 11);
        let mut default = session(args(dir.path()));
        assert_eq!(
            interactive_world(&mut default)
                .unwrap()
                .scene_renderer()
                .path(),
            vault_render::RenderPath::Reference
        );
    }
}
