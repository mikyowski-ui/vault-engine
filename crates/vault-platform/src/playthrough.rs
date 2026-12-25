//! SPEC-026: a playthrough is one character's game: a world (a settings
//! profile), a style with its rules, its mods, and its own saves.
//!
//! Each is a folder under `playthroughs/` in the per-user data folder, with a
//! `playthrough.toml` and, unless it was found with older saves, its own
//! `SAVEGAME/`. Older saves stay where they are: the playthrough points at the
//! profile's save folder, and nothing is moved or rewritten.
//!
//! Nothing here deletes a save. Removing a playthrough moves its folder to
//! `playthroughs-removed/`, and one that points at a profile's saves is only
//! hidden.
use crate::{
    config::{self, Value},
    storage,
};
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use vault_core::GameProfile;
use vault_formats::savegame::SaveHeader;

/// The file in each playthrough's folder.
pub const FILE: &str = "playthrough.toml";
const FOLDER: &str = "playthroughs";
const REMOVED: &str = "playthroughs-removed";
/// The longest name a playthrough takes, in characters.
pub const NAME_LIMIT: usize = 32;

/// The percentages a rule can take; 100 is the original game.
pub const STOPS: [u16; 9] = [25, 50, 75, 90, 100, 125, 150, 200, 300];

/// The world rules a player can set (SPEC-026 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    DamageDealt,
    DamageTaken,
    EnemyHealth,
    Healing,
    CarryWeight,
    OneLife,
    BuyPrices,
    SellPrices,
    StartingMoney,
    Loot,
    Ammo,
    Experience,
    SkillPoints,
    Encounters,
    TravelSpeed,
    TimeLimits,
}

impl Rule {
    pub const ALL: [Self; 16] = [
        Self::DamageDealt,
        Self::DamageTaken,
        Self::EnemyHealth,
        Self::Healing,
        Self::CarryWeight,
        Self::OneLife,
        Self::BuyPrices,
        Self::SellPrices,
        Self::StartingMoney,
        Self::Loot,
        Self::Ammo,
        Self::Experience,
        Self::SkillPoints,
        Self::Encounters,
        Self::TravelSpeed,
        Self::TimeLimits,
    ];

    /// Its key in `[rules]`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::DamageDealt => "damage_dealt",
            Self::DamageTaken => "damage_taken",
            Self::EnemyHealth => "enemy_health",
            Self::Healing => "healing",
            Self::CarryWeight => "carry_weight",
            Self::OneLife => "one_life",
            Self::BuyPrices => "buy_prices",
            Self::SellPrices => "sell_prices",
            Self::StartingMoney => "starting_money",
            Self::Loot => "loot",
            Self::Ammo => "ammo",
            Self::Experience => "experience",
            Self::SkillPoints => "skill_points",
            Self::Encounters => "encounters",
            Self::TravelSpeed => "travel_speed",
            Self::TimeLimits => "time_limits",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::DamageDealt => "Damage you deal",
            Self::DamageTaken => "Damage you take",
            Self::EnemyHealth => "Enemy health",
            Self::Healing => "Healing",
            Self::CarryWeight => "Carry weight",
            Self::OneLife => "One life",
            Self::BuyPrices => "Shop prices",
            Self::SellPrices => "What shops pay you",
            Self::StartingMoney => "Starting money",
            Self::Loot => "Loot amount",
            Self::Ammo => "Ammo amount",
            Self::Experience => "Experience",
            Self::SkillPoints => "Skill points per level",
            Self::Encounters => "Encounters",
            Self::TravelSpeed => "Travel speed",
            Self::TimeLimits => "Time limits",
        }
    }
    /// What it changes, for the help panel.
    pub const fn help(self) -> &'static str {
        match self {
            Self::DamageDealt => "How hard your own hits land.",
            Self::DamageTaken => {
                "How hard hits on you land. Enemies hitting each other are not affected."
            }
            Self::EnemyHealth => "How many hit points hostile creatures have.",
            Self::Healing => "How much stimpaks, drugs, First Aid and Doctor give back.",
            Self::CarryWeight => "How much you can carry.",
            Self::OneLife => {
                "Death ends the playthrough. Once you have started, this can be turned off \
                 but never on."
            }
            Self::BuyPrices => "What you pay in shops.",
            Self::SellPrices => "What shops give you for your goods.",
            Self::StartingMoney => "The money a new character starts with.",
            Self::Loot => {
                "Money, medicine and supplies found in the world. Single items, and so \
                 quest items, always stay."
            }
            Self::Ammo => "Ammunition found in the world.",
            Self::Experience => "Experience from every source.",
            Self::SkillPoints => "Skill points you get at each new level.",
            Self::Encounters => "How often something meets you on the world map.",
            Self::TravelSpeed => "How fast you cross the world map.",
            Self::TimeLimits => {
                "The main quest's deadline. Limits written inside a single quest's script stay."
            }
        }
    }
    /// A rule that is on or off, stored as 1 or 0.
    pub const fn is_switch(self) -> bool {
        matches!(self, Self::OneLife | Self::TimeLimits)
    }
    /// The original game's value.
    const fn original(self) -> u16 {
        match self {
            Self::OneLife => 0,
            Self::TimeLimits => 1,
            _ => 100,
        }
    }
    fn accepts(self, value: u16) -> bool {
        if self.is_switch() {
            value <= 1
        } else {
            STOPS.contains(&value)
        }
    }
}

