//! SPEC-026 §4: Home and its pages, driven as the shell drives them.
use super::*;
use crate::playthrough::tests::write_save;
use std::cell::RefCell;
use vault_core::GameProfile::{Fallout1, Fallout2};

thread_local! {
    /// The folder `save_root` puts each profile's saves in: a plain function
    /// is what Home takes.
    static SAVES: RefCell<PathBuf> = RefCell::new(PathBuf::new());
}

fn save_root(profile: &str) -> PathBuf {
    SAVES.with(|saves| saves.borrow().join(profile))
}

struct Bench {
    folder: tempfile::TempDir,
    dirs: PerGame<Vec<PathBuf>>,
}

const NOW: u64 = 1_798_113_600;

impl Bench {
    /// With each game installed or not.
    fn new(one: bool, two: bool) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        for name in ["one", "two", "saves"] {
            std::fs::create_dir(path(name)).unwrap();
        }
        if one {
            vault_fixtures::dat::fallout1_install(&path("one"));
        }
        if two {
            vault_fixtures::dat2::launcher_install(
                &path("two"),
                &vault_formats::fallout2::REQUIRED_MEMBERS,
            );
        }
        SAVES.with(|saves| *saves.borrow_mut() = path("saves"));
        let dirs = PerGame {
            fallout1: vec![path("one")],
            fallout2: vec![path("two")],
        };
        Self { folder, dirs }
    }
    fn store(&self) -> Store {
        Store::at(self.folder.path().join("data"))
    }
    fn home(&self, config: &Config) -> Home {
        Home::new(HomeSetup {
            config: config.clone(),
            dirs: self.dirs.clone(),
            store: self.store(),
            save_root,
            now: NOW,
            live: true,
        })
    }
    /// A world of `game` with these mods, the last one off.
    fn world(&self, config: &mut Config, name: &str, game: GameProfile, mods: &[&str]) {
        config.add_custom_profile(name, game).unwrap();
        let paths = mods.iter().map(|layer| {
            let path = self.folder.path().join(layer);
            std::fs::create_dir_all(&path).unwrap();
            path
        });
        let custom = config.custom_profiles.last_mut().unwrap();
        custom.scope.mod_list = Some(ModList::Paths(paths.collect()));
    }
}

fn press(home: &mut Home, key: KeyCode) -> Option<HomeAction> {
    home.handle(LauncherInput::Key { key, shift: false })
}

/// Click the middle of a widget, which must be on the page.
fn click(home: &mut Home, id: Id) -> Option<HomeAction> {
    let (_, rect) = home
        .layout()
        .into_iter()
        .find(|(it, _)| *it == id)
        .unwrap_or_else(|| panic!("{id:?} is not shown"));
    home.handle(LauncherInput::Press([
        rect.x + rect.w / 2,
        rect.y + rect.h / 2,
    ]))
}

fn draft(home: &Home) -> &Playthrough {
    &home.draft.as_ref().unwrap().own
}

#[test]
fn spec026_a_first_start_is_two_clicks_from_playing() {
    let bench = Bench::new(true, true);
    let mut home = bench.home(&Config::default());
    assert_eq!(home.status, "Both games are ready.");
    assert_eq!(home.focus, Id::Main(0));
    assert_eq!(press(&mut home, KeyCode::Enter), None);
    assert_eq!((home.page, home.focus), (Page::Edit, Id::Play));
    let Some(HomeAction::Play { own, resume }) = press(&mut home, KeyCode::Enter) else {
        panic!("{}", home.status);
    };
    assert_eq!((own.game, &*own.name, resume), (Fallout1, "Fallout", false));
    assert_eq!(own.rules, Rules::default());
    // It is on disk, so the next start lists it.
    let again = bench.home(&Config::default());
    assert_eq!(again.entries.len(), 1);
    assert_eq!(again.entries[0].own.id, own.id);
    assert!(again.live_saves()[0].is_none(), "nothing to play yet");
}

