//! SPEC-010 §3.8-3.11 and §3.13: sound-effect name builders, the effect
//! lookup and alias chain, speech file paths, distance-based relative
//! volume, and every sound's level with its master-volume device
//! attenuation.
//! Builders return names without a directory or extension.
use crate::fid::critter_suffix;

/// Weapon effect types 0-4 and their letters.
pub mod effect {
    pub const READY: u8 = 0;
    pub const ATTACK: u8 = 1;
    pub const OUT_OF_AMMO: u8 = 2;
    pub const FLIGHT: u8 = 3;
    pub const HIT: u8 = 4;
}
const EFFECT_LETTERS: [u8; 5] = *b"RAOFH";
/// Open/close actions 0-4: open, close, lock, unlock, use.
const ACTION_LETTERS: [u8; 5] = *b"OCLNU";

/// Uppercase ASCII `a`-`z`; a zero byte (from a zero sound byte) ends the
/// name at that point.
fn finish(mut name: Vec<u8>) -> Vec<u8> {
    if let Some(end) = name.iter().position(|byte| *byte == 0) {
        name.truncate(end);
    }
    name.make_ascii_uppercase();
    name
}

/// Character effect: the unaliased art-list stem, then the SPEC-007 suffix
/// for the animation (animation 38 takes its weapon code from `extra`),
/// with the first suffix letter overridden for falls with extra 2 (`y`) or
/// 3 (`z`) and for punch/kick contact (extra 4, `z`). `None` when the
/// suffix rule fails.
pub fn character_name(stem: &[u8], animation: u8, art_weapon: u8, extra: u8) -> Option<Vec<u8>> {
    let weapon = if animation == 38 { extra } else { art_weapon };
    let mut suffix = critter_suffix(animation, weapon).ok()?;
    match (animation, extra) {
        (20 | 21, 2) => suffix[0] = b'y',
        (20 | 21, 3) | (16 | 17, 4) => suffix[0] = b'z',
        _ => {}
    }
    Some(finish([stem, &suffix].concat()))
}

/// What a hit sound knows about its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    None,
    /// An item, scenery, or wall with its prototype material.
    Material(i32),
    /// Any other target category (critters included): no material.
    Other,
}
/// The material letter: `X` unless the effect is a hit on a target with a
/// weapon damage type other than plasma, EMP, or explosion; then glass,
/// metal, plastic `M`, wood `W`, dirt, stone, cement `S`, else `F`.
pub fn material_letter(effect: u8, target: Target, damage_type: i32) -> u8 {
    if effect != effect::HIT || target == Target::None || matches!(damage_type, 3 | 5 | 6) {
        return b'X';
    }
    match target {
        Target::Material(0..=2) => b'M',
        Target::Material(3) => b'W',
        Target::Material(4..=6) => b'S',
        _ => b'F',
    }
}
/// Weapon effect: `W`, the effect letter, the weapon sound byte (zero ends
/// the name), the variant digit (`1` for R and O; otherwise `1` for hit
/// modes 0, 2, 4 and `2` for the rest, kick included), the material letter,
/// `XX`, `1`. Effect types outside 0-4 have no name.
pub fn weapon_name(effect: u8, sound: u8, hit_mode: u8, material: u8) -> Option<Vec<u8>> {
    let letter = *EFFECT_LETTERS.get(usize::from(effect))?;
    let variant =
        if matches!(effect, effect::READY | effect::OUT_OF_AMMO) || matches!(hit_mode, 0 | 2 | 4) {
            b'1'
        } else {
            b'2'
        };
    Some(finish(vec![
        b'W', letter, sound, variant, material, b'X', b'X', b'1',
    ]))
}

/// The object an open/close name is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// A scenery object's sound byte, or `None` when its prototype cannot
    /// be loaded (which gives `A`).
    Scenery(Option<u8>),
    /// Any other object, treated as an item, with its item sound byte.
    Item(u8),
}
/// `S` action `DOORS` sound byte for scenery; `I` action `CNTNR` sound byte
/// otherwise (a zero byte gives the 7-character name). Actions outside 0-4
/// have no name.
pub fn open_name(object: Opened, action: u8) -> Option<Vec<u8>> {
    let action = *ACTION_LETTERS.get(usize::from(action))?;
    Some(match object {
        Opened::Scenery(sound) => finish(
            [
                &[b'S', action],
                b"DOORS".as_slice(),
                &[sound.unwrap_or(b'A')],
            ]
            .concat(),
        ),
        Opened::Item(sound) => finish([&[b'I', action], b"CNTNR".as_slice(), &[sound]].concat()),
    })
}

