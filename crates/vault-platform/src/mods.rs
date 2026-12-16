//! Mod layers' `vault-mod.toml` manifests on the desktop: which enabled
//! folder layers carry one, applying their `[enhanced]` settings to a
//! launch, and where the F9 overlay exports the current setup as a mod.
//! Engine extension, not part of any specification.
use crate::config::{self, Config, ModList, Preset};
use crate::enhanced::{EnhancedSettings, ViewportMode};
use crate::storage::{self, FsStorage, Namespace, StorageBackend, StorageOp};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use vault_core::{
    host_mods::{ModSession, ScriptedMod, script_value},
    mod_export::Setup,
    sfall::SfallValue,
};
use vault_formats::{
    EnhancedOverrides, LayerEntry, LoadOrderPolicy, ModManifest, Vfs,
    mod_manifest::{self, MANIFEST, ModSetting},
};

/// The folder a load-order entry mounts, resolved against `directory` as
/// the mount would resolve it: `None` for an archive-only entry, or a path
/// the `policy` refuses (the mount reports that).
pub fn layer_dir(directory: &Path, entry: &LayerEntry, policy: LoadOrderPolicy) -> Option<PathBuf> {
    let path = entry.path.as_deref()?;
    if path.trim().is_empty() || path.to_ascii_lowercase().ends_with(".dat") {
        return None;
    }
    let rooted = Path::new(path).is_absolute()
        || path.starts_with(['/', '\\'])
        || path.as_bytes().get(1) == Some(&b':');
    let traversal = path.split(['/', '\\']).any(|part| part == "..");
    if (rooted || traversal) && !policy.allow_outside {
        return None;
    }
    Some(directory.join(path))
}

/// A `load_order.toml` as read: the folder its relative paths are relative
/// to, and how far they may reach.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadOrder {
    pub directory: PathBuf,
    pub entries: Vec<LayerEntry>,
    pub policy: LoadOrderPolicy,
}

/// The policy of a load order in `directory`, with `user_root` the per-user
/// settings folder. A load order in a game or mod folder stays inside it, so a
/// downloaded one cannot reach out. The per-user folder holds no game or mod,
/// and only the player writes there, so its load order names layers anywhere,
/// as the settings' own path list does.
pub fn load_order_policy(directory: &Path, user_root: Option<&Path>) -> LoadOrderPolicy {
    LoadOrderPolicy {
        allow_outside: user_root == Some(directory),
    }
}

/// The one reader of a `load_order.toml`, through the `config` namespace
/// (SPEC-023 §3.10 rule 1). A file that is missing, unreadable or malformed
/// is an error naming it.
pub fn read_load_order(file: &Path) -> Result<LoadOrder, String> {
    let text = storage::read_config_file(file)?
        .ok_or_else(|| format!("{}: file not found", file.display()))?;
    let entries = vault_formats::parse_load_order(&text)
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let directory = match file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let root = storage::user_config_root();
    let policy = load_order_policy(&directory, root.as_deref());
    Ok(LoadOrder {
        directory,
        entries,
        policy,
    })
}

/// The enabled folder layers of `mod_list`, lowest first.
pub fn enabled_layer_dirs(mod_list: &ModList) -> Result<Vec<PathBuf>, String> {
    Ok(match mod_list {
        ModList::Paths(paths) => paths
            .iter()
            .filter(|path| {
                !path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".dat")
            })
            .cloned()
            .collect(),
        ModList::File(file) => {
            let order = read_load_order(file)?;
            order
                .entries
                .iter()
                .filter(|entry| entry.enabled)
                .filter_map(|entry| layer_dir(&order.directory, entry, order.policy))
                .collect()
        }
    })
}

/// The manifest at the root of layer folder `dir`, if it has one. A
/// malformed one, or a link in its place, is an error naming the folder.
pub fn read_manifest(dir: &Path) -> Result<Option<ModManifest>, String> {
    Ok(read_manifest_bytes(dir)?.map(|(manifest, _)| manifest))
}

/// [`read_manifest`], with the file's bytes (SPEC-024a §2.3 hashes them).
fn read_manifest_bytes(dir: &Path) -> Result<Option<(ModManifest, Vec<u8>)>, String> {
    let path = dir.join(MANIFEST);
    // A folder in its place is no entry, but it is no manifest either.
    if path.is_dir() {
        return Err(format!("{}: not a regular file", path.display()));
    }
    let bytes = FsStorage::mods_at(dir)
        .read(Namespace::Mods, MANIFEST)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    let text =
        String::from_utf8(bytes.clone()).map_err(|error| format!("{}: {error}", path.display()))?;
    ModManifest::parse(&text)
        .map(|manifest| Some((manifest, bytes)))
        .map_err(|error| format!("{}: {error}", dir.display()))
}

/// One enabled layer with a manifest.
pub struct ManifestLayer {
    dir: PathBuf,
    manifest: ModManifest,
    bytes: Vec<u8>,
}

