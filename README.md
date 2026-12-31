# Chess

Play a local game or face an engine in your terminal or browser. Both interfaces use the same Rust game session for move legality, notation, clocks, results and engine work.

## Run

```sh
cargo run --release --locked -- --vs human --time 5+3
cargo run --release --locked -- web --elo 2200 --time 10+2
```

Open the URL printed by `chess web`. The server tries port 8765 and falls back to a free port. Use `--port 0` to request a free port immediately. The server listens on loopback and hosts one in-memory game, which the browser tabs for that server share. Export a PGN to keep the game. The terminal runs its own local session and uses larger pixel pieces when the viewport fits them. The application serves its own web assets and works offline.

| Action | Terminal | Browser |
|---|---|---|
| Move | Arrows or `hjkl`, then Space or Enter. Left click selects or moves | Click, drag, or use arrow keys and Enter on the board |
| Promotion | Choose a displayed piece letter. Enter selects the default | Choose a piece in the promotion dialog |
| Flip / undo / new | `F` / `U` / `N` | Board controls, `F` / `U` |
| Review | `[` / `]`, Home / End | Click SAN or use review controls, `[` / `]`, Home / End |
| Analyze / claim draw | `A` / `D` | Analyze / Claim draw |
| Help / quit | `?` / `Q` or Ctrl+C | Close the browser tab and stop the server with Ctrl+C |

To claim a draw by an announced move, activate Claim draw and select one of the highlighted moves. The claim ends the game at the current position. In the browser, select a piece and destination during the engine turn to queue one premove. Escape cancels it. The game rechecks the move after the engine reply.

The web notation dialog imports and exports six-field FEN and single-game PGN. PGN import uses the mainline and preserves tag pairs. Setup positions and Chess960 castling rights are exported with the game. In Chess960, target the rook to castle. New game restores the startup configuration, including a startup FEN if one was supplied.

## Configuration

```sh
cargo run --release --locked -- --print-config > chess.json
cargo run --release --locked -- web --config chess.json
cargo run --release --locked -- --uci /usr/games/stockfish --elo 2000
```

JSON fields are optional and default to the values printed by `--print-config`. Explicit CLI flags override the file. `--time off` disables the clock. In live play, the clock begins with the first move or when the engine opens, then applies the configured Fischer increment after each accepted move.

| JSON keys | Values |
|---|---|
| `opponent`, `side` | `human` or `computer`, and `white`, `black` or `random` |
| `elo`, `search_ms`, `engine_path` | Target profile 600–2600, search budget 30–5000 ms, optional UCI executable path |
| `timed`, `minutes`, `increment` | Enable clock, minutes per side, Fischer increment in seconds |
| `variant` | `{"kind":"standard"}` or `{"kind":"chess960","index":518}` with an index from 0 to 959 |
| `initial_fen` | Optional starting position. For Chess960 use Shredder-FEN rook-file castling rights |
| `rules` | Toggle `castling`, `en_passant`, `fifty_move`, `repetition`, `insufficient_material` and `auto_claim`. Set `promotions` to a nonempty subset of `qrbn` |
| `theme` | Set `light`, `dark`, `last`, `selected`, `check` and `accent` with `#RRGGBB` colors |
| `god_mode` | Untimed practice with local control of both sides and undo |
| `ascii`, `premoves`, `web_port` | Terminal letter pieces, web premove switch, and loopback port |

Standard defaults implement claimable threefold and 50-move draws, automatic fivefold and 75-move draws, and insufficient-material adjudication. With `auto_claim` enabled, the earlier thresholds also end play automatically. King safety and stalemate remain invariant. The insufficient-material check covers common material classes.

Vendetta supplies the native standard-chess search. Lower profiles use a smaller search depth and may choose a lower-ranked line. Elo is a target profile pending empirical calibration. Stockfish is optional and handled through UCI. Chess960 can use an engine that advertises `UCI_Chess960`, or the built-in variant search. Custom en-passant or promotion rules use the built-in variant search to honor those settings throughout the search tree.

## Verification

`make check` runs formatting, strict Clippy, Rust tests, a locked release build and CLI smoke tests. The browser proof uses Node, Playwright and Chromium. The terminal proof uses a POSIX PTY, Python, pyte and Pillow. For the PNG captures, the proof script uses DejaVu Sans Mono and Noto Sans Symbols 2.

```sh
node tests/browser.cjs
python3 tests/terminal.py
```

The tests use `target/release/chess` by default. Override with `CHESS_BIN`, and use `PLAYWRIGHT_MODULE` or `CHROMIUM_PATH` to select an existing local installation. Set `CHESS_UCI` to an engine executable to include the external UCI check. Captures are in [work/proofs](work/proofs).

Visual references included [Lichess Analysis](https://lichess.org/analysis), [Chess.com Analysis](https://www.chess.com/analysis), [chess-tui](https://github.com/thomas-mauran/chess-tui) and the [Ratatui showcase](https://ratatui.rs/showcase/apps/). Standard draw thresholds follow the [FIDE Laws of Chess](https://handbook.fide.com/chapter/E012023).

## License

Chess is licensed under the Business Source License 1.1. Personal, noncommercial, teaching and academic production use is granted. The client converts to `AGPL-3.0-only` on 2030-11-05. Dependencies and the bundled Inter and JetBrains Mono fonts retain their licenses.

The browser **Controls** dialog accepts a local JSON profile for keyboard
shortcuts, gamepad buttons and signed axes, and touch direction buttons.
Use `code:KeyW` for a physical key position or `w` for its character.
The browser reports all attached keyboards as one input source.
