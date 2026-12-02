//! The document and terminal reader on the shell (owner brief
//! `docs/terminal-and-note-modal.md` §3.2-§3.3; SPEC-020 §2.10.6): drawing
//! the open reader's grid and routing keys and pointer presses to it.
//!
//! The reader's state lives in the host ([`vault_core::WorldHost::open_reader`],
//! SPEC-020 §2.1 rule 6). This module keeps no copy of it: each frame draws
//! [`ReaderState::grid`], its selection row and its style, and each key or
//! press becomes one [`ReaderKey`] for [`vault_core::WorldHost::reader_input`].
//!
//! - **Frame.** A full-screen modal window over the 640-by-480 interface
//!   frame: `paper` fills the frame with a plain panel and draws font 101,
//!   `terminal` fills it with black and draws a one-colour font. The
//!   enhanced unlocked view shows the same frame inside the bezel, as the
//!   Pip-Boy (the shell scales the frame to the window).
//! - **Cells.** Every grid cell is one size: the font's widest printable
//!   ASCII advance plus its letter spacing, by its height plus 2, cut to
//!   the frame's share (10 by 20). At `reader_text_scale` 2 each cell and
//!   glyph doubles when the doubled grid still fits the frame; otherwise
//!   the scale is 1. The grid is centred in the frame.
//! - **Input.** Keys map to [`ReaderKey`]s; a left press maps to the cell
//!   under it through the same [`ReaderLayout`] the drawing uses, and a
//!   right press is Esc. Every input is swallowed while the reader is open.
use super::{MapPreview, Screen};
use crate::AppResult;
use std::sync::Arc;
use vault_core::assets::WorldAssets;
use vault_core::ui::reader::{
    COLUMNS, READER_SOUND, ROWS, ReaderButton, ReaderKey, ReaderOutcome, ReaderPhase, ReaderState,
    ReaderStyle,
};
use vault_formats::{Font, FontKind, Palette};
use vault_render::IndexedImage;
use winit::keyboard::KeyCode;

/// The interface frame the reader fills.
pub(crate) const FRAME: [i32; 2] = [640, 480];
/// The font `paper` draws in (SPEC-002 §3.1's number for `font1.aaf`).
pub(crate) const PAPER_FONT: i32 = 101;
/// A cell when no font loads: the grid then fills the frame's share.
const FALLBACK_CELL: [i32; 2] = [8, 12];
/// The cell's height past the font's (brief §3.2 item 1).
const CELL_LEADING: i32 = 2;
/// An antialiased glyph's coverage drawn by the one-colour `terminal` style.
const ONE_COLOUR_COVERAGE: u8 = 4;
/// The first palette-cycling index (SPEC-001 §3.2): the reader's colours
/// stay below it, so they never animate.
const CYCLING: u8 = 229;

/// The settings' `reader_text_scale`: 1 or 2.
pub(crate) const TEXT_SCALES: std::ops::RangeInclusive<u8> = 1..=2;

/// Where the grid sits in the frame: its top-left pixel, one cell's size at
/// scale 1, and the integer scale it is drawn at. The drawing and the
/// pointer use the same layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReaderLayout {
    pub origin: [i32; 2],
    pub cell: [i32; 2],
    pub scale: i32,
}

