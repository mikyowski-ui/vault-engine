//! Where Home's widgets are, and its frames.
use super::{
    super::{
        font,
        view::color,
        widgets::{self as w, Look, Rect},
    },
    *,
};

const WIDTH: i32 = 640;
const HEIGHT: i32 = 480;
const FOOTER: i32 = 444;
/// A card's picture, inside its edge.
pub(super) const PICTURE: [i32; 2] = [299, 96];
const CARD: [i32; 2] = [305, 166];
const CARD_TOP: i32 = 30;
const ROW_TOP: i32 = 216;
const ROW_PITCH: i32 = 39;
const MOD_TOP: i32 = 58;
const MOD_PITCH: i32 = 15;
const NAVS: [(Nav, &str); 4] = [
    (Nav::Home, "Home"),
    (Nav::Mods, "Mods"),
    (Nav::Debug, "Debug"),
    (Nav::Settings, "Settings"),
];
/// The rules page's groups: left, top, title, first rule and the one after
/// its last.
const GROUPS: [(i32, i32, &str, usize, usize); 4] = [
    (10, 58, "SURVIVAL", 0, 6),
    (324, 58, "ECONOMY", 6, 11),
    (10, 266, "PROGRESSION", 11, 13),
    (324, 238, "WORLD", 13, 16),
];

/// A rule row's slider.
pub(super) fn track(row: Rect) -> Rect {
    Rect::new(row.x + 148, row.y + 5, 104, 15)
}

fn rule_rect(at: usize) -> Rect {
    let (x, y, _, first, _) = GROUPS
        .into_iter()
        .find(|(.., first, end)| (*first..*end).contains(&at))
        .unwrap_or(GROUPS[0]);
    Rect::new(x + 4, y + 22 + (at - first) as i32 * 27, 298, 25)
}

fn card_rect(card: usize) -> Rect {
    Rect::new(10 + 315 * card as i32, CARD_TOP, CARD[0], CARD[1])
}

fn world_rect(place: usize) -> Rect {
    Rect::new(10 + place as i32 * 208, 46, 204, 38)
}

fn style_rect(at: usize) -> Rect {
    Rect::new(10, 110 + at as i32 * 42, 620, 38)
}

fn chip_rect(at: usize) -> Rect {
    Rect::new(80 + at as i32 * 100, 30, 96, 17)
}

fn row_rect(place: usize) -> Rect {
    Rect::new(10, ROW_TOP + place as i32 * ROW_PITCH, 620, 35)
}

impl Home {
    /// The launcher's palette, with each picture's colours above it.
    pub fn palette(&self) -> [[u8; 4]; 256] {
        let mut palette = super::super::palette();
        for (card, picture) in self.pictures.iter().enumerate() {
            let first = live::FIRST + card * live::COLORS;
            let colors = picture.iter().flat_map(|picture| picture.palette.iter());
            for (entry, color) in palette[first..first + live::COLORS].iter_mut().zip(colors) {
                *entry = *color;
            }
        }
        palette
    }

    /// Whether a card has only its main button.
    fn single(&self, card: usize) -> bool {
        self.found.get(GAMES[card]).is_ok() && self.latest(card).is_none()
    }

