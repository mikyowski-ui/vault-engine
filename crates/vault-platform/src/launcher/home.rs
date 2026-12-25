//! SPEC-026 §4: the main screen. Home shows the two games and the player's
//! playthroughs; the pages behind it make one, set its rules and mods, and
//! remove it.
//!
//! It is headless, as the launcher is: [`Home::handle`] takes one input and may
//! answer with an action, and [`Home::image`] draws the frame. It reads the
//! disk only in [`Home::new`] and [`Home::refresh`], and starts no game.
mod draw;
pub(crate) mod live;

use super::{
    LauncherInput, Tab, field_text, stored_scope,
    widgets::{Rect, TextField, slider_stop},
};
use crate::{
    boot::{self, Installs},
    config::{self, Config, GAMES, ModList, PerGame},
    mods,
    playthrough::{
        self, Listing, ModRef, NAME_LIMIT, Playthrough, Rule, Rules, STOPS, SaveInfo, Saves, Store,
        Style,
    },
};
use std::path::{Path, PathBuf};
use vault_core::GameProfile;
use vault_render::IndexedImage;
use winit::keyboard::KeyCode;

/// Whether the engine applies the rules yet (SPEC-027). Until it does, the
/// screens say so instead of promising a change.
const RULES_APPLY: bool = false;

/// Rows of the list, of the Mods page, and worlds side by side.
const ROWS: usize = 5;
const MOD_ROWS: usize = 22;
const WORLDS: usize = 3;

/// What Home asks of the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    Quit,
    /// Start this playthrough, on its newest save or at the game's menu.
    Play {
        own: Box<Playthrough>,
        resume: bool,
    },
    /// The settings, on `tab` with `profile` active, and a path that was
    /// dropped on Home.
    Settings {
        tab: Tab,
        profile: Option<String>,
        dropped: Option<PathBuf>,
    },
    /// The live pictures were turned on or off.
    Live(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    /// Make a playthrough, or change one.
    Edit,
    Rules,
    Mods,
    Remove,
}

/// The header's places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nav {
    Home,
    Mods,
    Debug,
    Settings,
}

/// Everything that takes the focus or a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Id {
    Nav(Nav),
    /// A game card's main button, and its second.
    Main(usize),
    Second(usize),
    Row(usize),
    RowPlay(usize),
    RowOptions(usize),
    AddMod,
    Live,
    World(usize),
    Style(usize),
    OneLife,
    PickMods,
    Customize,
    Name,
    Back,
    Copy,
    Remove,
    Save,
    Play,
    Rule(usize),
    Reset,
    Mod(usize),
    WorldMods,
    Confirm,
}

/// A world a playthrough can be made in: a settings profile.
#[derive(Debug, Clone, PartialEq, Eq)]
struct World {
    profile: String,
    game: GameProfile,
    /// The game card it sits under.
    card: usize,
    title: String,
    line: String,
    ready: Result<(), String>,
    /// Its load order's layers, and which are on.
    layers: Vec<(ModRef, bool)>,
}

#[derive(Debug, Clone)]
struct Entry {
    own: Playthrough,
    saves: usize,
    newest: Option<SaveInfo>,
}

/// The playthrough being made or changed.
#[derive(Debug, Clone)]
struct Draft {
    own: Playthrough,
    card: usize,
    name: TextField,
    /// The player typed the name, so a style no longer changes it.
    named: bool,
    /// It has been played, and has no one-life rule to give back.
    one_life_gone: bool,
    /// The rule the help panel explains.
    rule: usize,
}

/// What Home starts from.
pub struct HomeSetup {
    pub config: Config,
    pub dirs: PerGame<Vec<PathBuf>>,
    pub store: Store,
    /// A profile's own save folder.
    pub save_root: fn(&str) -> PathBuf,
    pub now: u64,
    /// The live pictures are on.
    pub live: bool,
}