impl ReaderLayout {
    /// The layout for `font` (none: [`FALLBACK_CELL`]) at the requested
    /// text scale.
    pub(crate) fn new(font: Option<&Font>, text_scale: u8) -> Self {
        let [width, height] = font.map_or(FALLBACK_CELL, cell_of);
        let cell = [
            width.clamp(1, FRAME[0] / COLUMNS as i32),
            height.clamp(1, FRAME[1] / ROWS as i32),
        ];
        let fits = |scale: i32| {
            cell[0] * scale * COLUMNS as i32 <= FRAME[0]
                && cell[1] * scale * ROWS as i32 <= FRAME[1]
        };
        let scale = if text_scale >= 2 && fits(2) { 2 } else { 1 };
        let size = [
            cell[0] * scale * COLUMNS as i32,
            cell[1] * scale * ROWS as i32,
        ];
        Self {
            origin: [(FRAME[0] - size[0]) / 2, (FRAME[1] - size[1]) / 2],
            cell,
            scale,
        }
    }
    /// One cell's size on the frame.
    pub(crate) fn step(&self) -> [i32; 2] {
        [self.cell[0] * self.scale, self.cell[1] * self.scale]
    }
    /// The frame pixel of cell (`column`, `row`)'s top-left corner.
    pub(crate) fn cell_origin(&self, column: usize, row: usize) -> [i32; 2] {
        let [width, height] = self.step();
        [
            self.origin[0] + column as i32 * width,
            self.origin[1] + row as i32 * height,
        ]
    }
    /// The cell under frame pixel `point`, or `None` outside the grid.
    pub(crate) fn cell_at(&self, point: [i32; 2]) -> Option<(u8, u8)> {
        let [width, height] = self.step();
        let [x, y] = [point[0] - self.origin[0], point[1] - self.origin[1]];
        if x < 0 || y < 0 {
            return None;
        }
        let (column, row) = (x / width, y / height);
        (column < COLUMNS as i32 && row < ROWS as i32).then_some((column as u8, row as u8))
    }
    /// The cell under `point`, with a point outside the grid taken to the
    /// nearest cell (a right press is Esc wherever it lands).
    fn nearest_cell(&self, point: [i32; 2]) -> (u8, u8) {
        let [width, height] = self.step();
        let column = ((point[0] - self.origin[0]).max(0) / width).min(COLUMNS as i32 - 1);
        let row = ((point[1] - self.origin[1]).max(0) / height).min(ROWS as i32 - 1);
        (column as u8, row as u8)
    }
}

/// Brief §3.2 item 1: the widest printable ASCII advance plus the letter
/// spacing, by the font's height plus 2.
fn cell_of(font: &Font) -> [i32; 2] {
    let widest = (0x20..=0x7e_u8)
        .filter_map(|code| font.character_width(code))
        .max()
        .unwrap_or(0);
    [
        (widest + font.spacing()) as i32,
        font.height() as i32 + CELL_LEADING,
    ]
}

/// The palette's nearest entry to `rgb` outside index 0 and the cycling
/// range, mapped entries first (as the enhanced bezel picks its colours).
fn nearest(palette: &Palette, rgb: [u8; 3]) -> u8 {
    let target = rgb.map(|channel| i32::from(channel >> 2));
    let distance = |index: u8| {
        let color = palette.rgb6(index).map(i32::from);
        (0..3)
            .map(|axis| (color[axis] - target[axis]).pow(2))
            .sum::<i32>()
    };
    let mapped = (1..CYCLING).filter(|index| palette.is_mapped(*index));
    mapped
        .min_by_key(|index| (distance(*index), *index))
        .unwrap_or_else(|| {
            (1..CYCLING)
                .min_by_key(|index| (distance(*index), *index))
                .unwrap_or(1)
        })
}

/// A style's colours: the panel, the text, and the selection band.
struct Colours {
    panel: u8,
    ink: u8,
    band: u8,
}

impl Colours {
    fn of(style: ReaderStyle, palette: &Palette) -> Self {
        let [panel, ink, band] = match style {
            ReaderStyle::Paper => [[208, 192, 152], [40, 32, 24], [160, 136, 96]],
            ReaderStyle::Terminal => [[0, 0, 0], [0, 224, 0], [0, 88, 0]],
        };
        Self {
            panel: nearest(palette, panel),
            ink: nearest(palette, ink),
            band: nearest(palette, band),
        }
    }
}

/// The fonts a style draws in: `paper` font 101 then the terminal font,
/// `terminal` the lowest loaded one-colour (`.fon`) font then font 101.
pub(crate) fn style_font(
    style: ReaderStyle,
    font: impl Fn(i32) -> Option<Arc<Font>>,
) -> Option<Arc<Font>> {
    let terminal = || {
        vault_formats::font::FON_SUFFIXES
            .map(i32::from)
            .find_map(&font)
            .filter(|found| found.kind() == FontKind::Bitmap)
    };
    match style {
        ReaderStyle::Paper => font(PAPER_FONT).or_else(terminal),
        ReaderStyle::Terminal => terminal().or_else(|| font(PAPER_FONT)),
    }
}

