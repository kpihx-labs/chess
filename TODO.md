# TODO

## Status: Prototype (not installed on this PC)

`chess` is **isolated at prototype stage**. The installed `~/.cargo/bin/chess` binary was removed with trash-safe `rm`, and no config/data directories are installed. The v1.0.0 code is kept here as a working research prototype only — **do not reinstall or present it as a finished product** until the redesign below is complete.

## Required redesign before any reinstall or next release

1. **Eliminate terminal flickering (`scintillement`).**
   Replace the current full-frame redraw loop with proper double-buffering and/or differential rendering: keep a screen back-buffer, emit only changed cells/attributes, avoid clearing the whole screen between frames, and decouple rendering from input/event polling so cursor moves, clocks, and engine telemetry never cause visible flashing. Verify in real terminals at multiple sizes and refresh rates.

2. **Replace the disastrous piece rendering with high-craft visuals.**
   Design a deliberate, legible visual language for the pieces and board: high-craft Unicode/ASCII or pixel-art pieces with consistent weight and silhouette, carefully chosen square colors and border/frame styling, distinct highlights for selection, legal targets, last move, check, and coordinates. Test contrast on both light and dark terminal palettes and at compact geometry as well as wide layouts.

3. **Add clear, always-accessible inline help & controls around the board.**
   Show a persistent, compact control legend / shortcut bar adjacent to (or directly around) the board so the player never has to press `?` or read the README to discover keys. Contextual hints for selection, promotion, undo, flip, and game-end actions should be visible without cluttering the board, and degrade cleanly on narrow terminals.

4. **Revisit and improve the AI engine architecture / play feel.**
   Reassess how the UI drives Vendetta: search scheduling, responsiveness to input while thinking, clock-aware time allocation, strength-tier feel (especially at low Elo), MultiPV weakening behavior, cancellation/undo during a search, and telemetry presentation. Make the engine integration clean, async, and predictable rather than blocking the interface.

## Deferred until after the redesign

- Add an explicit underpromotion chooser while retaining queen as the zero-friction default.
- Add SAN and standards-compliant PGN export once the notation layer is justified by real use.
- Calibrate target Elo empirically with a large automated match set before presenting it as measured rating.
