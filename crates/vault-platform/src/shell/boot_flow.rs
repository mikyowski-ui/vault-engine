use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, Window},
};

use super::{
    DisplayPalette, Shell,
    cli::{
        Args, Launch, boot_args, launch_game_speed, launcher_for, launcher_on, play_args, prepare,
        start,
    },
    current_settings, session_toasts,
};
use crate::{
    audio, boot, config,
    input::InputCommand,
    launcher::{
        self,
        home::{Home, HomeAction, HomeSetup, live},
    },
    playthrough::{self, Playthrough},
    session, touch,
};

/// §2.4 what a choice makes of the settings it commits, all of it in one
/// commit: `game`, `last_played`, a toggle, and a hints value held in memory.
pub(super) fn apply_choice(
    settings: &mut config::Config,
    game: vault_core::GameProfile,
    toggle: Option<config::Preset>,
    hints_off: bool,
) {
    settings.last_played = Some(config::game_name(game).to_owned());
    settings.preset = toggle.or(settings.preset);
    if hints_off {
        settings.hotkey_hints = Some(config::HotkeyHints::Off);
    }
}

impl Shell {
    pub(super) fn refresh_launcher(&mut self, window: &Window) {
        let Some(launcher) = &self.launcher else {
            return;
        };
        if let Some(renderer) = &mut self.renderer {
            renderer.set_image(&launcher.image(), &launcher::palette());
        }
        window.request_redraw();
    }

