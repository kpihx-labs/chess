# Runtime contract

## Game session

- The terminal and web share the same in-process `Game` API. A mutation uses a legal move from the current position. The web rejects mutations submitted against a stale position revision.
- Standard and Chess960 use cozy-chess for legality. Castling, en passant and promotion availability respect the session rules. Both interfaces expose underpromotions.
- Standard defaults end play on checkmate, stalemate, detected insufficient material, fivefold repetition or 75 moves. Threefold and 50 moves can be claimed before playing the selected qualifying move or after reaching the qualifying position. Checkmate takes precedence.
- The clock starts on the first accepted move, or when the engine starts the opening turn. The active side alone loses time. An accepted move receives its increment. Flag fall freezes the clocks and can draw if the opponent lacks mating material.
- Undo rolls back one local ply or returns engine play to the human's previous decision, and restores the clock balances at the start of that turn.
- PGN and FEN imports commit only after validation. The PGN exchange covers one mainline and its tag pairs. Web games live in memory and browser tabs share the current session on a server.

## Search

- Only one search runs per game at a time. It runs outside the frontend event loop and stale results from an old position are discarded.
- Engine telemetry reports the search source, score from White's perspective, depth, time and nodes. Analysis can target a historical position. Engine moves are validated against the shared game rules before application.
- Standard native search uses Vendetta. Optional UCI uses a local executable chosen at startup, with bounded startup and response waits. Variant search uses the same legal-move rules as the session.

## Interfaces

- The terminal's differential buffer preserves unchanged cells. At 22 × 16 cells or more it shows the whole board, coordinates, clock balances, status and a shortcut legend.
- The terminal supports keyboard and mouse input, viewport resize, and restoration of the previous terminal screen and input mode on quit.
- The responsive web view serves its assets on loopback. It supports pointer and keyboard moves, one validated premove, ply review, analysis, theme and notation exchange.