/// `base` right-justified with spaces to at least `width` (never truncated).
fn justified(base: &[u8], width: usize) -> Vec<u8> {
    let mut text = vec![b' '; width.saturating_sub(base.len())];
    text.extend_from_slice(base);
    text
}
/// Ambient: `A`, base padded to 6, `1`.
pub fn ambient_name(base: &[u8]) -> Vec<u8> {
    finish([b"A".as_slice(), &justified(base, 6), b"1"].concat())
}
/// Interface and item: `N`, base padded to 6, `1`.
pub fn interface_name(base: &[u8]) -> Vec<u8> {
    finish([b"N".as_slice(), &justified(base, 6), b"1"].concat())
}
/// Scenery: `S`, `P` for selector 1 (passive) or `A`, the action letter,
/// base padded to 4, `1`. Actions outside 0-4 have no name.
pub fn scenery_name(selector: i32, action: u8, base: &[u8]) -> Option<Vec<u8>> {
    let mode = if selector == 1 { b'P' } else { b'A' };
    let action = *ACTION_LETTERS.get(usize::from(action))?;
    Some(finish(
        [&[b'S', mode, action], justified(base, 4).as_slice(), b"1"].concat(),
    ))
}

/// An owning object supplied by an animation-registered effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub critter: bool,
    /// Gender stat 1.
    pub female: bool,
}
/// The stems tried, in order, and the first that exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    pub attempts: Vec<Vec<u8>>,
    pub resolved: Option<Vec<u8>>,
}
/// The VFS path of an effect stem.
pub fn effect_path(stem: &[u8]) -> String {
    format!("sound/sfx/{}.ACM", String::from_utf8_lossy(stem))
}
/// "From character 7 on" (empty for a shorter name).
fn tail(name: &[u8]) -> &[u8] {
    name.get(6..).unwrap_or(&[])
}
/// §3.9 lookup: the name itself; for a critter owner and a name starting
/// with `H` or `N`, `H` + gender letter + `XXXX` + tail (an `A` becomes `F`
/// or `M` by gender), then `HMXXXX` + tail after a female attempt; then,
/// for names starting exactly with `MALIEU` or `MAMTN2`, `MAMTNT` + tail.
/// `exists` receives each stem (matched case-insensitively by the caller).
pub fn lookup(name: &[u8], owner: Option<Owner>, mut exists: impl FnMut(&[u8]) -> bool) -> Lookup {
    let mut attempts = vec![name.to_vec()];
    if owner.is_some_and(|owner| owner.critter) && matches!(name.first(), Some(b'H' | b'N')) {
        let female = owner.is_some_and(|owner| owner.female);
        let gender = match name.get(1).copied() {
            Some(b'A') => {
                if female {
                    b'F'
                } else {
                    b'M'
                }
            }
            Some(other) => other,
            None => 0,
        };
        attempts.push([&[b'H', gender], b"XXXX".as_slice(), tail(name)].concat());
        if gender == b'F' {
            attempts.push([b"HMXXXX".as_slice(), tail(name)].concat());
        }
    }
    if name.starts_with(b"MALIEU") || name.starts_with(b"MAMTN2") {
        attempts.push([b"MAMTNT".as_slice(), tail(name)].concat());
    }
    let mut tried = Vec::new();
    for attempt in attempts {
        let found = exists(&attempt);
        tried.push(attempt);
        if found {
            let resolved = tried.last().cloned();
            return Lookup {
                attempts: tried,
                resolved,
            };
        }
    }
    Lookup {
        attempts: tried,
        resolved: None,
    }
}

/// §3.10 speech stem: the sound field up to its first `.`, then at most 8
/// characters.
pub fn speech_stem(sound: &[u8]) -> &[u8] {
    let stem = &sound[..sound.iter().position(|b| *b == b'.').unwrap_or(sound.len())];
    &stem[..stem.len().min(8)]
}
/// Dialogue speech: `sound/speech/<head stem>/<stem>.ACM`. A head stem with
/// a dot is rejected (the reference would cut only the lip-file path).
pub fn speech_path(head: &[u8], sound: &[u8]) -> Option<String> {
    if head.contains(&b'.') {
        return None;
    }
    Some(format!(
        "sound/speech/{}/{}.ACM",
        String::from_utf8_lossy(head),
        String::from_utf8_lossy(speech_stem(sound))
    ))
}
/// Narration plays `sound/speech/<relative name>.ACM`.
pub fn narration_path(name: &[u8]) -> String {
    format!(
        "sound/speech/{}.ACM",
        String::from_utf8_lossy(name).replace('\\', "/")
    )
}

