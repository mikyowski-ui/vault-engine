use std::io::Write;

use serde::{Deserialize, Serialize};
use vault_core::{CommandId, SequenceIds};

use crate::AppResult;
use crate::enhanced::{CameraFollow, EnhancedSettings, RoofPeek, ViewportMode};

/// SPEC-024b §6.19 a recorded button's number: 0 left, 1 right, up to 7.
pub fn button_number(name: &str) -> Option<i32> {
    match name {
        "Left" => Some(0),
        "Right" => Some(1),
        "Middle" => Some(2),
        "Back" => Some(3),
        "Forward" => Some(4),
        other => other
            .strip_prefix("Other(")?
            .strip_suffix(')')?
            .parse()
            .ok()
            .filter(|button| (0..=7).contains(button)),
    }
}

/// Platform observations only; game-specific input bindings belong to later phases.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputCommand {
    Key {
        physical_key: String,
        pressed: bool,
        repeat: bool,
    },
    PointerMoved {
        x: f64,
        y: f64,
    },
    PointerButton {
        button: String,
        pressed: bool,
    },
    /// The pointer left the window.
    PointerLeft,
    Wheel {
        x: f64,
        y: f64,
        unit: WheelUnit,
    },
    Focus {
        focused: bool,
    },
    Modifiers {
        shift: bool,
        control: bool,
        alt: bool,
        super_key: bool,
    },
    Resize {
        width: u32,
        height: u32,
    },
    MapHover {
        elevation: u8,
        hex: Option<i32>,
        floor_square: Option<i32>,
        roof_square: Option<i32>,
    },
    Quit,
    /// One desktop frame: the shell clock, in milliseconds since the
    /// window opened, at which the preview ticked. A replay ticks at
    /// exactly these times.
    Tick {
        now_ms: u64,
    },
    /// The window's inner size in physical pixels when it opened (first
    /// in a log), before any resize.
    Surface {
        width: u32,
        height: u32,
    },
    /// A vault-debug mutation the F9 overlay committed. The shell logs it
    /// right after the input that committed it, then applies it; a replay
    /// applies the logged record, never the overlay's own outbox.
    Debug {
        command: vault_core::debug::DebugCommand,
    },
    /// An action the autoplay bot took. The shell logs it, then applies it; a
    /// replay applies the logged record and runs no agent.
    Bot {
        action: vault_core::autoplay::BotAction,
    },
    /// Watch Mode's bot was handed control or gave it back. Logged so a
    /// replay does not read the takeover's Space as ending a turn.
    Autoplay {
        on: bool,
    },
    /// The shell's display scaling: logged after the surface and on every
    /// Alt+S, so a replay maps the pointer through the same viewport. A
    /// log without one is replayed with integer scaling.
    Scaling {
        aspect_fit: bool,
        /// The settings' `reader_text_scale`, so a replay draws the reader
        /// as the desktop did: written only when it is not 1, so every
        /// other log is unchanged and reads as 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reader_text_scale: Option<u8>,
        /// The settings' `seamless_preload` (owner brief
        /// `docs/seamless-overland-edges.md` §4), so a replay preloads and
        /// draws border skirts as the desktop did: written only when off,
        /// so every other log is unchanged and reads as on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seamless_preload: Option<bool>,
    },
    /// The `enhanced` preset's presentation settings: logged after the
    /// surface and scaling when an enhanced session starts, and on every
    /// Alt+V viewport change. A replay applies them to the world; a log
    /// without one replays the Vanilla presentation.
    Enhanced {
        settings: EnhancedRecord,
    },
    /// The touch UI (`--touch-ui`): logged after the surface, scaling and
    /// enhanced records when a session starts with it on (a session
    /// without it logs none). A replay shows the pill bar from it, so the
    /// bar's buttons take the logged presses again; a log without one
    /// replays without the bar. Touches themselves are logged as the
    /// pointer, button and wheel records they become.
    TouchUi {
        enabled: bool,
    },
    /// SPEC-024a §2.3: the scripted layers and their settings, logged once
    /// with manifest scripting on, after the other session records and
    /// before the first tick. A replay compares its layers with it and takes
    /// the settings from it.
    ModStack {
        api: i32,
        mods: Vec<ModRecord>,
    },
    /// The `enhanced` preset's game speed (1.0, 1.5 or 2.0): logged after
    /// the surface, scaling, enhanced and touch UI records when a session
    /// starts at another speed than 1.0, and on every Alt+F. A replay
    /// applies it as the desktop did; a log without one keeps 1.0.
    GameSpeed {
        speed: f32,
    },
}

/// One scripted layer of a `mod_stack` record (SPEC-024a §2.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModRecord {
    pub id: String,
    pub version: String,
    /// `fnv1a64` of the manifest's bytes, 16 uppercase hexadecimal digits.
    pub manifest: String,
    /// Each declared key's value, ascending by key bytes.
    pub settings: std::collections::BTreeMap<String, String>,
}

