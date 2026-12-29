# Changelog

## Prototype status - 2026-12-29

- Isolated to prototype stage; uninstalled from this PC (trash-safe removal of `~/.cargo/bin/chess` and any config/data dirs).
- Documented required redesign in TODO.md: eliminate terminal flickering (`scintillement`) via double-buffering/differential rendering, replace piece/board rendering with high-craft visuals, add always-accessible inline help & controls around the board, and revisit the AI engine architecture and play feel.

## 1.0.0 - 2026-11-05

- Ship responsive local 1v1 and human-versus-engine terminal chess.
- Integrate Vendetta's full legal rules and high-performance Rust search engine.
- Add target Elo 600–2600, calibrated skill mapping, MultiPV weakening, engine telemetry, and configurable sides.
- Add chess clocks with increments, timeout detection, clock-aware undo, history, board flip, mouse input, and frozen results.
- Add strict local checks, dual-remote release, and native Cargo installation.