/// The codec of an audio file a request reads (owner brief
/// `docs/ogg-audio-streaming.md` section 3.1; MP3, SPEC-010 Revision 4
/// section 8.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Acm,
    Ogg,
    Mp3,
}

/// The file that serves an audio request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFile {
    /// The path read: the request's own, or its same-stem `.ogg` or `.mp3`.
    pub path: String,
    pub codec: AudioCodec,
    pub bytes: Vec<u8>,
    /// The mod layer that served it; `None` for the base data.
    pub layer: Option<String>,
}

/// `path` without a final `.<extension>` matched without ASCII case, or
/// `None` when it does not end so.
fn strip_extension<'a>(path: &'a str, extension: &str) -> Option<&'a str> {
    let split = path.len().checked_sub(extension.len())?;
    let (stem, tail) = (path.get(..split)?, path.get(split..)?);
    tail.eq_ignore_ascii_case(extension).then_some(stem)
}

/// The same-stem Ogg of an `.acm` path (`.ogg` in the case of the
/// extension it replaces), or `None` when `path` does not end `.acm`.
pub fn ogg_companion(path: &str) -> Option<String> {
    companion(path, ".ogg")
}

/// SPEC-010 Revision 4 section 8.5: the same-stem MP3 of an `.acm` path
/// (`.mp3` in the case of the extension it replaces), or `None` when
/// `path` does not end `.acm`.
pub fn mp3_companion(path: &str) -> Option<String> {
    companion(path, ".mp3")
}

/// `path` with its `.acm` extension replaced by `extension` (lower case),
/// upper-cased when the request's extension is `.ACM`.
fn companion(path: &str, extension: &str) -> Option<String> {
    let stem = strip_extension(path, ".acm")?;
    let upper = path.ends_with(".ACM");
    let extension = if upper {
        extension.to_ascii_uppercase()
    } else {
        extension.to_owned()
    };
    Some(format!("{stem}{extension}"))
}

/// The codec a path names directly: `.ogg` or `.mp3` (without case).
pub fn named_codec(path: &str) -> Option<AudioCodec> {
    if strip_extension(path, ".ogg").is_some() {
        Some(AudioCodec::Ogg)
    } else if strip_extension(path, ".mp3").is_some() {
        Some(AudioCodec::Mp3)
    } else {
        None
    }
}

/// Owner brief section 3.1, the lookup every audio request makes, with
/// SPEC-010 Revision 4 section 8.5's MP3.
///
/// - A path ending `.acm`: the mod layers from the highest down; in each the
///   `.acm` wins, then its same-stem `.ogg`, then its same-stem `.mp3`; the
///   first layer holding any of them serves it. With none in any layer, the
///   path is read exactly as before (the base data is never searched for
///   `.ogg` or `.mp3`).
/// - A path ending `.ogg` or `.mp3` is read as named, from the layers only.
/// - Any other path is read as before, as ACM.
///
/// Case folds as every `VfsPath` does. A layer's read failure other than an
/// absent file is reported, never answered from a lower layer.
pub fn read_audio(
    vfs: &dyn crate::Vfs,
    path: &str,
    max_bytes: usize,
) -> Result<AudioFile, crate::VfsError> {
    let serve = |path: String, codec, (bytes, layer)| AudioFile {
        path,
        codec,
        bytes,
        layer,
    };
    if let (Some(ogg), Some(mp3)) = (ogg_companion(path), mp3_companion(path)) {
        match vfs.read_first_in_layers(&[path, &ogg, &mp3], max_bytes) {
            Some(Ok((0, bytes, layer))) => {
                return Ok(serve(
                    path.to_owned(),
                    AudioCodec::Acm,
                    (bytes, Some(layer)),
                ));
            }
            Some(Ok((1, bytes, layer))) => {
                return Ok(serve(ogg, AudioCodec::Ogg, (bytes, Some(layer))));
            }
            Some(Ok((_, bytes, layer))) => {
                return Ok(serve(mp3, AudioCodec::Mp3, (bytes, Some(layer))));
            }
            Some(Err(error)) => return Err(error),
            None => {}
        }
    } else if let Some(codec) = named_codec(path) {
        return match vfs.read_first_in_layers(&[path], max_bytes) {
            Some(found) => {
                found.map(|(_, bytes, layer)| serve(path.to_owned(), codec, (bytes, Some(layer))))
            }
            None => Err(crate::VfsError::NotFound(crate::VfsPath::new(path)?)),
        };
    }
    let found = vfs.read_with_layer(path, max_bytes)?;
    Ok(serve(path.to_owned(), AudioCodec::Acm, found))
}