/// The `mod_stack` record of `session`.
pub fn mod_stack_record(session: &vault_core::host_mods::ModSession) -> InputCommand {
    let mods = session
        .mods()
        .iter()
        .enumerate()
        .map(|(index, scripted)| ModRecord {
            id: scripted.id.clone(),
            version: scripted.version.clone(),
            manifest: format!("{:016X}", scripted.manifest),
            settings: session
                .settings(index)
                .iter()
                .map(|(key, value)| (key.clone(), crate::mods::record_value(value)))
                .collect(),
        });
    InputCommand::ModStack {
        api: vault_core::host_mods::MOD_API_VERSION,
        mods: mods.collect(),
    }
}

/// The logged form of [`EnhancedSettings`], named as in `vault-engine.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnhancedRecord {
    pub viewport_mode: LoggedViewport,
    pub default_zoom: f32,
    pub smooth_camera: bool,
    pub roof_peek: LoggedRoofPeek,
    /// `None`: fit the window's height (`auto`).
    pub ui_scale: Option<f32>,
    /// The touch UI's navigation-only view (Vanilla preset): written only
    /// when set, so other logs are unchanged and read as `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub navigation_only: bool,
    /// The overlay a session starts with: written only when a profile names
    /// it, so other logs are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tactical_overlay: Option<bool>,
    /// `camera_follow` (`off`, `step` or `smooth`): written only when it is
    /// not the legacy `smooth`, so older logs read as `smooth`
    /// (`docs/camera-follow-toggle.md` §3.5 item 6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_follow: Option<CameraFollow>,
    /// `camera_recenter_margin`: written only when it is not
    /// [`CameraFollow::MARGIN`], which a log without it reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_recenter_margin: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoggedViewport {
    #[serde(rename = "fixed_640x480")]
    Fixed,
    #[serde(rename = "unlocked_widescreen")]
    Unlocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoggedRoofPeek {
    Vanilla,
    CursorXray,
    Hidden,
}

impl From<EnhancedSettings> for EnhancedRecord {
    fn from(settings: EnhancedSettings) -> Self {
        Self {
            viewport_mode: match settings.viewport {
                ViewportMode::Fixed => LoggedViewport::Fixed,
                ViewportMode::Unlocked => LoggedViewport::Unlocked,
            },
            default_zoom: settings.default_zoom,
            smooth_camera: settings.smooth_camera,
            roof_peek: match settings.roof_peek {
                RoofPeek::Vanilla => LoggedRoofPeek::Vanilla,
                RoofPeek::CursorXray => LoggedRoofPeek::CursorXray,
                RoofPeek::Hidden => LoggedRoofPeek::Hidden,
            },
            ui_scale: settings.ui_scale,
            tactical_overlay: settings.tactical_overlay,
            navigation_only: settings.navigation_only,
            camera_follow: (settings.camera_follow != CameraFollow::Smooth)
                .then_some(settings.camera_follow),
            camera_recenter_margin: (settings.camera_recenter_margin != CameraFollow::MARGIN)
                .then_some(settings.camera_recenter_margin),
        }
    }
}

impl From<EnhancedRecord> for EnhancedSettings {
    fn from(record: EnhancedRecord) -> Self {
        Self {
            viewport: match record.viewport_mode {
                LoggedViewport::Fixed => ViewportMode::Fixed,
                LoggedViewport::Unlocked => ViewportMode::Unlocked,
            },
            default_zoom: record.default_zoom,
            smooth_camera: record.smooth_camera,
            roof_peek: match record.roof_peek {
                LoggedRoofPeek::Vanilla => RoofPeek::Vanilla,
                LoggedRoofPeek::CursorXray => RoofPeek::CursorXray,
                LoggedRoofPeek::Hidden => RoofPeek::Hidden,
            },
            ui_scale: record.ui_scale,
            tactical_overlay: record.tactical_overlay,
            navigation_only: record.navigation_only,
            camera_follow: record.camera_follow.unwrap_or(CameraFollow::Smooth),
            camera_recenter_margin: record
                .camera_recenter_margin
                .unwrap_or(CameraFollow::MARGIN),
        }
    }
}

/// SPEC-014 §3.29: key auto-repeat starts after more than 500 ms...
pub const REPEAT_DELAY_MS: u64 = 500;
/// ...then repeats every more than 80 ms.
pub const REPEAT_INTERVAL_MS: u64 = 80;

/// The keyboard state the key repeat reads from the game at each poll
/// (SPEC-014 §3.29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyboard {
    /// Input is polled and the keyboard is enabled: not during a game fade
    /// (§3.2) or while combat disables the keyboard (§3.27).
    pub enabled: bool,
    /// How many times the game has cleared the keyboard (each player
    /// combat turn start and each main-menu loop pass); any change cancels
    /// the repeat of every held key.
    pub clears: u64,
}
impl Default for Keyboard {
    fn default() -> Self {
        Self {
            enabled: true,
            clears: 0,
        }
    }
}

