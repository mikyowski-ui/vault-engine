//! SPEC-026: the file, the pickup of older saves, and what never happens to a
//! save.
use super::*;
use std::time::Duration;

pub(crate) fn write_save(
    root: &Path,
    slot: &str,
    game: GameProfile,
    [name, description, map]: [&str; 3],
    written: u64,
) {
    let mut header = SaveHeader::default();
    header.name[..name.len()].copy_from_slice(name.as_bytes());
    header.description[..description.len()].copy_from_slice(description.as_bytes());
    header.map_file[..map.len()].copy_from_slice(map.as_bytes());
    header.thumbnail = vec![0; 224 * 133];
    if game == GameProfile::Fallout2 {
        header.set_fallout2(10, false);
    }
    let folder = root.join("SAVEGAME").join(slot);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("SAVE.DAT"), header.write().unwrap()).unwrap();
    std::fs::File::options()
        .write(true)
        .open(folder.join("SAVE.DAT"))
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(written))
        .unwrap();
}

fn sample() -> Playthrough {
    Playthrough {
        id: String::new(),
        name: "Albert \"the\" Second".into(),
        game: GameProfile::Fallout2,
        profile: "ettu".into(),
        style: Style::Survivor,
        rules: Style::Survivor
            .rules()
            .with(Rule::OneLife, 1)
            .with(Rule::Loot, 50),
        mods: Some(vec![ModRef {
            path: "/mods/a b".into(),
            name: "A".into(),
            version: Some("1.2".into()),
        }]),
        saves: Saves::Own,
        created: 5,
        last_played: Some(9),
        hidden: false,
    }
}

/// Every file below `root` with its bytes and time.
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    let mut out = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                let time = entry.metadata().unwrap().modified().unwrap();
                out.push((entry.path(), std::fs::read(entry.path()).unwrap(), time));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn spec026_a_playthrough_round_trips() {
    let own = sample();
    assert_eq!(Playthrough::parse("", &own.to_toml()), Ok(own.clone()));
    let none = Playthrough {
        mods: Some(Vec::new()),
        last_played: None,
        hidden: true,
        ..own.clone()
    };
    assert_eq!(Playthrough::parse("", &none.to_toml()), Ok(none));
    let follows = Playthrough { mods: None, ..own };
    assert_eq!(Playthrough::parse("", &follows.to_toml()), Ok(follows));
}

#[test]
fn spec026_bad_values_name_their_line_and_unknown_keys_pass() {
    let text = sample().to_toml();
    let with = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        Playthrough::parse("", &text.replace(from, to))
    };
    assert!(
        with("healing = 75", "healing = 76")
            .unwrap_err()
            .contains("healing")
    );
    assert!(with("healing = 75", "healing = -1").is_err());
    assert!(with("one_life = true", "one_life = 1").is_err());
    assert!(with("style = \"survivor\"", "style = \"hard\"").is_err());
    assert!(with("version = 1\nname", "version = 2\nname").is_err());
    assert!(with("game = \"fallout2\"\n", "").is_err());
    assert!(with("created = 5", "created = 5\nlater = \"x\"").is_ok());
    assert!(with("healing = 75", "future_rule = 3\nhealing = 75").is_ok());
}

/// The table the New playthrough page promises.
#[test]
fn spec026_the_styles_change_what_they_say() {
    assert_eq!(Style::Original.rules(), Rules::default());
    assert_eq!(Style::Original.rules().changes(), 0);
    let story = Style::Story.rules();
    assert_eq!(story.get(Rule::DamageTaken), 50);
    assert_eq!(story.get(Rule::Experience), 150);
    assert_eq!(story.text(Rule::TimeLimits), "Off");
    assert_eq!(Style::Survivor.rules().changes(), 3);
    assert_eq!(Style::Scavenger.rules().changes(), 5);
    assert_eq!(Style::WildWasteland.rules().get(Rule::Encounters), 200);
    // A value off the scale changes nothing.
    let mut rules = Rules::default();
    rules.set(Rule::Healing, 101);
    rules.set(Rule::OneLife, 2);
    assert_eq!(rules, Rules::default());
}

