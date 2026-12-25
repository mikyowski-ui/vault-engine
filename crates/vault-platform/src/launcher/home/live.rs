//! SPEC-026 §5: the pictures on Home's cards. Each is the game itself, played
//! by the autoplay bot from a copy of the card's newest save.
//!
//! It is only a picture. The session is headless and silent, its slots are in
//! memory, it reads and writes no preferences, and it is given no folder of
//! the player's. When it cannot run, the card keeps its drawn scene.
use super::draw::PICTURE;
use crate::{
    AppResult,
    autoplay_runner::autoplay_step,
    preview::PreviewArgs,
    replay::interactive_world,
    session::{SessionConfig, SessionRuntime},
    storage::{MemoryStorage, Namespace, StorageBackend, StorageOp},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
use vault_core::autoplay::AutoplayAgent;
use vault_render::IndexedImage;

/// The palette entries each card's picture has, above the launcher's own.
pub const COLORS: usize = 120;
/// The first of them.
pub const FIRST: usize = 16;

/// A tick, as Watch Mode's, and how many a picture shows: 12 a second.
const TICK_MS: u64 = 16;
const TICKS: u64 = 5;
/// The most ticks the save may take to come up.
const LOAD_TICKS: u64 = 600;
/// After two minutes the scene starts again, so it stays near the save.
const SCENE_TICKS: u64 = 120_000 / TICK_MS;

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const STOP: u8 = 2;

/// One frame for a card, with the colours it is drawn in.
#[derive(Debug, Clone)]
pub struct Picture {
    /// Pixels from 0 to `COLORS`, into `palette`.
    pub image: IndexedImage,
    pub palette: Arc<Vec<[u8; 4]>>,
}

/// What a card's picture plays.
pub struct Scene {
    /// The arguments its playthrough would start with.
    pub args: PreviewArgs,
    /// The slot's folder, `.../SAVEGAME/SLOTnn`. Only read.
    pub slot: PathBuf,
}

/// The pictures being played, a thread each. Dropping it ends them.
pub struct Live {
    control: Arc<AtomicU8>,
    newest: [Arc<Mutex<Option<Picture>>>; 2],
}

impl Live {
    pub fn start(scenes: [Option<Scene>; 2]) -> Self {
        let live = Self {
            control: Arc::new(AtomicU8::new(RUN)),
            newest: Default::default(),
        };
        for (scene, newest) in scenes.into_iter().zip(&live.newest) {
            let Some(scene) = scene else {
                continue;
            };
            let (control, newest) = (live.control.clone(), newest.clone());
            let play = move || {
                // Its notes are not the player's game's.
                let quiet =
                    tracing::subscriber::set_default(tracing::subscriber::NoSubscriber::default());
                let ended = play(&scene, &control, |picture| {
                    if let Ok(mut newest) = newest.lock() {
                        *newest = Some(picture);
                    }
                });
                drop(quiet);
                if let Err(error) = ended {
                    tracing::info!(%error, "a card shows no live picture");
                }
            };
            let thread = std::thread::Builder::new().name("live-picture".to_owned());
            if let Err(error) = thread.spawn(play) {
                tracing::info!(%error, "a card shows no live picture");
            }
        }
        live
    }
    /// Hold the games still, or let them go on.
    pub fn pause(&self, paused: bool) {
        self.control
            .store(if paused { PAUSE } else { RUN }, Ordering::Relaxed);
    }
    /// The picture that came since the last call.
    pub fn take(&self, card: usize) -> Option<Picture> {
        self.newest[card].lock().ok()?.take()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // Not joined: a game still loading must not hold the window.
        self.control.store(STOP, Ordering::Relaxed);
    }
}

/// Play `scene` until told to stop, showing each picture.
fn play(scene: &Scene, control: &AtomicU8, mut show: impl FnMut(Picture)) -> AppResult<()> {
    loop {
        let mut stage = Stage::load(scene)?;
        let mut shown = 0;
        while shown < SCENE_TICKS {
            match control.load(Ordering::Relaxed) {
                STOP => return Ok(()),
                PAUSE => {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                _ => {}
            }
            let begun = Instant::now();
            if !stage.advance(TICKS)? {
                break;
            }
            shown += TICKS;
            show(stage.picture()?);
            // At least as long at rest as at work, on a slow machine too.
            let spent = begun.elapsed();
            let frame = Duration::from_millis(TICK_MS * TICKS);
            std::thread::sleep(frame.saturating_sub(spent).max(spent));
        }
        // A scene that ends at once would only be loaded over and over.
        if shown < SCENE_TICKS / 20 {
            return Err("the save's scene ends at once".into());
        }
    }
}

/// One scene: the session, the bot playing it, and its clock.
struct Stage {
    session: SessionRuntime,
    agent: AutoplayAgent,
    now: u64,
    /// The game's palette, and what became of it.
    colors: Option<([[u8; 4]; 256], Reduced)>,
}

impl Stage {
    fn load(scene: &Scene) -> AppResult<Self> {
        let args = PreviewArgs {
            storage: Some(copy_slot(&scene.slot)?),
            // A folder of nobody's: nothing is read or written there.
            save_dir: Some(std::env::temp_dir().join("vault-engine-live-picture")),
            config: None,
            mod_export: None,
            debug: false,
            touch_ui: false,
            enhanced: None,
            preset: vault_core::EnginePreset::Vanilla,
            resume_latest: true,
            backdrop_cache_mib: Some(8),
            render_path: vault_render::RenderPath::default(),
            ..scene.args.clone()
        };
        let session =
            SessionRuntime::start(SessionConfig::replay(args))?.ok_or("nothing to play")?;
        let seed = i32::try_from(crate::playthrough::now() % 0x7FFF_FFFF).unwrap_or(1);
        let agent = AutoplayAgent::new(seed, false)?;
        let mut stage = Self {
            session,
            agent,
            now: 0,
            colors: None,
        };
        for _ in 0..LOAD_TICKS {
            stage.now += TICK_MS;
            stage.session.tick(stage.now)?;
            if interactive_world(&mut stage.session)
                .is_some_and(|world| world.loaded && !world.load_screen_open())
            {
                return Ok(stage);
            }
        }
        let why = interactive_world(&mut stage.session)
            .map(|world| String::from_utf8_lossy(&world.status).into_owned());
        Err(format!("the save did not load: {}", why.unwrap_or_default()).into())
    }

    /// Play `ticks`; whether its world still runs.
    fn advance(&mut self, ticks: u64) -> AppResult<bool> {
        for _ in 0..ticks {
            self.now += TICK_MS;
            let step = autoplay_step(&mut self.session, &mut self.agent, |_| Ok(()), self.now)?;
            if step.finished || interactive_world(&mut self.session).is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The map around the player, at half size.
    fn picture(&mut self) -> AppResult<Picture> {
        let palette = self.session.palette().rgba8();
        if self.colors.as_ref().is_none_or(|(of, _)| *of != palette) {
            self.colors = Some((palette, Reduced::new(&palette)));
        }
        let world = interactive_world(&mut self.session).ok_or("no world")?;
        world.center_on_player();
        let view = world.map_view_image()?;
        // Near a map's edge the view stops, and the player walks on in it.
        let at = world.player_in_view();
        let (_, reduced) = self.colors.as_ref().ok_or("no palette")?;
        half(&view, at, &palette, reduced)
    }
}

/// The slot at `folder`, copied into memory.
fn copy_slot(folder: &Path) -> AppResult<Arc<dyn StorageBackend>> {
    let name = folder.file_name().ok_or("no slot")?.to_string_lossy();
    let mut puts = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), name.into_owned())];
    while let Some((folder, key)) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let key = format!("{key}/{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                folders.push((entry.path(), key));
            } else if kind.is_file()
                // A staged write's leftovers are no part of the slot.
                && crate::storage::canonical_key(Namespace::Savegame, &key).is_ok()
            {
                puts.push(StorageOp::put(key, std::fs::read(entry.path())?));
            }
        }
    }
    let memory = MemoryStorage::new();
    memory.commit(Namespace::Savegame, &puts)?;
    Ok(Arc::new(memory))
}

