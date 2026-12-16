//! Unified SessionRuntime facade (SPEC-020 §2.3, Wave 2).
//!
//! Every session the desktop runs goes through one [`SessionRuntime`]: a
//! start from the launcher (`launcher`), from command-line flags (`main`),
//! a headless replay (`replay`) and the documentation gallery (`gallery`)
//! differ only in the [`SessionConfig`] they build (§2.3 rule 2). After
//! that the same steps run in the same order:
//!
//! 1. [`SessionRuntime::start`] validates the edition (§2.2 rule 3), then
//!    loads what the configuration names: the game flow (`game`), a map
//!    preview (`map_preview`), a movie or a sprite (`preview`).
//! 2. [`SessionRuntime::open_audio`] attaches the output a world or a movie
//!    plays through (a replay or the gallery opens none).
//! 3. Each frame, [`SessionRuntime::advance`] ticks the session, stops a
//!    finished one and hands back the engine key repeats that came due.
//! 4. Each key press goes through [`SessionRuntime::press_key`].
//!
//! What differs by edition is read from one table, [`EditionRules`]: the
//! game flow, the data mount and the edition check branch on its fields,
//! and only [`EditionRules::of`] matches on the profile (§2.2 rule 3).
//!
//! Worlds are configured by one step too: [`WorldOptions::apply`] gives a
//! map preview and each of the game's worlds the session's movie policy,
//! inspector, enhanced presentation, touch UI and mod export.
//!
//! Between those steps the session is its [`AssetPreview`] (the façade
//! dereferences to it), so input routing stays where it is.
//!
//! SPEC-023 §3.15: a session's game data is a `Vfs` and its slots live in a
//! [`StorageBackend`]. An entry point may hand in both ([`PreviewArgs::data`]
//! and [`PreviewArgs::storage`]); otherwise a desktop session mounts its files
//! and keeps its slots in [`FsStorage`], and a replay keeps them in
//! [`MemoryStorage`], so that it never touches the user's real storage.
//! Where a desktop session's files go, with no `--save-dir`, is
//! [`save_root_in`]'s rule.
use crate::{
    AppResult,
    audio::Audio,
    enhanced::EnhancedSettings,
    input::KeyRepeat,
    map_preview::MapPreview,
    preview::{AssetPreview, PreviewArgs},
    storage::{self, FsStorage, MemoryStorage, Namespace, StorageBackend, StorageError, StorageOp},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use vault_core::{
    GameProfile, WorldError,
    companion::SIDECAR,
    host_save::{SlotImage, SlotReader},
};
use vault_formats::{Dat2Archive, DatArchive};
use winit::keyboard::KeyCode;

/// Where a session was started from (SPEC-020 §2.3 rule 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOrigin {
    /// Command-line flags, or a zero-argument start from the settings.
    CommandLine,
    /// The launcher's Play.
    Launcher,
    /// A headless replay of an input log (`--replay-inputs`, and the
    /// replay tests).
    Replay,
    /// A headless documentation capture (`--capture-gallery`, run by
    /// `cargo xtask capture-gallery`).
    Gallery,
}

/// What a session runs: everything an entry point decides before the
/// shared steps begin.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub origin: SessionOrigin,
    /// The asset or game, its data, edition, preset and presentation.
    pub args: PreviewArgs,
}

impl SessionConfig {
    pub fn new(origin: SessionOrigin, args: PreviewArgs) -> Self {
        Self { origin, args }
    }
    /// A replay's session: headless, so its worlds complete movies instead
    /// of waiting for them.
    pub fn replay(args: PreviewArgs) -> Self {
        Self::new(
            SessionOrigin::Replay,
            PreviewArgs {
                headless: true,
                ..args
            },
        )
    }
}

/// A game edition the session cannot run (SPEC-020 §2.2 rule 3: refused at
/// session start, never handled by a default branch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditionError {
    /// A name that is neither edition (`--game-profile`).
    Unknown(String),
    /// The configured master database is the other edition's archive.
    Mismatch {
        edition: GameProfile,
        found: GameProfile,
        master: PathBuf,
    },
    /// Sfall mode was asked for under `fallout1` (SPEC-024b §3.1).
    SfallProfile,
}