/// Older saves join the list, and listing, playing and removing them leaves
/// every byte and time where it was.
#[test]
fn spec026_older_saves_are_picked_up_and_never_touched() {
    let (data, old) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (one, two) = (GameProfile::Fallout1, GameProfile::Fallout2);
    write_save(
        old.path(),
        "SLOT01",
        one,
        ["Albert", "", "JUNKENT.SAV"],
        100,
    );
    write_save(
        old.path(),
        "SLOT03",
        one,
        ["Albert", "In the Hub", "HUB.SAV"],
        200,
    );
    // One working directory can hold both games' slots.
    write_save(old.path(), "SLOT02", two, ["Chosen", "Den", "DEN.SAV"], 300);
    std::fs::create_dir_all(old.path().join("SAVEGAME/SLOT04")).unwrap();
    std::fs::write(old.path().join("SAVEGAME/SLOT04/SAVE.DAT"), b"short").unwrap();
    let before = tree(old.path());

    let store = Store::at(data.path());
    let profiles = [("fallout1".to_owned(), one), ("fallout2".to_owned(), two)];
    let root = |_: &str| old.path().to_path_buf();
    let listed = store.list(&profiles, root);
    assert!(listed.problems.is_empty());
    let names: Vec<_> = listed
        .playthroughs
        .iter()
        .map(|it| it.name.as_str())
        .collect();
    assert_eq!(names, ["Chosen", "Albert"], "the last played first");
    assert!(tree(data.path()).is_empty(), "listing writes nothing");

    let mut albert = listed.playthroughs[1].clone();
    assert_eq!(albert.style, Style::Original);
    assert_eq!(store.save_root(&albert, root), old.path());
    let (count, newest) = saves(old.path(), one);
    let newest = newest.unwrap();
    assert_eq!((count, newest.place.as_str()), (2, "In the Hub"));

    albert.last_played = Some(400);
    store.save(&mut albert).unwrap();
    let listed = store.list(&profiles, root).playthroughs;
    assert_eq!(listed.len(), 2, "saved once, listed once");
    assert_eq!(listed[0], albert);
    store.remove(&albert).unwrap();
    assert_eq!(store.list(&profiles, root).playthroughs.len(), 1);
    assert_eq!(tree(old.path()), before);
}

#[test]
fn spec026_new_ones_get_their_own_folder_and_removing_keeps_the_saves() {
    let data = tempfile::tempdir().unwrap();
    let store = Store::at(data.path());
    let root = |_: &str| -> PathBuf { panic!("own saves need no profile") };
    let (mut one, mut two) = (sample(), sample());
    store.save(&mut one).unwrap();
    store.save(&mut two).unwrap();
    assert_eq!(
        [&*one.id, &*two.id],
        ["albert-the-second", "albert-the-second-2"]
    );
    let mut odd = Playthrough {
        name: "profile-fallout1".into(),
        ..sample()
    };
    store.save(&mut odd).unwrap();
    assert_eq!(odd.id, "my-profile-fallout1");

    let folder = store.save_root(&one, root);
    write_save(&folder, "SLOT01", one.game, ["A", "", "ARVILLAG.SAV"], 77);
    let copy = store.copy(&one, "Copy".into(), root).unwrap();
    let (count, save) = saves(&store.save_root(&copy, root), copy.game);
    let save = save.unwrap();
    assert_eq!((count, save.written, &*save.place), (1, 77, "ARVILLAG"));
    assert_eq!(copy.rules, one.rules);

    let kept = store.remove(&one).unwrap();
    assert!(kept.contains("playthroughs-removed"), "{kept}");
    let moved = data.path().join("playthroughs-removed/albert-the-second");
    assert_eq!(saves(&moved, one.game).0, 1);
    // A second of the same name goes beside it, not over it.
    let mut again = sample();
    store.save(&mut again).unwrap();
    assert_eq!(again.id, "albert-the-second");
    store.remove(&again).unwrap();
    assert_eq!(saves(&moved, one.game).0, 1);
}

/// A file that does not parse is named, left alone, and still speaks for
/// its profile's saves.
#[test]
fn spec026_a_broken_file_is_reported_and_kept() {
    let (data, old) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let game = GameProfile::Fallout1;
    write_save(old.path(), "SLOT01", game, ["A", "", "A.SAV"], 1);
    let folder = data.path().join("playthroughs/profile-fallout1");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(FILE), "nonsense").unwrap();
    let store = Store::at(data.path());
    let profiles = [("fallout1".to_owned(), game)];
    let listed = store.list(&profiles, |_| old.path().to_path_buf());
    assert!(listed.playthroughs.is_empty());
    assert!(
        listed.problems[0].contains("line 1"),
        "{:?}",
        listed.problems
    );
    assert_eq!(std::fs::read(folder.join(FILE)).unwrap(), b"nonsense");
}

#[test]
fn the_list_says_how_long_ago() {
    let now = 1_798_113_600; // 24 December 2026, 12:00 UTC
    let hours = |count: u64| ago(now - count * 3600, now);
    assert_eq!(hours(0), "Just now");
    assert_eq!(hours(1), "1 hour ago");
    assert_eq!(hours(23), "23 hours ago");
    assert_eq!(hours(30), "Yesterday");
    assert_eq!(hours(49), "2 days ago");
    assert_eq!(hours(12 * 24), "12 Dec 2026");
    assert_eq!(ago(now + 50, now), "Just now", "a clock set back");
    assert_eq!(date(951_782_400), "29 Feb 2000");
    assert_eq!(date(0), "1 Jan 1970");
}
