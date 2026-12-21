//! SPEC-010 §4.3-4.5 and §4.8 name construction, lookup, volume,
//! speech-path, and device-attenuation vectors.
use crate::sfx::*;

#[test]
fn spec010_name_construction_vectors() {
    let character = |animation, weapon, extra| character_name(b"hmjmps", animation, weapon, extra);
    assert_eq!(character(16, 0, 4).unwrap(), b"HMJMPSZQ");
    assert_eq!(character(21, 0, 2).unwrap(), b"HMJMPSYB");
    assert_eq!(character(20, 0, 1).unwrap(), b"HMJMPSBA");
    assert_eq!(character(20, 0, 3).unwrap(), b"HMJMPSZA");
    assert_eq!(
        character(38, 0, 5).unwrap(),
        b"HMJMPSHC",
        "extra supplies weapon 5"
    );
    assert_eq!(character(39, 0, 0), None, "weapon 0 is rejected");
    assert_eq!(character(0, 11, 0), None, "weapon codes 11-15 fail");

    let item = Target::Material(1);
    assert_eq!(
        weapon_name(effect::HIT, b'E', 2, material_letter(effect::HIT, item, 0)).unwrap(),
        b"WHE1MXX1"
    );
    assert_eq!(
        weapon_name(effect::HIT, b'E', 5, material_letter(effect::HIT, item, 0)).unwrap(),
        b"WHE2MXX1"
    );
    assert_eq!(
        weapon_name(
            effect::HIT,
            b'H',
            0,
            material_letter(effect::HIT, Target::Other, 0)
        )
        .unwrap(),
        b"WHH1FXX1"
    );
    assert_eq!(
        weapon_name(effect::HIT, b'H', 0, material_letter(effect::HIT, item, 6)).unwrap(),
        b"WHH1XXX1"
    );
    assert_eq!(
        weapon_name(effect::ATTACK, b'H', 3, b'X').unwrap(),
        b"WAH2XXX1"
    );
    assert_eq!(
        weapon_name(effect::READY, b'A', 3, b'X').unwrap(),
        b"WRA1XXX1"
    );
    assert_eq!(
        weapon_name(effect::OUT_OF_AMMO, b'A', 5, b'X').unwrap(),
        b"WOA1XXX1"
    );
    assert_eq!(
        weapon_name(effect::ATTACK, 0, 2, b'X').unwrap(),
        b"WA",
        "zero ends the name"
    );
    // Materials: glass/metal/plastic M, wood W, dirt/stone/cement S,
    // leather and no material F; only hits with a target take a letter.
    let letters: Vec<u8> = (0..8)
        .map(|material| material_letter(effect::HIT, Target::Material(material), 0))
        .collect();
    assert_eq!(letters, b"MMMWSSSF");
    assert_eq!(material_letter(effect::HIT, Target::None, 0), b'X');
    assert_eq!(material_letter(effect::FLIGHT, item, 0), b'X');
    assert_eq!(material_letter(effect::HIT, item, 3), b'X');
    assert_eq!(material_letter(effect::HIT, item, 5), b'X');

    assert_eq!(
        open_name(Opened::Scenery(Some(b'C')), 1).unwrap(),
        b"SCDOORSC"
    );
    assert_eq!(open_name(Opened::Scenery(None), 0).unwrap(), b"SODOORSA");
    assert_eq!(open_name(Opened::Item(b'B'), 0).unwrap(), b"IOCNTNRB");
    assert_eq!(open_name(Opened::Item(0), 0).unwrap(), b"IOCNTNR");
    assert_eq!(open_name(Opened::Item(b'b'), 2).unwrap(), b"ILCNTNRB");
    assert_eq!(ambient_name(b"wind"), b"A  WIND1");
    assert_eq!(interface_name(b"button"), b"NBUTTON1");
    assert_eq!(
        ambient_name(b"thunder12"),
        b"ATHUNDER121",
        "never truncated"
    );
    assert_eq!(scenery_name(1, 4, b"ab").unwrap(), b"SPU  AB1");
    assert_eq!(scenery_name(0, 0, b"doors").unwrap(), b"SAODOORS1");
    // Action and effect codes beyond the letter tables have no name.
    assert_eq!(open_name(Opened::Item(b'A'), 5), None);
    assert_eq!(scenery_name(0, 9, b"x"), None);
    assert_eq!(weapon_name(5, b'A', 2, b'X'), None);
}