/// The manifests of the enabled `dirs`, lowest first, under SPEC-024a §2.2's
/// rules that reach past one manifest: each script is in its own layer's
/// `scripts/`, and two layers share no `id` and no script. The extended-art
/// rows (`docs/extended-art-namespaces.md` §4 items 1, 3, 4 and 5) follow
/// the same rules: each `[[art]]` file is in its layer's
/// `art/<category>/`, each `[[protos]]` file in its `proto/<category>/`,
/// each `[[tile_remap]]` map and sidecar in the layer, and two layers
/// share no (category, index) and no remapped map. The error names the
/// folder, and both folders for a conflict.
pub fn manifest_layers(dirs: &[PathBuf]) -> Result<Vec<ManifestLayer>, String> {
    let mut layers: Vec<ManifestLayer> = Vec::new();
    for dir in dirs {
        let Some((manifest, bytes)) = read_manifest_bytes(dir)? else {
            continue;
        };
        let scripts = script_files(&manifest);
        let held = layer_files(&manifest);
        for path in scripts
            .iter()
            .map(|file| format!("scripts/{file}"))
            .chain(held)
        {
            if crate::launcher::validate::find_loose(dir, &path).is_none() {
                return Err(format!("{}: {path} is not in this layer", dir.display()));
            }
        }
        for other in &layers {
            if let (Some(id), Some(theirs)) = (&manifest.id, &other.manifest.id)
                && id == theirs
            {
                return Err(format!(
                    "{} and {} both have id \"{id}\"",
                    other.dir.display(),
                    dir.display()
                ));
            }
            let named = script_files(&other.manifest);
            if let Some(file) = scripts.iter().find(|file| named.contains(*file)) {
                return Err(format!(
                    "{} and {} both name {file}",
                    other.dir.display(),
                    dir.display()
                ));
            }
            let theirs = registered_rows(&other.manifest);
            if let Some(row) = registered_rows(&manifest)
                .into_iter()
                .find(|row| theirs.contains(row))
            {
                return Err(format!(
                    "{} and {} both register {row}",
                    other.dir.display(),
                    dir.display()
                ));
            }
        }
        layers.push(ManifestLayer {
            dir: dir.clone(),
            manifest,
            bytes,
        });
    }
    Ok(layers)
}

/// The layer files `manifest`'s extended-art rows name, as layer paths:
/// each `[[art]]` file under `art/<category>/`, each `[[protos]]` file
/// under `proto/<category>/`, each `[[tile_remap]]` map under `maps/`
/// and its sidecar, and (SPEC-024a §2.6.3 item 3) each `[[readers]]` file.
fn layer_files(manifest: &ModManifest) -> Vec<String> {
    let art = manifest.art.iter().map(|row| {
        let directory = vault_formats::fid::ART_DIRECTORIES
            .get(usize::from(row.category))
            .copied()
            .unwrap_or("?");
        format!("art/{directory}/{}", row.file)
    });
    let protos = manifest.protos.iter().map(|row| {
        let directory = mod_manifest::PROTO_CATEGORIES
            .get(usize::from(row.category))
            .copied()
            .unwrap_or("?");
        format!("proto/{directory}/{}", row.file)
    });
    let remaps = manifest
        .tile_remaps
        .iter()
        .flat_map(|row| [format!("maps/{}", row.map), row.file.clone()]);
    let readers = manifest.readers.iter().map(|row| row.file.clone());
    art.chain(protos).chain(remaps).chain(readers).collect()
}

/// What `manifest`'s extended-art rows register, as a conflict names it:
/// each art row and prototype entry by category and index, each remapped
/// map, and (SPEC-024a §2.6.3 item 2) each reader id.
fn registered_rows(manifest: &ModManifest) -> Vec<String> {
    let art = manifest.art.iter().map(|row| {
        let directory = vault_formats::fid::ART_DIRECTORIES
            .get(usize::from(row.category))
            .copied()
            .unwrap_or("?");
        format!("{directory} art row {}", row.index)
    });
    let protos = manifest.protos.iter().map(|row| {
        let directory = mod_manifest::PROTO_CATEGORIES
            .get(usize::from(row.category))
            .copied()
            .unwrap_or("?");
        format!("{directory} prototype {}", row.index)
    });
    let remaps = manifest
        .tile_remaps
        .iter()
        .map(|row| format!("a tile remap of map {}", row.map.to_ascii_lowercase()));
    let readers = manifest
        .readers
        .iter()
        .map(|row| format!("reader \"{}\"", row.id));
    art.chain(protos).chain(remaps).chain(readers).collect()
}

/// The scripts `manifest`'s rows name, lowercased.
fn script_files(manifest: &ModManifest) -> Vec<String> {
    let globals = manifest.global_scripts.iter().map(|row| row.file.clone());
    let hooks = manifest.hooks.iter().map(|row| row.file.clone());
    let mut files: Vec<String> = globals.chain(hooks).collect();
    files.sort_unstable();
    files.dedup();
    files
}

/// A script's value as a setting, for storage.
fn stored_value(value: &SfallValue) -> ModSetting {
    match value {
        SfallValue::Int(value) => ModSetting::Int(*value),
        SfallValue::Float(bits) => ModSetting::Float(f32::from_bits(*bits)),
        SfallValue::Text(text) => ModSetting::Text(String::from_utf8_lossy(text).into_owned()),
    }
}

/// SPEC-024a §2.3's text of a setting: `i:` and decimal, `f:` and the
/// binary32 bits, or `s:` and the text.
pub fn record_value(value: &SfallValue) -> String {
    match value {
        SfallValue::Int(value) => format!("i:{value}"),
        SfallValue::Float(bits) => format!("f:{bits:08X}"),
        SfallValue::Text(text) => format!("s:{}", String::from_utf8_lossy(text)),
    }
}

/// [`record_value`] read back.
pub fn parse_record_value(text: &str) -> Option<SfallValue> {
    let (kind, value) = text.split_once(':')?;
    match kind {
        "i" => value.parse().ok().map(SfallValue::Int),
        "f" => u32::from_str_radix(value, 16)
            .ok()
            .map(|bits| SfallValue::float(f32::from_bits(bits))),
        "s" => Some(SfallValue::text(value.as_bytes())),
        _ => None,
    }
}

/// The `config` key of mod `id`'s changed settings (SPEC-024a §7.4).
fn settings_key(id: &str) -> String {
    format!("mod-settings-{id}.toml")
}