impl std::fmt::Display for EditionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(name) => write!(
                f,
                "unsupported game edition `{name}`: expected fallout1 or fallout2"
            ),
            Self::Mismatch {
                edition,
                found,
                master,
            } => write!(
                f,
                "unsupported game edition for this install: {} is a {} archive, but the \
                 session's edition is {} (set the game to {})",
                master.display(),
                edition_title(*found),
                edition_title(*edition),
                crate::config::game_name(*found),
            ),
            Self::SfallProfile => {
                write!(f, "sfall mode runs only under the fallout2 profile")
            }
        }
    }
}
impl std::error::Error for EditionError {}

/// An edition's name in messages.
fn edition_title(edition: GameProfile) -> &'static str {
    EditionRules::of(edition).title
}

/// How an edition's data is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archives {
    /// SPEC-008: a MASTER.DAT and CRITTER.DAT pair.
    Dat,
    /// SPEC-015 and SPEC-018 §1-§2: the Fallout 2 install found in the
    /// folder that holds MASTER.DAT, with its optional patch000.dat.
    Dat2Install,
}

/// The session-level differences between the editions outside the world
/// (SPEC-020 §2.2 rule 3). [`EditionRules::of`] is the one place the
/// platform session branches on [`GameProfile`]: the game flow, the data
/// mount and the edition check read these fields rather than comparing
/// profiles at each site. Its `match` has no default arm, so a new edition
/// cannot start without rules of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditionRules {
    /// The edition these rules are for.
    pub edition: GameProfile,
    /// The other edition, whose archives a mismatched install holds.
    pub other: GameProfile,
    /// The edition's name in messages.
    pub title: &'static str,
    /// How the session mounts the edition's data.
    pub archives: Archives,
    /// SPEC-019 §3.2: the main menu is Fallout 2's six buttons
    /// (`vault_core::ui::fallout2`); otherwise SPEC-014 §3.3-§3.5's.
    pub six_button_menu: bool,
    /// SPEC-019 §3.3: the selection portrait fills Fallout 2's selection
    /// screen window; otherwise SPEC-014's monitor holds it.
    pub portrait_in_screen: bool,
    /// SPEC-014: the premade's ID text under the portrait (SPEC-019 §3.3
    /// shows none).
    pub premade_id: bool,
    /// SPEC-018 §6.6 step 1: the campaign tables and initializer are
    /// parsed before the selection screen, a load or the preferences.
    pub campaign_tables: bool,
}

impl EditionRules {
    /// The rules for `edition`.
    pub const fn of(edition: GameProfile) -> Self {
        match edition {
            GameProfile::Fallout1 => Self {
                edition,
                other: GameProfile::Fallout2,
                title: "Fallout 1",
                archives: Archives::Dat,
                six_button_menu: false,
                portrait_in_screen: false,
                premade_id: true,
                campaign_tables: false,
            },
            GameProfile::Fallout2 => Self {
                edition,
                other: GameProfile::Fallout1,
                title: "Fallout 2",
                archives: Archives::Dat2Install,
                six_button_menu: true,
                portrait_in_screen: true,
                premade_id: false,
                campaign_tables: true,
            },
        }
    }
}

/// An edition named on the command line: `fallout1` or `fallout2`, as the
/// settings' `game` key; any other name is refused.
pub fn parse_edition(text: &str) -> Result<GameProfile, EditionError> {
    crate::config::parse_game(text).ok_or_else(|| EditionError::Unknown(text.to_owned()))
}

/// Whether `master` opens as `edition`'s archive format (SPEC-008 for
/// Fallout 1, SPEC-015 for Fallout 2). Only directory tables are read.
fn opens_as(master: &Path, edition: GameProfile) -> bool {
    match EditionRules::of(edition).archives {
        Archives::Dat => DatArchive::open(master).is_ok(),
        Archives::Dat2Install => Dat2Archive::open(master).is_ok(),
    }
}

/// SPEC-020 §2.2 rule 3: the edition a session starts with, checked against
/// its data. A master database that opens only as the other edition's
/// archive is refused, naming the edition it is. Without a master database
/// (loose data) there is nothing to tell the editions apart here; a map of
/// the other edition is refused by its version when it loads (SPEC-016).
/// A file that is neither archive is left to the load, which reports why.
pub fn validate_edition(
    edition: GameProfile,
    master: Option<&Path>,
) -> Result<GameProfile, EditionError> {
    let other = EditionRules::of(edition).other;
    if let Some(master) = master
        && opens_as(master, other)
        && !opens_as(master, edition)
    {
        return Err(EditionError::Mismatch {
            edition,
            found: other,
            master: master.to_path_buf(),
        });
    }
    Ok(edition)
}