    /// A window event while the launcher shows: its input goes to the
    /// launcher (never to the input log); the window's own events come
    /// back for the shared handling.
    pub(super) fn launcher_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        event: WindowEvent,
    ) -> Option<WindowEvent> {
        // What the session under the selector must still see.
        let original = self.stopped.is_some().then(|| event.clone());
        if self.stopped.is_some() {
            match &event {
                WindowEvent::Focused(_) | WindowEvent::ModifiersChanged(_) => {
                    self.hold_back(original.clone());
                }
                WindowEvent::Resized(size) => {
                    if let Some(renderer) = &mut self.renderer {
                        renderer.resize(size.width, size.height);
                    }
                    self.hold_back(original);
                    window.request_redraw();
                    return None;
                }
                _ => {}
            }
        }
        let input = match event {
            WindowEvent::CloseRequested => {
                // A session's log ends as at any quit.
                if self.session.is_some() {
                    self.boot = None;
                    self.launcher = None;
                    self.record(InputCommand::Quit);
                }
                event_loop.exit();
                return None;
            }
            // While a finger is down mouse events derived from it drop.
            WindowEvent::CursorMoved { .. } | WindowEvent::MouseInput { .. }
                if self.touch.active() =>
            {
                return None;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return None;
                };
                let pressed = event.state == ElementState::Pressed;
                if self.shell_key(event_loop, window, key, pressed, event.repeat) {
                    return None;
                }
                if !pressed {
                    // Pressed before the selector opened: the session
                    // has to see it go.
                    self.hold_back(original);
                    return None;
                }
                // A held key moves and types on the main screen, and never
                // chooses twice.
                let chooses = matches!(
                    key,
                    KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::Escape
                );
                let home = matches!(self.boot, Some(boot::Screen::Home(_)));
                if event.repeat && self.boot.is_some() && (chooses || !home) {
                    return None;
                }
                // Its release stays with the shell, even once closed.
                if self.stopped.is_some() && !event.repeat {
                    self.shell_keys.push(key);
                }
                launcher::LauncherInput::Key {
                    key,
                    shift: self.shift,
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.alt = modifiers.state().alt_key();
                self.shift = modifiers.state().shift_key();
                return None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Some(self.scaled_pointer(window, [position.x, position.y]));
                launcher::LauncherInput::Pointer(self.pixel()?)
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.virtual_pointer.left();
                return None;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } if self.boot.is_some() || self.stopped.is_some() => {
                self.boot_buttons.push(button);
                match self.pixel() {
                    Some(pixel) if button == MouseButton::Left => {
                        launcher::LauncherInput::Press(pixel)
                    }
                    _ => return None,
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button,
                ..
            } if self.boot.is_some() || self.stopped.is_some() => {
                if !self.take_boot_button(button) {
                    self.hold_back(original);
                }
                return None;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => launcher::LauncherInput::Press(self.pixel()?),
            WindowEvent::MouseInput { .. } => return None,
            WindowEvent::MouseWheel { delta, .. } => launcher::LauncherInput::Wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                MouseScrollDelta::PixelDelta(position) => position.y / 40.0,
            }),
            WindowEvent::DroppedFile(path) => launcher::LauncherInput::Dropped(path),
            WindowEvent::Focused(true) => {
                if let Some(live) = &self.live {
                    live.pause(false);
                }
                return None;
            }
            WindowEvent::Focused(false) => {
                if let Some(live) = &self.live {
                    live.pause(true);
                }
                self.shell_keys.clear();
                self.touch = touch::TouchGestures::new(self.touch.slop);
                return None;
            }
            // With the touch UI a tap hovers and presses as the mouse does
            // (the launcher has no camera or right button).
            WindowEvent::Touch(touch) if self.touch_ui => {
                let point = [touch.location.x, touch.location.y];
                let now = self.now();
                let actions = self.touch.feed(
                    touch.phase,
                    touch.id,
                    point,
                    now,
                    touch::TouchContext::default(),
                );
                for action in actions {
                    if self.launcher.is_none() && self.boot.is_none() {
                        break;
                    }
                    let input = match action {
                        touch::TouchAction::Pointer(point) => {
                            self.pointer = Some(point);
                            self.virtual_pointer.anchor(point);
                            match self.pixel() {
                                Some(pixel) => launcher::LauncherInput::Pointer(pixel),
                                None => continue,
                            }
                        }
                        touch::TouchAction::Button {
                            button: touch::TouchButton::Left,
                            pressed: true,
                        } => match self.pixel() {
                            Some(pixel) => launcher::LauncherInput::Press(pixel),
                            None => continue,
                        },
                        _ => continue,
                    };
                    self.launcher_input(event_loop, window, input);
                }
                return None;
            }
            other => return Some(other),
        };
        self.launcher_input(event_loop, window, input);
        None
    }

    /// One launcher input, and what its action asks for.
    fn launcher_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        input: launcher::LauncherInput,
    ) {
        if self.boot.is_some() {
            return self.boot_input(event_loop, window, input);
        }
        let Some(launcher) = self.launcher.as_mut() else {
            return;
        };
        let action = launcher.handle(input);
        match action {
            None => self.refresh_launcher(window),
            Some(launcher::LauncherAction::Quit) => event_loop.exit(),
            Some(launcher::LauncherAction::Back) => self.setup_back(window),
            Some(launcher::LauncherAction::Play) => self.launcher_play(event_loop, window, false),
            Some(launcher::LauncherAction::PlayDebug) => {
                self.launcher_play(event_loop, window, true);
            }
            Some(launcher::LauncherAction::ResumeLast) => {
                self.resume_next = true;
                self.launcher_play(event_loop, window, false);
            }
            Some(launcher::LauncherAction::AutoplayTest) => {
                self.autoplay_start = Some((1, false));
                self.launcher_play(event_loop, window, false);
            }
        }
    }

    /// Play. Over a session it is a switch (case S25): the launcher has
    /// validated its data, so the session ends and the game boots.
    fn launcher_play(&mut self, event_loop: &ActiveEventLoop, window: &Window, debug: bool) {
        if self.stopped.is_some() {
            self.end_session();
            self.pending = self.switch_base.clone();
        }
        self.start_game(event_loop, window, debug);
    }

    /// Play: the launcher's settings start the game exactly as a
    /// zero-argument start with those settings would, in this window and
    /// renderer. When it does not load, the launcher stays and says why.
    fn start_game(&mut self, event_loop: &ActiveEventLoop, window: &Window, debug: bool) {
        let (Some(launcher), Some(pending)) = (self.launcher.as_mut(), self.pending.as_ref())
        else {
            return;
        };
        let config = launcher.launch_config();
        // Its own Save wrote the value held in memory, or it changed it.
        self.hints_off &= config.hotkey_hints == Some(config::HotkeyHints::Off)
            && config::find(&config::search_dirs()).is_none();
        self.playing = None;
        let mut args = play_args(pending, debug);
        args.preview.resume_latest = std::mem::take(&mut self.resume_next);
        let (launch, session, audio) =
            match start(&mut args, Some(&config), session::SessionOrigin::Launcher) {
                Ok((launch, Some(session), audio)) => (launch, session, audio),
                Ok((_, None, _)) => {
                    launcher.launch_failed("the settings name no game data");
                    return self.refresh_launcher(window);
                }
                Err(error) => {
                    tracing::error!(%error, "the launcher's game did not start");
                    launcher.launch_failed(error);
                    return self.refresh_launcher(window);
                }
            };
        tracing::info!(
            debug = args.preview.debug,
            game = config::game_name(session.edition()),
            "launcher: starting the game"
        );
        self.enter_session(event_loop, window, (launch, session, audio), &config);
    }

    /// A started session takes over the window, whichever way it started:
    /// the launcher's Play, a boot screen's choice, or a warm switch.
    fn enter_session(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        (launch, session, audio): (Launch, session::SessionRuntime, Option<audio::Audio>),
        config: &config::Config,
    ) {
        self.launcher = None;
        self.boot = None;
        self.close_live();
        self.pending = None;
        self.toasts = session_toasts(Some(config));
        self.hints_once = boot::hint_setting(Some(config)) == config::HotkeyHints::Once;
        self._audio = audio;
        self.display = Some(DisplayPalette::new(session.palette(), session.brightness()));
        self.session = Some(session);
        // The game's clock starts at its first frame, as in a direct start.
        self.started = Some(Instant::now());
        self.scaling = launch.scaling;
        self.enhanced = launch.enhanced;
        self.touch_ui = launch.touch_ui;
        self.game_speed = launch_game_speed(&launch, Some(config));
        if let Some(renderer) = &mut self.renderer {
            renderer.set_scaling(self.scaling);
        }
        if launch.fullscreen && window.fullscreen().is_none() {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        // `--record-inputs` starts here, with what a direct start logs first.
        let size = window.inner_size();
        self.log(
            event_loop,
            InputCommand::Surface {
                width: size.width,
                height: size.height,
            },
        );
        self.log_session_records();
        self.refresh_preview(event_loop, window);
    }

    /// The main screen or the selector on the window.
    pub(super) fn refresh_boot(&mut self, window: &Window) {
        let Some(screen) = &self.boot else {
            return;
        };
        if let Some(renderer) = &mut self.renderer {
            renderer.set_image(&screen.image(), &screen.palette());
        }
        let title = screen.title();
        if title != self.title {
            window.set_title(title);
            self.title = title.to_owned();
        }
        window.request_redraw();
    }

    /// One input on the main screen or the selector, and what it asks for.
    fn boot_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        input: launcher::LauncherInput,
    ) {
        let action = match self.boot.as_mut() {
            None => return,
            Some(boot::Screen::Home(home)) => {
                let action = home.handle(input);
                return self.home_action(event_loop, window, action);
            }
            Some(boot::Screen::Selector(selector)) => selector.handle(&input),
        };
        match action {
            None => self.refresh_boot(window),
            Some(boot::BootAction::Leave) => self.close_switch(event_loop, window),
            Some(boot::BootAction::Choose(game)) => self.choose_edition(event_loop, window, game),
            Some(boot::BootAction::Setup(game)) => self.open_setup(window, game),
        }
    }

    /// The main screen, on `settings`.
    pub(super) fn open_home(&mut self, settings: config::Config) {
        let live = settings.live_pictures.unwrap_or(true);
        let home = Home::new(HomeSetup {
            config: settings,
            dirs: config::standard_data_dirs(),
            store: playthrough::Store::desktop(),
            save_root: session::desktop_save_root,
            now: playthrough::now(),
            live,
        });
        self.boot = Some(boot::Screen::Home(Box::new(home)));
        self.follow_live();
    }

    fn close_live(&mut self) {
        self.live = None;
        self.live_of = [None, None];
    }

    /// The cards play the saves the main screen names now.
    fn follow_live(&mut self) {
        let (Some(boot::Screen::Home(home)), Some(pending)) = (&self.boot, &self.pending) else {
            return self.close_live();
        };
        let saves = home.live_saves();
        let named = saves.clone().map(|save| save.map(|(_, slot)| slot));
        if named == self.live_of {
            return;
        }
        let settings = home.settings();
        let scenes = saves.map(|save| {
            let (own, slot) = save?;
            let (_, run) = world_settings(settings, &own).ok()?;
            let mut args = boot_args(pending, None);
            prepare(&mut args, Some(&run), session::SessionOrigin::Launcher).ok()?;
            Some(live::Scene {
                args: args.preview,
                slot,
            })
        });
        self.live = scenes
            .iter()
            .any(Option::is_some)
            .then(|| live::Live::start(scenes));
        self.live_of = named;
    }

    fn home_action(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        action: Option<HomeAction>,
    ) {
        match action {
            None => {}
            Some(HomeAction::Quit) => return event_loop.exit(),
            Some(HomeAction::Play { own, resume }) => {
                // What it is doing shows while the game loads.
                self.refresh_boot(window);
                return self.play_own(event_loop, window, *own, resume);
            }
            Some(HomeAction::Settings {
                tab,
                profile,
                dropped,
            }) => {
                let mut settings = current_settings();
                if let Some(profile) = profile {
                    settings.select_profile(&profile);
                }
                let Some(args) = self.pending.as_ref() else {
                    return;
                };
                let launcher = launcher_on(args, Some(&settings), None)
                    .opened_by_home(tab, dropped.as_deref());
                self.close_live();
                return self.show_launcher(window, launcher);
            }
            Some(HomeAction::Live(on)) => {
                let mut settings = current_settings();
                settings.live_pictures = Some(on);
                if let Err(error) = boot::commit_choice(&settings, &config::search_dirs()) {
                    tracing::warn!(%error, "the live pictures' switch was not saved");
                }
            }
        }
        self.follow_live();
        self.refresh_boot(window);
    }

    /// Play a playthrough: its world, its mods and its own saves. When it does
    /// not start, the main screen stays and says why.
    fn play_own(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        own: Playthrough,
        resume: bool,
    ) {
        let (Some(boot::Screen::Home(home)), Some(pending)) = (&self.boot, &self.pending) else {
            return;
        };
        let store = home.store().clone();
        let save_dir = store.save_root(&own, session::desktop_save_root);
        let mut args = boot_args(pending, None);
        args.preview.save_dir = Some(save_dir.clone());
        args.preview.resume_latest = resume;
        let started = world_settings(home.settings(), &own).and_then(|(settings, run)| {
            boot::check_profile(&run, own.game, args.preview.sfall)?;
            match start(&mut args, Some(&run), session::SessionOrigin::Launcher) {
                Ok((launch, Some(session), audio)) => Ok((settings, (launch, session, audio))),
                Ok((_, None, _)) => Err("the settings name no game data".to_owned()),
                Err(error) => Err(error.to_string()),
            }
        });
        match started {
            Ok((mut settings, session)) => {
                tracing::info!(id = %own.id, "starting a playthrough");
                self.commit_start(&mut settings, own.game, None);
                Home::started(&store, &own);
                self.playing = Some(Playing {
                    profile: own.profile.clone(),
                    save_dir,
                    mods: own_mods(&own),
                });
                self.enter_session(event_loop, window, session, &settings);
            }
            Err(error) => {
                tracing::error!(%error, "the playthrough did not start");
                if let Some(boot::Screen::Home(home)) = &mut self.boot {
                    home.fail(format!("{} did not start: {error}", own.name));
                }
                self.refresh_boot(window);
            }
        }
    }

    /// Record what was started in the settings.
    fn commit_start(
        &mut self,
        settings: &mut config::Config,
        game: vault_core::GameProfile,
        toggle: Option<config::Preset>,
    ) {
        apply_choice(settings, game, toggle, self.hints_off);
        match boot::commit_choice(settings, &config::search_dirs()) {
            Ok(_) => self.hints_off = false,
            Err(error) => tracing::warn!(%error, "the choice of game was not saved"),
        }
    }

    fn show_launcher(&mut self, window: &Window, launcher: launcher::Launcher) {
        window.set_title(&launcher.title());
        self.title = launcher.title();
        self.launcher = Some(Box::new(launcher));
        self.boot = None;
        self.refresh_launcher(window);
    }

    /// Setup: the launcher, on the Game data tab with `game` in its Game
    /// row. A session under it stays stopped.
    fn open_setup(&mut self, window: &Window, game: vault_core::GameProfile) {
        let mut settings = current_settings();
        if self.hints_off {
            settings.hotkey_hints = Some(config::HotkeyHints::Off);
        }
        let args = self.pending.as_ref().or(self.switch_base.as_ref());
        let Some(args) = args else {
            return;
        };
        let launcher = launcher_on(args, Some(&settings), None).opened_by_selector(game);
        self.show_launcher(window, launcher);
    }

    /// Back from the settings: the main screen, or over a session the
    /// selector. Either reads everything again, because Save may have changed
    /// what it showed.
    fn setup_back(&mut self, window: &Window) {
        let Some(launcher) = self.launcher.take() else {
            return;
        };
        if config::find(&config::search_dirs()).is_some() {
            self.hints_off = false;
        }
        if self.stopped.is_some() {
            self.boot = self
                .switch_selector()
                .map(|selector| boot::Screen::Selector(selector.highlighting(launcher.game())));
        } else {
            self.open_home(current_settings());
        }
        self.refresh_boot(window);
    }

    /// A warm switch's boot of `game`, through the same path as Play. A failed
    /// boot opens the launcher, showing why. The playthrough that was running
    /// keeps its saves and mods when its own world starts again.
    pub(super) fn boot_edition(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        mut settings: config::Config,
        (game, paths): (vault_core::GameProfile, config::GamePaths),
        toggle: Option<config::Preset>,
    ) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        settings.choose_game(game, paths);
        self.commit_start(&mut settings, game, toggle);
        // The toggle is a choice for this boot: a later one takes the usual
        // order, so a carried `--preset` does not undo it.
        if let (Some(_), Some(base)) = (toggle, &mut self.switch_base) {
            base.preset = None;
        }
        let mut args = boot_args(&pending, toggle);
        let mut run = settings.clone();
        self.playing
            .take_if(|playing| playing.profile != settings.scope_name(game));
        if let Some(playing) = &self.playing {
            playing.apply(&mut run, &mut args);
        }
        let origin = session::SessionOrigin::Launcher;
        let reason = match start(&mut args, Some(&run), origin) {
            Ok((launch, Some(session), audio)) => {
                tracing::info!(game = config::game_name(game), "boot: starting the game");
                return self.enter_session(event_loop, window, (launch, session, audio), &settings);
            }
            Ok((_, None, _)) => "the settings name no game data".to_owned(),
            Err(error) => {
                tracing::error!(%error, "the chosen game did not start");
                error.to_string()
            }
        };
        self.boot = None;
        let problem = format!("The game did not start: {reason}");
        self.launcher = launcher_for(&pending, Some(&settings), Some(problem)).map(Box::new);
        self.pending = Some(pending);
        self.refresh_launcher(window);
    }

    /// Whether `button`'s press happened on a boot screen.
    pub(super) fn take_boot_button(&mut self, button: MouseButton) -> bool {
        match self.boot_buttons.iter().position(|held| *held == button) {
            Some(at) => {
                self.boot_buttons.swap_remove(at);
                true
            }
            None => false,
        }
    }

    /// The launcher's preview runs on its own clock, at its own step.
    pub(super) fn launcher_tick(&mut self, event_loop: &ActiveEventLoop) {
        let now = self.now();
        let changed = self
            .launcher
            .as_mut()
            .is_some_and(|launcher| launcher.tick(now));
        if changed && let Some(window) = self.window.clone() {
            self.refresh_launcher(&window);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(40),
        ));
    }

    /// The main screen's cards show their newest pictures; the selector
    /// waits for input.
    pub(super) fn boot_tick(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(boot::Screen::Home(home)), Some(live)) = (&mut self.boot, &self.live) else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        let shown = home.cards_shown();
        let mut changed = false;
        for card in 0..2 {
            if let Some(picture) = live.take(card) {
                changed |= home.show_picture(card, picture);
            }
        }
        // Behind another page the games stand still.
        if shown != self.live_shown {
            live.pause(!shown);
            self.live_shown = shown;
        }
        if changed && let Some(window) = self.window.clone() {
            self.refresh_boot(&window);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(40),
        ));
    }
}