    /// Every widget of the page, in focus order.
    pub(super) fn layout(&self) -> Vec<(Id, Rect)> {
        let mut out = Vec::new();
        let mut put = |id: Id, x: i32, y: i32, width: i32, height: i32| {
            out.push((id, Rect::new(x, y, width, height)));
        };
        match self.page {
            Page::Home => {
                for card in 0..2 {
                    let Rect { x, y, .. } = card_rect(card);
                    let wide = if self.single(card) { 281 } else { 136 };
                    put(Id::Main(card), x + 12, y + 136, wide, 22);
                    if wide == 136 {
                        put(Id::Second(card), x + 157, y + 136, 136, 22);
                    }
                }
                let shown = self.entries.len().saturating_sub(self.scroll).min(ROWS);
                for place in 0..shown {
                    let (at, r) = (self.scroll + place, row_rect(place));
                    put(Id::RowPlay(at), 466, r.y + 8, 62, 19);
                    put(Id::RowOptions(at), 534, r.y + 8, 78, 19);
                    put(Id::Row(at), r.x, r.y, r.w, r.h);
                }
                put(Id::AddMod, 10, 417, 90, 19);
                put(Id::Live, 490, 415, 140, 23);
            }
            Page::Edit => {
                let first = self.first_choice();
                let shown = self.choices().len().saturating_sub(first).min(WORLDS);
                for place in 0..shown {
                    out.push((Id::World(first + place), world_rect(place)));
                }
                out.extend((0..Style::ALL.len()).map(|at| (Id::Style(at), style_rect(at))));
                let mut put = |id: Id, x: i32, y: i32, width: i32, height: i32| {
                    out.push((id, Rect::new(x, y, width, height)));
                };
                put(Id::OneLife, 10, 342, 306, 24);
                put(Id::PickMods, 366, 345, 132, 18);
                put(Id::Customize, 504, 345, 126, 18);
                put(Id::Name, 44, 379, 272, 18);
                put(Id::Back, 10, 412, 90, 24);
                if self.draft.as_ref().is_some_and(|it| !it.own.id.is_empty()) {
                    put(Id::Copy, 106, 412, 80, 24);
                    put(Id::Remove, 192, 412, 80, 24);
                }
                put(Id::Save, 380, 412, 94, 24);
                put(Id::Play, 480, 412, 150, 24);
            }
            Page::Rules => {
                out.extend((0..Style::ALL.len()).map(|at| (Id::Style(at), chip_rect(at))));
                out.extend((0..Rule::ALL.len()).map(|at| (Id::Rule(at), rule_rect(at))));
                out.push((Id::Back, Rect::new(10, 412, 90, 24)));
                out.push((Id::Reset, Rect::new(106, 412, 170, 24)));
            }
            Page::Mods => {
                let layers = self.draft_layers().len();
                for place in 0..layers.saturating_sub(self.scroll).min(MOD_ROWS) {
                    let y = MOD_TOP + place as i32 * MOD_PITCH;
                    put(Id::Mod(self.scroll + place), 14, y, 606, MOD_PITCH);
                }
                put(Id::Back, 10, 412, 90, 24);
                put(Id::WorldMods, 106, 412, 170, 24);
                put(Id::AddMod, 480, 412, 150, 24);
            }
            Page::Remove => {
                put(Id::Back, 170, 250, 140, 24);
                put(Id::Confirm, 330, 250, 140, 24);
            }
        }
        for (at, (nav, _)) in NAVS.into_iter().enumerate() {
            out.push((Id::Nav(nav), Rect::new(374 + at as i32 * 65, 4, 61, 16)));
        }
        out
    }

    fn look(&self, id: Id) -> Look {
        Look {
            focused: self.focus == id,
            hovered: self.hover == Some(id),
            disabled: false,
        }
    }

    pub fn image(&self) -> IndexedImage {
        let mut image =
            IndexedImage::new(WIDTH as u32, HEIGHT as u32).expect("the frame size is valid");
        let to = &mut image;
        Rect::new(0, 0, WIDTH, HEIGHT).fill(to, color::BACKGROUND);
        self.draw_frame(to);
        match self.page {
            Page::Home => self.draw_home(to),
            Page::Edit => self.draw_edit(to),
            Page::Rules => self.draw_rules(to),
            Page::Mods => self.draw_mods(to),
            Page::Remove => self.draw_remove(to),
        }
        // Buttons last, over what they lie on.
        for (id, rect) in self.layout() {
            self.draw_button(to, id, rect);
        }
        image
    }