/// SPEC-023 §3.11 rule 2: saving into `slot` lists the slot, then makes one
/// commit: a put of every file of the image, a delete of the sidecar when the
/// image has none, and a delete of every stale `.SAV`. A save with sfall mode
/// off also names `VAULTSFL.DAT` (SPEC-024b §5.8). Other files of the slot
/// are left alone. A save counts once it is durable.
pub fn commit_slot(
    storage: &dyn StorageBackend,
    slot: &str,
    image: &SlotImage,
) -> Result<(), StorageError> {
    let mut ops: Vec<StorageOp> = image
        .files()
        .iter()
        .map(|(name, bytes)| StorageOp::put(format!("{slot}/{name}"), bytes.as_slice()))
        .collect();
    if !image.has_sidecar() {
        ops.push(StorageOp::delete(format!("{slot}/{SIDECAR}")));
    }
    for key in storage.list(Namespace::Savegame, Some(slot))? {
        if key.rsplit('/').next().is_some_and(|name| image.stale(name)) {
            ops.push(StorageOp::delete(key));
        }
    }
    if image.drops_sfall() {
        ops.push(StorageOp::delete(format!(
            "{slot}/{}",
            vault_core::sfall::SIDECAR
        )));
    }
    storage.commit(Namespace::Savegame, &ops)?;
    storage.flush()
}

/// A slot's files in a [`StorageBackend`], for a load.
pub struct StoredSlot<'a> {
    pub storage: &'a dyn StorageBackend,
    pub slot: &'a str,
}

impl SlotReader for StoredSlot<'_> {
    fn read_file(&mut self, name: &str) -> Result<Option<Vec<u8>>, WorldError> {
        let key = format!("{}/{name}", self.slot);
        Ok(self.storage.read(Namespace::Savegame, &key)?)
    }
}

/// The writable data folder of `profile`, an edition's name or a custom
/// profile's, with no `--save-dir` (which wins, and never reaches this).
///
/// A `legacy` folder (the working directory, the default before per-user
/// roots) that holds a save slot stays an edition's save root, so no player
/// loses sight of a save and nothing is moved or deleted. Otherwise it is the
/// profile's folder under `data`, the per-user data folder. A custom profile
/// had no legacy folder, so its saves are always its own. With no per-user
/// folder at all, it is `legacy`, as it always was.
pub fn save_root_in(profile: &str, legacy: &Path, data: Option<&Path>) -> PathBuf {
    let edition = crate::config::parse_game(profile).is_some();
    // A folder that cannot be listed is left to report that, as it did.
    let in_use = || {
        FsStorage::at_save_root(legacy)
            .slots()
            .map_or(true, |slots| !slots.is_empty())
    };
    match data {
        Some(data) if !(edition && in_use()) => storage::profile_save_root(data, profile),
        _ => legacy.to_path_buf(),
    }
}

/// [`save_root_in`] on this host: the working directory is the legacy folder.
pub fn desktop_save_root(profile: &str) -> PathBuf {
    save_root_in(
        profile,
        Path::new("."),
        storage::user_data_root().as_deref(),
    )
}

/// Whether a session with no `--save-dir` takes a per-user save root. A
/// replay, a gallery capture and any headless session run as they always
/// have, in the working directory, and keep to it.
fn takes_user_root(origin: SessionOrigin, args: &PreviewArgs) -> bool {
    matches!(origin, SessionOrigin::CommandLine | SessionOrigin::Launcher)
        && !args.headless
        && args.save_dir.is_none()
}

/// The storage a session gets when its entry point names none.
fn default_storage(origin: SessionOrigin, args: &PreviewArgs) -> Arc<dyn StorageBackend> {
    match origin {
        SessionOrigin::Replay => Arc::new(MemoryStorage::new()),
        _ => {
            let root = args.save_dir.as_deref().unwrap_or(Path::new("."));
            Arc::new(FsStorage::at_save_root(root))
        }
    }
}

/// What a frame did to the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Advance {
    /// A standalone movie ended, a map preview's quit was confirmed, or
    /// the game exited: the session is over.
    Finished,
    /// The session runs on: whether its frame changed, and the held keys
    /// whose engine repeat came due (SPEC-014 §3.29), to press in order.
    Running { changed: bool, due: Vec<KeyCode> },
}

/// What a key press did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPress {
    /// The session took it; its frame changed.
    Changed,
    /// An Escape the session did not take, where Escape exits.
    Exit,
    /// Nothing.
    Ignored,
}