/// Whether some mod layer holds the same-stem `.ogg` of the `.acm` path
/// `path`.
pub fn layer_ogg(vfs: &dyn crate::Vfs, path: &str) -> bool {
    ogg_companion(path).is_some_and(|ogg| vfs.layers_hold(&ogg))
}

/// Whether some mod layer holds the same-stem `.ogg` or `.mp3` of the
/// `.acm` path `path`: with the file test the caller already makes for the
/// `.acm`, this answers whether a §3.9 alias-chain stem exists under the
/// owner brief's section 3.1 and SPEC-010 Revision 4 section 8.5.
pub fn layer_companion(vfs: &dyn crate::Vfs, path: &str) -> bool {
    layer_ogg(vfs, path) || mp3_companion(path).is_some_and(|mp3| vfs.layers_hold(&mp3))
}

/// SPEC-010 Revision 3 §7.2: why a mod sound name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModNameError {
    Empty,
    Absolute,
    /// An empty, `.` or `..` path segment.
    Segment,
    Backslash,
    /// A byte outside `[A-Za-z0-9_./-]`.
    Character(u8),
}
impl std::fmt::Display for ModNameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => formatter.write_str("the name is empty"),
            Self::Absolute => formatter.write_str("the name is absolute"),
            Self::Segment => formatter.write_str("the name has an empty, . or .. segment"),
            Self::Backslash => formatter.write_str("the name has a backslash"),
            Self::Character(byte) => write!(formatter, "the name has byte {byte:#04x}"),
        }
    }
}
/// SPEC-010 Revision 3 §7.2: check a mod sound name. Bytes are
/// `[A-Za-z0-9_./-]`; `/` separates subfolders; no segment is empty, `.`
/// or `..`; the name does not start with `/`.
pub fn check_mod_name(name: &[u8]) -> Result<(), ModNameError> {
    if name.is_empty() {
        return Err(ModNameError::Empty);
    }
    if name[0] == b'/' {
        return Err(ModNameError::Absolute);
    }
    if let Some(byte) = name
        .iter()
        .copied()
        .find(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'/' | b'-')))
    {
        return Err(if byte == b'\\' {
            ModNameError::Backslash
        } else {
            ModNameError::Character(byte)
        });
    }
    if name
        .split(|byte| *byte == b'/')
        .any(|segment| matches!(segment, b"" | b"." | b".."))
    {
        return Err(ModNameError::Segment);
    }
    Ok(())
}
/// `name` with `.acm` appended unless it already ends `.acm`, `.ogg` or
/// `.mp3` (without case), under `directory`.
fn mod_audio_path(directory: &str, name: &[u8]) -> Result<String, ModNameError> {
    check_mod_name(name)?;
    let name = String::from_utf8_lossy(name);
    let named = strip_extension(&name, ".acm").is_some() || named_codec(&name).is_some();
    Ok(if named {
        format!("{directory}/{name}")
    } else {
        format!("{directory}/{name}.acm")
    })
}
/// SPEC-010 Revision 3 §7.2: the speech path of a mod sound name,
/// `sound/speech/<name>` with `.acm` appended unless the name already ends
/// `.acm` or `.ogg` (or, Revision 4 §8.5, `.mp3`).
pub fn mod_speech_path(name: &[u8]) -> Result<String, ModNameError> {
    mod_audio_path("sound/speech", name)
}
/// SPEC-010 Revision 3 §7.4: an effect name that ends `.ogg` names the
/// file `sound/sfx/<name>` itself (read from the layers only); `None` for
/// any other name, which takes the §3.9 lookup.
pub fn mod_ogg_effect_path(name: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(name).ok()?;
    strip_extension(text, ".ogg").map(|_| format!("sound/sfx/{text}"))
}
/// SPEC-010 Revision 4 §8.5: an effect name that ends `.ogg` or `.mp3`
/// names the file `sound/sfx/<name>` itself (read from the layers only);
/// `None` for any other name, which takes the §3.9 lookup.
pub fn mod_named_effect_path(name: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(name).ok()?;
    named_codec(text).map(|_| format!("sound/sfx/{text}"))
}
/// SPEC-010 Revision 3 §7.2: whether a mod layer serves the audio path
/// `path` under §6.13 rules 1 and 3 — an `.ogg` (or, Revision 4 §8.5,
/// `.mp3`) path as named, any other path or its same-stem `.ogg` or `.mp3`
/// — never counting the base data.
pub fn layers_hold_audio(vfs: &dyn crate::Vfs, path: &str) -> bool {
    vfs.layers_hold(path) || layer_companion(vfs, path)
}