/// A value for every [`Rule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules([u16; Rule::ALL.len()]);

impl Default for Rules {
    fn default() -> Self {
        Self(Rule::ALL.map(Rule::original))
    }
}

impl Rules {
    pub fn get(&self, rule: Rule) -> u16 {
        self.0[rule as usize]
    }
    /// Set `rule`; a value it cannot take changes nothing.
    pub fn set(&mut self, rule: Rule, value: u16) {
        if rule.accepts(value) {
            self.0[rule as usize] = value;
        }
    }
    fn with(mut self, rule: Rule, value: u16) -> Self {
        self.set(rule, value);
        self
    }
    /// Whether `rule` is other than the original game's.
    pub fn changed(&self, rule: Rule) -> bool {
        self.get(rule) != rule.original()
    }
    /// How many rules differ from the original game.
    pub fn changes(&self) -> usize {
        Rule::ALL.iter().filter(|rule| self.changed(**rule)).count()
    }
    /// The value's place in [`STOPS`].
    pub fn stop(&self, rule: Rule) -> usize {
        let value = self.get(rule);
        STOPS.iter().position(|stop| *stop == value).unwrap_or(4)
    }
    /// The value as the screens write it.
    pub fn text(&self, rule: Rule) -> String {
        match (rule.is_switch(), self.get(rule)) {
            (true, 0) => "Off".to_owned(),
            (true, _) => "On".to_owned(),
            (false, value) => format!("{value}%"),
        }
    }
}

/// A one-click set of rules.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Original,
    Story,
    Survivor,
    Scavenger,
    WildWasteland,
}

impl Style {
    pub const ALL: [Self; 5] = [
        Self::Original,
        Self::Story,
        Self::Survivor,
        Self::Scavenger,
        Self::WildWasteland,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Story => "story",
            Self::Survivor => "survivor",
            Self::Scavenger => "scavenger",
            Self::WildWasteland => "wild-wasteland",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.key() == text)
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Story => "Story",
            Self::Survivor => "Survivor",
            Self::Scavenger => "Scavenger",
            Self::WildWasteland => "Wild Wasteland",
        }
    }
    /// What it is like to play.
    pub const fn line(self) -> &'static str {
        match self {
            Self::Original => "The game as it was made.",
            Self::Story => "See the story without the grind.",
            Self::Survivor => "Every fight and every stimpak counts.",
            Self::Scavenger => "Supplies are scarce. Trade is hard.",
            Self::WildWasteland => "The road is busy and generous.",
        }
    }
    /// What it changes.
    pub const fn effect(self) -> &'static str {
        match self {
            Self::Original => "Changes nothing",
            Self::Story => "Half damage taken, +50% XP, no time limits",
            Self::Survivor => "+50% damage taken, less healing, lighter load",
            Self::Scavenger => "Half the loot and ammo, dear shops, few caps",
            Self::WildWasteland => "Twice the encounters, tougher foes, more loot",
        }
    }
    pub fn rules(self) -> Rules {
        let rules = Rules::default();
        match self {
            Self::Original => rules,
            Self::Story => rules
                .with(Rule::DamageTaken, 50)
                .with(Rule::Experience, 150)
                .with(Rule::TimeLimits, 0),
            Self::Survivor => rules
                .with(Rule::DamageTaken, 150)
                .with(Rule::Healing, 75)
                .with(Rule::CarryWeight, 75),
            Self::Scavenger => rules
                .with(Rule::Loot, 50)
                .with(Rule::Ammo, 50)
                .with(Rule::BuyPrices, 150)
                .with(Rule::SellPrices, 75)
                .with(Rule::StartingMoney, 50),
            Self::WildWasteland => rules
                .with(Rule::Encounters, 200)
                .with(Rule::EnemyHealth, 125)
                .with(Rule::Loot, 150),
        }
    }
}