/// The stored settings of a mod over its manifest's: a key the manifest does
/// not declare, or a value of the wrong type, is dropped with a diagnostic.
fn apply_stored(session: &ModSession, index: usize, storage: &dyn StorageBackend) {
    let id = &session.mods()[index].id;
    let key = settings_key(id);
    let text = match storage.read(Namespace::Config, &key) {
        Ok(Some(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
        Ok(None) => return,
        Err(error) => {
            session.note(format!("{key}: {error}"));
            return;
        }
    };
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let restored = line.split_once('=').is_some_and(|(name, value)| {
            ModSetting::parse(value)
                .is_ok_and(|setting| session.restore(index, name.trim(), script_value(&setting)))
        });
        if !restored {
            session.note(format!("{key}: dropped {line:?}"));
        }
    }
}

/// The session's scripted mods, when any enabled layer of `dirs` is scripted
/// (SPEC-024a §2.1). Settings start from `storage`; a replay passes none, and
/// `commits` is off, because it takes them from its log and writes nothing.
pub fn mod_session(
    dirs: &[PathBuf],
    storage: Option<&dyn StorageBackend>,
    commits: bool,
) -> Result<Option<Arc<ModSession>>, String> {
    let mods: Vec<ScriptedMod> = manifest_layers(dirs)?
        .iter()
        .filter(|layer| layer.manifest.scripted())
        .map(scripted_mod)
        .collect();
    if mods.is_empty() {
        return Ok(None);
    }
    let session = ModSession::new(mods, commits);
    if let Some(storage) = storage {
        for index in 0..session.mods().len() {
            apply_stored(&session, index, storage);
        }
    }
    Ok(Some(Arc::new(session)))
}

fn scripted_mod(layer: &ManifestLayer) -> ScriptedMod {
    ScriptedMod::from_manifest(&layer.manifest, &layer.bytes)
}

/// The batch of SPEC-024a §7.4's commit: each changed mod's file, holding
/// the keys that differ from its manifest, or no file when none does.
pub fn settings_batch(changed: Vec<(String, BTreeMap<String, SfallValue>)>) -> Vec<StorageOp> {
    changed
        .into_iter()
        .map(|(id, keys)| {
            let key = settings_key(&id);
            if keys.is_empty() {
                return StorageOp::Delete { key };
            }
            let text: String = keys
                .iter()
                .map(|(name, value)| format!("{name} = {}\n", stored_value(value).to_toml()))
                .collect();
            StorageOp::put(key, text)
        })
        .collect()
}

/// `manifest`'s `[enhanced]` settings over `config` (each key it sets
/// replaces the settings file's).
pub fn apply(config: &mut Config, manifest: &ModManifest) {
    if let Some(sfall) = manifest.sfall {
        config.sfall = Some(sfall);
    }
    let Some(enhanced) = &manifest.enhanced else {
        return;
    };
    if let Some(preset) = enhanced.preset.as_deref().and_then(Preset::parse) {
        config.preset = Some(preset);
    }
    if let Some(mode) = enhanced
        .viewport_mode
        .as_deref()
        .and_then(config::parse_viewport)
    {
        config.viewport_mode = Some(mode);
    }
    if let Some(zoom) = enhanced.default_zoom {
        config.default_zoom = Some(zoom);
    }
    if let Some(smooth) = enhanced.smooth_camera {
        config.smooth_camera = Some(smooth);
    }
    if let Some(mode) = enhanced
        .roof_peek
        .as_deref()
        .and_then(config::parse_roof_peek)
    {
        config.roof_peek = Some(mode);
    }
    if let Some(mode) = enhanced
        .camera_follow
        .as_deref()
        .and_then(crate::enhanced::CameraFollow::parse)
    {
        config.camera_follow = Some(mode);
    }
    if let Some(margin) = enhanced.camera_recenter_margin {
        config.camera_recenter_margin = Some(margin);
    }
}

/// `config` with the `[enhanced]` settings of every enabled layer's
/// manifest applied, lowest layer first (so the highest wins a key, as its
/// files do), and the names of the mods that carried settings. The command
/// line still wins over the result ([`crate`]'s launch resolution). A
/// malformed manifest stops the launch.
pub fn with_mods(config: &Config) -> Result<(Config, Vec<String>), String> {
    let mut merged = config.clone();
    let mut applied = Vec::new();
    let Some(mod_list) = &config.mod_list else {
        return Ok((merged, applied));
    };
    for dir in enabled_layer_dirs(mod_list)? {
        if let Some(manifest) = read_manifest(&dir)? {
            if manifest.enhanced.is_some() || manifest.sfall.is_some() {
                applied.push(manifest.name.clone());
            }
            apply(&mut merged, &manifest);
        }
    }
    Ok((merged, applied))
}

/// Where the F9 overlay exports mods: `mods/` beside the load order the
/// settings name, else in the working directory.
pub fn export_root(mod_list: Option<&ModList>) -> PathBuf {
    match mod_list {
        Some(ModList::File(file)) => match file.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join("mods"),
            _ => PathBuf::from("mods"),
        },
        _ => PathBuf::from("mods"),
    }
}

/// The manifest of an exported setup named `name`: the `enhanced` preset
/// with `settings`' viewport, smoothing, roof peek and camera follow (mode
/// and margin), and `zoom` (to two places, in range) as the zoom a map
/// starts at.
pub fn setup_manifest(
    name: &str,
    description: &str,
    settings: &EnhancedSettings,
    zoom: f64,
) -> ModManifest {
    let range = mod_manifest::ZOOM_RANGE;
    let zoom = (((zoom * 100.0).round() / 100.0) as f32).clamp(*range.start(), *range.end());
    ModManifest {
        name: name.into(),
        version: Some("1.0.0".into()),
        author: None,
        description: Some(description.into()),
        enhanced: Some(EnhancedOverrides {
            preset: Some("enhanced".into()),
            viewport_mode: Some(config::viewport_name(settings.viewport).into()),
            default_zoom: Some(zoom),
            smooth_camera: Some(settings.smooth_camera),
            roof_peek: Some(config::roof_peek_name(settings.roof_peek).into()),
            camera_follow: Some(settings.camera_follow.as_str().into()),
            camera_recenter_margin: Some(settings.camera_recenter_margin),
        }),
        ..ModManifest::default()
    }
}