/// The single platform session (SPEC-020 §2.3).
pub struct SessionRuntime {
    origin: SessionOrigin,
    edition: GameProfile,
    preset: vault_core::EnginePreset,
    /// The `Vfs` came from memory (SPEC-023 §3.15), so nothing was
    /// discovered and nothing can be switched to (SPEC-020 §2.5).
    memory_mounted: bool,
    preview: AssetPreview,
}

impl SessionRuntime {
    /// Validate the configuration's edition, then load what it names.
    /// `None` when it names nothing to show (the bare color test).
    pub fn start(config: SessionConfig) -> AppResult<Option<Self>> {
        let SessionConfig { origin, mut args } = config;
        let edition = validate_edition(args.game_profile, args.master_dat.as_deref())?;
        if args.sfall && edition != GameProfile::Fallout2 {
            return Err(EditionError::SfallProfile.into());
        }
        let user_root = takes_user_root(origin, &args);
        if user_root {
            args.save_dir = Some(desktop_save_root(crate::config::game_name(edition)));
        }
        let storage = args
            .storage
            .take()
            .unwrap_or_else(|| default_storage(origin, &args));
        args.storage = Some(storage);
        let memory_mounted = args.data.is_some();
        let preset = args.preset;
        let Some(preview) = args.load()? else {
            return Ok(None);
        };
        // A slot's commit makes its folders; a printed sheet expects this one.
        if let Some(root) = args.save_dir.as_ref().filter(|_| user_root)
            && let Err(error) = std::fs::create_dir_all(root)
        {
            tracing::warn!(dir = %root.display(), %error, "save folder not made");
        }
        tracing::info!(
            ?origin,
            edition = crate::config::game_name(edition),
            "session started"
        );
        Ok(Some(Self {
            origin,
            edition,
            preset,
            memory_mounted,
            preview,
        }))
    }
    /// The validated edition the session runs.
    pub fn edition(&self) -> GameProfile {
        self.edition
    }
    /// The preset the session runs, as the settings name it.
    pub fn preset(&self) -> crate::config::Preset {
        match self.preset {
            vault_core::EnginePreset::Vanilla => crate::config::Preset::Vanilla,
            vault_core::EnginePreset::Enhanced => crate::config::Preset::Enhanced,
        }
    }
    /// The screen a game shows, as `--debug` titles it.
    #[cfg(test)]
    pub fn stage(&self) -> Option<String> {
        match &self.preview {
            AssetPreview::Game(game) => Some(game.title()),
            _ => None,
        }
    }
    /// Whether the session's data came from memory (SPEC-020 §2.5).
    pub fn memory_mounted(&self) -> bool {
        self.memory_mounted
    }
    /// SPEC-020 §2.6: whether a hotkey toast may show and its timer run:
    /// the map screen, free of combat, dialogue, windows, movies, the F9
    /// panel and any HUD message. It only reads the session.
    pub fn hints_ready(&self) -> bool {
        match &self.preview {
            AssetPreview::Map(map) => map.hints_ready(),
            AssetPreview::Game(game) => game.hints_ready(),
            AssetPreview::Sprite(_) | AssetPreview::Movie(_) => false,
        }
    }
    /// Open the audio output a world or a movie plays through (`device`:
    /// a real output device, else a silent one) and attach it. Sprites need
    /// none, and neither does a replay or the gallery.
    pub fn open_audio(&mut self, device: bool) -> Option<Audio> {
        if matches!(self.origin, SessionOrigin::Replay | SessionOrigin::Gallery) {
            return None;
        }
        let output = || {
            if device {
                Audio::open()
            } else {
                Audio::silent()
            }
        };
        match &mut self.preview {
            AssetPreview::Map(map) => {
                let audio = output();
                map.audio = audio.handle();
                Some(audio)
            }
            AssetPreview::Movie(movie) => {
                let audio = output();
                movie.player.audio = audio.handle();
                Some(audio)
            }
            AssetPreview::Game(game) => {
                let audio = output();
                game.set_audio(audio.handle());
                Some(audio)
            }
            AssetPreview::Sprite(_) => None,
        }
    }
    /// One frame at `now`: the session ticks, a finished one stops, and
    /// the held keys whose repeat came due are returned.
    pub fn advance(&mut self, now: u64, repeat: &mut KeyRepeat) -> AppResult<Advance> {
        let changed = self.preview.tick(now)?;
        if self.preview.finished() {
            return Ok(Advance::Finished);
        }
        let due = repeat.poll(now, self.preview.keyboard());
        Ok(Advance::Running { changed, due })
    }
    /// A key press (or an engine repeat). An Escape the session does not
    /// take exits when `exits` (the standalone previews do; the game never
    /// exits on a key, G-01).
    pub fn press_key(&mut self, key: KeyCode, exits: bool) -> KeyPress {
        if self.preview.step(key) {
            KeyPress::Changed
        } else if key == KeyCode::Escape && exits {
            KeyPress::Exit
        } else {
            KeyPress::Ignored
        }
    }
}