/// `view` around `at` at half size, four pixels averaged into each.
fn half(
    view: &IndexedImage,
    at: Option<[i64; 2]>,
    palette: &[[u8; 4]; 256],
    colors: &Reduced,
) -> AppResult<Picture> {
    let [width, height] = PICTURE.map(|side| side as usize);
    let (across, pixels) = (view.width() as usize, view.pixels());
    let down = view.height() as usize;
    // The player's feet are at the hex; the picture's middle is their body.
    let [x, y] = at.map_or([across as i64 / 2, down as i64 / 2], |[x, y]| [x, y - 30]);
    let start = |middle: i64, side: usize, whole: usize| {
        let last = whole.saturating_sub(2 * side) as i64;
        (middle - side as i64).clamp(0, last) as usize
    };
    let [left, top] = [start(x, width, across), start(y, height, down)];
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0_u16; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (px, py) = (left + 2 * x + dx, top + 2 * y + dy);
                let index = if px < across && py < down {
                    pixels[py * across + px]
                } else {
                    0
                };
                for (total, level) in sum.iter_mut().zip(palette[usize::from(index)]) {
                    *total += u16::from(level);
                }
            }
            out.push(colors.nearest(sum.map(|total| (total / 4) as u8)));
        }
    }
    Ok(Picture {
        image: IndexedImage::from_pixels(width as u32, height as u32, out)?,
        palette: colors.palette.clone(),
    })
}