    fn draw_frame(&self, to: &mut IndexedImage) {
        Rect::new(0, 0, WIDTH, 24).fill(to, color::PANEL);
        to.fill_rect([0, 23, WIDTH, 1], color::BORDER);
        let end = font::draw_scaled(to, [10, 4], "VAULT ENGINE", color::ACCENT, 2);
        let new = self.draft.as_ref().is_some_and(|it| it.own.id.is_empty());
        let page = match self.page {
            Page::Home => "",
            Page::Edit if new => "New playthrough",
            Page::Edit => "Options",
            Page::Rules => "Customize rules",
            Page::Mods => "Mods",
            Page::Remove => "Remove",
        };
        font::draw(to, [end + 6, 11], page, color::DIM);
        Rect::new(0, FOOTER, WIDTH, HEIGHT - FOOTER).fill(to, color::PANEL);
        to.fill_rect([0, FOOTER, WIDTH, 1], color::BORDER);
        let ink = if self.bad {
            color::ERROR
        } else {
            color::ACCENT
        };
        let status = font::clip_end(&self.status, font::columns(WIDTH - 20));
        font::draw(to, [10, 452], &status, ink);
        let keys = match self.page {
            Page::Home => "Arrows move   Enter play   N new playthrough   Del remove   Esc quit",
            Page::Edit => "Arrows move   Enter choose   C customize   Esc back",
            Page::Rules => "Arrows move   Left/Right change   R reset one   Esc back",
            Page::Mods | Page::Remove => "Arrows move   Enter choose   Esc back",
        };
        font::draw(to, [10, 466], keys, color::DIM);
    }

    fn draw_button(&self, to: &mut IndexedImage, id: Id, rect: Rect) {
        let look = self.look(id);
        let style = self.draft.as_ref().map(|draft| draft.own.style);
        match id {
            Id::Nav(nav) => {
                let label = NAVS.iter().find(|(it, _)| *it == nav).map_or("", |it| it.1);
                let here = nav == Nav::Home && self.page == Page::Home;
                w::pill(to, rect, label, here, look);
            }
            Id::Main(card) => {
                let found = self.found.get(GAMES[card]).is_ok();
                let label = match (self.latest(card).is_some(), found) {
                    (true, _) => "Continue",
                    (false, true) => "Start playing",
                    (false, false) => "Find it for me",
                };
                w::primary(to, rect, label, look);
            }
            Id::Second(card) => {
                let label = match self.found.get(GAMES[card]) {
                    Ok(_) => "New playthrough",
                    Err(_) => "Choose folder",
                };
                w::button(to, rect, label, look);
            }
            Id::RowPlay(_) | Id::Play => w::primary(to, rect, "Play", look),
            Id::RowOptions(_) => w::button(to, rect, "Options", look),
            Id::AddMod => w::button(to, rect, "Add a mod", look),
            Id::Live => {
                w::row(to, rect, look);
                let y = rect.y + 8;
                font::draw(to, [rect.x + 4, y], "Live pictures", color::DIM);
                w::switch(to, Rect::new(rect.x, rect.y, rect.w - 4, rect.h), self.live);
            }
            Id::Style(at) if self.page == Page::Rules => {
                let on = style == Some(Style::ALL[at]);
                w::chip(to, rect, Style::ALL[at].name(), on, look);
            }
            Id::PickMods => {
                let on = self.draft_layers().iter().filter(|(_, on)| *on).count();
                w::button(to, rect, &format!("{}: choose", count(on, "mod")), look);
            }
            Id::Customize => w::button(to, rect, "Customize rules", look),
            Id::Name => {
                if let Some(draft) = &self.draft {
                    w::text_field(to, rect, &draft.name, "Name it", look);
                }
            }
            Id::Back => {
                let label = match self.page {
                    Page::Remove => "Keep it",
                    Page::Rules | Page::Mods => "Done",
                    _ => "Back",
                };
                w::button(to, rect, label, look);
            }
            Id::Copy => w::button(to, rect, "Copy", look),
            Id::Remove => w::button(to, rect, "Remove", look),
            Id::Save => w::button(to, rect, "Save", look),
            Id::Reset => {
                let style = style.unwrap_or_default().name();
                w::button(to, rect, &format!("Reset to {style}"), look);
            }
            Id::WorldMods => w::button(to, rect, "Use the world's own", look),
            Id::Confirm => w::button(to, rect, "Remove it", look),
            // Drawn with their pages, under what is written on them.
            Id::Row(_) | Id::World(_) | Id::Style(_) | Id::OneLife | Id::Rule(_) | Id::Mod(_) => {}
        }
    }

    /// A panel that can be chosen, with the focus or pointer on it.
    fn draw_choice(&self, to: &mut IndexedImage, id: Id, rect: Rect, on: bool) {
        let look = self.look(id);
        let fill = match (on, look.hovered) {
            (true, _) => color::SELECTED,
            (false, true) => color::HOVER,
            (false, false) => color::BUTTON,
        };
        rect.rounded(to, fill, 3);
        let edge = match (look.focused, on) {
            (true, _) => color::FOCUS,
            (false, true) => color::ACCENT,
            (false, false) => color::BORDER,
        };
        rect.rounded_outline(to, edge, 3);
    }