/// SPEC-014 §3.29 keyboard auto-repeat, produced by the game from the
/// shell clock instead of the operating system's repeat. At each poll with
/// the keyboard enabled every key still held makes one more press, when
/// more than 500 ms have passed since its press or more than 80 ms since
/// its previous repeat. Every physical key repeats alike, window toggles
/// included (F1, Tab, Esc and the window hotkeys): a held toggle opens its
/// window, its repeats then reach that window, which may close it, and so
/// on until the key is released. Clearing the keyboard cancels every held
/// key's repeat until that key is pressed again.
///
/// Times are frame times: a press counts from the first poll after it, so
/// no repeat comes early, and a replay of the logged frames repeats as the
/// desktop did. Modifier and lock keys repeat by the same rule; each press
/// or repeat is a key event of its own, but it translates to no key code
/// ([`is_modifier`]).
#[derive(Debug, Default)]
pub struct KeyRepeat {
    /// The held keys, in press order.
    held: Vec<HeldKey>,
    /// The keyboard clears last seen.
    clears: u64,
}
#[derive(Debug, Clone, Copy)]
struct HeldKey {
    key: winit::keyboard::KeyCode,
    /// The poll after the press (`None` until it comes), then the last
    /// repeat.
    last: Option<u64>,
    repeating: bool,
}
impl KeyRepeat {
    /// A clear since the last look cancels every held key.
    fn sync(&mut self, keyboard: Keyboard) {
        if keyboard.clears != self.clears {
            self.clears = keyboard.clears;
            self.held.clear();
        }
    }
    /// A key went down (before the press was handled).
    pub fn press(&mut self, key: winit::keyboard::KeyCode, keyboard: Keyboard) {
        self.sync(keyboard);
        self.held.retain(|held| held.key != key);
        self.held.push(HeldKey {
            key,
            last: None,
            repeating: false,
        });
    }
    /// A key went up: it stops repeating.
    pub fn release(&mut self, key: winit::keyboard::KeyCode) {
        self.held.retain(|held| held.key != key);
    }
    /// The window lost the keyboard: nothing repeats.
    pub fn clear(&mut self) {
        self.held.clear();
    }
    /// The poll at `now`: the held keys whose repeat is due, in press
    /// order. Nothing repeats while the keyboard is disabled.
    pub fn poll(&mut self, now: u64, keyboard: Keyboard) -> Vec<winit::keyboard::KeyCode> {
        self.sync(keyboard);
        let mut due = Vec::new();
        for held in &mut self.held {
            let Some(last) = held.last else {
                held.last = Some(now);
                continue;
            };
            let wait = if held.repeating {
                REPEAT_INTERVAL_MS
            } else {
                REPEAT_DELAY_MS
            };
            if !keyboard.enabled || now.saturating_sub(last) <= wait {
                continue;
            }
            held.last = Some(now);
            held.repeating = true;
            due.push(held.key);
        }
        due
    }
}

/// SPEC-014 §3.29: Shift, Ctrl, Alt, Caps Lock, Num Lock and Scroll Lock
/// (and the Windows keys) are physical keys like any other: they are timed
/// and repeated, and each press or repeat takes one slot of the 32-event
/// keyboard buffer (§3.27). A buffered event is translated to a key code
/// only when it is read, with the modifiers held when it was typed, and a
/// modifier key on its own translates to none: its event is removed and
/// nothing acts, so no window opens or closes and no "any key" test is
/// met. Holding Ctrl never closes the pause window Ctrl+P opened, while P
/// held with Ctrl repeats Ctrl+P like any other key.
pub fn is_modifier(key: winit::keyboard::KeyCode) -> bool {
    use winit::keyboard::KeyCode::*;
    matches!(
        key,
        ShiftLeft
            | ShiftRight
            | ControlLeft
            | ControlRight
            | AltLeft
            | AltRight
            | SuperLeft
            | SuperRight
            | CapsLock
            | NumLock
            | ScrollLock
    )
}