/// Request, owner, attempt order, and resolved stem.
type LookupCase<'a> = (&'a [u8], Option<Owner>, &'a [&'a [u8]], Option<&'a [u8]>);

#[test]
fn spec010_lookup_vectors() {
    let files: [&[u8]; 5] = [
        b"HMXXXXAN",
        b"HFXXXXAA",
        b"HMXXXXAA",
        b"MAMTNTAN",
        b"IB1P1XX1",
    ];
    let exists = |stem: &[u8]| files.iter().any(|file| file.eq_ignore_ascii_case(stem));
    let male = Some(Owner {
        critter: true,
        female: false,
    });
    let female = Some(Owner {
        critter: true,
        female: true,
    });
    let cases: [LookupCase; 8] = [
        (
            b"HAPOWRAA",
            male,
            &[b"HAPOWRAA", b"HMXXXXAA"],
            Some(b"HMXXXXAA"),
        ),
        (
            b"HAPOWRAA",
            female,
            &[b"HAPOWRAA", b"HFXXXXAA"],
            Some(b"HFXXXXAA"),
        ),
        (
            b"HFCMBTAN",
            male,
            &[b"HFCMBTAN", b"HFXXXXAN", b"HMXXXXAN"],
            Some(b"HMXXXXAN"),
        ),
        (
            b"NACHLDAA",
            female,
            &[b"NACHLDAA", b"HFXXXXAA"],
            Some(b"HFXXXXAA"),
        ),
        (b"HAPOWRAA", None, &[b"HAPOWRAA"], None),
        (
            b"MALIEUAN",
            None,
            &[b"MALIEUAN", b"MAMTNTAN"],
            Some(b"MAMTNTAN"),
        ),
        (b"malieuan", None, &[b"malieuan"], None),
        (b"ib1p1xx1", None, &[b"ib1p1xx1"], Some(b"ib1p1xx1")),
    ];
    for (name, owner, attempts, resolved) in cases {
        let found = lookup(name, owner, exists);
        assert_eq!(
            found.attempts,
            attempts,
            "{}",
            String::from_utf8_lossy(name)
        );
        assert_eq!(found.resolved.as_deref(), resolved);
    }
    // A non-critter owner takes no gender alias; MAMTN2 aliases too.
    let item = Some(Owner {
        critter: false,
        female: false,
    });
    assert_eq!(lookup(b"HAPOWRAA", item, exists).attempts.len(), 1);
    assert_eq!(
        lookup(b"MAMTN2AN", None, exists).resolved.as_deref(),
        Some(b"MAMTNTAN".as_slice())
    );
    // A name shorter than 7 characters gives an empty tail.
    assert_eq!(
        lookup(b"HA", male, |_| false).attempts,
        [b"HA".to_vec(), b"HMXXXX".to_vec()]
    );
    assert_eq!(effect_path(b"HMXXXXAA"), "sound/sfx/HMXXXXAA.ACM");
}

#[test]
fn spec010_relative_volume_and_speech_paths() {
    for (distance, perception, relative, applied) in [
        (5, 5, 32767, 16383),
        (6, 5, 28399, 14199),
        (9, 5, 15292, 7645),
        (10, 5, 10922, 5460),
        (7, 4, 16384, 8191),
        (3, 0, 10922, 5460),
        (0, 0, 32767, 16383),
    ] {
        let volume = relative_volume(false, distance, perception);
        assert_eq!(volume, relative, "d {distance} P {perception}");
        assert_eq!(applied_volume(volume, 16383), applied);
    }
    assert_eq!(relative_volume(true, 40, 1), FULL_VOLUME);

    // Speech: the sound field before its first dot, at most 8 characters.
    assert_eq!(speech_stem(b"vic_12.lip"), b"vic_12");
    assert_eq!(speech_stem(b"abcdefghij"), b"abcdefgh");
    assert_eq!(speech_stem(b"abcdefgh"), b"abcdefgh", "8 characters work");
    assert_eq!(
        speech_path(b"aradesh", b"ara_101.acm").unwrap(),
        "sound/speech/aradesh/ara_101.ACM"
    );
    assert_eq!(speech_path(b"bad.stem", b"x"), None);
    assert_eq!(
        narration_path(b"narrator\\options"),
        "sound/speech/narrator/options.ACM"
    );
}