impl std::ops::Deref for SessionRuntime {
    type Target = AssetPreview;
    fn deref(&self) -> &AssetPreview {
        &self.preview
    }
}
impl std::ops::DerefMut for SessionRuntime {
    fn deref_mut(&mut self) -> &mut AssetPreview {
        &mut self.preview
    }
}

/// The session options a world starts with: one step configures a map
/// preview and each world the game creates (SPEC-020 §2.3 rule 2).
pub(crate) struct WorldOptions {
    /// The settings profile the session runs.
    pub profile_name: Option<String>,
    /// Worlds complete movies instead of waiting for them.
    pub headless: bool,
    /// The vault-debug inspector runs.
    pub debug: bool,
    /// The enhanced presentation (`None`: Vanilla).
    pub enhanced: Option<EnhancedSettings>,
    /// The touch UI's pill bar shows.
    pub touch_ui: bool,
    /// Where the F9 overlay exports the current setup as a mod.
    pub mod_export: Option<PathBuf>,
    /// A `--debug` session (debug-only world actions).
    pub debug_session: bool,
    /// SPEC-022 the session's world-canvas renderer, shared by its worlds.
    pub renderer: crate::map_preview::SharedRenderer,
    /// SPEC-024b §4.5 the writable folder of a session in sfall mode.
    pub sfall_files: Option<PathBuf>,
    /// `reader_text_scale` (1 or 2).
    pub reader_text_scale: u8,
    /// `seamless_preload` (default on).
    pub seamless_preload: bool,
}

impl WorldOptions {
    /// Apply the options to `world`. `before_debug` runs once the movie
    /// policy is set and before the inspector attaches (a map preview
    /// queues its startup movies there).
    pub fn apply(self, world: &mut MapPreview, before_debug: impl FnOnce(&mut MapPreview)) {
        if self.headless {
            world.host.movie_policy = vault_core::movie::MoviePolicy::CompleteImmediately;
        }
        before_debug(world);
        world.set_debug(self.debug);
        world.set_enhanced(self.enhanced);
        world.set_touch_ui(self.touch_ui);
        world.mod_export = self.mod_export;
        world.profile_name = self.profile_name;
        world.debug_session = self.debug_session;
        world.set_scene_renderer(self.renderer);
        world.set_reader_text_scale(self.reader_text_scale);
        world.set_seamless_preload(self.seamless_preload);
        if let Some(root) = self.sfall_files {
            world.host.set_sfall_ini_files(Box::new(FolderIni { root }));
        }
    }
}

/// Sfall mode for a world's host, before its campaign and map load (SPEC-024b
/// §3.1). The session has refused `fallout1` by then ([`SessionRuntime::start`]).
pub(crate) fn start_sfall<A: vault_core::assets::WorldAssets>(
    host: &mut vault_core::WorldHost<A>,
    sfall: bool,
) {
    if sfall && let Err(error) = host.enable_sfall() {
        host.world.diagnostic(error.to_string());
    }
}

/// SPEC-024c §3.1: `ddraw.ini`, under sfall mode, by SPEC-024b §4.5's lookup
/// (the `Vfs` layers, then the writable folder), then the install folder,
/// with the name compared without case. With no file, every default.
pub(crate) fn read_startup(
    vfs: &dyn vault_formats::Vfs,
    writable: Option<&Path>,
    install: Option<&Path>,
) -> Arc<vault_core::sfall_startup::StartupOptions> {
    use vault_core::sfall_startup::{FILE, StartupOptions};
    let in_folder = |folder: &Path| {
        let path = crate::launcher::validate::find_loose(folder, FILE)?;
        std::fs::read(path).ok()
    };
    let bytes = vfs
        .read_bounded(FILE, vault_formats::fallout2::text::MAX_FILE)
        .ok()
        .or_else(|| writable.and_then(in_folder))
        .or_else(|| install.and_then(in_folder));
    let options = bytes.map_or_else(StartupOptions::default, |bytes| {
        StartupOptions::parse(&bytes)
    });
    for note in &options.notes {
        tracing::warn!(%note, "ddraw.ini");
    }
    Arc::new(options)
}