/// `--export-mod` (and `cargo xtask export-mod`): what to export and the
/// command line's overrides.
#[derive(Debug, Clone, Default)]
pub struct ExportRequest {
    /// The mod's folder name and manifest name.
    pub name: String,
    /// The folder to write; default `mods/<name>` ([`export_root`]).
    pub output: Option<PathBuf>,
    /// Extra loose folders to take setup files from, highest last.
    pub from: Vec<PathBuf>,
    pub viewport: Option<ViewportMode>,
    pub zoom: Option<f32>,
}

/// A mod folder name: ASCII letters, digits, `-`, `_` and `.`, not
/// starting with a dot.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Export the setup the settings describe as a mod folder; returns it and
/// how many files it carries. The settings' enhanced settings, with the
/// enabled mods' manifests over them and the request's flags over both,
/// fill the manifest; the setup files ([`vault_core::mod_export`]) come
/// from the settings' game data and mod layers, then each `from` folder
/// (a later source wins a path). Nothing is discovered or saved.
pub fn export_setup(
    config: Option<&Config>,
    request: &ExportRequest,
) -> crate::AppResult<(PathBuf, usize)> {
    if !valid_name(&request.name) {
        return Err(format!(
            "mod name {:?}: use letters, digits, '-', '_' and '.'",
            request.name
        )
        .into());
    }
    let none = Config::default();
    let (config, _) = with_mods(config.unwrap_or(&none))?;
    let mut settings = config.enhanced_settings();
    settings.viewport = request.viewport.unwrap_or(settings.viewport);
    settings.default_zoom = request.zoom.unwrap_or(settings.default_zoom);
    let manifest = setup_manifest(
        &request.name,
        "Enhanced viewport, camera and roof-peek settings (with any table overrides and \
         enhanced scripts in use), exported with cargo xtask export-mod.",
        &settings,
        f64::from(settings.default_zoom),
    );
    let mut sources: Vec<Arc<dyn Vfs>> = Vec::new();
    if config.has_game_data() {
        let args = crate::preview::PreviewArgs {
            master_dat: config.master_dat.clone(),
            critter_dat: config.critter_dat.clone(),
            corpus_dir: config.data_root.clone(),
            mods: config.mod_list.clone(),
            ..Default::default()
        };
        sources.push(args.source()?);
    } else if let Some(mods) = &config.mod_list {
        let empty: Arc<dyn Vfs> = Arc::new(crate::launcher::Empty);
        sources.push(crate::preview::PreviewArgs::mount_mods(empty, mods)?);
    }
    for folder in &request.from {
        let vfs = vault_formats::LocalDirProvider::mount(folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        sources.push(Arc::new(vfs));
    }
    let mut setup = Setup::default();
    for source in &sources {
        setup.merge(vault_core::mod_export::setup(source.as_ref())?);
    }
    let output = request
        .output
        .clone()
        .unwrap_or_else(|| export_root(config.mod_list.as_ref()).join(&request.name));
    let files = write_setup(&output, manifest, setup)?;
    Ok((output, files))
}

/// Write `setup` as a mod folder at `output` with `manifest`, which gains
/// the setup's registrations; returns how many game files it holds.
pub fn write_setup(
    output: &Path,
    mut manifest: ModManifest,
    setup: Setup,
) -> crate::AppResult<usize> {
    manifest.scripts = setup.scripts.into_values().collect();
    manifest.maps = setup.maps.into_values().collect();
    manifest.patches = setup.patches;
    manifest.art = setup.art.into_values().collect();
    manifest.protos = setup.protos.into_values().collect();
    manifest.tile_remaps = setup.tile_remaps.into_values().collect();
    manifest.readers = setup.readers.into_values().collect();
    manifest.seamless_edges = setup.seamless_edges.into_values().collect();
    // SPEC-024a §2.1: a `[[readers]]` row makes the layer scripted, which
    // needs an `id` and the word API; the folder name gives the id.
    if !manifest.readers.is_empty() {
        if manifest.id.is_none() {
            manifest.id = Some(export_id(&manifest.name));
        }
        manifest.api.get_or_insert(mod_manifest::MOD_API);
    }
    let files: Vec<(String, Vec<u8>)> = setup.files.into_iter().collect();
    mod_manifest::write_mod_folder(output, &manifest, &files)
        .map_err(|error| format!("{}: {error}", output.display()))?;
    Ok(files.len())
}

/// A manifest `id` (`[a-z0-9_-]`, 1 to 32 bytes) from an export's name:
/// lowercased, with any other byte as `-`.
fn export_id(name: &str) -> String {
    let id: String = name
        .bytes()
        .take(32)
        .map(|byte| match byte.to_ascii_lowercase() {
            byte @ (b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-') => char::from(byte),
            _ => '-',
        })
        .collect();
    if id.is_empty() { "export".into() } else { id }
}

/// The first free folder `root/<slug>`, `root/<slug>-2`, ... (an export
/// never overwrites).
pub fn free_folder(root: &Path, slug: &str) -> PathBuf {
    (1..)
        .map(|number| match number {
            1 => root.join(slug),
            _ => root.join(format!("{slug}-{number}")),
        })
        .find(|path| !path.exists())
        .expect("an unused folder name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enhanced::{RoofPeek, ViewportMode};

    fn manifest(dir: &Path, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(MANIFEST), text).unwrap();
    }

    #[test]
    fn enabled_layers_apply_their_enhanced_settings_highest_last() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        manifest(
            &root.join("mods/camera"),
            "name = \"Camera\"\n[enhanced]\npreset = \"enhanced\"\ndefault_zoom = 2.0\n\
             roof_peek = \"cursor_xray\"\nviewport_mode = \"unlocked_widescreen\"",
        );
        manifest(
            &root.join("mods/calm"),
            "name = \"Calm\"\n[enhanced]\nsmooth_camera = false\ndefault_zoom = 1.5",
        );
        manifest(&root.join("mods/maps"), "name = \"Maps only\"");
        manifest(
            &root.join("mods/off"),
            "name = \"Off\"\n[enhanced]\nroof_peek = \"hidden\"",
        );
        std::fs::write(
            root.join("load_order.toml"),
            "[[layer]]\npath = \"mods/camera\"\n[[layer]]\npath = \"mods/maps\"\n\
             [[layer]]\npath = \"mods/calm\"\n[[layer]]\npath = \"mods/off\"\nenabled = false\n\
             [[layer]]\npath = \"mods/none\"\n[[layer]]\npath = \"patch.dat\"\n",
        )
        .unwrap();
        let config = Config {
            preset: Some(Preset::Vanilla),
            roof_peek: Some(RoofPeek::Vanilla),
            smooth_camera: Some(true),
            mod_list: Some(ModList::File(root.join("load_order.toml"))),
            ..Config::default()
        };
        let (merged, applied) = with_mods(&config).unwrap();
        assert_eq!(applied, ["Camera", "Calm"]);
        assert_eq!(merged.preset, Some(Preset::Enhanced));
        assert_eq!(merged.viewport_mode, Some(ViewportMode::Unlocked));
        assert_eq!(merged.default_zoom, Some(1.5), "the higher layer wins");
        assert_eq!(merged.smooth_camera, Some(false));
        assert_eq!(
            merged.roof_peek,
            Some(RoofPeek::CursorXray),
            "a disabled layer applies nothing"
        );
        // Without a mod list nothing changes.
        let plain = Config::default();
        assert_eq!(with_mods(&plain).unwrap(), (plain, Vec::new()));
        // A malformed manifest stops the launch, naming the folder.
        manifest(
            &root.join("mods/maps"),
            "name = \"Maps\"\n[enhanced]\nzoom = 2",
        );
        let error = with_mods(&config).unwrap_err();
        assert!(error.contains("maps") && error.contains("zoom"), "{error}");
    }

    /// A layer's `camera_follow` and `camera_recenter_margin` apply as its
    /// other `[enhanced]` keys do; a bad value stops the launch; an
    /// exported setup carries the session's mode and margin.
    #[test]
    fn layers_apply_and_exports_carry_the_camera_follow() {
        use crate::enhanced::CameraFollow;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        manifest(
            &root.join("mods/still"),
            "name = \"Still\"\n[enhanced]\ncamera_follow = \"off\"\ncamera_recenter_margin = 0",
        );
        manifest(
            &root.join("mods/smooth"),
            "name = \"Smooth\"\n[enhanced]\ncamera_follow = \"smooth\"",
        );
        std::fs::write(
            root.join("load_order.toml"),
            "[[layer]]\npath = \"mods/still\"\n[[layer]]\npath = \"mods/smooth\"\n",
        )
        .unwrap();
        let config = Config {
            camera_follow: Some(CameraFollow::Step),
            camera_recenter_margin: Some(200),
            mod_list: Some(ModList::File(root.join("load_order.toml"))),
            ..Config::default()
        };
        let (merged, applied) = with_mods(&config).unwrap();
        assert_eq!(applied, ["Still", "Smooth"]);
        assert_eq!(
            merged.camera_follow,
            Some(CameraFollow::Smooth),
            "the higher wins"
        );
        assert_eq!(merged.camera_recenter_margin, Some(0));
        manifest(
            &root.join("mods/smooth"),
            "name = \"Smooth\"\n[enhanced]\ncamera_follow = \"follow\"",
        );
        let error = with_mods(&config).unwrap_err();
        assert!(
            error.contains("smooth") && error.contains("follow"),
            "{error}"
        );
        manifest(
            &root.join("mods/smooth"),
            "name = \"Smooth\"\n[enhanced]\ncamera_recenter_margin = 2000",
        );
        let error = with_mods(&config).unwrap_err();
        assert!(error.contains("0 to 1024"), "{error}");
        let settings = EnhancedSettings {
            camera_follow: CameraFollow::Off,
            camera_recenter_margin: 64,
            ..EnhancedSettings::default()
        };
        let enhanced = setup_manifest("cam", "A camera", &settings, 1.0)
            .enhanced
            .unwrap();
        assert_eq!(enhanced.camera_follow.as_deref(), Some("off"));
        assert_eq!(enhanced.camera_recenter_margin, Some(64));
    }

    #[test]
    fn layer_folders_resolve_as_the_mount_resolves_them() {
        let entry = |path: &str| LayerEntry {
            path: Some(path.into()),
            ..LayerEntry::default()
        };
        let strict = LoadOrderPolicy::default();
        let base = Path::new("/games/fallout");
        assert_eq!(
            layer_dir(base, &entry("mods/a"), strict),
            Some(base.join("mods/a"))
        );
        for refused in ["../elsewhere", "/abs/mod", "C:\\mod", "patch.DAT", ""] {
            assert_eq!(layer_dir(base, &entry(refused), strict), None, "{refused}");
        }
        let open = LoadOrderPolicy {
            allow_outside: true,
        };
        assert!(layer_dir(base, &entry("../elsewhere"), open).is_some());
        let paths = ModList::Paths(vec!["/m/a".into(), "/m/b.dat".into()]);
        assert_eq!(enabled_layer_dirs(&paths), Ok(vec![PathBuf::from("/m/a")]));
    }

    #[test]
    fn only_a_load_order_in_the_user_folder_reaches_outside_it() {
        let root = Path::new("/home/a/.config/vault-engine");
        assert!(load_order_policy(root, Some(root)).allow_outside);
        let game = Path::new("/games/fallout2");
        assert!(!load_order_policy(game, Some(root)).allow_outside);
        assert!(!load_order_policy(game, None).allow_outside);
    }

    /// One reader, whose errors name the file, and which a launch and a
    /// mount both see. Nothing here reads as "no mods".
    #[test]
    fn a_load_order_that_cannot_be_read_is_an_error_not_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("load_order.toml");
        let list = ModList::File(file.clone());
        let name = file.display().to_string();
        let missing = enabled_layer_dirs(&list).unwrap_err();
        assert!(
            missing.contains(&name) && missing.contains("not found"),
            "{missing}"
        );
        assert_eq!(read_load_order(&file).unwrap_err(), missing);
        let config = Config {
            mod_list: Some(list.clone()),
            ..Config::default()
        };
        assert_eq!(with_mods(&config).unwrap_err(), missing);

        std::fs::write(&file, "[[layer]\n").unwrap();
        let malformed = enabled_layer_dirs(&list).unwrap_err();
        assert!(malformed.starts_with(&name), "{malformed}");
        std::fs::write(&file, b"\xff\xfe").unwrap();
        assert!(read_load_order(&file).unwrap_err().starts_with(&name));

        // A good file: its entries, and the folder they resolve against.
        std::fs::write(
            &file,
            "[[layer]]\npath = \"mods/a\"\n[[layer]]\npath = \"mods/b\"\nenabled = false\n",
        )
        .unwrap();
        let order = read_load_order(&file).unwrap();
        assert_eq!(order.directory, dir.path());
        assert_eq!(order.entries.len(), 2);
        assert_eq!(order.policy, LoadOrderPolicy::default());
        assert_eq!(
            enabled_layer_dirs(&list),
            Ok(vec![dir.path().join("mods/a")])
        );
        // The bare name of a load order beside the working directory.
        let error = read_load_order(Path::new("no-such-file.toml")).unwrap_err();
        assert!(error.contains("no-such-file.toml"), "{error}");
    }

    #[test]
    fn the_settings_export_carries_their_settings_mods_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // A mod layer with a table override and a manifest, and the camera
        // demo corpus as an extra folder.
        let layer = root.join("mods/tables");
        std::fs::create_dir_all(layer.join("data/vault-engine")).unwrap();
        let towns = vault_core::tables::Table::Towns.canonical();
        std::fs::write(layer.join("data/vault-engine/towns.txt"), towns).unwrap();
        manifest(
            &layer,
            "name = \"Tables\"\n[enhanced]\nroof_peek = \"cursor_xray\"",
        );
        std::fs::write(root.join("load_order.toml"), "layers = [\"mods/tables\"]").unwrap();
        let demo = root.join("demo");
        std::fs::create_dir_all(&demo).unwrap();
        vault_fixtures::state::write_corpus(&demo);
        vault_fixtures::state::write_cam_demo(&demo);
        let config = Config {
            smooth_camera: Some(false),
            default_zoom: Some(1.25),
            mod_list: Some(ModList::File(root.join("load_order.toml"))),
            ..Config::default()
        };
        let request = ExportRequest {
            name: "my-camera".into(),
            from: vec![demo],
            zoom: Some(2.0),
            ..ExportRequest::default()
        };
        let (folder, files) = export_setup(Some(&config), &request).unwrap();
        assert_eq!(folder, root.join("mods/my-camera"));
        assert_eq!(files, 2);
        let written = read_manifest(&folder).unwrap().unwrap();
        assert_eq!(written.name, "my-camera");
        let enhanced = written.enhanced.unwrap();
        assert_eq!(enhanced.preset.as_deref(), Some("enhanced"));
        assert_eq!(enhanced.default_zoom, Some(2.0), "the flag wins");
        assert_eq!(enhanced.smooth_camera, Some(false), "the file's");
        assert_eq!(
            enhanced.roof_peek.as_deref(),
            Some("cursor_xray"),
            "the mod's"
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("data/vault-engine/towns.txt")).unwrap(),
            towns
        );
        assert!(folder.join("scripts/camdemo.int").is_file());
        assert!(folder.join("README.txt").is_file());
        // Never over an earlier export, and only plain names.
        assert!(export_setup(Some(&config), &request).is_err());
        for bad in ["", ".hidden", "../up", "a/b", "sp ace"] {
            let request = ExportRequest {
                name: bad.into(),
                output: Some(root.join("other")),
                ..ExportRequest::default()
            };
            assert!(export_setup(None, &request).is_err(), "{bad}");
        }
        assert!(!root.join("other").exists());
        // With no settings at all, the defaults are exported.
        let request = ExportRequest {
            name: "defaults".into(),
            output: Some(root.join("defaults")),
            ..ExportRequest::default()
        };
        assert_eq!(export_setup(None, &request).unwrap().1, 0);
    }

    #[test]
    fn exports_go_beside_the_load_order_in_fresh_folders() {
        let file = ModList::File("/games/fallout/load_order.toml".into());
        assert_eq!(export_root(Some(&file)), Path::new("/games/fallout/mods"));
        assert_eq!(export_root(None), Path::new("mods"));
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(free_folder(dir.path(), "setup"), dir.path().join("setup"));
        std::fs::create_dir(dir.path().join("setup")).unwrap();
        std::fs::create_dir(dir.path().join("setup-2")).unwrap();
        assert_eq!(free_folder(dir.path(), "setup"), dir.path().join("setup-3"));
    }

    #[test]
    fn the_highest_layer_that_sets_sfall_wins_over_the_settings_file() {
        let mut config = Config::default();
        let on = ModManifest::parse("name = \"On\"\n[scripting]\nsfall = true").unwrap();
        let off = ModManifest::parse("name = \"Off\"\n[scripting]\nsfall = false").unwrap();
        let silent = ModManifest::parse("name = \"Silent\"").unwrap();
        apply(&mut config, &on);
        assert_eq!(config.sfall, Some(true));
        apply(&mut config, &silent);
        assert_eq!(config.sfall, Some(true));
        apply(&mut config, &off);
        assert_eq!(config.sfall, Some(false));
    }

    const N1: &str = include_str!("../../../tests/fixtures/spec024a/vault-mod.toml");

    fn scripted_layer(dir: &Path, manifest_text: &str, script: Option<&str>) {
        manifest(dir, manifest_text);
        if let Some(file) = script {
            std::fs::create_dir_all(dir.join("scripts")).unwrap();
            std::fs::write(dir.join("scripts").join(file), b"").unwrap();
        }
    }

    /// SPEC-024a §9.5's vectors that need folders: N8, N10, N11 and N12.
    #[test]
    fn spec024a_layers_are_checked_across_the_load_order() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        scripted_layer(&a, N1, None);
        let error = manifest_layers(std::slice::from_ref(&a)).err().unwrap();
        assert!(error.contains("scripts/gl_cheapap.int"), "N8: {error}");
        scripted_layer(&a, N1, Some("GL_CHEAPAP.INT"));
        assert_eq!(
            manifest_layers(std::slice::from_ref(&a))
                .ok()
                .unwrap()
                .len(),
            1
        );
        scripted_layer(&b, N1, Some("gl_cheapap.int"));
        let both = [a.clone(), b.clone()];
        let error = manifest_layers(&both).err().unwrap();
        assert!(
            error.contains(&a.display().to_string()) && error.contains(&b.display().to_string()),
            "N10: {error}"
        );
        let renamed = N1.replace("cheap-ap", "other");
        scripted_layer(&b, &renamed, Some("gl_cheapap.int"));
        let error = manifest_layers(&both).err().unwrap();
        assert!(error.contains("both name gl_cheapap.int"), "{error}");
        // N11: a disabled layer counts for nothing.
        std::fs::write(
            dir.path().join("load_order.toml"),
            "[[layer]]\npath = \"a\"\nenabled = false\n",
        )
        .unwrap();
        let list = ModList::File(dir.path().join("load_order.toml"));
        assert!(
            mod_session(&enabled_layer_dirs(&list).unwrap(), None, true)
                .unwrap()
                .is_none()
        );
        // N12: settings alone are valid, and not scripted.
        let n12: String = N1.split("[[global_scripts]]").next().unwrap().to_owned();
        scripted_layer(&a, &n12, None);
        let found = mod_session(std::slice::from_ref(&a), None, true).unwrap();
        assert!(found.is_none(), "N12");
    }

    /// §2.2: the launcher shows the launch's error on the layer.
    #[test]
    fn spec024a_the_launcher_shows_a_conflict_on_the_layer() {
        let dir = tempfile::tempdir().unwrap();
        scripted_layer(&dir.path().join("a"), N1, Some("gl_cheapap.int"));
        scripted_layer(&dir.path().join("b"), N1, Some("gl_cheapap.int"));
        let entries =
            vault_formats::parse_load_order("[[layer]]\npath = \"a\"\n[[layer]]\npath = \"b\"\n")
                .unwrap();
        let checked =
            crate::launcher::validate::mods(dir.path(), &entries, LoadOrderPolicy::default());
        assert!(checked.layers[0].is_ok());
        assert!(!checked.layers[1].is_ok());
    }

    /// `docs/extended-art-namespaces.md` §4 items 1, 3 and 5: each
    /// extended-art row's file is in its own layer, or the launch stops
    /// naming the layer's folder and the path, as a script row does.
    #[test]
    fn extended_art_rows_need_their_files_in_their_own_layer() {
        use vault_fixtures::art::manifest as rows;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let refused = |text: &str, path: &str| {
            manifest(&a, text);
            let error = manifest_layers(std::slice::from_ref(&a)).err().unwrap();
            assert_eq!(
                error,
                format!("{}: {path} is not in this layer", a.display())
            );
        };
        let touch = |path: &str| {
            let path = a.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        };
        let art = rows("a", &[("scenery", "tc_rock.frm", 5000)], &[], &[]);
        refused(&art, "art/scenery/tc_rock.frm");
        touch("art/scenery/TC_ROCK.FRM");
        assert_eq!(manifest_layers(std::slice::from_ref(&a)).unwrap().len(), 1);
        let protos = rows("a", &[], &[("items", "00005000.pro", 5000)], &[]);
        refused(&protos, "proto/items/00005000.pro");
        touch("proto/items/00005000.pro");
        assert!(manifest_layers(std::slice::from_ref(&a)).is_ok());
        let remap = rows("a", &[], &[], &[("tc_hall.map", "maps/tc_hall.tlx")]);
        refused(&remap, "maps/tc_hall.map");
        touch("maps/tc_hall.map");
        refused(&remap, "maps/tc_hall.tlx");
        touch("maps/tc_hall.tlx");
        assert!(manifest_layers(std::slice::from_ref(&a)).is_ok());
    }

    /// §4 items 4 and 5: two layers registering one (category, index), or
    /// remapping one map, is a conflict naming both folders, as two layers
    /// naming one script are.
    #[test]
    fn two_layers_registering_one_art_row_or_remap_conflict() {
        use vault_fixtures::art::manifest as rows;
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for (text, conflict) in [
            (
                rows("x", &[("scenery", "r.frm", 5000)], &[], &[]),
                "scenery art row 5000",
            ),
            (
                rows("x", &[], &[("misc", "00000009.pro", 9)], &[]),
                "misc prototype 9",
            ),
            (
                rows("x", &[], &[], &[("tc.map", "maps/tc.tlx")]),
                "a tile remap of map tc.map",
            ),
        ] {
            for layer in [&a, &b] {
                let _ = std::fs::remove_dir_all(layer);
                manifest(layer, &text);
                for path in [
                    "art/scenery/r.frm",
                    "proto/misc/00000009.pro",
                    "maps/tc.map",
                    "maps/tc.tlx",
                ] {
                    let path = layer.join(path);
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, b"").unwrap();
                }
            }
            let error = manifest_layers(&[a.clone(), b.clone()]).err().unwrap();
            assert_eq!(
                error,
                format!(
                    "{} and {} both register {conflict}",
                    a.display(),
                    b.display()
                )
            );
        }
    }

    /// A refused layer stops the launch with `mod_list:` and the layer.
    #[test]
    fn a_refused_art_row_stops_the_launch_with_mod_list() {
        let corpus = crate::map_preview::test_support::synthetic_corpus();
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("tc");
        manifest(
            &a,
            &vault_fixtures::art::manifest("tc", &[("scenery", "gone.frm", 5000)], &[], &[]),
        );
        let args = crate::preview::PreviewArgs {
            corpus_dir: Some(corpus.path().to_path_buf()),
            preview_map: Some("maps/synthetic.map".into()),
            player_gcd: Some("premade/synthetic.gcd".into()),
            mods: Some(ModList::Paths(vec![a.clone()])),
            headless: true,
            ..Default::default()
        };
        let error = args.load().err().unwrap().to_string();
        assert_eq!(
            error,
            format!(
                "mod_list: {}: art/scenery/gone.frm is not in this layer",
                a.display()
            )
        );
    }

    /// The export carries the setup's `[[art]]`, `[[protos]]` and
    /// `[[tile_remap]]` rows into its manifest.
    #[test]
    fn an_export_keeps_the_extended_art_rows() {
        use vault_formats::mod_manifest::{
            ArtRegistration, ProtoRegistration, TileRemapRegistration,
        };
        let art = ArtRegistration {
            category: 2,
            file: "tc_rock.frm".into(),
            index: 5000,
            fidgets: [0; 3],
        };
        // SPEC-024a Revision 8: a head row's non-zero counts are carried.
        let head = ArtRegistration {
            category: vault_formats::fid::HEAD_CATEGORY,
            file: "tchead".into(),
            index: 120,
            fidgets: [0, 1, 15],
        };
        let plain_head = ArtRegistration {
            category: vault_formats::fid::HEAD_CATEGORY,
            file: "tcplain".into(),
            index: 121,
            fidgets: [0; 3],
        };
        let proto = ProtoRegistration {
            category: 0,
            file: "00005000.pro".into(),
            index: 5000,
        };
        let remap = TileRemapRegistration {
            map: "tc_hall.map".into(),
            file: "maps/tc_hall.tlx".into(),
        };
        let mut setup = Setup::default();
        setup.art.insert((2, 5000), art.clone());
        setup.art.insert((8, 120), head.clone());
        setup.art.insert((8, 121), plain_head.clone());
        setup.protos.insert((0, 5000), proto.clone());
        setup
            .tile_remaps
            .insert("tc_hall.map".into(), remap.clone());
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("export");
        let name = ModManifest {
            name: "tc".into(),
            ..ModManifest::default()
        };
        write_setup(&output, name, setup).unwrap();
        let written = read_manifest(&output).unwrap().unwrap();
        assert_eq!(written.art, [art, head, plain_head]);
        // Keys at 0 are left out; the rows without counts keep their text.
        let text = std::fs::read_to_string(output.join(MANIFEST)).unwrap();
        assert!(
            text.contains(
                "\n[[art]]\ncategory = \"heads\"\nfile = \"tchead\"\nindex = 120\n\
                 neutral_fidgets = 1\nbad_fidgets = 15\n\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("\n[[art]]\ncategory = \"heads\"\nfile = \"tcplain\"\nindex = 121\n\n"),
            "{text}"
        );
        assert!(
            text.contains(
                "\n[[art]]\ncategory = \"scenery\"\nfile = \"tc_rock.frm\"\nindex = 5000\n\n"
            ),
            "{text}"
        );
        assert!(!text.contains("good_fidgets"), "{text}");
        assert_eq!(written.protos, [proto]);
        assert_eq!(written.tile_remaps, [remap]);
    }

    /// The export carries the setup's `[[readers]]` rows, which make its
    /// manifest scripted: it gains an `id` from its name and the word API.
    #[test]
    fn an_export_keeps_the_reader_rows_and_is_scripted() {
        use vault_formats::mod_manifest::ReaderRegistration;
        let row = ReaderRegistration {
            id: "cell_console".into(),
            file: "data/readers/cell_console.toml".into(),
        };
        let mut setup = Setup::default();
        setup.readers.insert(row.id.clone(), row.clone());
        setup.files.insert(
            row.file.clone(),
            vault_fixtures::reader::TERMINAL_TOML.as_bytes().to_vec(),
        );
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("export");
        let name = ModManifest {
            name: "Cell.Block".into(),
            ..ModManifest::default()
        };
        write_setup(&output, name, setup).unwrap();
        let written = read_manifest(&output).unwrap().unwrap();
        assert_eq!(written.readers, [row]);
        assert_eq!(written.id.as_deref(), Some("cell-block"));
        assert_eq!(written.api, Some(mod_manifest::MOD_API));
        assert!(written.scripted());
        assert_eq!(export_id(""), "export");
        // Without readers the manifest stays unscripted, as before.
        let output = dir.path().join("plain");
        let name = ModManifest {
            name: "plain".into(),
            ..ModManifest::default()
        };
        write_setup(&output, name, Setup::default()).unwrap();
        let written = read_manifest(&output).unwrap().unwrap();
        assert_eq!((written.id, written.api), (None, None));
    }

    /// §2.3's text of each type of setting.
    #[test]
    fn spec024a_setting_records_round_trip() {
        for (value, text) in [
            (SfallValue::Int(-3), "i:-3"),
            (SfallValue::float(1.5), "f:3FC00000"),
            (SfallValue::text(&b"a:b"[..]), "s:a:b"),
        ] {
            assert_eq!(record_value(&value), text);
            assert_eq!(parse_record_value(text), Some(value));
        }
        assert_eq!(parse_record_value("x:1"), None);
        let keys = BTreeMap::from([("b".to_owned(), SfallValue::Int(2))]);
        let keys = [("m".to_owned(), keys), ("n".to_owned(), BTreeMap::new())];
        assert_eq!(
            settings_batch(keys.to_vec()),
            [
                StorageOp::put("mod-settings-m.toml", "b = 2\n"),
                StorageOp::Delete {
                    key: "mod-settings-n.toml".into()
                },
            ]
        );
    }
}