#[test]
fn spec026_a_missing_game_can_be_found_or_pointed_at() {
    let bench = Bench::new(false, true);
    let mut home = bench.home(&Config::default());
    assert!(home.status.contains("Fallout was not found"));
    click(&mut home, Id::Main(0));
    assert!(home.bad, "{}", home.status);
    let wanted = HomeAction::Settings {
        tab: Tab::Data,
        profile: Some("fallout1".into()),
        dropped: None,
    };
    assert_eq!(click(&mut home, Id::Second(0)), Some(wanted));
    vault_fixtures::dat::fallout1_install(&bench.folder.path().join("one"));
    click(&mut home, Id::Main(0));
    assert_eq!((home.bad, &*home.status), (false, "Fallout 1 was found."));
    click(&mut home, Id::Main(0));
    assert_eq!(home.page, Page::Edit);
}

/// Older saves: Continue is the first button, it plays the profile's own
/// folder, and the card's picture is of the newest slot.
#[test]
fn spec026_older_saves_continue_where_they_are() {
    let bench = Bench::new(true, true);
    let old = ["Albert", "In the Hub", "HUB.SAV"];
    write_save(&save_root("fallout2"), "SLOT03", Fallout2, old, NOW - 7200);
    let mut home = bench.home(&Config::default());
    assert_eq!(home.focus, Id::Main(1));
    let [one, two] = home.live_saves();
    assert!(one.is_none());
    let (_, slot) = two.unwrap();
    assert_eq!(slot, save_root("fallout2").join("SAVEGAME/SLOT03"));
    let Some(HomeAction::Play { own, resume }) = press(&mut home, KeyCode::Enter) else {
        panic!("{}", home.status);
    };
    assert!(resume);
    assert_eq!((own.saves, &*own.profile), (Saves::Profile, "fallout2"));
    // The switch stops the pictures, and only them.
    assert_eq!(click(&mut home, Id::Live), Some(HomeAction::Live(false)));
    assert!(home.live_saves()[1].is_none());
}

#[test]
fn spec026_worlds_sit_under_their_game() {
    let bench = Bench::new(true, true);
    let mut config = Config::default();
    bench.world(&mut config, "ettu", Fallout2, &["fo1in2"]);
    bench.world(&mut config, "mojave", Fallout2, &["base", "quests"]);
    let mut home = bench.home(&config);
    home.new_playthrough(0);
    let titles = |home: &Home| -> Vec<String> {
        home.choices().iter().map(|it| it.profile.clone()).collect()
    };
    assert_eq!(titles(&home), ["fallout1", "ettu"]);
    press(&mut home, KeyCode::Escape);
    home.new_playthrough(1);
    assert_eq!(titles(&home), ["fallout2", "mojave"]);
    click(&mut home, Id::World(1));
    assert_eq!(draft(&home).profile, "mojave");
    assert_eq!(home.draft_layers().len(), 2);
    // A change makes the playthrough's own list; the world's stays.
    click(&mut home, Id::PickMods);
    click(&mut home, Id::Mod(0));
    let own: Vec<_> = draft(&home).mods.clone().unwrap();
    assert_eq!(own.len(), 1);
    assert!(own[0].path.ends_with("quests"));
    click(&mut home, Id::WorldMods);
    assert_eq!(draft(&home).mods, None);
    // Another world has other mods.
    click(&mut home, Id::Mod(0));
    press(&mut home, KeyCode::Escape);
    click(&mut home, Id::World(0));
    assert_eq!(draft(&home).mods, None);
    // Without a world of its own, Et Tu is not offered.
    let plain = bench.home(&Config::default());
    assert!(plain.worlds.iter().all(|world| world.profile != "ettu"));
}

#[test]
fn spec026_rules_change_by_key_and_by_pointer() {
    let bench = Bench::new(true, false);
    let mut home = bench.home(&Config::default());
    home.new_playthrough(0);
    click(&mut home, Id::Style(2));
    assert_eq!(draft(&home).name, "Fallout, Survivor");
    press(&mut home, KeyCode::KeyC);
    assert_eq!((home.page, home.focus), (Page::Rules, Id::Rule(0)));
    press(&mut home, KeyCode::ArrowRight);
    assert_eq!(draft(&home).rules.get(Rule::DamageDealt), 125);
    press(&mut home, KeyCode::ArrowDown);
    assert_eq!(home.focus, Id::Rule(1));
    press(&mut home, KeyCode::ArrowLeft);
    assert_eq!(draft(&home).rules.get(Rule::DamageTaken), 125);
    press(&mut home, KeyCode::KeyR);
    assert_eq!(
        draft(&home).rules.get(Rule::DamageTaken),
        150,
        "the style's"
    );
    // The slider's left end is the lowest stop.
    let (_, row) = home
        .layout()
        .into_iter()
        .find(|it| it.0 == Id::Rule(6))
        .unwrap();
    let track = draw::track(row);
    home.handle(LauncherInput::Press([track.x + 1, track.y + 5]));
    assert_eq!(draft(&home).rules.get(Rule::BuyPrices), STOPS[0]);
    // A press on its name changes nothing.
    home.handle(LauncherInput::Press([row.x + 8, row.y + 8]));
    assert_eq!(draft(&home).rules.get(Rule::BuyPrices), STOPS[0]);
    click(&mut home, Id::Reset);
    assert_eq!(draft(&home).rules, Style::Survivor.rules());
    // Until the rules apply, the page must not promise that they do.
    assert!(
        RULES_APPLY || home.status.contains("next update"),
        "{}",
        home.status
    );
}