    fn draw_home(&self, to: &mut IndexedImage) {
        for card in 0..2 {
            self.draw_card(to, card);
        }
        font::draw(to, [12, 203], "YOUR PLAYTHROUGHS", color::DIM);
        if self.entries.is_empty() {
            self.draw_welcome(to);
        } else {
            right(to, [628, 203], "Sorted by last played", color::DIM);
        }
        for (place, entry) in self.entries.iter().skip(self.scroll).take(ROWS).enumerate() {
            self.draw_row(to, place, entry);
        }
        w::scrollbar(
            to,
            Rect::new(633, ROW_TOP, 3, ROWS as i32 * ROW_PITCH - 4),
            self.scroll,
            ROWS,
            self.entries.len(),
        );
        let hint = "Drop a game or mod folder here to add it.";
        font::draw(to, [110, 423], hint, color::DIM);
    }

    fn draw_card(&self, to: &mut IndexedImage, card: usize) {
        let rect = card_rect(card);
        let found = self.found.get(GAMES[card]);
        let latest = self.latest(card);
        rect.rounded(to, color::PANEL, 3);
        let picture = Rect::new(rect.x + 3, rect.y + 3, PICTURE[0], PICTURE[1]);
        match &self.pictures[card] {
            Some(shown) => {
                let first = (live::FIRST + card * live::COLORS) as u8;
                let across = shown.image.width() as i32;
                for (at, pixel) in (0..).zip(shown.image.pixels()) {
                    let [x, y] = [picture.x + at % across, picture.y + at / across];
                    to.fill_rect([x, y, 1, 1], first + pixel);
                }
            }
            None => scene(to, picture, card == 1, found.is_ok()),
        }
        let focused = matches!(self.focus, Id::Main(at) | Id::Second(at) if at == card);
        let edge = if focused {
            color::ACCENT
        } else {
            color::BORDER
        };
        rect.rounded_outline(to, edge, 3);
        let name = ["FALLOUT", "FALLOUT 2"][card];
        font::draw_scaled(to, [rect.x + 12, rect.y + 104], name, color::TEXT, 2);
        let (text, fill, ink) = match found {
            Ok(_) => ("Ready", color::SELECTED, color::BRIGHT),
            Err(_) => ("Not found", color::FIELD, color::WARN),
        };
        let x = rect.right() - 12 - w::badge_width(text);
        w::badge(to, [x, rect.y + 106], text, fill, ink);
        let line = match (latest, found) {
            (Some(entry), _) => {
                let mut parts = vec![entry.own.name.clone()];
                parts.extend(entry.newest.as_ref().map(|save| save.place.clone()));
                parts.push(self.when(entry));
                parts.join(" - ")
            }
            (None, Ok(paths)) => {
                let folder = paths.master_dat.as_deref().or(paths.data_root.as_deref());
                let folder = folder.and_then(Path::parent).unwrap_or(Path::new(""));
                format!("Found in {}", folder.display())
            }
            (None, Err(_)) => "Vault Engine needs your own copy.".to_owned(),
        };
        let line = font::clip_end(&line, font::columns(rect.w - 24));
        font::draw(to, [rect.x + 12, rect.y + 124], &line, color::DIM);
    }

    /// When it was last played, or last saved if that is later.
    fn when(&self, entry: &Entry) -> String {
        let saved = entry.newest.as_ref().map(|save| save.written);
        match entry.own.last_played.max(saved) {
            Some(at) => playthrough::ago(at, self.now),
            None => "Not started".to_owned(),
        }
    }

    fn draw_welcome(&self, to: &mut IndexedImage) {
        let rect = Rect::new(10, ROW_TOP, 620, 100);
        rect.rounded(to, color::PANEL, 3);
        rect.rounded_outline(to, color::BORDER, 3);
        font::draw_scaled(to, [26, 230], "Nothing here yet", color::TEXT, 2);
        let lines = [
            "Pick a game above, choose a style, and you are in.",
            "Each playthrough keeps its own saves, rules and mods, so nothing you",
            "try in one can break another.",
        ];
        for (at, line) in lines.iter().enumerate() {
            font::draw(to, [26, 258 + at as i32 * 14], line, color::DIM);
        }
    }