#[test]
fn spec010_multihex_effect_distance() {
    // §3.11 step 3: minus 1 for each multi-hex object, not below 0.
    assert_eq!(effect_distance(6, [false, false]), 6);
    assert_eq!(effect_distance(6, [true, false]), 5);
    assert_eq!(effect_distance(6, [false, true]), 5);
    assert_eq!(effect_distance(6, [true, true]), 4);
    assert_eq!(effect_distance(1, [true, true]), 0);
    assert_eq!(effect_distance(0, [true, false]), 0);
}

#[test]
fn spec010_volume_level_vectors() {
    // §4.8: (master M, level L, v, A).
    let effect = applied_volume(FAR_VOLUME, 22281);
    assert_eq!(effect, 7426);
    let music = music_level(22281);
    assert_eq!(music, 20944);
    let speech = speech_level(22281);
    assert_eq!(speech, 15373);
    for (master, level, volume, decibels) in [
        (22281, 22281, 15150, -1112),
        (22281, effect, 5049, -2698),
        (22281, music, 14241, -1202),
        (22281, speech, 10453, -1648),
        (22281, LIBRARY_LEVEL, 22281, -556),
        (32767, 32, 32, -9999),
        (32767, 31, 31, -10000),
        (0, 32767, 0, -10000),
        (0, 1, 0, -10000),
    ] {
        assert_eq!(device_volume(master, level), volume, "M {master} L {level}");
        assert_eq!(attenuation(volume), decibels, "v {volume}");
        assert_eq!(device_attenuation(master, level), decibels);
    }
    // Movie audio: v = trunc(0.94 x music_volume), unscaled by master.
    assert_eq!(attenuation(music_level(22281)), -645);
    // v is capped at 32767; full volume is 0 dB.
    assert_eq!(device_volume(32767, 32767), 32767);
    assert_eq!(attenuation(32767), 0);
    // The double-precision products: 0.69 x 300 truncates to 206.
    assert_eq!(speech_level(300), 206);
    assert_eq!(speech_level(32767), 22609);
    assert_eq!(speech_level(0), 0);
    assert_eq!(music_level(32767), 30800);
    assert_eq!(music_level(1), 0);
    // Amplitude 10^(A / 2000): every 2000 is a factor of 10.
    assert!((attenuation_gain(-2000) - 0.1).abs() < 1e-6);
    assert_eq!(attenuation_gain(0), 1.0);
}

/// Owner brief `docs/ogg-audio-streaming.md` section 3.1 and vector E:
/// the layered audio lookup, over in-memory trees, a memory mount's
/// layers (SPEC-023 section 3.4) and folder layers.
mod ogg_lookup {
    use crate::sfx::*;
    use crate::{
        ByteSource, LayeredVfs, MAX_ASSET_BYTES, MemoryDir, MemoryMount, ModLayer, Vfs, VfsError,
    };
    use std::sync::Arc;