#[test]
fn spec026_one_life_cannot_be_turned_on_later() {
    let bench = Bench::new(true, false);
    let mut home = bench.home(&Config::default());
    home.new_playthrough(0);
    click(&mut home, Id::OneLife);
    click(&mut home, Id::Style(1));
    assert_eq!(draft(&home).rules.get(Rule::OneLife), 1, "a style keeps it");
    click(&mut home, Id::Save);
    home.edit(0);
    // Not begun, so it can still go both ways.
    click(&mut home, Id::OneLife);
    click(&mut home, Id::OneLife);
    assert_eq!(draft(&home).rules.get(Rule::OneLife), 1);
    let own = draft(&home).clone();
    Home::started(home.store(), &own);
    let mut home = bench.home(&Config::default());
    home.edit(0);
    click(&mut home, Id::OneLife);
    click(&mut home, Id::Save);
    home.edit(0);
    click(&mut home, Id::OneLife);
    assert_eq!(draft(&home).rules.get(Rule::OneLife), 0);
    assert!(home.bad, "{}", home.status);
}

#[test]
fn spec026_names_are_typed_kept_apart_and_required() {
    let bench = Bench::new(true, false);
    let mut home = bench.home(&Config::default());
    home.new_playthrough(0);
    click(&mut home, Id::Save);
    home.new_playthrough(0);
    assert_eq!(draft(&home).name, "Fallout 2", "the first is Fallout");
    home.focus = Id::Name;
    for _ in 0..40 {
        press(&mut home, KeyCode::Backspace);
    }
    click(&mut home, Id::Save);
    assert_eq!((home.page, home.focus), (Page::Edit, Id::Name));
    for _ in 0..50 {
        press(&mut home, KeyCode::KeyC);
    }
    assert_eq!(home.page, Page::Edit, "C is a letter here");
    assert_eq!(draft(&home).name, "c".repeat(NAME_LIMIT));
    click(&mut home, Id::Style(1));
    assert_eq!(draft(&home).name, "c".repeat(NAME_LIMIT), "it was typed");
}

#[test]
fn spec026_copy_and_remove_from_the_options() {
    let bench = Bench::new(true, false);
    let old = ["Albert", "", "HUB.SAV"];
    write_save(&save_root("fallout1"), "SLOT01", Fallout1, old, NOW - 60);
    let mut home = bench.home(&Config::default());
    click(&mut home, Id::RowOptions(0));
    click(&mut home, Id::Copy);
    let names = |home: &Home| -> Vec<_> {
        let mut names: Vec<_> = home.entries.iter().map(|it| it.own.name.clone()).collect();
        names.sort();
        names
    };
    assert_eq!(names(&home), ["Albert", "Albert copy"]);
    assert!(home.entries.iter().all(|entry| entry.saves == 1));
    // Delete asks first, and stands on the answer that keeps it.
    home.focus = Id::Row(0);
    press(&mut home, KeyCode::Delete);
    assert_eq!((home.page, home.focus), (Page::Remove, Id::Back));
    press(&mut home, KeyCode::Enter);
    press(&mut home, KeyCode::Escape);
    assert_eq!(home.entries.len(), 2);
    let at = home
        .entries
        .iter()
        .position(|it| it.own.name == "Albert")
        .unwrap();
    click(&mut home, Id::RowOptions(at));
    click(&mut home, Id::Remove);
    click(&mut home, Id::Confirm);
    assert_eq!(names(&home), ["Albert copy"]);
    assert_eq!(playthrough::saves(&save_root("fallout1"), Fallout1).0, 1);
}