    fn draw_row(&self, to: &mut IndexedImage, place: usize, entry: &Entry) {
        let (at, rect) = (self.scroll + place, row_rect(place));
        let look = self.look(Id::Row(at));
        rect.rounded(
            to,
            if look.hovered {
                color::HOVER
            } else {
                color::BUTTON
            },
            2,
        );
        let mine =
            matches!(self.focus, Id::Row(it) | Id::RowPlay(it) | Id::RowOptions(it) if it == at);
        if look.focused {
            rect.rounded_outline(to, color::FOCUS, 2);
        } else if mine {
            rect.rounded_outline(to, color::ACCENT, 2);
        }
        let own = &entry.own;
        // The style's badge starts by x 210 at the latest, before the place.
        let name = font::clip_end(
            &own.name,
            font::columns(204 - w::badge_width(own.style.name())),
        );
        let end = font::draw(to, [20, rect.y + 7], &name, color::TEXT);
        let style = own.style.name();
        w::badge(
            to,
            [end + 5, rect.y + 5],
            style,
            color::SELECTED,
            color::BRIGHT,
        );
        let world = self.world_of(own);
        let title = world.map_or(own.profile.as_str(), |world| world.title.as_str());
        let ready = world.is_some_and(|world| world.ready.is_ok());
        let ink = if ready { color::ACCENT } else { color::WARN };
        let title = match ready {
            true => title.to_owned(),
            false => format!("{title} (not found)"),
        };
        let title = font::clip_end(&title, 34);
        font::draw(to, [20, rect.y + 21], &title, ink);
        let where_at = entry.newest.as_ref().map_or("New game", |save| &save.place);
        let where_at = font::clip_end(where_at, 26);
        font::draw(to, [236, rect.y + 7], &where_at, color::TEXT);
        font::draw(to, [236, rect.y + 21], &self.when(entry), color::DIM);
        let layers = match (&own.mods, world) {
            (Some(mods), _) => mods.len(),
            (None, Some(world)) => world.layers.iter().filter(|(_, on)| *on).count(),
            (None, None) => 0,
        };
        font::draw(to, [400, rect.y + 7], &count(layers, "mod"), color::DIM);
        font::draw(
            to,
            [400, rect.y + 21],
            &count(entry.saves, "save"),
            color::DIM,
        );
    }

    fn draw_edit(&self, to: &mut IndexedImage) {
        let Some(draft) = &self.draft else {
            return;
        };
        font::draw(to, [12, 34], "1  WORLD", color::DIM);
        let (choices, first) = (self.choices(), self.first_choice());
        if choices.len() > WORLDS {
            let text = format!("{} worlds: arrows show the rest", choices.len());
            right(to, [628, 34], &text, color::DIM);
        }
        for (place, world) in choices.iter().skip(first).take(WORLDS).enumerate() {
            let rect = world_rect(place);
            let on = world.profile == draft.own.profile;
            self.draw_choice(to, Id::World(first + place), rect, on);
            let ink = if on { color::BRIGHT } else { color::TEXT };
            let title = font::clip_end(&world.title, 30);
            font::draw(to, [rect.x + 10, 54], &title, ink);
            let (line, ink) = match world.ready {
                Ok(()) => (world.line.as_str(), color::DIM),
                Err(_) => ("Not ready", color::WARN),
            };
            font::draw(to, [rect.x + 10, 69], line, ink);
        }
        font::draw(to, [12, 98], "2  STYLE", color::DIM);
        for (at, style) in Style::ALL.into_iter().enumerate() {
            let rect = style_rect(at);
            let on = draft.own.style == style;
            self.draw_choice(to, Id::Style(at), rect, on);
            let ink = if on { color::BRIGHT } else { color::TEXT };
            let mut name = style.name().to_owned();
            let mut plain = style.rules();
            plain.set(Rule::OneLife, draft.own.rules.get(Rule::OneLife));
            if on && draft.own.rules != plain {
                name.push_str(", customized");
            }
            font::draw(to, [22, rect.y + 8], &name, ink);
            font::draw(to, [22, rect.y + 22], style.line(), color::DIM);
            font::draw(to, [300, rect.y + 15], style.effect(), ink);
        }
        font::draw(to, [12, 330], "3  EXTRAS (OPTIONAL)", color::DIM);
        let rect = Rect::new(10, 342, 306, 24);
        w::row(to, rect, self.look(Id::OneLife));
        let text = "One life: death ends the playthrough";
        let ink = if draft.one_life_gone {
            color::DIM
        } else {
            color::TEXT
        };
        font::draw(to, [20, 350], text, ink);
        let on = draft.own.rules.get(Rule::OneLife) == 1;
        w::switch(to, Rect::new(10, 342, 300, 24), on);
        font::draw(to, [330, 350], "Mods", color::TEXT);
        font::draw(to, [12, 384], "Name", color::TEXT);
        let later = "Style, rules and mods can change later.";
        font::draw(to, [330, 384], later, color::DIM);
    }