/// Where a playthrough's saves are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saves {
    /// `SAVEGAME/` in its own folder.
    Own,
    /// The save folder its profile always had.
    Profile,
}

/// A mod a playthrough plays with, as it was when it was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModRef {
    pub path: PathBuf,
    pub name: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playthrough {
    /// Its folder's name; empty until the store writes it.
    pub id: String,
    pub name: String,
    pub game: GameProfile,
    /// The settings profile it plays: its world.
    pub profile: String,
    pub style: Style,
    pub rules: Rules,
    /// Its own mods, lowest first. `None` follows the profile's load order.
    pub mods: Option<Vec<ModRef>>,
    pub saves: Saves,
    /// Unix seconds.
    pub created: u64,
    pub last_played: Option<u64>,
    /// Taken off the list, with its saves left in the profile's folder.
    pub hidden: bool,
}

impl Playthrough {
    /// One that points at `profile`'s existing saves.
    fn adopted(profile: &str, game: GameProfile, name: String, last_played: u64) -> Self {
        Self {
            id: format!("profile-{profile}"),
            name,
            game,
            profile: profile.to_owned(),
            style: Style::Original,
            rules: Rules::default(),
            mods: None,
            saves: Saves::Profile,
            created: last_played,
            last_played: Some(last_played),
            hidden: false,
        }
    }

    pub fn to_toml(&self) -> String {
        let quote = config::quote;
        let mut out = String::from("# A Vault Engine playthrough (SPEC-026).\nversion = 1\n");
        let mut line = |key: &str, value: String| {
            let _ = writeln!(out, "{key} = {value}");
        };
        line("name", quote(&self.name));
        line("game", quote(config::game_name(self.game)));
        line("profile", quote(&self.profile));
        line("style", quote(self.style.key()));
        line(
            "saves",
            quote(match self.saves {
                Saves::Own => "own",
                Saves::Profile => "profile",
            }),
        );
        line("created", self.created.to_string());
        if let Some(at) = self.last_played {
            line("last_played", at.to_string());
        }
        if self.hidden {
            line("hidden", "true".to_owned());
        }
        if let Some(mods) = &self.mods {
            // An empty list is a choice too: play with none.
            line("own_mods", "true".to_owned());
            for layer in mods {
                out.push_str("\n[[mods]]\n");
                let _ = writeln!(out, "path = {}", quote(&layer.path.to_string_lossy()));
                let _ = writeln!(out, "name = {}", quote(&layer.name));
                if let Some(version) = &layer.version {
                    let _ = writeln!(out, "version = {}", quote(version));
                }
            }
        }
        // Every rule is written, so a later change of a style's numbers
        // never changes a playthrough already begun.
        out.push_str("\n[rules]\n");
        for rule in Rule::ALL {
            let value = self.rules.get(rule);
            let _ = match rule.is_switch() {
                true => writeln!(out, "{} = {}", rule.key(), value == 1),
                false => writeln!(out, "{} = {value}", rule.key()),
            };
        }
        out
    }