/// The character a key types on the US layout (SPEC-014 §3.10): a letter,
/// upper case with Shift; a number-row digit, or with Shift its symbol;
/// the punctuation keys, plain or shifted; and Space. The keypad and every
/// other key type none.
/// SPEC-024b §6.13's codes of a physical key: the DirectInput scan code (the
/// set-1 make code, with `0x80` added for extended keys) and the Windows
/// virtual-key code.
const KEY_CODES: &[(winit::keyboard::KeyCode, i32, i32)] = {
    use winit::keyboard::KeyCode::*;
    &[
        (Escape, 1, 27),
        (Digit1, 2, 49),
        (Digit2, 3, 50),
        (Digit3, 4, 51),
        (Digit4, 5, 52),
        (Digit5, 6, 53),
        (Digit6, 7, 54),
        (Digit7, 8, 55),
        (Digit8, 9, 56),
        (Digit9, 10, 57),
        (Digit0, 11, 48),
        (Minus, 12, 189),
        (Equal, 13, 187),
        (Backspace, 14, 8),
        (Tab, 15, 9),
        (KeyQ, 16, 81),
        (KeyW, 17, 87),
        (KeyE, 18, 69),
        (KeyR, 19, 82),
        (KeyT, 20, 84),
        (KeyY, 21, 89),
        (KeyU, 22, 85),
        (KeyI, 23, 73),
        (KeyO, 24, 79),
        (KeyP, 25, 80),
        (BracketLeft, 26, 219),
        (BracketRight, 27, 221),
        (Enter, 28, 13),
        (ControlLeft, 29, 162),
        (KeyA, 30, 65),
        (KeyS, 31, 83),
        (KeyD, 32, 68),
        (KeyF, 33, 70),
        (KeyG, 34, 71),
        (KeyH, 35, 72),
        (KeyJ, 36, 74),
        (KeyK, 37, 75),
        (KeyL, 38, 76),
        (Semicolon, 39, 186),
        (Quote, 40, 222),
        (Backquote, 41, 192),
        (ShiftLeft, 42, 160),
        (Backslash, 43, 220),
        (KeyZ, 44, 90),
        (KeyX, 45, 88),
        (KeyC, 46, 67),
        (KeyV, 47, 86),
        (KeyB, 48, 66),
        (KeyN, 49, 78),
        (KeyM, 50, 77),
        (Comma, 51, 188),
        (Period, 52, 190),
        (Slash, 53, 191),
        (ShiftRight, 54, 161),
        (NumpadMultiply, 55, 106),
        (AltLeft, 56, 164),
        (Space, 57, 32),
        (CapsLock, 58, 20),
        (F1, 59, 112),
        (F2, 60, 113),
        (F3, 61, 114),
        (F4, 62, 115),
        (F5, 63, 116),
        (F6, 64, 117),
        (F7, 65, 118),
        (F8, 66, 119),
        (F9, 67, 120),
        (F10, 68, 121),
        (F11, 87, 122),
        (F12, 88, 123),
        (NumpadEnter, 156, 13),
        (ControlRight, 157, 163),
        (NumpadDivide, 181, 111),
        (AltRight, 184, 165),
        (Home, 199, 36),
        (ArrowUp, 200, 38),
        (PageUp, 201, 33),
        (ArrowLeft, 203, 37),
        (ArrowRight, 205, 39),
        (End, 207, 35),
        (ArrowDown, 208, 40),
        (PageDown, 209, 34),
        (Insert, 210, 45),
        (Delete, 211, 46),
        (Pause, 197, 19),
        (ScrollLock, 70, 145),
        (NumLock, 69, 144),
        (PrintScreen, 183, 44),
    ]
};
/// The scan code and virtual-key code of `key`, when it has them.
pub fn key_codes(key: winit::keyboard::KeyCode) -> Option<(i32, i32)> {
    KEY_CODES
        .iter()
        .find(|(known, ..)| *known == key)
        .map(|(_, scan, virtual_key)| (*scan, *virtual_key))
}
/// The physical key of a scan code.
pub fn key_of_scan(scan: i32) -> Option<winit::keyboard::KeyCode> {
    KEY_CODES
        .iter()
        .find(|(_, known, _)| *known == scan)
        .map(|(key, ..)| *key)
}

#[cfg(test)]
mod key_code_tests {
    use super::*;
    use winit::keyboard::KeyCode;

    #[test]
    fn the_spec_024b_key_codes_are_the_published_ones_and_each_scan_is_one_key() {
        assert_eq!(key_codes(KeyCode::KeyA), Some((30, 65)));
        assert_eq!(key_codes(KeyCode::Escape), Some((1, 27)));
        // An extended key adds 0x80 to its make code.
        assert_eq!(key_codes(KeyCode::ArrowUp), Some((0x48 + 0x80, 38)));
        assert_eq!(key_codes(KeyCode::KeyB).unwrap().0, 48);
        assert_eq!(key_of_scan(30), Some(KeyCode::KeyA));
        assert_eq!(key_of_scan(0), None);
        let mut scans: Vec<i32> = KEY_CODES.iter().map(|row| row.1).collect();
        scans.sort_unstable();
        scans.dedup();
        assert_eq!(scans.len(), KEY_CODES.len());
        for (key, scan, _) in KEY_CODES {
            assert_eq!(key_of_scan(*scan), Some(*key));
        }
    }
}

pub fn key_text(key: winit::keyboard::KeyCode, shift: bool) -> Option<u8> {
    use winit::keyboard::KeyCode::{self, *};
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    let pick = |plain: u8, shifted: u8| Some(if shift { shifted } else { plain });
    if let Some(at) = LETTERS.iter().position(|&each| each == key) {
        return pick(
            b"abcdefghijklmnopqrstuvwxyz"[at],
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZ"[at],
        );
    }
    if let Some(at) = DIGITS.iter().position(|&each| each == key) {
        return pick(b"0123456789"[at], b")!@#$%^&*("[at]);
    }
    let (plain, shifted) = match key {
        Minus => (b'-', b'_'),
        Equal => (b'=', b'+'),
        BracketLeft => (b'[', b'{'),
        BracketRight => (b']', b'}'),
        Backquote => (b'`', b'~'),
        Quote => (b'\'', b'"'),
        Period => (b'.', b'>'),
        Comma => (b',', b'<'),
        Slash => (b'/', b'?'),
        Semicolon => (b';', b':'),
        Backslash => (b'\\', b'|'),
        Space => (b' ', b' '),
        _ => return None,
    };
    pick(plain, shifted)
}

/// The digit a number-row or keypad key types, as its character.
pub fn key_digit(key: winit::keyboard::KeyCode) -> Option<u8> {
    use winit::keyboard::KeyCode::*;
    let keypad = [
        Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    ];
    (keypad.iter().position(|&each| each == key))
        .map(|at| b"0123456789"[at])
        .or_else(|| key_text(key, false).filter(u8::is_ascii_digit))
}

