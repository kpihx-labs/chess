# Interface verification

The captures were produced from the locked release binary using the test scripts in `tests/`.

| Capture | Scenario |
|---|---|
| [Wide terminal](terminal-wide.png) · [text](terminal-wide.txt) | 111 × 34 PTY cells. Played `e4 d5` with keyboard and mouse, then ran Vendetta analysis. |
| [Compact terminal](terminal-compact.png) · [text](terminal-compact.txt) | Resized the same running terminal to 43 × 21 cells after undo. |
| [Desktop Chromium](chromium-desktop.png) | 1440 × 1000 viewport. Played `e4 d5 exd5 Nf6`, reviewed a ply, flipped the board and analyzed the live position. |
| [Mobile Chromium](chromium-mobile.png) | 390 × 844 touch viewport at 2× density. Played `d4`, selected the black knight and switched to the light theme. |

The terminal PNGs are rasterized from the application's ANSI output captured through a POSIX PTY. The PTY suite also checks differential updates, monochrome squares, underpromotion, and restoration of the previous terminal mode. Chromium 161 exercises click, drag, keyboard and touch, checks the legal-move indicators and check state, imports and exports notation, claims a draw by an announced move, promotes a pawn, and executes a premove after a native engine reply. The optional UCI check ran against Stockfish 17.1.