    /// Each tree as (path, bytes) pairs, base first, then the layers
    /// lowest first.
    type Trees<'a> = [&'a [(&'a str, &'a [u8])]];

    fn tree(files: &[(&str, &[u8])]) -> MemoryDir {
        MemoryDir::new(
            files
                .iter()
                .map(|(path, bytes)| (*path, ByteSource::new(bytes.to_vec()).unwrap())),
        )
        .unwrap()
    }
    fn layer_name(index: usize) -> String {
        format!("layer{}", index + 1)
    }
    /// The trees as a `LayeredVfs` of memory layers.
    fn layered(trees: &Trees) -> Arc<dyn Vfs> {
        let layers = trees[1..]
            .iter()
            .enumerate()
            .map(|(index, files)| ModLayer::from_tree(layer_name(index), tree(files)))
            .collect();
        Arc::new(LayeredVfs::new(Arc::new(tree(trees[0])), layers))
    }
    /// The trees as a SPEC-023 section 3.4 memory mount.
    fn mounted(trees: &Trees) -> Arc<dyn Vfs> {
        Arc::new(
            MemoryMount {
                loose: Some(tree(trees[0])),
                layers: trees[1..]
                    .iter()
                    .enumerate()
                    .map(|(index, files)| (layer_name(index), tree(files)))
                    .collect(),
                ..Default::default()
            }
            .mount()
            .unwrap(),
        )
    }
    /// The trees as folders: the base mounted plain and each layer as a
    /// loose folder layer.
    #[cfg(feature = "host-fs")]
    fn folders(trees: &Trees) -> (tempfile::TempDir, Arc<dyn Vfs>) {
        use crate::LocalDirProvider;
        let dir = tempfile::tempdir().unwrap();
        for (index, files) in trees.iter().enumerate() {
            let root = dir.path().join(index.to_string());
            std::fs::create_dir_all(&root).unwrap();
            for (path, bytes) in *files {
                let file = root.join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, bytes).unwrap();
            }
        }
        let mount = |index: usize| LocalDirProvider::mount(dir.path().join(index.to_string()));
        let layers = (1..trees.len())
            .map(|index| {
                ModLayer::new(
                    layer_name(index - 1),
                    Some(mount(index).unwrap()),
                    None,
                    None,
                )
            })
            .collect();
        let vfs = Arc::new(LayeredVfs::new(Arc::new(mount(0).unwrap()), layers));
        (dir, vfs)
    }
    /// Every mount style of `trees`.
    fn mounts(trees: &Trees, check: impl Fn(&str, &dyn Vfs)) {
        check("memory layers", &*layered(trees));
        check("memory mount", &*mounted(trees));
        #[cfg(feature = "host-fs")]
        {
            let (_dir, vfs) = folders(trees);
            check("folder layers", &*vfs);
        }
    }
    fn served(vfs: &dyn Vfs, path: &str) -> (AudioCodec, Vec<u8>, Option<String>, String) {
        let file = read_audio(vfs, path, MAX_ASSET_BYTES).unwrap();
        (file.codec, file.bytes, file.layer, file.path)
    }

    const BASE: (&str, &[u8]) = ("sound/sfx/a.acm", b"base acm");

    #[test]
    fn vector_e_layer_ogg_over_base_acm() {
        // Base `a.acm`, layer 1 `a.ogg`, layer 2 nothing: layer 1's Ogg.
        let trees: &Trees = &[&[BASE], &[("sound/sfx/a.ogg", b"layer ogg")], &[]];
        mounts(trees, |style, vfs| {
            let (codec, bytes, layer, path) = served(vfs, &effect_path(b"a"));
            assert_eq!(codec, AudioCodec::Ogg, "{style}");
            assert_eq!(bytes, b"layer ogg", "{style}");
            assert_eq!(layer.as_deref(), Some("layer1"), "{style}");
            assert_eq!(path, "sound/sfx/a.OGG", "{style}: the request's case");
            assert!(layer_ogg(vfs, &effect_path(b"a")), "{style}");
            assert!(layer_ogg(vfs, "SOUND/SFX/A.acm"), "{style}: case folds");
        });
    }

    #[test]
    fn vector_e_no_layers_reads_the_base_acm() {
        let trees: &Trees = &[&[BASE, ("sound/sfx/b.ogg", b"base ogg")]];
        mounts(trees, |style, vfs| {
            assert_eq!(
                served(vfs, &effect_path(b"A")),
                (
                    AudioCodec::Acm,
                    b"base acm".to_vec(),
                    None,
                    "sound/sfx/A.ACM".into()
                ),
                "{style}"
            );
            // The base data is never searched for `.ogg`, whatever the
            // request names.
            assert!(!layer_ogg(vfs, "sound/sfx/b.acm"), "{style}");
            assert!(matches!(
                read_audio(vfs, "sound/sfx/b.acm", MAX_ASSET_BYTES),
                Err(VfsError::NotFound(_))
            ));
            assert!(matches!(
                read_audio(vfs, "sound/sfx/b.ogg", MAX_ASSET_BYTES),
                Err(VfsError::NotFound(_))
            ));
        });
    }

    #[test]
    fn vector_e_a_higher_layers_acm_wins() {
        let trees: &Trees = &[
            &[BASE],
            &[("sound/sfx/a.ogg", b"layer ogg")],
            &[("sound/sfx/a.acm", b"layer 2 acm")],
        ];
        mounts(trees, |style, vfs| {
            let (codec, bytes, layer, _) = served(vfs, &effect_path(b"a"));
            assert_eq!(
                (codec, bytes, layer.as_deref()),
                (AudioCodec::Acm, b"layer 2 acm".to_vec(), Some("layer2")),
                "{style}"
            );
        });
    }

    #[test]
    fn one_layer_holding_both_plays_its_acm() {
        let trees: &Trees = &[
            &[BASE],
            &[
                ("sound/sfx/a.ogg", b"ogg"),
                ("sound/sfx/a.acm", b"layer acm"),
            ],
        ];
        mounts(trees, |style, vfs| {
            let (codec, bytes, ..) = served(vfs, "sound/sfx/a.ACM");
            assert_eq!(
                (codec, bytes),
                (AudioCodec::Acm, b"layer acm".to_vec()),
                "{style}"
            );
        });
    }

    #[test]
    fn library_names_ending_ogg_read_from_the_layers_only() {
        let trees: &Trees = &[
            &[("sound/sfx/base.ogg", b"base")],
            &[("sound/sfx/loop.ogg", b"layer")],
        ];
        mounts(trees, |style, vfs| {
            let (codec, bytes, layer, _) = served(vfs, "SOUND\\SFX\\LOOP.OGG");
            assert_eq!(
                (codec, bytes, layer.as_deref()),
                (AudioCodec::Ogg, b"layer".to_vec(), Some("layer1")),
                "{style}"
            );
            assert!(
                matches!(
                    read_audio(vfs, "sound/sfx/base.ogg", MAX_ASSET_BYTES),
                    Err(VfsError::NotFound(_))
                ),
                "{style}"
            );
            // Any other name reads as before, as ACM.
            assert!(read_audio(vfs, "sound/sfx/loop.wav", MAX_ASSET_BYTES).is_err());
        });
    }

    /// Owner brief section 5 item 5: with layers but no `.ogg` in any, and
    /// with no layers, every request reads exactly the bytes a plain read
    /// gives, from the same place.
    #[test]
    fn without_a_layer_ogg_every_request_reads_what_it_did() {
        let base: &[(&str, &[u8])] = &[
            BASE,
            ("sound/speech/synth/hello.acm", b"speech"),
            ("sound/music/track.acm", b"music"),
            ("sound/sfx/loop.raw", b"raw"),
        ];
        let layer: &[(&str, &[u8])] =
            &[("sound/sfx/a.acm", b"override"), ("text/readme.txt", b"x")];
        for trees in [&[base][..], &[base, layer][..]] {
            mounts(trees, |style, vfs| {
                for path in [
                    "sound/sfx/a.acm",
                    "SOUND/SPEECH/SYNTH/HELLO.ACM",
                    "sound/music/track.acm",
                    "sound/sfx/loop.raw",
                    "sound/sfx/missing.acm",
                ] {
                    let plain = vfs.read_with_layer(path, MAX_ASSET_BYTES);
                    let audio = read_audio(vfs, path, MAX_ASSET_BYTES);
                    match (plain, audio) {
                        (Ok((bytes, layer)), Ok(file)) => {
                            assert_eq!(
                                (file.codec, file.bytes, file.layer),
                                (AudioCodec::Acm, bytes, layer)
                            );
                            assert_eq!(file.path, path);
                        }
                        (Err(VfsError::NotFound(_)), Err(VfsError::NotFound(_))) => {}
                        other => panic!("{style} {path}: {other:?}"),
                    }
                }
            });
        }
    }

    /// Each attempted stem of the SPEC-010 section 3.9 alias chain counts as
    /// present when its `.acm` exists or a layer holds its `.ogg`.
    #[test]
    fn the_alias_chain_looks_each_stem_up_by_the_layer_rule() {
        let trees: &Trees = &[&[], &[("sound/sfx/mamtntan.ogg", b"alias ogg")]];
        let vfs = layered(trees);
        let exists = |stem: &[u8]| {
            let path = effect_path(stem);
            vfs.read_with_layer(&path, 16).is_ok() || layer_ogg(&*vfs, &path)
        };
        let found = lookup(b"MALIEUAN", None, exists);
        assert_eq!(found.resolved.as_deref(), Some(&b"MAMTNTAN"[..]));
        let file = read_audio(&*vfs, &effect_path(b"MAMTNTAN"), MAX_ASSET_BYTES).unwrap();
        assert_eq!(
            (file.codec, file.bytes),
            (AudioCodec::Ogg, b"alias ogg".to_vec())
        );
    }

    #[test]
    fn ogg_companions_keep_the_extension_case() {
        assert_eq!(
            ogg_companion("sound/sfx/A.ACM").as_deref(),
            Some("sound/sfx/A.OGG")
        );
        assert_eq!(
            ogg_companion("sound/music/x.acm").as_deref(),
            Some("sound/music/x.ogg")
        );
        assert_eq!(
            ogg_companion("sound/music/x.Acm").as_deref(),
            Some("sound/music/x.ogg")
        );
        assert_eq!(ogg_companion("x.ogg"), None);
        assert_eq!(ogg_companion("acm"), None);
    }

    /// SPEC-010 Revision 4 §8.5: a layer's `.mp3` beside an `.acm` name
    /// serves music, effect and speech requests, in the request's case.
    #[test]
    fn spec010_rev4_layer_mp3_beside_an_acm_name() {
        let trees: &Trees = &[
            &[
                BASE,
                ("sound/music/track.acm", b"base music"),
                ("sound/speech/synth/hello.acm", b"base speech"),
            ],
            &[
                ("sound/sfx/a.mp3", b"layer mp3"),
                ("sound/music/track.mp3", b"music mp3"),
                ("sound/speech/synth/hello.mp3", b"speech mp3"),
            ],
        ];
        mounts(trees, |style, vfs| {
            for (request, served_path, bytes) in [
                ("sound/sfx/a.ACM", "sound/sfx/a.MP3", &b"layer mp3"[..]),
                (
                    "sound/music/track.acm",
                    "sound/music/track.mp3",
                    b"music mp3",
                ),
                (
                    "SOUND/SPEECH/SYNTH/HELLO.ACM",
                    "SOUND/SPEECH/SYNTH/HELLO.MP3",
                    b"speech mp3",
                ),
            ] {
                let (codec, read, layer, path) = served(vfs, request);
                assert_eq!(
                    (codec, read, layer.as_deref(), path.as_str()),
                    (AudioCodec::Mp3, bytes.to_vec(), Some("layer1"), served_path),
                    "{style} {request}"
                );
                assert!(layer_companion(vfs, request), "{style} {request}");
                assert!(!layer_ogg(vfs, request), "{style} {request}");
                assert!(layers_hold_audio(vfs, request), "{style} {request}");
            }
        });
    }

    /// §8.5: in one layer the `.acm` wins, then the `.ogg`, then the
    /// `.mp3`; across layers the highest layer holding any of them serves.
    #[test]
    fn spec010_rev4_ogg_wins_over_mp3() {
        let trees: &Trees = &[
            &[BASE],
            &[
                ("sound/sfx/b.ogg", b"low ogg"),
                ("sound/sfx/c.acm", b"low acm"),
            ],
            &[
                ("sound/sfx/a.mp3", b"mp3"),
                ("sound/sfx/a.ogg", b"ogg"),
                ("sound/sfx/b.mp3", b"high mp3"),
                ("sound/sfx/c.mp3", b"c mp3"),
                ("sound/sfx/c.acm", b"c acm"),
            ],
        ];
        mounts(trees, |style, vfs| {
            for (request, codec, bytes) in [
                ("sound/sfx/a.acm", AudioCodec::Ogg, &b"ogg"[..]),
                ("sound/sfx/b.acm", AudioCodec::Mp3, b"high mp3"),
                ("sound/sfx/c.acm", AudioCodec::Acm, b"c acm"),
            ] {
                let (found, read, layer, _) = served(vfs, request);
                assert_eq!(
                    (found, read, layer.as_deref()),
                    (codec, bytes.to_vec(), Some("layer2")),
                    "{style} {request}"
                );
            }
        });
    }

    /// §8.5: the base data is never searched for `.mp3`; with no `.ogg`
    /// or `.mp3` in a layer every request reads what it did; a name ending
    /// `.mp3` is read as named, from the layers only.
    #[test]
    fn spec010_rev4_mp3_lookup_changes_nothing_without_a_layer_mp3() {
        let trees: &Trees = &[
            &[BASE, ("sound/sfx/b.mp3", b"base mp3")],
            &[("sound/sfx/loop.mp3", b"layer")],
        ];
        mounts(trees, |style, vfs| {
            assert_eq!(
                served(vfs, "sound/sfx/a.acm"),
                (
                    AudioCodec::Acm,
                    b"base acm".to_vec(),
                    None,
                    "sound/sfx/a.acm".into()
                ),
                "{style}"
            );
            assert!(!layer_companion(vfs, "sound/sfx/b.acm"), "{style}");
            assert!(matches!(
                read_audio(vfs, "sound/sfx/b.acm", MAX_ASSET_BYTES),
                Err(VfsError::NotFound(_))
            ));
            assert!(matches!(
                read_audio(vfs, "sound/sfx/b.mp3", MAX_ASSET_BYTES),
                Err(VfsError::NotFound(_))
            ));
            let (codec, bytes, layer, _) = served(vfs, "SOUND\\SFX\\LOOP.MP3");
            assert_eq!(
                (codec, bytes, layer.as_deref()),
                (AudioCodec::Mp3, b"layer".to_vec(), Some("layer1")),
                "{style}"
            );
        });
    }

    #[test]
    fn spec010_rev4_mp3_companions_keep_the_extension_case() {
        assert_eq!(
            mp3_companion("sound/sfx/A.ACM").as_deref(),
            Some("sound/sfx/A.MP3")
        );
        assert_eq!(
            mp3_companion("sound/music/x.acm").as_deref(),
            Some("sound/music/x.mp3")
        );
        assert_eq!(mp3_companion("x.mp3"), None);
        assert_eq!(named_codec("a/b.Mp3"), Some(AudioCodec::Mp3));
        assert_eq!(named_codec("a/b.OGG"), Some(AudioCodec::Ogg));
        assert_eq!(named_codec("a/b.acm"), None);
    }
}