/// How a wheel delta is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelUnit {
    Lines,
    Pixels,
}

#[derive(Serialize)]
struct Record<'a> {
    command_id: CommandId,
    #[serde(flatten)]
    command: &'a InputCommand,
}

/// One logged command, as read back for a replay.
#[derive(Debug, Deserialize)]
pub struct LoggedCommand {
    pub command_id: CommandId,
    #[serde(flatten)]
    pub command: InputCommand,
}

/// One JSON object per line, without timestamps or debug-formatted payloads.
/// The caller flushes (the shell once per event-loop pass, P-02).
pub fn write_command(
    mut writer: impl Write,
    ids: &mut SequenceIds,
    command: &InputCommand,
) -> AppResult<()> {
    let record = Record {
        command_id: ids.next_command()?,
        command,
    };
    serde_json::to_writer(&mut writer, &record)?;
    writeln!(writer)?;
    Ok(())
}

/// SPEC-014 §3.18 `mouse_sensitivity` (1.0 through 2.5) for the drawn
/// software cursor. The spec gives no formula; this engine scales the OS
/// pointer's motion by it while the game draws its own cursor, and uses
/// the OS absolute position unchanged whenever the system cursor shows, at
/// sensitivity 1.0, or when the pointer comes back into the window.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct VirtualPointer {
    /// The last OS absolute position.
    os: Option<[f64; 2]>,
    /// The pointer the game uses (surface pixels).
    at: Option<[f64; 2]>,
}
impl VirtualPointer {
    /// The OS pointer moved to `os`. With the software cursor at a
    /// sensitivity above 1.0 the pointer moves by the OS delta times
    /// `scale`, kept inside the `surface`; otherwise it is `os` itself.
    pub fn moved(
        &mut self,
        os: [f64; 2],
        scale: f64,
        software: bool,
        surface: [f64; 2],
    ) -> [f64; 2] {
        let at = match (self.os, self.at) {
            (Some(last), Some(at)) if software && scale > 1.0 => {
                let limit =
                    |axis: usize, value: f64| value.clamp(0.0, (surface[axis] - 1.0).max(0.0));
                [
                    limit(0, at[0] + (os[0] - last[0]) * scale),
                    limit(1, at[1] + (os[1] - last[1]) * scale),
                ]
            }
            _ => os,
        };
        self.os = Some(os);
        self.at = Some(at);
        at
    }
    /// The pointer left the window: the next position re-anchors on the OS.
    pub fn left(&mut self) {
        *self = Self::default();
    }
    /// The OS pointer was moved to the game's pointer (a warp), so both
    /// agree again.
    pub fn anchor(&mut self, point: [f64; 2]) {
        self.os = Some(point);
        self.at = Some(point);
    }
    /// The game's pointer is away from the hidden OS pointer by more than
    /// half a pixel, so the OS pointer should follow it (a warp) before it
    /// can leave the window on its own.
    pub fn drifted(&self) -> Option<[f64; 2]> {
        let (os, at) = (self.os?, self.at?);
        ((os[0] - at[0]).abs() > 0.5 || (os[1] - at[1]).abs() > 0.5).then_some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_sensitivity_scales_software_cursor_motion_only() {
        let surface = [960.0, 640.0];
        let mut pointer = VirtualPointer::default();
        // The first position, and the system cursor, are the OS position.
        assert_eq!(
            pointer.moved([100.0, 100.0], 2.0, true, surface),
            [100.0, 100.0]
        );
        assert_eq!(
            pointer.moved([110.0, 95.0], 2.0, true, surface),
            [120.0, 90.0]
        );
        assert_eq!(pointer.drifted(), Some([120.0, 90.0]));
        pointer.anchor([120.0, 90.0]);
        assert_eq!(pointer.drifted(), None);
        assert_eq!(
            pointer.moved([130.0, 90.0], 2.0, false, surface),
            [130.0, 90.0]
        );
        assert_eq!(
            pointer.moved([140.0, 90.0], 1.0, true, surface),
            [140.0, 90.0]
        );
        // Scaled motion stays inside the surface.
        assert_eq!(
            pointer.moved([600.0, 0.0], 2.5, true, surface),
            [959.0, 0.0]
        );
        // Leaving the window re-anchors on the OS position.
        pointer.left();
        assert_eq!(pointer, VirtualPointer::default());
        assert_eq!(pointer.moved([5.0, 6.0], 2.5, true, surface), [5.0, 6.0]);
    }

    #[test]
    fn input_log_has_stable_ids_and_typed_json_fields() {
        let mut output = Vec::new();
        let mut ids = SequenceIds::default();
        for command in [
            InputCommand::Key {
                physical_key: "KeyA".into(),
                pressed: true,
                repeat: false,
            },
            InputCommand::PointerMoved { x: 10.5, y: 20.0 },
            InputCommand::Quit,
        ] {
            write_command(&mut output, &mut ids, &command).unwrap();
        }
        assert_eq!(
            String::from_utf8(output).unwrap(),
            include_str!("../../../tests/fixtures/input-commands.jsonl")
        );
    }

    #[test]
    fn keys_repeat_after_more_than_500_ms_then_more_than_80_ms() {
        use winit::keyboard::KeyCode;
        let on = Keyboard::default();
        let mut repeat = KeyRepeat::default();
        repeat.press(KeyCode::ArrowUp, on);
        // Frames every 16 ms, the first after the press at 1000: the first
        // repeat comes on the first frame more than 500 ms later (512 ms),
        // the next on the first frame more than 80 ms after it (96 ms).
        let mut fired = Vec::new();
        let mut now = 984;
        while now < 1800 {
            now += 16;
            for key in repeat.poll(now, on) {
                assert_eq!(key, KeyCode::ArrowUp);
                fired.push(now);
            }
        }
        assert_eq!(fired[0], 1512, "500 ms is not yet more than 500");
        assert_eq!(fired[1] - fired[0], 96, "the first frame past 80 ms");
        repeat.release(KeyCode::ArrowUp);
        // Exactly 500 ms does not repeat.
        repeat.press(KeyCode::ArrowLeft, on);
        assert!(repeat.poll(0, on).is_empty());
        assert!(repeat.poll(500, on).is_empty());
        assert_eq!(repeat.poll(501, on), [KeyCode::ArrowLeft]);
        assert!(repeat.poll(581, on).is_empty());
        assert_eq!(repeat.poll(582, on), [KeyCode::ArrowLeft]);
        // Every held key repeats, each on its own clock, in press order.
        repeat.press(KeyCode::KeyA, on);
        assert!(repeat.poll(600, on).is_empty());
        assert_eq!(repeat.poll(663, on), [KeyCode::ArrowLeft]);
        assert_eq!(repeat.poll(1101, on), [KeyCode::ArrowLeft, KeyCode::KeyA]);
        // Releasing another key changes nothing; releasing it stops it.
        repeat.release(KeyCode::KeyA);
        assert_eq!(repeat.poll(1200, on), [KeyCode::ArrowLeft]);
        repeat.release(KeyCode::ArrowLeft);
        assert!(repeat.poll(2000, on).is_empty());
        // Fixture S: Tab held from 0 ms with polls every 41 ms repeats at
        // 533, 615 and 697 ms: window toggles repeat like any key.
        repeat.press(KeyCode::Tab, on);
        let fired: Vec<u64> = (0..18)
            .map(|poll| poll * 41)
            .filter(|now| !repeat.poll(*now, on).is_empty())
            .collect();
        assert_eq!(fired, [533, 615, 697]);
        // No repeat while the keyboard is disabled; the next enabled poll
        // past the interval repeats.
        let off = Keyboard {
            enabled: false,
            ..on
        };
        assert!(repeat.poll(1000, off).is_empty());
        assert_eq!(repeat.poll(1001, on), [KeyCode::Tab]);
        // Clearing the keyboard (a player turn start, a main-menu pass)
        // cancels the repeat until the key is pressed again.
        let cleared = Keyboard { clears: 1, ..on };
        assert!(repeat.poll(3000, cleared).is_empty());
        assert!(repeat.poll(5000, cleared).is_empty());
        repeat.press(KeyCode::Tab, cleared);
        assert!(repeat.poll(5000, cleared).is_empty());
        assert_eq!(repeat.poll(5501, cleared), [KeyCode::Tab]);
        // A clear between a press and the next poll cancels it too.
        repeat.press(KeyCode::Escape, cleared);
        assert!(repeat.poll(6000, Keyboard { clears: 2, ..on }).is_empty());
        assert!(repeat.poll(7000, Keyboard { clears: 2, ..on }).is_empty());
        // Focus loss stops a repeat.
        repeat.press(KeyCode::ArrowDown, on);
        repeat.clear();
        assert!(repeat.poll(9000, on).is_empty());
    }

    #[test]
    fn spec014_modifier_and_lock_keys_repeat_like_any_key() {
        use winit::keyboard::KeyCode;
        let on = Keyboard::default();
        let mut repeat = KeyRepeat::default();
        // Ctrl held from 0 ms with polls every 41 ms repeats as Tab does in
        // Fixture S, and so does a lock key held beside it.
        repeat.press(KeyCode::ControlLeft, on);
        repeat.press(KeyCode::CapsLock, on);
        let fired: Vec<(u64, Vec<KeyCode>)> = (0..18)
            .map(|poll| poll * 41)
            .map(|now| (now, repeat.poll(now, on)))
            .filter(|(_, due)| !due.is_empty())
            .collect();
        let both = vec![KeyCode::ControlLeft, KeyCode::CapsLock];
        assert_eq!(
            fired,
            [(533, both.clone()), (615, both.clone()), (697, both)]
        );
        // They translate to no key code; the keys they modify do.
        for key in [
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
            KeyCode::CapsLock,
            KeyCode::NumLock,
            KeyCode::ScrollLock,
        ] {
            assert!(is_modifier(key), "{key:?}");
        }
        assert!(!is_modifier(KeyCode::KeyP));
        assert!(!is_modifier(KeyCode::Escape));
    }

    #[test]
    fn spec014_keys_type_their_us_layout_characters() {
        use winit::keyboard::KeyCode;
        let text = |key, shift| key_text(key, shift).map(char::from);
        // Letters, with Shift upper case.
        assert_eq!(text(KeyCode::KeyA, false), Some('a'));
        assert_eq!(text(KeyCode::KeyA, true), Some('A'));
        assert_eq!(text(KeyCode::KeyZ, false), Some('z'));
        assert_eq!(text(KeyCode::KeyQ, true), Some('Q'));
        // The number row and its shifted symbols.
        let digits = [
            KeyCode::Digit0,
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        let plain: String = digits.iter().filter_map(|&key| text(key, false)).collect();
        let shifted: String = digits.iter().filter_map(|&key| text(key, true)).collect();
        assert_eq!(plain, "0123456789");
        assert_eq!(shifted, ")!@#$%^&*(");
        // The punctuation keys, plain and shifted, and Space either way.
        for (key, plain, shifted) in [
            (KeyCode::Minus, '-', '_'),
            (KeyCode::Equal, '=', '+'),
            (KeyCode::BracketLeft, '[', '{'),
            (KeyCode::BracketRight, ']', '}'),
            (KeyCode::Backquote, '`', '~'),
            (KeyCode::Quote, '\'', '"'),
            (KeyCode::Period, '.', '>'),
            (KeyCode::Comma, ',', '<'),
            (KeyCode::Slash, '/', '?'),
            (KeyCode::Semicolon, ';', ':'),
            (KeyCode::Backslash, '\\', '|'),
            (KeyCode::Space, ' ', ' '),
        ] {
            assert_eq!(text(key, false), Some(plain), "{key:?}");
            assert_eq!(text(key, true), Some(shifted), "{key:?}");
        }
        // The keypad types no text; its digits are digits all the same.
        assert_eq!(text(KeyCode::Numpad7, false), None);
        assert_eq!(text(KeyCode::NumpadAdd, false), None);
        assert_eq!(key_digit(KeyCode::Numpad7), Some(b'7'));
        assert_eq!(key_digit(KeyCode::Numpad0), Some(b'0'));
        assert_eq!(key_digit(KeyCode::Digit3), Some(b'3'));
        assert_eq!(key_digit(KeyCode::NumpadAdd), None);
        assert_eq!(key_digit(KeyCode::KeyA), None);
        // Keys that are not characters.
        for key in [
            KeyCode::F1,
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Escape,
            KeyCode::Tab,
            KeyCode::Backspace,
            KeyCode::ArrowLeft,
            KeyCode::ShiftLeft,
            KeyCode::IntlBackslash,
        ] {
            assert_eq!(text(key, false), None, "{key:?}");
            assert_eq!(text(key, true), None, "{key:?}");
        }
    }

    #[test]
    fn debug_records_round_trip() {
        let mut output = Vec::new();
        let mut ids = SequenceIds::default();
        let command = InputCommand::Debug {
            command: vault_core::debug::DebugCommand::SetGlobalVar {
                index: 3,
                value: -7,
            },
        };
        write_command(&mut output, &mut ids, &command).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(
            text,
            "{\"command_id\":1,\"kind\":\"debug\",\"command\":{\"op\":\"set_global_var\",\"index\":3,\"value\":-7}}\n"
        );
        let logged: LoggedCommand = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(logged.command, command);
    }

    #[test]
    fn enhanced_records_round_trip_with_the_settings_file_names() {
        let mut output = Vec::new();
        let mut ids = SequenceIds::default();
        let settings = EnhancedSettings {
            viewport: ViewportMode::Fixed,
            default_zoom: 1.25,
            smooth_camera: false,
            roof_peek: RoofPeek::CursorXray,
            ui_scale: Some(2.0),
            navigation_only: false,
            tactical_overlay: None,
            ..EnhancedSettings::default()
        };
        let command = InputCommand::Enhanced {
            settings: settings.into(),
        };
        write_command(&mut output, &mut ids, &command).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(
            text,
            "{\"command_id\":1,\"kind\":\"enhanced\",\"settings\":{\"viewport_mode\":\"fixed_640x480\",\
             \"default_zoom\":1.25,\"smooth_camera\":false,\"roof_peek\":\"cursor_xray\",\"ui_scale\":2.0}}\n"
        );
        let logged: LoggedCommand = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(logged.command, command);
        let InputCommand::Enhanced { settings: record } = logged.command else {
            unreachable!()
        };
        assert_eq!(EnhancedSettings::from(record), settings);
        let auto: LoggedCommand = serde_json::from_str(
            r#"{"command_id":2,"kind":"enhanced","settings":{"viewport_mode":"unlocked_widescreen","default_zoom":1.0,"smooth_camera":true,"roof_peek":"hidden","ui_scale":null}}"#,
        )
        .unwrap();
        let InputCommand::Enhanced { settings: record } = auto.command else {
            panic!("an enhanced record expected");
        };
        assert_eq!(
            EnhancedSettings::from(record),
            EnhancedSettings {
                roof_peek: RoofPeek::Hidden,
                ..EnhancedSettings::default()
            }
        );
        // The touch UI's navigation-only view writes its flag, and only it.
        let navigation = EnhancedSettings {
            navigation_only: true,
            ..EnhancedSettings::default()
        };
        let mut output = Vec::new();
        let command = InputCommand::Enhanced {
            settings: navigation.into(),
        };
        write_command(&mut output, &mut ids, &command).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains(",\"navigation_only\":true}}"), "{text}");
        let logged: LoggedCommand = serde_json::from_str(text.trim()).unwrap();
        let InputCommand::Enhanced { settings: record } = logged.command else {
            unreachable!()
        };
        assert_eq!(EnhancedSettings::from(record), navigation);
    }

    /// `camera_follow` and `camera_recenter_margin` are logged only when
    /// they differ from the legacy `smooth` and the default margin, so a
    /// record without them (every log before them) reads as those.
    #[test]
    fn enhanced_records_carry_the_camera_follow_only_when_not_legacy() {
        let legacy = EnhancedSettings::default();
        assert_eq!(legacy.camera_follow, CameraFollow::Smooth);
        let record = EnhancedRecord::from(legacy);
        assert_eq!(
            (record.camera_follow, record.camera_recenter_margin),
            (None, None)
        );
        let text = serde_json::to_string(&record).unwrap();
        assert!(!text.contains("camera_"), "{text}");
        for (follow, margin, fields) in [
            (CameraFollow::Off, 96, r#","camera_follow":"off"}"#),
            (CameraFollow::Step, 96, r#","camera_follow":"step"}"#),
            (
                CameraFollow::Off,
                0,
                r#","camera_follow":"off","camera_recenter_margin":0}"#,
            ),
            (
                CameraFollow::Smooth,
                1024,
                r#","camera_recenter_margin":1024}"#,
            ),
        ] {
            let settings = EnhancedSettings {
                camera_follow: follow,
                camera_recenter_margin: margin,
                ..legacy
            };
            let text = serde_json::to_string(&EnhancedRecord::from(settings)).unwrap();
            assert!(text.ends_with(fields), "{text}");
            let read: EnhancedRecord = serde_json::from_str(&text).unwrap();
            assert_eq!(EnhancedSettings::from(read), settings);
        }
        // An older record reads as the legacy camera.
        let old: EnhancedRecord = serde_json::from_str(
            r#"{"viewport_mode":"unlocked_widescreen","default_zoom":1.0,"smooth_camera":true,"roof_peek":"vanilla","ui_scale":null}"#,
        )
        .unwrap();
        assert_eq!(EnhancedSettings::from(old), legacy);
        // An unknown mode is a malformed record.
        assert!(
            serde_json::from_str::<EnhancedRecord>(
                r#"{"viewport_mode":"unlocked_widescreen","default_zoom":1.0,"smooth_camera":true,"roof_peek":"vanilla","ui_scale":null,"camera_follow":"follow"}"#,
            )
            .is_err()
        );
    }

    #[test]
    fn touch_ui_records_round_trip() {
        let mut output = Vec::new();
        let mut ids = SequenceIds::default();
        let command = InputCommand::TouchUi { enabled: true };
        write_command(&mut output, &mut ids, &command).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(
            text,
            "{\"command_id\":1,\"kind\":\"touch_ui\",\"enabled\":true}\n"
        );
        let logged: LoggedCommand = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(logged.command, command);
    }

    #[test]
    fn game_speed_records_round_trip() {
        let mut output = Vec::new();
        let mut ids = SequenceIds::default();
        let command = InputCommand::GameSpeed { speed: 1.5 };
        write_command(&mut output, &mut ids, &command).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(
            text,
            "{\"command_id\":1,\"kind\":\"game_speed\",\"speed\":1.5}\n"
        );
        let logged: LoggedCommand = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(logged.command, command);
        let whole: LoggedCommand =
            serde_json::from_str(r#"{"command_id":2,"kind":"game_speed","speed":2}"#).unwrap();
        assert_eq!(whole.command, InputCommand::GameSpeed { speed: 2.0 });
    }

    #[test]
    fn frame_records_read_back() {
        let tick: LoggedCommand =
            serde_json::from_str(r#"{"command_id":9,"kind":"tick","now_ms":1234}"#).unwrap();
        assert_eq!(tick.command, InputCommand::Tick { now_ms: 1234 });
        let mut output = Vec::new();
        let mut ids = SequenceIds::default();
        let surface = InputCommand::Surface {
            width: 1920,
            height: 1280,
        };
        write_command(&mut output, &mut ids, &surface).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "{\"command_id\":1,\"kind\":\"surface\",\"width\":1920,\"height\":1280}\n"
        );
    }

    #[test]
    fn logged_commands_read_back_with_their_ids() {
        let log = include_str!("../../../tests/fixtures/input-commands.jsonl");
        let commands: Vec<LoggedCommand> = log
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(commands.len(), 3);
        assert_eq!(commands[1].command_id.get(), 2);
        assert_eq!(
            commands[1].command,
            InputCommand::PointerMoved { x: 10.5, y: 20.0 }
        );
        let wheel: LoggedCommand = serde_json::from_str(
            r#"{"command_id":4,"kind":"wheel","x":0.0,"y":-1.0,"unit":"lines"}"#,
        )
        .unwrap();
        assert_eq!(
            wheel.command,
            InputCommand::Wheel {
                x: 0.0,
                y: -1.0,
                unit: WheelUnit::Lines
            }
        );
    }
}