/// The reader's frame: the panel, the selection band, and each grid byte
/// in its cell. A byte the font has no glyph for draws as its space, that
/// is nothing.
pub(crate) fn draw(
    state: &ReaderState,
    font: Option<&Font>,
    palette: &Palette,
    layout: ReaderLayout,
) -> AppResult<IndexedImage> {
    let mut image = IndexedImage::new(FRAME[0] as u32, FRAME[1] as u32)?;
    let colours = Colours::of(state.style, palette);
    image.fill_rect([0, 0, FRAME[0], FRAME[1]], colours.panel);
    let step = layout.step();
    if let Some(row) = state.selected_row() {
        let [x, y] = layout.cell_origin(0, row);
        image.fill_rect([x, y, step[0] * COLUMNS as i32, step[1]], colours.band);
    }
    let Some(font) = font else {
        return Ok(image);
    };
    let pen = Pen {
        font,
        palette,
        layout,
        colours: &colours,
        style: state.style,
    };
    for row in 0..ROWS {
        for (column, code) in state.grid.row(row).iter().enumerate() {
            pen.glyph(&mut image, *code, layout.cell_origin(column, row));
        }
    }
    Ok(image)
}

/// What one frame's glyphs are drawn with.
struct Pen<'a> {
    font: &'a Font,
    palette: &'a Palette,
    layout: ReaderLayout,
    colours: &'a Colours,
    style: ReaderStyle,
}

impl Pen<'_> {
    /// One glyph in its cell: centred in the cell's width as a monospaced
    /// layout centres it, bottom-aligned to the font's height, cut to the
    /// cell, each pixel a `scale`-square block. `paper` blends an
    /// antialiased font's edges over the panel; `terminal` draws one colour.
    fn glyph(&self, image: &mut IndexedImage, code: u8, origin: [i32; 2]) {
        let Pen {
            font,
            palette,
            layout,
            colours,
            style,
        } = *self;
        let Some(shape) = font.glyph(code) else {
            return;
        };
        let width = font.character_width(code).unwrap_or(0) as i32;
        let left = ((layout.cell[0] - width - font.spacing() as i32) / 2).max(0);
        let top = font.height() as i32 - shape.height as i32;
        let scale = layout.scale;
        let stride = image.width() as usize;
        for y in 0..shape.height {
            let cell_y = top + y as i32;
            if !(0..layout.cell[1]).contains(&cell_y) {
                continue;
            }
            for x in 0..shape.width {
                let cell_x = left + x as i32;
                if cell_x >= layout.cell[0] {
                    break;
                }
                let coverage = font.coverage(code, x, y).unwrap_or(0);
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = origin[0] + cell_x * scale + dx;
                        let py = origin[1] + cell_y * scale + dy;
                        if px < 0 || py < 0 || px >= FRAME[0] || py >= FRAME[1] {
                            continue;
                        }
                        let at = py as usize * stride + px as usize;
                        let pixels = image.pixels_mut();
                        let colour = match (font.kind(), style) {
                            (FontKind::Bitmap, _) => (coverage != 0).then_some(colours.ink),
                            (FontKind::Antialiased, ReaderStyle::Terminal) => {
                                (coverage >= ONE_COLOUR_COVERAGE).then_some(colours.ink)
                            }
                            (FontKind::Antialiased, ReaderStyle::Paper) => {
                                (coverage != 0).then(|| {
                                    palette
                                        .blend_coverage(coverage, colours.ink, pixels[at])
                                        .unwrap_or(colours.ink)
                                })
                            }
                        };
                        if let Some(colour) = colour {
                            pixels[at] = colour;
                        }
                    }
                }
            }
        }
    }
}

