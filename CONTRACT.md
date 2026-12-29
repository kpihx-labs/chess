# Runtime Contract

> **Status: Prototype (not installed on this PC).** This contract documents the v1.0.0 prototype behavior and is **subject to redesign** before any reinstall or next release. Required redesign: eliminate terminal flickering (`scintillement`) with double-buffering / differential rendering; replace piece and board rendering with high-craft Unicode/ASCII/pixel art; keep inline help & controls always accessible around the board; revisit the AI engine architecture and play feel. See [TODO.md](TODO.md).

## Rules

- Every accepted move comes from Vendetta's legal move generator.
- Checkmate, stalemate, repetition, fifty-move, and insufficient-material results come from the engine game state.
- Promotions choose queen when multiple legal promotions share the selected destination.
- A timeout freezes the position and identifies the side that lost on time.

## Engine

- Target Elo is validated within 600–2600.
- Search uses Vendetta's Elo-to-skill mapping and a clock-derived bounded move time.
- Lower levels deliberately select lower-ranked MultiPV lines; higher levels select the principal line.
- UI telemetry reports the actual returned score, depth, nodes, and elapsed search time.

## Interface

- The complete board always remains visible; cells expand with terminal geometry.
- Wide terminals add clocks, history, and engine telemetry without shrinking the board.
- Local play undoes one ply; engine play undoes a complete human-engine turn.
- Undo restores board state and both clocks.
- Terminal state and mouse capture are restored on normal exit.

## Prototype caveats (to be resolved in redesign)

- Full-frame redraws cause visible terminal flickering (`scintillement`); the interface contract must move to buffered/differential rendering.
- Piece and board visuals are not of acceptable craft and must be redesigned.
- Controls are not persistently documented on screen; inline help around the board is required.
- Engine search coupling and play feel require architectural review.
