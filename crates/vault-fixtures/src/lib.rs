//! Dependency-free synthetic fixture builders, shared by the workspace's tests
//! and by `cargo xtask fixtures`. The builders and their data stay under
//! `tests/fixtures/`; this crate compiles them once.
//!
//! `tests/fixtures/items/support.rs` is not part of it: it implements
//! `vault-core` types, so `vault-core` includes that file as its own module.

#[path = "../../../tests/fixtures/art/support.rs"]
pub mod art;
#[path = "../../../tests/fixtures/backdrop/support.rs"]
pub mod backdrop;
#[path = "../../../tests/fixtures/campaign/support.rs"]
pub mod campaign;
#[path = "../../../tests/fixtures/archive/dat.rs"]
pub mod dat;
#[path = "../../../tests/fixtures/archive/dat2.rs"]
pub mod dat2;
#[path = "../../../tests/fixtures/fallout2/support.rs"]
pub mod fallout2;
#[path = "../../../tests/fixtures/formats/support.rs"]
pub mod formats;
#[path = "../../../tests/fixtures/gallery/support.rs"]
pub mod gallery;
#[path = "../../../tests/fixtures/spec024a/dialogue.rs"]
pub mod manifest_dialogue;
#[path = "../../../tests/fixtures/movie/support.rs"]
pub mod movie;
#[path = "../../../tests/fixtures/sound/mp3.rs"]
pub mod mp3;
#[path = "../../../tests/fixtures/spec024a/reader.rs"]
pub mod reader;
#[path = "../../../tests/fixtures/seamless/support.rs"]
pub mod seamless;
#[path = "../../../tests/fixtures/sound/support.rs"]
pub mod sound;
#[path = "../../../tests/fixtures/state/support.rs"]
pub mod state;
#[path = "../../../tests/fixtures/vm/support.rs"]
pub mod vm;
#[path = "../../../tests/fixtures/sound/vorbis.rs"]
pub mod vorbis;
#[path = "../../../tests/fixtures/world/support.rs"]
pub mod world;