    fn draw_rules(&self, to: &mut IndexedImage) {
        let Some(draft) = &self.draft else {
            return;
        };
        let rules = &draft.own.rules;
        font::draw(to, [12, 35], "Start from", color::DIM);
        for (x, y, title, first, end) in GROUPS {
            let rect = Rect::new(x, y, 306, 26 + (end - first) as i32 * 27);
            rect.rounded(to, color::PANEL, 3);
            rect.rounded_outline(to, color::BORDER, 3);
            font::draw(to, [x + 10, y + 8], title, color::DIM);
        }
        for (at, rule) in Rule::ALL.into_iter().enumerate() {
            let rect = rule_rect(at);
            let look = self.look(Id::Rule(at));
            w::row(to, rect, look);
            let changed = rules.changed(rule);
            let ink = if changed { color::BRIGHT } else { color::TEXT };
            font::draw(to, [rect.x + 6, rect.y + 9], rule.label(), ink);
            if rule.is_switch() {
                let to_right = Rect::new(rect.x, rect.y, rect.w - 6, rect.h);
                w::switch(to, to_right, rules.get(rule) == 1);
            } else {
                w::slider(to, track(rect), rules.stop(rule), STOPS.len(), look);
                let ink = if changed { color::BRIGHT } else { color::DIM };
                right(to, [rect.right() - 5, rect.y + 9], &rules.text(rule), ink);
            }
        }
        let rule = Rule::ALL[draft.rule];
        Rect::new(10, 354, 620, 50).rounded(to, color::SELECTED, 3);
        let title = format!("{}: {}", rule.label(), rules.text(rule));
        font::draw(to, [22, 363], &title, color::BRIGHT);
        let original = Rules::default().text(rule);
        let help = format!("{} The original is {original}.", rule.help());
        let lines = font::wrap(&help, font::columns(596));
        for (at, line) in lines.iter().take(2).enumerate() {
            font::draw(to, [22, 377 + at as i32 * 12], line, color::TEXT);
        }
    }

    fn draw_mods(&self, to: &mut IndexedImage) {
        let Some(draft) = &self.draft else {
            return;
        };
        let layers = self.draft_layers();
        let title = match draft.own.mods {
            Some(_) => "This playthrough's own choice. The lowest in the list wins.",
            None => "The same mods as its world. Change one to make this playthrough's own list.",
        };
        font::draw(to, [12, 35], title, color::DIM);
        let rect = Rect::new(10, 52, 620, 344);
        rect.rounded(to, color::PANEL, 3);
        rect.rounded_outline(to, color::BORDER, 3);
        if layers.is_empty() {
            let text = "This world has no mods yet. Add a mod puts one in its list.";
            font::draw(to, [24, 68], text, color::DIM);
        }
        for (place, (layer, on)) in layers.iter().skip(self.scroll).take(MOD_ROWS).enumerate() {
            let y = MOD_TOP + place as i32 * MOD_PITCH;
            let row = Rect::new(14, y, 606, MOD_PITCH);
            w::row(to, row, self.look(Id::Mod(self.scroll + place)));
            w::checkbox(to, [20, y + 3], *on);
            let name = font::clip_end(&layer.name, 50);
            let ink = if *on { color::TEXT } else { color::DIM };
            font::draw(to, [38, y + 4], &name, ink);
            if let Some(version) = &layer.version {
                right(to, [612, y + 4], &font::clip_end(version, 20), color::DIM);
            }
        }
        let track = Rect::new(623, MOD_TOP, 3, MOD_ROWS as i32 * MOD_PITCH);
        w::scrollbar(to, track, self.scroll, MOD_ROWS, layers.len());
    }