/// Manifest scripting for a world's host, likewise (SPEC-024a §2.1).
pub(crate) fn start_mods<A: vault_core::assets::WorldAssets>(
    host: &mut vault_core::WorldHost<A>,
    session: Option<Arc<vault_core::host_mods::ModSession>>,
) {
    if let Some(session) = session {
        host.enable_mod_scripts(session);
    }
}

/// The INI files of the profile's writable folder (SPEC-024b §4.5).
struct FolderIni {
    root: PathBuf,
}

impl vault_core::sfall_ini::IniFiles for FolderIni {
    fn read(&self, file: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(file)).ok()
    }
    fn write(&mut self, file: &str, text: &[u8]) -> Result<(), String> {
        let path = self.root.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(path, text).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_preview::test_support::synthetic_corpus;
    use GameProfile::{Fallout1, Fallout2};

    const MAP: &str = "maps/synthetic.map";

    /// A map session over `master`/`critter` under `edition`.
    fn dat_args(edition: GameProfile, master: &Path, critter: &Path) -> PreviewArgs {
        PreviewArgs {
            game_profile: edition,
            master_dat: Some(master.to_path_buf()),
            critter_dat: Some(critter.to_path_buf()),
            preview_map: Some(MAP.into()),
            ..Default::default()
        }
    }

    /// `SAVE.DAT` in `SAVEGAME/SLOT01` of `root`.
    fn slot_in(root: &Path) {
        let slot = root.join("SAVEGAME/SLOT01");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(slot.join("SAVE.DAT"), b"x").unwrap();
    }

    #[test]
    fn a_save_root_is_per_profile_and_a_legacy_slot_keeps_its_folder() {
        let temp = tempfile::tempdir().unwrap();
        let (legacy, data) = (temp.path().join("cwd"), temp.path().join("data"));
        std::fs::create_dir_all(&legacy).unwrap();
        let root = |profile| save_root_in(profile, &legacy, Some(&data));
        // Nothing in the old place: each profile has its own folder.
        assert_eq!(root("fallout1"), data.join("saves/fallout1"));
        assert_eq!(root("fallout2"), data.join("saves/fallout2"));
        assert_eq!(root("ettu"), data.join("saves/ettu"));
        // A folder with no slot in it is not a save root in use.
        std::fs::create_dir_all(legacy.join("SAVEGAME/SLOT02")).unwrap();
        assert_eq!(root("fallout1"), data.join("saves/fallout1"));
        // A slot there keeps the editions on it, and stays where it is.
        slot_in(&legacy);
        assert_eq!(root("fallout1"), legacy);
        assert_eq!(root("fallout2"), legacy);
        assert!(legacy.join("SAVEGAME/SLOT01/SAVE.DAT").is_file());
        assert!(!data.exists(), "the rule moves and makes nothing");
        // A custom profile never had that folder.
        assert_eq!(root("ettu"), data.join("saves/ettu"));
        // With no per-user folder at all, the old place.
        assert_eq!(save_root_in("ettu", &legacy, None), legacy);
        assert_eq!(save_root_in("fallout1", &legacy, None), legacy);
    }

    #[test]
    fn only_an_interactive_desktop_session_takes_a_user_root() {
        let args = PreviewArgs::default();
        assert!(takes_user_root(SessionOrigin::CommandLine, &args));
        assert!(takes_user_root(SessionOrigin::Launcher, &args));
        assert!(!takes_user_root(SessionOrigin::Replay, &args));
        assert!(!takes_user_root(SessionOrigin::Gallery, &args));
        let headless = PreviewArgs {
            headless: true,
            ..PreviewArgs::default()
        };
        assert!(!takes_user_root(SessionOrigin::CommandLine, &headless));
        // `--save-dir` is used as it stands.
        let named = PreviewArgs {
            save_dir: Some("/chosen".into()),
            ..PreviewArgs::default()
        };
        assert!(!takes_user_root(SessionOrigin::Launcher, &named));
    }

    #[test]
    fn both_editions_parse_and_any_other_name_is_refused() {
        assert_eq!(parse_edition("fallout1"), Ok(Fallout1));
        assert_eq!(parse_edition("fallout2"), Ok(Fallout2));
        for name in ["fallout3", "tactics", "", "Fallout 2"] {
            let error = parse_edition(name).unwrap_err();
            assert_eq!(error, EditionError::Unknown(name.to_owned()));
            let text = error.to_string();
            assert!(text.contains("unsupported game edition"), "{text}");
            assert!(text.contains("expected fallout1 or fallout2"), "{text}");
        }
    }

    #[test]
    fn each_edition_has_its_own_rules() {
        let fallout1 = EditionRules::of(Fallout1);
        let fallout2 = EditionRules::of(Fallout2);
        assert_eq!((fallout1.edition, fallout1.other), (Fallout1, Fallout2));
        assert_eq!((fallout2.edition, fallout2.other), (Fallout2, Fallout1));
        assert_eq!((fallout1.title, fallout2.title), ("Fallout 1", "Fallout 2"));
        assert_eq!(fallout1.archives, Archives::Dat);
        assert_eq!(fallout2.archives, Archives::Dat2Install);
        // SPEC-014's menu, monitor portrait and ID text; SPEC-019's six
        // buttons, screen portrait and no ID; SPEC-018 §6.6's tables.
        assert!(!fallout1.six_button_menu && fallout2.six_button_menu);
        assert!(!fallout1.portrait_in_screen && fallout2.portrait_in_screen);
        assert!(fallout1.premade_id && !fallout2.premade_id);
        assert!(!fallout1.campaign_tables && fallout2.campaign_tables);
        for edition in crate::config::GAMES {
            let rules = EditionRules::of(edition);
            assert_eq!(EditionRules::of(rules.other).other, edition);
        }
    }

    #[test]
    fn each_edition_accepts_its_own_archives_and_refuses_the_other() {
        let fallout1 = tempfile::tempdir().unwrap();
        vault_fixtures::dat::fallout1_install(fallout1.path());
        let fallout1 = fallout1.path().join("MASTER.DAT");
        let corpus = synthetic_corpus();
        let install = tempfile::tempdir().unwrap();
        let (fallout2, _) =
            vault_fixtures::dat2::fallout2_install(corpus.path(), install.path(), 2);

        assert_eq!(validate_edition(Fallout1, Some(&fallout1)), Ok(Fallout1));
        assert_eq!(validate_edition(Fallout2, Some(&fallout2)), Ok(Fallout2));
        assert_eq!(
            validate_edition(Fallout2, Some(&fallout1)),
            Err(EditionError::Mismatch {
                edition: Fallout2,
                found: Fallout1,
                master: fallout1.clone(),
            })
        );
        assert_eq!(
            validate_edition(Fallout1, Some(&fallout2)),
            Err(EditionError::Mismatch {
                edition: Fallout1,
                found: Fallout2,
                master: fallout2.clone(),
            })
        );
        // Loose data, a missing file or a file that is neither archive is
        // left to the load.
        let junk = install.path().join("junk.dat");
        std::fs::write(&junk, b"not an archive").unwrap();
        let missing = install.path().join("missing.dat");
        for edition in crate::config::GAMES {
            assert_eq!(validate_edition(edition, None), Ok(edition));
            assert_eq!(validate_edition(edition, Some(&junk)), Ok(edition));
            assert_eq!(validate_edition(edition, Some(&missing)), Ok(edition));
        }
    }

    #[test]
    fn both_editions_start_a_session() {
        let corpus = synthetic_corpus();
        let loose = SessionRuntime::start(SessionConfig::replay(PreviewArgs {
            corpus_dir: Some(corpus.path().to_path_buf()),
            preview_map: Some(MAP.into()),
            ..Default::default()
        }))
        .unwrap()
        .unwrap();
        assert_eq!(loose.edition(), Fallout1);
        assert_eq!(loose.origin, SessionOrigin::Replay);
        let AssetPreview::Map(map) = &*loose else {
            panic!("a map session");
        };
        assert_eq!(map.host.world.map.header.version, 19);

        let install = tempfile::tempdir().unwrap();
        let (master, critter) =
            vault_fixtures::dat2::fallout2_install(corpus.path(), install.path(), 2);
        let mut fallout2 = SessionRuntime::start(SessionConfig::new(
            SessionOrigin::CommandLine,
            PreviewArgs {
                headless: true,
                ..dat_args(Fallout2, &master, &critter)
            },
        ))
        .unwrap()
        .unwrap();
        assert_eq!(fallout2.edition(), Fallout2);
        let AssetPreview::Map(map) = &*fallout2 else {
            panic!("a map session");
        };
        assert_eq!(map.host.world.map.header.version, 20);
        // The shared frame step runs the session on.
        let mut repeat = KeyRepeat::default();
        assert!(matches!(
            fallout2.advance(16, &mut repeat).unwrap(),
            Advance::Running { .. }
        ));
    }

    #[test]
    fn a_session_whose_install_is_the_other_edition_is_refused_at_start() {
        let corpus = synthetic_corpus();
        let install = tempfile::tempdir().unwrap();
        let (master, critter) =
            vault_fixtures::dat2::fallout2_install(corpus.path(), install.path(), 2);
        for origin in [
            SessionOrigin::CommandLine,
            SessionOrigin::Launcher,
            SessionOrigin::Replay,
        ] {
            let error = SessionRuntime::start(SessionConfig::new(
                origin,
                dat_args(Fallout1, &master, &critter),
            ))
            .err()
            .expect("refused");
            let text = error.to_string();
            assert!(text.contains("unsupported game edition"), "{text}");
            assert!(text.contains("is a Fallout 2 archive"), "{text}");
            assert!(text.contains("set the game to fallout2"), "{text}");
        }

        let fallout1 = tempfile::tempdir().unwrap();
        vault_fixtures::dat::fallout1_install(fallout1.path());
        let error = SessionRuntime::start(SessionConfig::new(
            SessionOrigin::Launcher,
            PreviewArgs {
                game: true,
                preview_map: None,
                ..dat_args(
                    Fallout2,
                    &fallout1.path().join("MASTER.DAT"),
                    &fallout1.path().join("CRITTER.DAT"),
                )
            },
        ))
        .err()
        .expect("refused");
        let text = error.to_string();
        assert!(text.contains("is a Fallout 1 archive"), "{text}");
        assert!(text.contains("session's edition is Fallout 2"), "{text}");
    }

    #[test]
    fn a_configuration_naming_nothing_starts_no_session() {
        let session = SessionRuntime::start(SessionConfig::new(
            SessionOrigin::CommandLine,
            PreviewArgs::default(),
        ))
        .unwrap();
        assert!(session.is_none());
    }

    #[test]
    fn a_fallout2_session_runs_in_sfall_mode_and_a_key_passes_with_no_hook() {
        let corpus = synthetic_corpus();
        let install = tempfile::tempdir().unwrap();
        let (master, critter) =
            vault_fixtures::dat2::fallout2_install(corpus.path(), install.path(), 2);
        let mut session = SessionRuntime::start(SessionConfig::new(
            SessionOrigin::CommandLine,
            PreviewArgs {
                headless: true,
                sfall: true,
                ..dat_args(Fallout2, &master, &critter)
            },
        ))
        .unwrap()
        .unwrap();
        let AssetPreview::Map(map) = &mut *session else {
            panic!("a map session");
        };
        assert!(map.host.sfall_mode());
        // Vector F3: the empty extension state's hash.
        let f3 = include_str!("../../../oracle/SPEC-024/sfall-array-vectors.tsv")
            .lines()
            .find_map(|line| line.strip_prefix("F3\tsfall_hash\t"))
            .and_then(|row| row.split('\t').nth(1))
            .unwrap();
        assert_eq!(
            map.host.world.sfall_hash(),
            u64::from_str_radix(f3, 16).unwrap()
        );
        map.tick(16).unwrap();
        map.tick(32).unwrap();
        assert_eq!(
            session.physical_key(true, KeyCode::KeyA),
            KeyCode::KeyA,
            "no hook registered"
        );
        assert_eq!(session.physical_key(false, KeyCode::KeyA), KeyCode::KeyA);
    }

    #[test]
    fn a_session_refuses_sfall_mode_under_fallout1_when_it_is_built() {
        let corpus = synthetic_corpus();
        let args = PreviewArgs {
            sfall: true,
            game_profile: Fallout1,
            corpus_dir: Some(corpus.path().to_path_buf()),
            preview_map: Some(MAP.into()),
            ..Default::default()
        };
        let Err(error) =
            SessionRuntime::start(SessionConfig::new(SessionOrigin::CommandLine, args))
        else {
            panic!("sfall mode needs fallout2");
        };
        assert!(error.to_string().contains("fallout2"), "{error}");
    }
}