/// The running playthrough's own places.
pub(crate) struct Playing {
    profile: String,
    save_dir: PathBuf,
    /// `None`: its profile's.
    mods: Option<config::ModList>,
}

impl Playing {
    fn apply(&self, run: &mut config::Config, args: &mut Args) {
        args.preview.save_dir = Some(self.save_dir.clone());
        if let Some(mods) = &self.mods {
            run.mod_list = Some(mods.clone());
        }
    }
}

fn own_mods(own: &Playthrough) -> Option<config::ModList> {
    let mods = own.mods.as_ref()?;
    let paths = mods.iter().map(|layer| layer.path.clone()).collect();
    Some(config::ModList::Paths(paths))
}

/// `settings` with `own`'s world active on its data: what to write, and what
/// to run, which has its own mods too.
fn world_settings(
    settings: &config::Config,
    own: &Playthrough,
) -> Result<(config::Config, config::Config), String> {
    let mut chosen = settings.clone();
    if !chosen.select_profile(&own.profile) {
        return Err(format!(
            "its world, {}, is not in the settings",
            own.profile
        ));
    }
    let paths = boot::find_edition(&chosen, &config::standard_data_dirs(), own.game)?;
    chosen.choose_game(own.game, paths);
    let mut run = chosen.clone();
    if let Some(mods) = own_mods(own) {
        run.mod_list = Some(mods);
    }
    Ok((chosen, run))
}