    /// Read a `playthrough.toml` for the folder `id`. A key it does not know
    /// is ignored; a value it cannot take is an error naming its line.
    pub fn parse(id: &str, text: &str) -> Result<Self, String> {
        let mut own = Self {
            id: id.to_owned(),
            name: String::new(),
            game: GameProfile::Fallout1,
            profile: String::new(),
            style: Style::Original,
            rules: Rules::default(),
            mods: None,
            saves: Saves::Own,
            created: 0,
            last_played: None,
            hidden: false,
        };
        let (mut version, mut game) = (None, None);
        let mut table = String::new();
        for (index, line) in text.lines().enumerate() {
            let at = |reason: String| format!("line {}: {reason}", index + 1);
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                table = line.to_owned();
                if table == "[[mods]]" {
                    own.mods.get_or_insert_default().push(ModRef {
                        path: PathBuf::new(),
                        name: String::new(),
                        version: None,
                    });
                }
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| at("expected `key = value`".into()))?;
            let key = key.trim();
            let (value, rest) = config::parse_value(value.trim_start()).map_err(at)?;
            if !(rest.trim().is_empty() || rest.trim_start().starts_with('#')) {
                return Err(at(format!("unexpected `{}`", rest.trim())));
            }
            let bad = || at(format!("`{key}` cannot be {value:?}"));
            let seconds = || match value {
                Value::Integer(number) => u64::try_from(number).map_err(|_| bad()),
                _ => Err(bad()),
            };
            match (table.as_str(), key, &value) {
                ("", "version", Value::Integer(number)) => version = Some(*number),
                ("", "name", Value::String(text)) => own.name = text.clone(),
                ("", "game", Value::String(text)) => {
                    game = Some(config::parse_game(text).ok_or_else(bad)?);
                }
                ("", "profile", Value::String(text)) => own.profile = text.clone(),
                ("", "style", Value::String(text)) => {
                    own.style = Style::parse(text).ok_or_else(bad)?;
                }
                ("", "saves", Value::String(text)) => {
                    own.saves = match text.as_str() {
                        "own" => Saves::Own,
                        "profile" => Saves::Profile,
                        _ => return Err(bad()),
                    };
                }
                ("", "created", _) => own.created = seconds()?,
                ("", "last_played", _) => own.last_played = Some(seconds()?),
                ("", "hidden", Value::Bool(flag)) => own.hidden = *flag,
                ("", "own_mods", Value::Bool(true)) => {
                    own.mods.get_or_insert_default();
                }
                ("[[mods]]", _, Value::String(text)) => {
                    if let Some(layer) = own.mods.as_mut().and_then(|mods| mods.last_mut()) {
                        match key {
                            "path" => layer.path = PathBuf::from(text),
                            "name" => layer.name = text.clone(),
                            "version" => layer.version = Some(text.clone()),
                            _ => {}
                        }
                    }
                }
                ("[rules]", _, _) => {
                    let Some(rule) = Rule::ALL.into_iter().find(|rule| rule.key() == key) else {
                        continue;
                    };
                    let number = match (&value, rule.is_switch()) {
                        (Value::Bool(flag), true) => u16::from(*flag),
                        (Value::Integer(number), false) => {
                            u16::try_from(*number).map_err(|_| bad())?
                        }
                        _ => return Err(bad()),
                    };
                    if !rule.accepts(number) {
                        return Err(bad());
                    }
                    own.rules.set(rule, number);
                }
                (
                    "",
                    "version" | "name" | "game" | "profile" | "style" | "saves" | "hidden"
                    | "own_mods",
                    _,
                ) => return Err(bad()),
                _ => {}
            }
        }
        if version != Some(1) {
            return Err("not a version 1 playthrough".into());
        }
        own.game = game.ok_or("it names no `game`")?;
        if own.name.trim().is_empty() || own.profile.is_empty() {
            return Err("it has no name or no profile".into());
        }
        if own
            .mods
            .iter()
            .flatten()
            .any(|layer| layer.path.as_os_str().is_empty())
        {
            return Err("a mod has no path".into());
        }
        Ok(own)
    }
}

/// The newest save a playthrough's list row describes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveInfo {
    /// The slot's folder under `SAVEGAME/`.
    pub folder: PathBuf,
    /// Unix seconds.
    pub written: u64,
    pub character: String,
    /// The player's own words for it, else its map's file name.
    pub place: String,
}

/// A header text as the launcher's font can show it.
fn shown(text: &[u8]) -> String {
    let text: String = text
        .iter()
        .map(|byte| match byte {
            b' '..=b'~' => char::from(*byte),
            _ => ' ',
        })
        .collect();
    text.trim().to_owned()
}