#[test]
fn spec026_what_cannot_start_says_why() {
    let bench = Bench::new(true, true);
    let mut config = Config::default();
    bench.world(&mut config, "mojave", Fallout2, &["base"]);
    let mut home = bench.home(&config);
    home.new_playthrough(1);
    click(&mut home, Id::World(1));
    click(&mut home, Id::PickMods);
    click(&mut home, Id::Mod(0));
    click(&mut home, Id::Mod(0));
    press(&mut home, KeyCode::Escape);
    std::fs::remove_dir(bench.folder.path().join("base")).unwrap();
    assert_eq!(click(&mut home, Id::Play), None);
    assert!(
        home.bad && home.status.contains("the mod base"),
        "{}",
        home.status
    );
    // Its world gone from the settings.
    let mut home = bench.home(&Config::default());
    assert_eq!(home.entries.len(), 1);
    assert_eq!(press(&mut home, KeyCode::ArrowDown), None);
    home.focus = Id::Row(0);
    assert_eq!(press(&mut home, KeyCode::Enter), None);
    assert!(home.status.contains("mojave"), "{}", home.status);
}

/// Every widget lies on the frame and apart from the others, but for a row
/// under its own buttons, and the keys alone reach each one.
#[test]
fn spec026_every_page_is_whole_and_reachable() {
    let bench = Bench::new(true, false);
    for number in 0..7 {
        let slot = ["A", "", "A.SAV"];
        let mut own = Playthrough::parse(
            "",
            &format!(
                "version = 1\ngame = \"fallout1\"\nprofile = \"fallout1\"\nname = \"n{number}\""
            ),
        )
        .unwrap();
        bench.store().save(&mut own).unwrap();
        write_save(
            &bench.store().save_root(&own, save_root),
            "SLOT01",
            Fallout1,
            slot,
            9,
        );
    }
    let mut config = Config::default();
    bench.world(&mut config, "ettu", Fallout2, &["a", "b", "c"]);
    let mut home = bench.home(&config);
    for page in [
        Page::Home,
        Page::Edit,
        Page::Rules,
        Page::Mods,
        Page::Remove,
    ] {
        if page != Page::Home {
            home.edit(0);
            home.open(page);
        }
        let layout = home.layout();
        for (at, (id, rect)) in layout.iter().enumerate() {
            assert!(rect.x >= 0 && rect.right() <= 640, "{id:?}");
            assert!(rect.y >= 0 && rect.bottom() <= 444, "{id:?}");
            for (other, it) in &layout[at + 1..] {
                let apart = rect.right() <= it.x
                    || it.right() <= rect.x
                    || rect.bottom() <= it.y
                    || it.bottom() <= rect.y;
                let own = matches!((id, other), (Id::RowPlay(a) | Id::RowOptions(a), Id::Row(b)) if a == b);
                assert!(apart || own, "{page:?}: {id:?} over {other:?}");
            }
        }
        // From anywhere, Tab goes round; the arrows never get stuck in a
        // place Tab cannot leave.
        let mut seen = Vec::new();
        for _ in 0..layout.len() {
            seen.push(home.focus);
            press(&mut home, KeyCode::Tab);
        }
        for (id, _) in &layout {
            assert!(seen.contains(id), "{page:?}: {id:?}");
        }
        home.image();
    }
    // The list scrolls under the arrows.
    home.draft = None;
    home.open(Page::Home);
    home.focus = Id::Row(0);
    for _ in 0..6 {
        press(&mut home, KeyCode::ArrowDown);
    }
    assert_eq!((home.focus, home.scroll), (Id::Row(6), 2));
}

#[test]
fn spec026_a_dropped_folder_goes_to_its_settings() {
    let bench = Bench::new(true, false);
    let mut home = bench.home(&Config::default());
    let mut drop = |path: PathBuf| match home.handle(LauncherInput::Dropped(path)) {
        Some(HomeAction::Settings { tab, .. }) => tab,
        other => panic!("{other:?}"),
    };
    assert_eq!(drop(bench.folder.path().join("one")), Tab::Data);
    assert_eq!(drop(bench.folder.path().join("two")), Tab::Mods);
}