/// A game's palette brought down to [`COLORS`], by median cut, with the
/// nearest of them for every 15-bit colour.
struct Reduced {
    palette: Arc<Vec<[u8; 4]>>,
    table: Vec<u8>,
}

impl Reduced {
    fn new(full: &[[u8; 4]; 256]) -> Self {
        let mut colors: Vec<[u8; 3]> = full.iter().map(|[r, g, b, _]| [*r, *g, *b]).collect();
        colors.sort_unstable();
        colors.dedup();
        // The widest channel of a box, and its spread there.
        let widest = |part: &[[u8; 3]]| {
            (0..3)
                .map(|channel| {
                    let levels = || part.iter().map(|color| color[channel]);
                    let low = levels().min().unwrap_or(0);
                    (levels().max().unwrap_or(0) - low, channel)
                })
                .max()
                .unwrap_or((0, 0))
        };
        let mut boxes = vec![colors];
        while boxes.len() < COLORS {
            let next = (0..boxes.len()).max_by_key(|at| widest(&boxes[*at]).0);
            let Some(at) = next.filter(|at| boxes[*at].len() > 1) else {
                break;
            };
            let channel = widest(&boxes[at]).1;
            boxes[at].sort_unstable_by_key(|color| color[channel]);
            let middle = boxes[at].len() / 2;
            let upper = boxes[at].split_off(middle);
            boxes.push(upper);
        }
        let palette: Vec<[u8; 4]> = boxes
            .iter()
            .map(|part| {
                let mean = |channel: usize| {
                    let sum: usize = part.iter().map(|color| usize::from(color[channel])).sum();
                    (sum / part.len().max(1)) as u8
                };
                [mean(0), mean(1), mean(2), 255]
            })
            .collect();
        let table = (0..1_u32 << 15)
            .map(|key| {
                let level = |shift: u32| ((key >> shift & 31) * 255 / 31) as i32;
                let want = [level(10), level(5), level(0)];
                let far = |color: &[u8; 4]| -> i32 {
                    want.iter()
                        .zip(color)
                        .map(|(want, have)| (want - i32::from(*have)).pow(2))
                        .sum()
                };
                (0..palette.len())
                    .min_by_key(|at| far(&palette[*at]))
                    .unwrap_or(0) as u8
            })
            .collect();
        Self {
            palette: Arc::new(palette),
            table,
        }
    }
    fn nearest(&self, [r, g, b]: [u8; 3]) -> u8 {
        let five = |level: u8| usize::from(level >> 3);
        self.table[five(r) << 10 | five(g) << 5 | five(b)]
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