fn unix(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The seconds now.
pub fn now() -> u64 {
    unix(SystemTime::now())
}

/// `game`'s saves under the save root `root`: how many, and the last written.
/// Only headers are read, and a slot of the other game does not count.
pub fn saves(root: &Path, game: GameProfile) -> (usize, Option<SaveInfo>) {
    let Ok(slots) = std::fs::read_dir(root.join("SAVEGAME")) else {
        return (0, None);
    };
    let mut count = 0;
    let mut newest: Option<SaveInfo> = None;
    for slot in slots.flatten() {
        // Only what the game itself would load.
        let name = slot.file_name().to_string_lossy().to_ascii_uppercase();
        let numbered = name.strip_prefix("SLOT").is_some_and(|number| {
            number.len() == 2
                && number
                    .parse()
                    .is_ok_and(|number| (1..=10).contains(&number))
        });
        if !numbered && name != vault_core::host_save::QUICK_SLOT {
            continue;
        }
        let file = slot.path().join("SAVE.DAT");
        let Some((header, written)) = header(&file, game) else {
            continue;
        };
        count += 1;
        let folder = slot.path();
        let later = newest.as_ref().is_none_or(|best| {
            (written, std::cmp::Reverse(&folder)) > (best.written, std::cmp::Reverse(&best.folder))
        });
        if later {
            let description = shown(header.description_text());
            let map = shown(header.map_file_text());
            let map = map.rsplit_once('.').map_or(map.as_str(), |(stem, _)| stem);
            newest = Some(SaveInfo {
                place: if description.is_empty() {
                    map.to_owned()
                } else {
                    description
                },
                character: shown(header.name_text()),
                written,
                folder,
            });
        }
    }
    (count, newest)
}

fn header(file: &Path, game: GameProfile) -> Option<(SaveHeader, u64)> {
    use std::io::Read as _;
    let data = std::fs::File::open(file).ok()?;
    let written = unix(data.metadata().ok()?.modified().ok()?);
    let mut bytes = Vec::new();
    data.take(HEADER_BYTES).read_to_end(&mut bytes).ok()?;
    Some((SaveHeader::parse_for(&bytes, game).ok()?, written))
}

/// More than a save's whole header, and far less than a save.
const HEADER_BYTES: u64 = 32 * 1024;

/// The playthroughs on disk, under the data folder `root`.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// What [`Store::list`] found.
#[derive(Debug, Default)]
pub struct Listing {
    pub playthroughs: Vec<Playthrough>,
    /// Folders that could not be read, and why. They are left alone.
    pub problems: Vec<String>,
}

impl Store {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    /// This host's: the per-user data folder, else the working directory, as
    /// saves have always gone.
    pub fn desktop() -> Self {
        Self::at(storage::user_data_root().unwrap_or_else(|| PathBuf::from(".")))
    }
    fn folder(&self, id: &str) -> PathBuf {
        self.root.join(FOLDER).join(id)
    }
    /// The save root of `own`, with `profile_root` its profile's.
    pub fn save_root(&self, own: &Playthrough, profile_root: impl Fn(&str) -> PathBuf) -> PathBuf {
        match own.saves {
            Saves::Own => self.folder(&own.id),
            Saves::Profile => profile_root(&own.profile),
        }
    }

    /// Every playthrough, the last played first. A profile of `profiles`
    /// whose folder holds saves no playthrough points at joins the list; it
    /// is written only when it is played or changed.
    pub fn list(
        &self,
        profiles: &[(String, GameProfile)],
        profile_root: impl Fn(&str) -> PathBuf,
    ) -> Listing {
        let mut found = Listing::default();
        for folder in std::fs::read_dir(self.root.join(FOLDER))
            .into_iter()
            .flatten()
            .flatten()
        {
            let id = folder.file_name().to_string_lossy().into_owned();
            let read = storage::read_config_file(&folder.path().join(FILE));
            match read.map(|text| text.map(|text| Playthrough::parse(&id, &text))) {
                Ok(Some(Ok(own))) => found.playthroughs.push(own),
                Ok(Some(Err(reason))) | Err(reason) => {
                    found.problems.push(format!("{id}: {reason}"));
                }
                // An empty folder, or something else entirely.
                Ok(None) => {}
            }
        }
        for (profile, game) in profiles {
            let id = format!("profile-{profile}");
            // A file that cannot be read still speaks for its saves.
            if self.folder(&id).join(FILE).exists() {
                continue;
            }
            if let (_, Some(save)) = saves(&profile_root(profile), *game) {
                let name = if save.character.is_empty() {
                    "Your saves".to_owned()
                } else {
                    save.character
                };
                found
                    .playthroughs
                    .push(Playthrough::adopted(profile, *game, name, save.written));
            }
        }
        found.playthroughs.retain(|own| !own.hidden);
        found.playthroughs.sort_by(|a, b| {
            let at = |own: &Playthrough| own.last_played.unwrap_or(own.created);
            at(b).cmp(&at(a)).then_with(|| a.id.cmp(&b.id))
        });
        found
    }

    /// Write `own`, giving a new one its folder.
    pub fn save(&self, own: &mut Playthrough) -> Result<(), String> {
        if own.id.is_empty() {
            own.id = self.claim(&own.name)?;
        }
        let folder = self.folder(&own.id);
        // One found with older saves has no folder until now.
        std::fs::create_dir_all(&folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        config::write_replacing(&folder.join(FILE), own.to_toml().as_bytes())
            .map_err(|error| error.to_string())
    }

    /// Make a new folder named for `name`.
    fn claim(&self, name: &str) -> Result<String, String> {
        let mut slug = String::new();
        for c in name.chars() {
            if c.is_ascii_alphanumeric() {
                slug.push(c.to_ascii_lowercase());
            } else if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug = slug.trim_end_matches('-');
        // `profile-` is kept for the ones found with older saves.
        let slug = match slug {
            "" => "playthrough".to_owned(),
            slug if slug.starts_with("profile-") => format!("my-{slug}"),
            slug => slug.to_owned(),
        };
        free_folder(&self.root.join(FOLDER), &slug, |folder| {
            std::fs::create_dir(folder)
        })
    }

    /// A copy of `own` with its own saves, named `name`.
    pub fn copy(
        &self,
        own: &Playthrough,
        name: String,
        profile_root: impl Fn(&str) -> PathBuf,
    ) -> Result<Playthrough, String> {
        let from = self.save_root(own, profile_root).join("SAVEGAME");
        let mut copy = Playthrough {
            id: String::new(),
            name,
            saves: Saves::Own,
            created: now(),
            ..own.clone()
        };
        copy.id = self.claim(&copy.name)?;
        if from.is_dir() {
            copy_folder(&from, &self.folder(&copy.id).join("SAVEGAME"))
                .map_err(|error| format!("the saves were not copied: {error}"))?;
        }
        self.save(&mut copy)?;
        Ok(copy)
    }

    /// Take `own` off the list. Its folder moves aside, saves and all; saves
    /// in a profile's folder stay there. Where the saves are now, in words.
    pub fn remove(&self, own: &Playthrough) -> Result<String, String> {
        if own.saves == Saves::Profile {
            let mut hidden = own.clone();
            hidden.hidden = true;
            self.save(&mut hidden)?;
            return Ok("Its saves stay where they were.".to_owned());
        }
        let from = self.folder(&own.id);
        let to = free_folder(&self.root.join(REMOVED), &own.id, |folder| {
            // Never over something already there.
            match folder.exists() {
                true => Err(std::io::ErrorKind::AlreadyExists.into()),
                false => std::fs::rename(&from, folder),
            }
        })?;
        Ok(format!(
            "Its saves are in {}.",
            self.root.join(REMOVED).join(to).display()
        ))
    }
}

/// The first of `name`, `name-2`, `name-3`... in `parent` that `make` takes.
fn free_folder(
    parent: &Path,
    name: &str,
    make: impl Fn(&Path) -> std::io::Result<()>,
) -> Result<String, String> {
    std::fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    for number in 1..1000 {
        let name = match number {
            1 => name.to_owned(),
            _ => format!("{name}-{number}"),
        };
        match make(&parent.join(&name)) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("{}: {error}", parent.join(name).display())),
        }
    }
    Err(format!("{}: too many of that name", parent.display()))
}

/// Copy a folder of files and folders. A link is not followed or copied.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else if kind.is_file() {
            // `copy` keeps no times, and the newest save is found by its time.
            let written = entry.metadata()?.modified()?;
            std::fs::copy(entry.path(), &target)?;
            std::fs::File::options()
                .write(true)
                .open(&target)?
                .set_modified(written)?;
        }
    }
    Ok(())
}

/// How long ago `then` was, as the list writes it.
pub fn ago(then: u64, now: u64) -> String {
    const HOUR: u64 = 3600;
    const DAY: u64 = 24 * HOUR;
    match now.saturating_sub(then) {
        0..HOUR => "Just now".to_owned(),
        spent if spent < 2 * HOUR => "1 hour ago".to_owned(),
        spent if spent < DAY => format!("{} hours ago", spent / HOUR),
        spent if spent < 2 * DAY => "Yesterday".to_owned(),
        spent if spent < 7 * DAY => format!("{} days ago", spent / DAY),
        _ => date(then),
    }
}

/// The day of `seconds`, such as `12 Dec 2026` (UTC).
fn date(seconds: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut days = seconds / 86_400;
    let mut year = 1970;
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let lengths = [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 0;
    while days >= lengths[month] {
        days -= lengths[month];
        month += 1;
    }
    format!("{} {} {year}", days + 1, MONTHS[month])
}

#[cfg(test)]
#[path = "playthrough_tests.rs"]
pub(crate) mod tests;