/// SPEC-010 Revision 3 §7.6 vectors MS-1 to MS-9: mod sound names and the
/// paths they give.
#[test]
fn spec010_rev3_mod_sound_names() {
    assert_eq!(
        mod_speech_path(b"fnv/goodsprings/0012ab_1").unwrap(),
        "sound/speech/fnv/goodsprings/0012ab_1.acm"
    );
    assert_eq!(
        mod_speech_path(b"bark-01.ogg").unwrap(),
        "sound/speech/bark-01.ogg"
    );
    assert_eq!(
        mod_speech_path(b"Line.ACM").unwrap(),
        "sound/speech/Line.ACM"
    );
    assert_eq!(mod_speech_path(b""), Err(ModNameError::Empty));
    assert_eq!(mod_speech_path(b"/abs"), Err(ModNameError::Absolute));
    assert_eq!(mod_speech_path(b"a/../b"), Err(ModNameError::Segment));
    assert_eq!(mod_speech_path(b"a//b"), Err(ModNameError::Segment));
    assert_eq!(mod_speech_path(b"a/"), Err(ModNameError::Segment));
    assert_eq!(mod_speech_path(b"a\\b"), Err(ModNameError::Backslash));
    assert_eq!(mod_speech_path(b"a b"), Err(ModNameError::Character(b' ')));
    assert_eq!(mod_speech_path(b"a:b"), Err(ModNameError::Character(b':')));
    assert_eq!(
        mod_ogg_effect_path(b"fnv/door.OGG").as_deref(),
        Some("sound/sfx/fnv/door.OGG")
    );
    assert_eq!(mod_ogg_effect_path(b"WAE1XXX1"), None);
}

/// SPEC-010 Revision 4 §8.5: mod sound names ending `.mp3` name the file
/// itself, as `.ogg` names do.
#[test]
fn spec010_rev4_mod_sound_names_ending_mp3() {
    assert_eq!(
        mod_speech_path(b"bark-01.mp3").unwrap(),
        "sound/speech/bark-01.mp3"
    );
    assert_eq!(
        mod_speech_path(b"fnv/Line.MP3").unwrap(),
        "sound/speech/fnv/Line.MP3"
    );
    assert_eq!(
        mod_named_effect_path(b"fnv/door.MP3").as_deref(),
        Some("sound/sfx/fnv/door.MP3")
    );
    assert_eq!(
        mod_named_effect_path(b"fnv/door.ogg").as_deref(),
        Some("sound/sfx/fnv/door.ogg")
    );
    assert_eq!(mod_named_effect_path(b"WAE1XXX1"), None);
    assert_eq!(mod_ogg_effect_path(b"fnv/door.mp3"), None);
}
