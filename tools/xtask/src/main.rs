use std::{
    error::Error,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use clap::{Parser, Subcommand};
use vault_fixtures::{dat, dat2, gallery, state, vm};

mod clean_room;
mod install_desktop;
mod wasm_check;

#[derive(Parser)]
#[command(about = "Vault Engine workspace verification")]
struct Args {
    #[command(subcommand)]
    command: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Run all engineering gates from AGENTS.md (clippy and tests with
    /// `--locked`, then the wasm32 compile gate and the fuzz targets' format
    /// and build checks).
    Check,
    /// SPEC-023 §3.17: compile the portable crates for
    /// `wasm32-unknown-unknown`, with no download. Where the target is
    /// missing it says so and checks them on the host instead;
    /// `VAULT_REQUIRE_WASM=1` makes a missing target a failure.
    WasmCheck,
    /// The ingestion rule of `CLAUDE.md`: scan `specs/`, `oracle/` and `docs/`
    /// for 40-character hashes, foreign source paths and C code fences, print
    /// each hit as `file:line: kind`, and exit 1 if there is one. It edits
    /// nothing. CI runs it; it is not one of `check`'s gates.
    CleanRoomCheck,
    /// Materialize a complete synthetic map/prototype/art/INT corpus in an empty
    /// directory, and the same corpus with the enhanced camera demo map
    /// `maps/cam_demo.map` in `<PATH>-cam-demo`, also empty.
    Fixtures {
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
    },
    /// Export the current setup as a ready-to-share mod folder: a
    /// `vault-mod.toml` with the enhanced viewport, zoom, smoothing and
    /// roof-peek settings of `vault-engine.toml` (found as the game finds
    /// it, from the working directory; the enabled mods' manifests apply
    /// over it), the table overrides and enhanced scripts of its game data
    /// and mods, and a README.txt on loading it in the launcher's Mods
    /// tab. Runs the desktop shell's `--export-mod`.
    ExportMod {
        /// The mod's name and folder name (letters, digits, '-', '_', '.').
        #[arg(long, value_name = "SLUG")]
        name: String,
        /// The folder to write, such as mods/<SLUG>; it must not exist or
        /// be empty.
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
        /// Also take table overrides and enhanced scripts from this loose
        /// folder (repeatable), such as the `-cam-demo` corpus `fixtures`
        /// writes.
        #[arg(long, value_name = "PATH")]
        from: Vec<PathBuf>,
        /// The viewport (`fixed_640x480` or `unlocked_widescreen`) instead
        /// of the settings'.
        #[arg(long, value_name = "MODE")]
        viewport: Option<String>,
        /// The zoom a map starts at (0.5-3.0) instead of the settings'.
        #[arg(long, value_name = "ZOOM")]
        zoom: Option<String>,
    },
    /// Render the documentation gallery from synthetic fixtures only:
    /// `compare-viewport.png`, `launcher-overview.png`,
    /// `roof-xray-peek.gif` and `tactical-zoom.gif`. Stages the synthetic
    /// corpus and two placeholder installs in `--stage` (rebuilt each run),
    /// then runs the desktop shell's hidden `--capture-gallery` headlessly
    /// (release build).
    CaptureGallery {
        /// Where the pictures go.
        #[arg(long, value_name = "PATH", default_value = "docs/assets")]
        output: PathBuf,
        /// The scratch folder for the gallery's inputs; it is emptied first.
        #[arg(long, value_name = "PATH", default_value = "target/gallery")]
        stage: PathBuf,
        /// The world canvas's render path (SPEC-022 §3.1): `reference`, the
        /// default, or `instanced`.
        #[arg(long, value_name = "PATH")]
        render_path: Option<String>,
    },
    /// Put the release build in the Linux desktop menu for this user: the
    /// binary in `~/.local/bin`, an icon, and a desktop entry with an action
    /// for each game. It never builds: run `cargo build --release --package
    /// vault-platform` first.
    InstallDesktop {
        /// Remove those three files instead.
        #[arg(long)]
        uninstall: bool,
    },
}

/// The workspace root.
fn root() -> Result<&'static Path, Box<dyn Error>> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("xtask is not inside a workspace")?)
}

fn cargo() -> std::ffi::OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

fn check() -> Result<(), Box<dyn Error>> {
    let root = root()?;
    let cargo = cargo();
    for args in [
        &["fmt", "--all", "--", "--check"][..],
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        &["test", "--workspace", "--locked"],
    ] {
        let status = Command::new(&cargo).args(args).current_dir(root).status()?;
        if !status.success() {
            return Err(format!("cargo {} failed: {status}", args.join(" ")).into());
        }
    }
    if wasm_check::run(root, &cargo)? != 0 {
        return Err("the wasm32 compile gate failed".into());
    }
    fuzz_check(root, &cargo)
}

/// CI's `fuzz-check` job: `fuzz/` is its own workspace, so neither the
/// format gate nor the lints of this one reach its targets.
fn fuzz_check(root: &Path, cargo: &std::ffi::OsStr) -> Result<(), Box<dyn Error>> {
    let mut targets = std::fs::read_dir(root.join("fuzz/fuzz_targets"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    targets.retain(|path| path.extension().is_some_and(|extension| extension == "rs"));
    targets.sort();
    let rustfmt = std::env::var_os("RUSTFMT").unwrap_or_else(|| "rustfmt".into());
    let status = Command::new(rustfmt)
        .args(["--edition", "2024", "--check"])
        .args(&targets)
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(format!("the fuzz targets' format check failed: {status}").into());
    }
    let build = [
        "check",
        "--manifest-path",
        "fuzz/Cargo.toml",
        "--bins",
        "--locked",
    ];
    let status = Command::new(cargo).args(build).current_dir(root).status()?;
    if !status.success() {
        return Err(format!("cargo {} failed: {status}", build.join(" ")).into());
    }
    Ok(())
}

/// The exit of a task whose closing line says how it went, so the status is
/// all that is left.
fn exit_with(status: Result<u8, Box<dyn Error>>) -> ExitCode {
    match status {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let result = match Args::parse().command {
        Task::Check => check(),
        Task::WasmCheck => {
            return exit_with(root().and_then(|root| wasm_check::run(root, &cargo())));
        }
        Task::CleanRoomCheck => return exit_with(root().and_then(clean_room::run)),
        Task::Fixtures { output } => materialize(&output),
        Task::ExportMod {
            name,
            output,
            from,
            viewport,
            zoom,
        } => export_mod(&name, &output, &from, viewport, zoom),
        Task::CaptureGallery {
            output,
            stage,
            render_path,
        } => capture_gallery(&output, &stage, render_path.as_deref()),
        Task::InstallDesktop { uninstall } => if uninstall {
            install_desktop::run_uninstall()
        } else {
            install_desktop::run()
        }
        .map_err(Into::into),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The shell's `--export-mod` in the working directory (where the game
/// would look for `vault-engine.toml`), so relative paths are the user's.
fn export_mod(
    name: &str,
    output: &Path,
    from: &[PathBuf],
    viewport: Option<String>,
    zoom: Option<String>,
) -> Result<(), Box<dyn Error>> {
    let manifest = root()?.join("Cargo.toml");
    let mut command = Command::new(cargo());
    command
        .args([
            "run",
            "--quiet",
            "--locked",
            "--package",
            "vault-platform",
            "--manifest-path",
        ])
        .arg(manifest)
        .args(["--", "--export-mod", name, "--export-output"])
        .arg(output);
    for folder in from {
        command.arg("--export-from").arg(folder);
    }
    if let Some(viewport) = viewport {
        command.args(["--viewport", &viewport]);
    }
    if let Some(zoom) = zoom {
        command.args(["--zoom", &zoom]);
    }
    let status = command.status()?;
    if !status.success() {
        return Err(format!("the mod export failed: {status}").into());
    }
    Ok(())
}

/// The file marking a folder as the gallery's stage, which a later run
/// may empty.
const STAGE_MARK: &str = ".vault-gallery-stage";

/// Stage the gallery's inputs in `stage` (relative paths are the
/// workspace's), then run the shell's `--capture-gallery` into `output`.
fn capture_gallery(
    output: &Path,
    stage: &Path,
    render_path: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let root = root()?;
    let output = root.join(output);
    let stage = root.join(stage);
    if stage.exists() {
        let empty = stage.read_dir()?.next().is_none();
        if !empty && !stage.join(STAGE_MARK).is_file() {
            return Err(format!(
                "{} is not a gallery stage (no {STAGE_MARK}); choose another --stage",
                stage.display()
            )
            .into());
        }
        std::fs::remove_dir_all(&stage)?;
    }
    let corpus = stage.join("corpus");
    let fallout1 = stage.join("Fallout");
    let fallout2 = stage.join("Fallout 2");
    for directory in [&corpus, &fallout1, &fallout2] {
        std::fs::create_dir_all(directory)?;
    }
    std::fs::write(stage.join(STAGE_MARK), "cargo xtask capture-gallery\n")?;
    state::write_corpus(&corpus);
    gallery::write_hud(&corpus);
    gallery::write_showcase(&corpus);
    dat::fallout1_install(&fallout1);
    // SPEC-018 §2.2's required members, as the launcher checks them.
    dat2::launcher_install(&fallout2, &vault_formats::fallout2::REQUIRED_MEMBERS);
    let mut command = Command::new(cargo());
    command
        .args([
            "run",
            "--quiet",
            "--locked",
            "--release",
            "--package",
            "vault-platform",
            "--manifest-path",
        ])
        .arg(root.join("Cargo.toml"))
        .arg("--")
        .arg("--capture-gallery")
        .arg(&output)
        .arg("--capture-stage")
        .arg(&stage);
    if let Some(path) = render_path {
        command.args(["--render-path", path]);
    }
    // The launcher's picture names the installs relative to the stage.
    let status = command.current_dir(&stage).status()?;
    if !status.success() {
        return Err(format!("the gallery capture failed: {status}").into());
    }
    println!("Gallery written to {}", output.display());
    Ok(())
}

/// The synthetic corpus in `output`, and beside it in `<output>-cam-demo`
/// the same corpus with the enhanced camera demo added. The demo's script
/// parses only under the Enhanced preset, so it is kept out of `output`,
/// whose files a Vanilla audit validates.
fn materialize(output: &Path) -> Result<(), Box<dyn Error>> {
    let mut name = output
        .file_name()
        .ok_or("fixture output directory needs a name")?
        .to_os_string();
    name.push("-cam-demo");
    let demo = output.with_file_name(name);
    for directory in [output, &demo] {
        if directory.exists() && directory.read_dir()?.next().is_some() {
            return Err(format!(
                "fixture output directory {} must be empty",
                directory.display()
            )
            .into());
        }
    }
    for directory in [output, &demo] {
        std::fs::create_dir_all(directory)?;
        state::write_corpus(directory);
        // The interface bar's art, so interactive previews show the bar.
        gallery::write_hud(directory);
        std::fs::write(directory.join("scripts/core-fixture.int"), vm::program())?;
    }
    // `maps/cam_demo.map` and its map script, appended to `scripts.lst`.
    state::write_cam_demo(&demo);
    println!("Synthetic corpus written to {}", output.display());
    println!("Enhanced camera demo corpus written to {}", demo.display());
    Ok(())
}