pub const FULL_VOLUME: i32 = 32767;
pub const FAR_VOLUME: i32 = 10922;
/// §3.11 relative volume: full on screen or within Perception, then
/// linearly falling to `2P`, else 10922 (no division for `P = 0`).
pub fn relative_volume(on_screen: bool, distance: i32, perception: i32) -> i32 {
    if on_screen || distance <= perception {
        FULL_VOLUME
    } else if distance < perception.saturating_mul(2) {
        let fall = 21844 * i64::from(distance - perception) / i64::from(perception);
        FULL_VOLUME - fall as i32
    } else {
        FAR_VOLUME
    }
}
/// The applied effect volume `floor(V x S / 32767)`.
pub fn applied_volume(relative: i32, setting: i32) -> i32 {
    (i64::from(relative) * i64::from(setting) / i64::from(FULL_VOLUME)) as i32
}
/// §3.11 the hex distance an effect's volume uses: the plain hex distance
/// (no elevation condition), minus 1 for each of the two objects that is
/// multi-hex, not below 0.
pub fn effect_distance(distance: i32, multihex: [bool; 2]) -> i32 {
    (distance - multihex.map(i32::from).iter().sum::<i32>()).max(0)
}

/// §3.13 level of a library sound started by `soundplay` (`0x8098`): full,
/// changed by no opcode; only master volume scales it.
pub const LIBRARY_LEVEL: i32 = FULL_VOLUME;
/// §3.13 silence, in hundredths of a decibel.
pub const SILENT_ATTENUATION: i32 = -10000;
/// §3.13 level of talking-head speech and narration:
/// `trunc(0.69 x speech_volume)`, a double-precision product (so 300 gives
/// 206, one below `floor(69 x 300 / 100)`).
pub fn speech_level(speech_volume: i32) -> i32 {
    (f64::from(speech_volume.clamp(0, FULL_VOLUME)) * 0.69) as i32
}
/// §3.13 level of background music, and SPEC-012 §3.8's movie level while
/// music is on: `trunc(0.94 x music_volume)` in double precision.
pub fn music_level(music_volume: i32) -> i32 {
    (f64::from(music_volume.clamp(0, FULL_VOLUME)) * 0.94) as i32
}
/// §3.13 step 1: the level scaled by master volume,
/// `floor(master_volume x L / 32767)`, capped at 32767.
pub fn device_volume(master_volume: i32, level: i32) -> i32 {
    let scaled = i64::from(master_volume.max(0)) * i64::from(level.max(0)) / i64::from(FULL_VOLUME);
    scaled.min(i64::from(FULL_VOLUME)) as i32
}
/// §3.13 steps 2-3: the attenuation of a scaled volume v, in hundredths of
/// a decibel. v = 0 gives -10000; otherwise `-1000 x log2(32767 / v)` in
/// double precision, clamped to -10000..0 and truncated toward zero. Any v
/// of 31 or less is silent.
pub fn attenuation(volume: i32) -> i32 {
    if volume <= 0 {
        return SILENT_ATTENUATION;
    }
    let decibels = -1000.0 * (f64::from(FULL_VOLUME) / f64::from(volume)).log2();
    decibels.clamp(f64::from(SILENT_ATTENUATION), 0.0) as i32
}
/// §3.13 the attenuation of a sound at `level` under `master_volume`.
pub fn device_attenuation(master_volume: i32, level: i32) -> i32 {
    attenuation(device_volume(master_volume, level))
}
/// §3.13 the output amplitude factor `10^(A / 2000)` of an attenuation A.
pub fn attenuation_gain(attenuation: i32) -> f32 {
    10_f32.powf(attenuation as f32 / 2000.0)
}