/// Brief §3.3 item 1 and 4: the reader key a key press is, with Shift
/// held as `shift`, in `phase`. The password screen types every printable
/// byte (digits included); elsewhere the digits 1 to 9 choose and letters
/// are bytes (`C` takes a copy). A lockout closes on any key.
pub(crate) fn key_of(key: KeyCode, shift: bool, phase: ReaderPhase) -> Option<ReaderKey> {
    let named = match key {
        KeyCode::ArrowUp => Some(ReaderKey::Up),
        KeyCode::ArrowDown => Some(ReaderKey::Down),
        KeyCode::ArrowLeft => Some(ReaderKey::Left),
        KeyCode::ArrowRight => Some(ReaderKey::Right),
        KeyCode::PageUp => Some(ReaderKey::PageUp),
        KeyCode::PageDown => Some(ReaderKey::PageDown),
        KeyCode::Enter | KeyCode::NumpadEnter => Some(ReaderKey::Enter),
        KeyCode::Escape => Some(ReaderKey::Escape),
        KeyCode::Backspace => Some(ReaderKey::Backspace),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let keypad =
        crate::input::key_digit(key).filter(|_| crate::input::key_text(key, false).is_none());
    let typed = keypad.or_else(|| crate::input::key_text(key, shift));
    let found = match (phase, typed) {
        (ReaderPhase::Password, Some(byte @ 0x20..=0x7e)) => Some(ReaderKey::Char(byte)),
        (_, Some(digit @ b'1'..=b'9')) => Some(ReaderKey::Digit(digit - b'0')),
        (_, Some(byte @ 0x20..=0x7e)) => Some(ReaderKey::Char(byte)),
        _ => None,
    };
    match (found, phase) {
        // Any key closes a lockout.
        (None, ReaderPhase::LockedOut) => Some(ReaderKey::Escape),
        _ => found,
    }
}

impl MapPreview {
    /// A reader is open: it is modal over every screen.
    pub(crate) fn reader_open(&self) -> bool {
        self.host.open_reader().is_some()
    }
    /// The open reader's font and layout at the session's text scale.
    pub(crate) fn reader_layout(&self) -> Option<(Option<Arc<Font>>, ReaderLayout)> {
        let state = self.host.open_reader()?;
        let font = style_font(state.style, |number| self.host.assets.font_number(number));
        let layout = ReaderLayout::new(font.as_deref(), self.reader_text_scale);
        Some((font, layout))
    }
    /// The open reader's frame, or `None` with no reader.
    pub(crate) fn reader_image(&self) -> AppResult<Option<IndexedImage>> {
        let (Some(state), Some((font, layout))) = (self.host.open_reader(), self.reader_layout())
        else {
            return Ok(None);
        };
        draw(state, font.as_deref(), self.game_palette(), layout).map(Some)
    }
    /// The session's `reader_text_scale` (1 or 2; anything else is 1).
    pub fn set_reader_text_scale(&mut self, scale: u8) {
        self.reader_text_scale = if TEXT_SCALES.contains(&scale) {
            scale
        } else {
            1
        };
    }
    pub fn reader_text_scale(&self) -> u8 {
        self.reader_text_scale
    }
    /// Brief §3.3: while a reader is open every key goes to it (the game's
    /// own hotkeys do nothing). Returns whether a reader took the key.
    pub(crate) fn reader_key(&mut self, key: KeyCode) -> bool {
        let Some(state) = self.host.open_reader() else {
            return false;
        };
        if let Some(input) = key_of(key, self.hud.modifiers[0], state.phase) {
            self.reader_input(input);
        }
        true
    }
    /// A press while a reader is open: a left press on a grid cell is a
    /// click on it, a right press anywhere is Esc, and every press is
    /// swallowed. Returns whether a reader took the press.
    pub(crate) fn reader_click(&mut self, point: [i32; 2], right: bool) -> bool {
        let Some((_, layout)) = self.reader_layout() else {
            return false;
        };
        // H14, as for a dialog box: the press's release is swallowed too.
        match &mut self.screen {
            Screen::World(world) => world.swallow_release(),
            Screen::World2(world) => world.swallow_release(),
            _ => {}
        }
        let input = if right {
            let (column, row) = layout.nearest_cell(point);
            Some(ReaderKey::Click {
                column,
                row,
                button: ReaderButton::Right,
            })
        } else {
            layout.cell_at(point).map(|(column, row)| ReaderKey::Click {
                column,
                row,
                button: ReaderButton::Left,
            })
        };
        if let Some(input) = input {
            self.reader_input(input);
        }
        true
    }
    /// One input to the open reader: the button sound on each choice, and
    /// a failed resume reported in the status line.
    fn reader_input(&mut self, input: ReaderKey) -> Option<ReaderOutcome> {
        match self.host.reader_input(input) {
            Ok(outcome) => {
                if outcome.sound() {
                    self.play_effect(READER_SOUND.as_bytes(), None);
                }
                if outcome != ReaderOutcome::Ignored {
                    self.thaw_view();
                }
                Some(outcome)
            }
            Err(error) => {
                self.status = error.to_string().into_bytes();
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