    fn draw_remove(&self, to: &mut IndexedImage) {
        let Some(draft) = &self.draft else {
            return;
        };
        let rect = Rect::new(120, 140, 400, 152);
        rect.rounded(to, color::PANEL, 3);
        rect.rounded_outline(to, color::WARN, 3);
        let name = format!("Remove {}?", draft.own.name);
        font::draw(to, [140, 158], &name, color::TEXT);
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.own.id == draft.own.id);
        let saves = count(entry.map_or(0, |entry| entry.saves), "save");
        let text = match draft.own.saves {
            Saves::Own => format!(
                "It leaves the list, and its folder ({saves}) moves to playthroughs-removed. \
                 Nothing is deleted."
            ),
            Saves::Profile => format!(
                "It leaves the list. Its folder ({saves}) stays where it is. Nothing is deleted."
            ),
        };
        for (at, line) in font::wrap(&text, 58).iter().enumerate() {
            font::draw(to, [140, 182 + at as i32 * 14], line, color::DIM);
        }
    }
}

/// Text that ends at `x`.
fn right(to: &mut IndexedImage, [x, y]: [i32; 2], text: &str, ink: u8) {
    font::draw(to, [x - font::width(text), y], text, ink);
}

/// The picture of a card with nothing playing: hills under a dithered sky,
/// with a round door in one and tents and a sun in the other.
fn scene(to: &mut IndexedImage, r: Rect, second: bool, lit: bool) {
    r.fill(to, color::FIELD);
    let (sky, hill, near) = match lit {
        true => (color::SELECTED, color::HOVER, color::BUTTON),
        false => (color::PANEL, color::BUTTON, color::PANEL),
    };
    let mark = if lit { color::ACCENT } else { color::DIM };
    let (cx, cy, radius) = match second {
        true => (225, 34, 16),
        false => (225, 54, 30),
    };
    for y in 0..r.h {
        for x in 0..r.w {
            let fx = x as f32;
            let swell = if second { 9.0 * (fx / 57.0).cos() } else { 0.0 };
            let far = 52.0 + 11.0 * (fx / 31.0).sin() + 5.0 * (fx / 11.0 + 1.0).sin() + swell;
            let front = 78.0 + 6.0 * (fx / 43.0 + f32::from(u8::from(second)) * 2.0).sin();
            let (dx, dy) = ((x - cx) as f32, (y - cy) as f32);
            let from = (dx * dx + dy * dy).sqrt() - radius as f32;
            let mut ink = None;
            if (x + 2 * y) % 4 == 0 && y > 8 + (x * 7 + y * 3) % 23 {
                ink = Some(sky);
            }
            if second && from < 0.0 {
                ink = Some(mark);
            }
            if y as f32 > far {
                ink = Some(hill);
            }
            if y as f32 > front {
                ink = Some(near);
            }
            if !second {
                let turn = dy.atan2(dx) * 12.0 / std::f32::consts::TAU;
                let tooth = if turn.rem_euclid(1.0) < 0.5 { 5.0 } else { 0.0 };
                if from < tooth {
                    ink = Some(color::BORDER);
                }
                if (from + 4.0).abs() < 1.0 || (from + 17.0).abs() < 1.0 {
                    ink = Some(mark);
                }
            }
            if let Some(ink) = ink {
                to.fill_rect([r.x + x, r.y + y, 1, 1], ink);
            }
        }
    }
    if second {
        let tent = if lit { color::DIM } else { color::BORDER };
        for (x, h) in [(40, 14), (68, 20), (102, 13), (142, 17)] {
            for row in 0..h {
                let at = [r.x + x - row, r.y + 80 - h + row, 2 * row + 1, 1];
                to.fill_rect(at, tent);
            }
            to.fill_rect([r.x + x - 1, r.y + 74, 3, 6], mark);
        }
    }
}
