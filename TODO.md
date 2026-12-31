# TODO

## Validation beyond the redesign

- Calibrate the native Elo profiles with a reproducible engine tournament. Measure Chess960 strength separately.
- Expand dead-position adjudication beyond common insufficient-material cases, particularly locked positions where no series of legal moves can lead to mate.
- Expand PGN coverage to preserve recursive annotation variations, comments and multiple games.
- Exercise the terminal with additional emulators and glyph fonts, and the web interface on physical mobile devices.

The redesign now provides a shared Rust session, a differential TUI, a responsive web interface, Standard and Chess960, notation exchange and optional UCI analysis. The runtime contract is in [CONTRACT.md](CONTRACT.md). Test captures are in [work/proofs](work/proofs).
