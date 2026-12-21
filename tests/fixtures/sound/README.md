# SPEC-010 sound fixtures

Synthetic ACM streams A-H from SPEC-010 sections 4.1-4.2, as offset-addressed
hex. Each is a complete file: the 14-byte little-endian header, then the
LSB-first block bitstream. The expected samples and errors are asserted in
`crates/vault-formats/src/acm_tests.rs`. They were authored from the
specification and contain no game audio.

`vorbis/` holds the Ogg Vorbis vectors of SPEC-010 section 6.10, and `vorbis.rs`
the tones, the encoder command and a `chain` helper that joins streams byte for
byte for section 6.14's chained vectors. `mp3/` holds the MP3 vectors M1-M6 of
SPEC-010 section 8.9 and a stock decoder's reference output for each; `mp3.rs`
gives the tones, the encoder command and the tool versions. Every stream is a
tone computed for this project; none is game or third-party audio.