pub struct Home {
    config: Config,
    dirs: PerGame<Vec<PathBuf>>,
    store: Store,
    save_root: fn(&str) -> PathBuf,
    now: u64,
    found: Installs,
    worlds: Vec<World>,
    entries: Vec<Entry>,
    page: Page,
    focus: Id,
    hover: Option<Id>,
    /// The first row the list or the Mods page shows.
    scroll: usize,
    draft: Option<Draft>,
    status: String,
    bad: bool,
    live: bool,
    /// The newest picture of each card's save, playing.
    pictures: [Option<live::Picture>; 2],
}

/// The layers `list` names, and which are on. A list that cannot be read has
/// none here; starting the world says why.
fn layers(list: Option<&ModList>) -> Vec<(ModRef, bool)> {
    let layer = |path: PathBuf, on: bool| {
        let manifest = mods::read_manifest(&path).ok().flatten();
        let file = path.file_name().map(|name| name.to_string_lossy());
        let name = file.unwrap_or_else(|| path.to_string_lossy()).into_owned();
        let (name, version) = match manifest {
            Some(manifest) => (manifest.name, manifest.version),
            None => (name, None),
        };
        (
            ModRef {
                path,
                name,
                version,
            },
            on,
        )
    };
    match list {
        None => Vec::new(),
        Some(ModList::Paths(paths)) => paths.iter().map(|it| layer(it.clone(), true)).collect(),
        Some(ModList::File(file)) => mods::read_load_order(file)
            .map(|order| {
                order
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        // An archive-only layer cannot be named by a path list.
                        let dir = mods::layer_dir(&order.directory, entry, order.policy)?;
                        Some(layer(dir, entry.enabled))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// The card a profile sits under. Et Tu runs in Fallout 2's engine, but it is
/// Fallout.
fn card_of(profile: &str, game: GameProfile) -> usize {
    match game {
        GameProfile::Fallout2 if profile != config::ETTU_PROFILE => 1,
        _ => 0,
    }
}

/// How many `one`s, in words: `1 mod`, `4 mods`, `No mods`.
fn count(number: usize, one: &str) -> String {
    match number {
        0 => format!("No {one}s"),
        1 => format!("1 {one}"),
        _ => format!("{number} {one}s"),
    }
}

impl Home {
    pub fn new(setup: HomeSetup) -> Self {
        let missing = || Err(String::new());
        let mut home = Self {
            config: setup.config,
            dirs: setup.dirs,
            store: setup.store,
            save_root: setup.save_root,
            now: setup.now,
            found: PerGame {
                fallout1: missing(),
                fallout2: missing(),
            },
            worlds: Vec::new(),
            entries: Vec::new(),
            page: Page::Home,
            focus: Id::Main(0),
            hover: None,
            scroll: 0,
            draft: None,
            status: String::new(),
            bad: false,
            live: setup.live,
            pictures: [None, None],
        };
        home.refresh();
        if let Some(own) = home.entries.first().map(|entry| entry.own.clone()) {
            home.focus = Id::Main(card_of(&own.profile, own.game));
        }
        home
    }

    /// Read the installs, the worlds and the playthroughs again.
    pub fn refresh(&mut self) {
        self.found = boot::discover(&self.config, &self.dirs);
        let profiles = self.config.profile_names();
        self.worlds = profiles
            .iter()
            .filter_map(|(profile, game)| self.world(profile, *game))
            .collect();
        let Listing {
            playthroughs,
            problems,
        } = self.store.list(&profiles, self.save_root);
        self.entries = playthroughs
            .into_iter()
            .map(|own| {
                let root = self.store.save_root(&own, self.save_root);
                let (saves, newest) = playthrough::saves(&root, own.game);
                Entry { own, saves, newest }
            })
            .collect();
        self.scroll = self.scroll.min(self.entries.len().saturating_sub(ROWS));
        self.greet();
        if let Some(problem) = problems.first() {
            self.fail(format!("A playthrough could not be read. {problem}"));
        }
    }

    fn world(&self, profile: &str, game: GameProfile) -> Option<World> {
        let active = self.config.active_profile() == profile;
        let edition = config::parse_game(profile).is_some();
        let stored = stored_scope(&self.config, profile);
        let (mod_list, own_data) = match active {
            true => (
                self.config.mod_list.as_ref(),
                self.config.install_dir.is_some(),
            ),
            false => (
                stored.and_then(|scope| scope.mod_list.as_ref()),
                stored.is_some_and(|scope| scope.install_dir.is_some()),
            ),
        };
        // The launcher always lists Et Tu; without anything set up for it, it
        // is only Fallout 2 again.
        if profile == config::ETTU_PROFILE && mod_list.is_none() && !own_data {
            return None;
        }
        let ready = match edition {
            true => self.found.get(game).clone().map(drop),
            false => {
                let mut config = self.config.clone();
                config.select_profile(profile);
                boot::find_edition(&config, &self.dirs, game).map(drop)
            }
        };
        let layers = layers(mod_list);
        let line = match (edition, profile) {
            (true, _) => "The original game".to_owned(),
            (_, config::ETTU_PROFILE) => "Fallout in 2's engine".to_owned(),
            _ => count(layers.iter().filter(|(_, on)| *on).count(), "mod"),
        };
        Some(World {
            title: match (edition, game) {
                (true, GameProfile::Fallout1) => "Fallout".to_owned(),
                _ => super::profile_title(profile, game),
            },
            card: card_of(profile, game),
            profile: profile.to_owned(),
            game,
            line,
            ready,
            layers,
        })
    }

    pub fn title(&self) -> &'static str {
        "Vault Engine"
    }

    /// The status line at rest.
    fn greet(&mut self) {
        let ready = |card: usize| self.found.get(GAMES[card]).is_ok();
        let text = match (self.entries.first(), ready(0), ready(1)) {
            (Some(entry), _, _) => format!("Enter continues {}.", entry.own.name),
            (None, true, true) => "Both games are ready.".to_owned(),
            (None, true, false) => {
                "Fallout is ready. Fallout 2 was not found on this computer.".to_owned()
            }
            (None, false, true) => {
                "Fallout 2 is ready. Fallout was not found on this computer.".to_owned()
            }
            (None, false, false) => {
                "Neither game was found. Choose the folder one is installed in.".to_owned()
            }
        };
        self.say(text);
    }
    fn say(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.bad = false;
    }
    /// Show why something did not happen.
    pub fn fail(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.bad = true;
    }

    /// The playthrough a card continues: the last played of its worlds.
    fn latest(&self, card: usize) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| card_of(&entry.own.profile, entry.own.game) == card)
    }
    /// The save each card's picture plays, with the playthrough it is from.
    pub fn live_saves(&self) -> [Option<(Playthrough, PathBuf)>; 2] {
        [0, 1].map(|card| {
            let entry = self.latest(card).filter(|_| self.live)?;
            let world = self.world_of(&entry.own)?;
            world.ready.as_ref().ok()?;
            Some((entry.own.clone(), entry.newest.as_ref()?.folder.clone()))
        })
    }
    /// A new picture for a card. Whether it shows now.
    pub fn show_picture(&mut self, card: usize, picture: live::Picture) -> bool {
        self.pictures[card] = Some(picture);
        self.page == Page::Home
    }
    /// Whether the cards are in view, so their games should move.
    pub fn cards_shown(&self) -> bool {
        self.page == Page::Home && self.live
    }

    fn world_of(&self, own: &Playthrough) -> Option<&World> {
        self.worlds
            .iter()
            .find(|world| world.profile == own.profile)
    }
    /// The worlds under the draft's card.
    fn choices(&self) -> Vec<&World> {
        let card = self.draft.as_ref().map_or(0, |draft| draft.card);
        let own = self.draft.as_ref().filter(|draft| !draft.own.id.is_empty());
        self.worlds
            .iter()
            .filter(|world| match own {
                // Its saves belong to its world, so that is the only one.
                Some(draft) => world.profile == draft.own.profile,
                None => world.card == card,
            })
            .collect()
    }
    /// The first world shown of [`Self::choices`], so the chosen one is.
    fn first_choice(&self) -> usize {
        let chosen = self.draft.as_ref().and_then(|draft| {
            self.choices()
                .iter()
                .position(|world| world.profile == draft.own.profile)
        });
        chosen.unwrap_or(0).saturating_sub(WORLDS - 1)
    }

    /// The draft's layers: its world's, with the ones it plays on, then any of
    /// its own its world no longer lists.
    fn draft_layers(&self) -> Vec<(ModRef, bool)> {
        let Some(draft) = &self.draft else {
            return Vec::new();
        };
        let listed = self
            .world_of(&draft.own)
            .map_or_else(Vec::new, |world| world.layers.clone());
        let Some(own) = &draft.own.mods else {
            return listed;
        };
        let mut all: Vec<_> = listed
            .into_iter()
            .map(|(layer, _)| {
                let on = own.iter().any(|it| it.path == layer.path);
                (layer, on)
            })
            .collect();
        for layer in own {
            if !all.iter().any(|(it, _)| it.path == layer.path) {
                all.push((layer.clone(), true));
            }
        }
        all
    }

    // --- Input -------------------------------------------------------

    pub fn handle(&mut self, input: LauncherInput) -> Option<HomeAction> {
        match input {
            LauncherInput::Key { key, shift } => self.key(key, shift),
            LauncherInput::Pointer(point) => {
                self.hover = self.hit(point);
                if let (Page::Rules, Some(Id::Rule(at)), Some(draft)) =
                    (self.page, self.hover, &mut self.draft)
                {
                    draft.rule = at;
                }
                None
            }
            LauncherInput::Press(point) => {
                let id = self.hit(point)?;
                self.focus = id;
                self.press(id, point)
            }
            LauncherInput::Wheel(lines) => {
                self.wheel(lines);
                None
            }
            LauncherInput::Dropped(path) => {
                let tab = match path.is_dir() && holds_game(&path) {
                    true => Tab::Data,
                    false => Tab::Mods,
                };
                Some(HomeAction::Settings {
                    tab,
                    profile: self.draft.as_ref().map(|draft| draft.own.profile.clone()),
                    dropped: Some(path),
                })
            }
        }
    }

    fn wheel(&mut self, lines: f64) {
        let len = match self.page {
            Page::Home => self.entries.len().saturating_sub(ROWS),
            Page::Mods => self.draft_layers().len().saturating_sub(MOD_ROWS),
            _ => return,
        };
        self.scroll = if lines > 0.0 {
            self.scroll.saturating_sub(1)
        } else {
            (self.scroll + usize::from(lines < 0.0)).min(len)
        };
    }

    fn key(&mut self, key: KeyCode, shift: bool) -> Option<HomeAction> {
        if self.focus == Id::Name
            && !matches!(key, KeyCode::ArrowUp | KeyCode::ArrowDown)
            && let Some(draft) = &mut self.draft
        {
            let full = draft.name.text.chars().count() >= NAME_LIMIT;
            let typed = field_text(key, shift)
                .filter(|_| !matches!(key, KeyCode::Enter | KeyCode::NumpadEnter));
            // A letter past the limit is still a letter, and no shortcut.
            if full && typed.is_some() {
                return None;
            }
            if let Some(changed) = draft.name.edit(key, typed) {
                draft.named |= changed;
                draft.own.name = draft.name.text.trim().to_owned();
                return None;
            }
        }
        match key {
            KeyCode::Escape => return self.back(),
            KeyCode::Tab => self.step_focus(if shift { -1 } else { 1 }),
            KeyCode::ArrowLeft | KeyCode::ArrowRight if matches!(self.focus, Id::Rule(_)) => {
                self.change_rule(if key == KeyCode::ArrowLeft { -1 } else { 1 });
            }
            KeyCode::ArrowUp => self.move_focus([0, -1]),
            KeyCode::ArrowDown => self.move_focus([0, 1]),
            KeyCode::ArrowLeft => self.move_focus([-1, 0]),
            KeyCode::ArrowRight => self.move_focus([1, 0]),
            KeyCode::KeyR if self.page == Page::Rules => {
                if let (Id::Rule(at), Some(draft)) = (self.focus, &mut self.draft) {
                    let rule = Rule::ALL[at];
                    let value = draft.own.style.rules().get(rule);
                    self.set_rule(rule, value);
                }
            }
            KeyCode::KeyC if self.page == Page::Edit => self.open(Page::Rules),
            KeyCode::KeyN if self.page == Page::Home => {
                let card = match self.focus {
                    Id::Main(card) | Id::Second(card) => card,
                    _ => 0,
                };
                self.new_playthrough(card);
            }
            KeyCode::Delete => {
                if let Id::Row(at) | Id::RowPlay(at) | Id::RowOptions(at) = self.focus {
                    self.edit(at);
                    self.open(Page::Remove);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                return self.activate(self.focus);
            }
            _ => {}
        }
        None
    }

    /// Escape, and Back: the page this one came from.
    fn back(&mut self) -> Option<HomeAction> {
        match self.page {
            Page::Home => return Some(HomeAction::Quit),
            Page::Edit => {
                self.draft = None;
                self.open(Page::Home);
                self.greet();
            }
            Page::Rules | Page::Mods | Page::Remove => self.open(Page::Edit),
        }
        None
    }

    fn open(&mut self, page: Page) {
        if self.draft.is_none() && page != Page::Home {
            return;
        }
        let from = std::mem::replace(&mut self.page, page);
        self.scroll = 0;
        self.hover = None;
        self.focus = match (page, from) {
            (Page::Home, _) => Id::Main(0),
            (Page::Edit, Page::Rules) => Id::Customize,
            (Page::Edit, Page::Mods) => Id::PickMods,
            (Page::Edit, _) => Id::Play,
            (Page::Rules, _) => Id::Rule(0),
            (Page::Mods, _) => Id::Back,
            // Never the button that removes.
            (Page::Remove, _) => Id::Back,
        };
        if page != Page::Home {
            self.describe();
        }
    }

    /// What the draft's rules come to, on the status line.
    fn describe(&mut self) {
        let Some(draft) = &self.draft else {
            return;
        };
        let changes = draft.own.rules.changes();
        let style = draft.own.style.name();
        let text = match changes {
            0 => "The original game's rules.".to_owned(),
            _ if !RULES_APPLY => {
                format!(
                    "{style} will be kept. Its rules start with the next update; until then, Original."
                )
            }
            1 => format!("{style}: 1 rule differs from the original game."),
            _ => format!("{style}: {changes} rules differ from the original game."),
        };
        self.say(text);
    }

    fn step_focus(&mut self, delta: isize) {
        let order = self.layout();
        let at = order.iter().position(|(id, _)| *id == self.focus);
        let next = at.map_or(0, |at| {
            (at as isize + delta).rem_euclid(order.len().max(1) as isize) as usize
        });
        if let Some((id, _)) = order.get(next) {
            self.focus = *id;
        }
        self.follow_focus();
    }

    /// The nearest widget the way `[dx, dy]` points. From the list's edge the
    /// list scrolls instead.
    fn move_focus(&mut self, [dx, dy]: [i32; 2]) {
        let rows = match self.page {
            Page::Home => (self.entries.len(), ROWS),
            Page::Mods => (self.draft_layers().len(), MOD_ROWS),
            _ => (0, 0),
        };
        if let Id::Row(at) | Id::RowPlay(at) | Id::RowOptions(at) | Id::Mod(at) = self.focus {
            let next = at as i32 + dy;
            let edge = dy != 0 && next >= 0 && (next as usize) < rows.0;
            if edge && !(self.scroll..self.scroll + rows.1).contains(&(next as usize)) {
                self.scroll = (self.scroll as i32 + dy) as usize;
            }
        }
        let order = self.layout();
        let Some((_, from)) = order.iter().find(|(id, _)| *id == self.focus) else {
            return self.step_focus(1);
        };
        let middle = |rect: &Rect| [rect.x + rect.w / 2, rect.y + rect.h / 2];
        let from_at = middle(from);
        let best = order
            .iter()
            .filter(|(id, _)| *id != self.focus)
            .filter_map(|(id, rect)| {
                let at = middle(rect);
                let [x, y] = [at[0] - from_at[0], at[1] - from_at[1]];
                let (along, across) = match dx {
                    0 => (y * dy, x.abs()),
                    _ => (x * dx, y.abs()),
                };
                // Sideways stays on its own line.
                let level = dx == 0 || (rect.y < from.bottom() && from.y < rect.bottom());
                (along > 0 && level).then_some((along * 4 + across, *id))
            })
            .min_by_key(|(cost, _)| *cost);
        if let Some((_, id)) = best {
            self.focus = id;
        }
        self.follow_focus();
    }

    fn follow_focus(&mut self) {
        if let (Id::Rule(at), Some(draft)) = (self.focus, &mut self.draft) {
            draft.rule = at;
        }
    }

    fn hit(&self, point: [i32; 2]) -> Option<Id> {
        // A row's buttons lie on it, and come first.
        self.layout()
            .into_iter()
            .find(|(_, rect)| rect.contains(point))
            .map(|(id, _)| id)
    }

    fn press(&mut self, id: Id, point: [i32; 2]) -> Option<HomeAction> {
        let rect = self.layout().into_iter().find(|(it, _)| *it == id)?.1;
        match id {
            Id::Name => {
                if let Some(draft) = &mut self.draft {
                    draft.name.click(rect, point[0]);
                }
                None
            }
            Id::Rule(at) if !Rule::ALL[at].is_switch() => {
                self.follow_focus();
                let track = draw::track(rect);
                // A press on the name only explains the rule.
                if point[0] >= track.x - 4 && point[0] <= track.right() + 4 {
                    let stop = slider_stop(track, point[0], STOPS.len());
                    self.set_rule(Rule::ALL[at], STOPS[stop]);
                }
                None
            }
            _ => self.activate(id),
        }
    }

    fn activate(&mut self, id: Id) -> Option<HomeAction> {
        let settings = |tab, profile| {
            Some(HomeAction::Settings {
                tab,
                profile,
                dropped: None,
            })
        };
        let active = self.draft.as_ref().map(|draft| draft.own.profile.clone());
        match id {
            Id::Nav(Nav::Home) => {
                self.draft = None;
                self.open(Page::Home);
                self.greet();
            }
            Id::Nav(Nav::Mods) | Id::AddMod => return settings(Tab::Mods, active),
            Id::Nav(Nav::Debug) => return settings(Tab::Debug, active),
            Id::Nav(Nav::Settings) => return settings(Tab::Display, active),
            Id::Live => {
                self.live = !self.live;
                self.pictures = [None, None];
                return Some(HomeAction::Live(self.live));
            }
            Id::Main(card) => match (self.found.get(GAMES[card]), self.latest(card)) {
                (_, Some(entry)) => {
                    let own = entry.own.clone();
                    return self.play(own);
                }
                (Ok(_), None) => self.new_playthrough(card),
                (Err(_), None) => {
                    self.refresh();
                    let name = boot::edition_name(GAMES[card]);
                    match self.found.get(GAMES[card]) {
                        Ok(_) => self.say(format!("{name} was found.")),
                        Err(_) => self.fail(format!(
                            "{name} is not in the usual places. Choose the folder it is in."
                        )),
                    }
                }
            },
            Id::Second(card) => {
                if self.found.get(GAMES[card]).is_err() {
                    let profile = config::game_name(GAMES[card]).to_owned();
                    return settings(Tab::Data, Some(profile));
                }
                self.new_playthrough(card);
            }
            Id::Row(at) | Id::RowPlay(at) => {
                let own = self.entries.get(at)?.own.clone();
                return self.play(own);
            }
            Id::RowOptions(at) => self.edit(at),
            Id::World(at) => {
                let world = self.choices().get(at).map(|world| {
                    (
                        world.profile.clone(),
                        world.game,
                        world.ready.as_ref().err().cloned(),
                    )
                });
                let (profile, game, problem) = world?;
                let draft = self.draft.as_mut()?;
                if draft.own.profile != profile {
                    (draft.own.profile, draft.own.game) = (profile, game);
                    // Another world has other mods.
                    draft.own.mods = None;
                    self.suggest_name();
                }
                self.describe();
                if let Some(problem) = problem {
                    self.fail(format!("This world is not ready: {problem}"));
                }
            }
            Id::Style(at) => {
                let draft = self.draft.as_mut()?;
                let one_life = draft.own.rules.get(Rule::OneLife);
                draft.own.style = Style::ALL[at];
                draft.own.rules = Style::ALL[at].rules();
                // One life is its own choice, whatever the style.
                draft.own.rules.set(Rule::OneLife, one_life);
                if self.page == Page::Edit {
                    self.suggest_name();
                }
                self.describe();
            }
            Id::OneLife => {
                let on = self.draft.as_ref()?.own.rules.get(Rule::OneLife);
                self.set_rule(Rule::OneLife, 1 - on);
            }
            Id::Rule(at) => {
                self.follow_focus();
                if Rule::ALL[at].is_switch() {
                    self.change_rule(1);
                }
            }
            Id::Reset => {
                let draft = self.draft.as_ref()?;
                let at = Style::ALL.iter().position(|it| *it == draft.own.style)?;
                return self.activate(Id::Style(at));
            }
            Id::Name => self.step_focus(1),
            Id::PickMods => self.open(Page::Mods),
            Id::Customize => self.open(Page::Rules),
            Id::Back => return self.back(),
            Id::Remove => self.open(Page::Remove),
            Id::Mod(at) => {
                let mut layers = self.draft_layers();
                let layer = layers.get_mut(at)?;
                layer.1 = !layer.1;
                let on = layers.into_iter().filter(|(_, on)| *on);
                let on = on.map(|(layer, _)| layer).collect();
                self.draft.as_mut()?.own.mods = Some(on);
            }
            Id::WorldMods => self.draft.as_mut()?.own.mods = None,
            Id::Save => {
                if self.keep() {
                    self.leave_edit("Saved.");
                }
            }
            Id::Copy => self.copy(),
            Id::Confirm => self.remove(),
            Id::Play => {
                if self.keep() {
                    let own = self.draft.as_ref()?.own.clone();
                    return self.play(own);
                }
            }
        }
        None
    }

    // --- Playthroughs ------------------------------------------------

    /// Start `own` on its newest save, else at the game's menu.
    fn play(&mut self, own: Playthrough) -> Option<HomeAction> {
        let problem = match self.world_of(&own) {
            None => Some(format!("its world, {}, is not set up", own.profile)),
            Some(world) => world.ready.as_ref().err().cloned(),
        };
        let gone = own.mods.iter().flatten().find(|it| !it.path.exists());
        let problem = problem.or_else(|| {
            gone.map(|layer| format!("the mod {} is not at {}", layer.name, layer.path.display()))
        });
        if let Some(problem) = problem {
            self.fail(format!("{} cannot start: {problem}", own.name));
            return None;
        }
        let root = self.store.save_root(&own, self.save_root);
        let resume = playthrough::saves(&root, own.game).0 > 0;
        self.say(format!("Starting {}...", own.name));
        Some(HomeAction::Play {
            own: Box::new(own),
            resume,
        })
    }

    fn new_playthrough(&mut self, card: usize) {
        let under = |world: &&World| world.card == card;
        let ready = self
            .worlds
            .iter()
            .filter(under)
            .find(|world| world.ready.is_ok());
        let Some(world) = ready else {
            let name = boot::edition_name(GAMES[card]);
            return self.fail(format!("{name} was not found. Choose the folder it is in."));
        };
        let own = Playthrough {
            id: String::new(),
            name: String::new(),
            game: world.game,
            profile: world.profile.clone(),
            style: Style::Original,
            rules: Rules::default(),
            mods: None,
            saves: Saves::Own,
            created: self.now,
            last_played: None,
            hidden: false,
        };
        self.draft = Some(Draft {
            own,
            card,
            name: TextField::default(),
            named: false,
            one_life_gone: false,
            rule: 0,
        });
        self.suggest_name();
        self.open(Page::Edit);
    }

    /// The options of the playthrough at `at`.
    fn edit(&mut self, at: usize) {
        let Some(entry) = self.entries.get(at) else {
            return;
        };
        let own = entry.own.clone();
        self.draft = Some(Draft {
            card: card_of(&own.profile, own.game),
            name: TextField::new(own.name.clone()),
            named: true,
            one_life_gone: (entry.saves > 0 || own.last_played.is_some())
                && own.rules.get(Rule::OneLife) == 0,
            rule: 0,
            own,
        });
        self.open(Page::Edit);
    }

    /// `Fallout, Survivor`, until the player types one.
    fn suggest_name(&mut self) {
        let Some(draft) = self.draft.as_ref().filter(|draft| !draft.named) else {
            return;
        };
        let world = self.world_of(&draft.own).map(|world| world.title.clone());
        let base = match (world, draft.own.style) {
            (Some(world), Style::Original) => world,
            (Some(world), style) => format!("{world}, {}", style.name()),
            (None, style) => style.name().to_owned(),
        };
        let name = self.free_name(&base);
        if let Some(draft) = &mut self.draft {
            draft.name = TextField::new(name.clone());
            draft.own.name = name;
        }
    }

    /// `base`, with a number when another playthrough has it.
    fn free_name(&self, base: &str) -> String {
        let taken = |name: &str| self.entries.iter().any(|entry| entry.own.name == name);
        (1..)
            .map(|number| {
                let tail = match number {
                    1 => String::new(),
                    _ => format!(" {number}"),
                };
                let room = NAME_LIMIT - tail.len();
                let base: String = base.chars().take(room).collect();
                format!("{}{tail}", base.trim_end())
            })
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    fn change_rule(&mut self, delta: isize) {
        let (Id::Rule(at), Some(draft)) = (self.focus, &self.draft) else {
            return;
        };
        let rule = Rule::ALL[at];
        let value = if rule.is_switch() {
            1 - draft.own.rules.get(rule)
        } else {
            let last = STOPS.len() - 1;
            STOPS[draft
                .own
                .rules
                .stop(rule)
                .saturating_add_signed(delta)
                .min(last)]
        };
        self.set_rule(rule, value);
    }

    fn set_rule(&mut self, rule: Rule, value: u16) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        if rule == Rule::OneLife && value == 1 && draft.one_life_gone {
            return self.fail("One life can only be chosen before a playthrough begins.");
        }
        draft.own.rules.set(rule, value);
        self.describe();
    }

    /// Write the draft. Whether it was.
    fn keep(&mut self) -> bool {
        let Some(draft) = &mut self.draft else {
            return false;
        };
        if draft.own.name.is_empty() {
            self.focus = Id::Name;
            self.fail("Give it a name first.");
            return false;
        }
        match self.store.save(&mut draft.own) {
            Ok(()) => true,
            Err(error) => {
                self.fail(format!("Not saved: {error}"));
                false
            }
        }
    }

    fn copy(&mut self) {
        let Some(draft) = &self.draft else {
            return;
        };
        let base = format!("{} copy", draft.own.name);
        let name = self.free_name(&base);
        match self.store.copy(&draft.own, name, self.save_root) {
            Ok(copy) => self.leave_edit(&format!("Made {}, with its own saves.", copy.name)),
            Err(error) => self.fail(format!("Not copied: {error}")),
        }
    }

    fn remove(&mut self) {
        let Some(draft) = &self.draft else {
            return;
        };
        let name = draft.own.name.clone();
        match self.store.remove(&draft.own) {
            Ok(kept) => self.leave_edit(&format!("{name} is off the list. {kept}")),
            Err(error) => self.fail(format!("Not removed: {error}")),
        }
    }

    fn leave_edit(&mut self, text: &str) {
        self.draft = None;
        self.open(Page::Home);
        self.refresh();
        if !self.bad {
            self.say(text);
        }
    }

    /// Note that `own` was started, for the list's order.
    pub fn started(store: &Store, own: &Playthrough) {
        let mut own = own.clone();
        own.last_played = Some(playthrough::now());
        if let Err(error) = store.save(&mut own) {
            tracing::warn!(%error, "the playthrough's last-played time was not saved");
        }
    }
    pub fn settings(&self) -> &Config {
        &self.config
    }
    pub fn store(&self) -> &Store {
        &self.store
    }
}

/// Whether a folder looks like a game's: it holds a `MASTER.DAT`.
fn holds_game(folder: &Path) -> bool {
    config::entry_any_case(folder, "master.dat", |path| path.is_file()).is_some()
}

#[cfg(test)]
#[path = "home/home_tests.rs"]
mod tests;
