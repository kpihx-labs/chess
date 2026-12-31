use crate::{
    config::rgb,
    game::{Game, MoveInput, Snapshot, format_clock},
};
use crossterm::{
    ExecutableCommand, QueueableCommand,
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
        MouseButton, MouseEventKind,
    },
    execute,
    terminal::{
        self, BeginSynchronizedUpdate, EndSynchronizedUpdate, EnterAlternateScreen,
        LeaveAlternateScreen,
    },
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Gauge, Paragraph},
};
use std::{
    io::{self, stdout},
    time::Duration,
};

const BG: Color = Color::Rgb(15, 15, 18);
const PANEL: Color = Color::Rgb(25, 25, 29);
const TEXT: Color = Color::Rgb(238, 233, 225);
const DIM: Color = Color::Rgb(173, 168, 161);
const BORDER: Color = Color::Rgb(65, 61, 58);

pub struct App {
    game: Game,
    monochrome: bool,
    cursor: u8,
    selected: Option<u8>,
    flipped: bool,
    promotion: Vec<MoveInput>,
    claim_intended: bool,
    help: bool,
    review: Option<usize>,
    message: Option<String>,
    layout: Layout,
}

#[derive(Default)]
struct Layout {
    board: Rect,
    panel: Rect,
    cell_w: u16,
    cell_h: u16,
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(
            stdout(),
            EnterAlternateScreen,
            EnableMouseCapture,
            crossterm::cursor::Hide
        )?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(
            stdout(),
            crossterm::style::ResetColor,
            DisableMouseCapture,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        let _ = terminal::disable_raw_mode();
    }
}

impl App {
    pub fn new(game: Game) -> Self {
        let flipped = game.initial_flip();
        Self {
            game,
            monochrome: crossterm::style::Colored::ansi_color_disabled(),
            cursor: if flipped { 52 } else { 12 },
            selected: None,
            flipped,
            promotion: Vec::new(),
            claim_intended: false,
            help: false,
            review: None,
            message: None,
            layout: Layout::default(),
        }
    }

    pub fn run(mut self) -> io::Result<()> {
        let _guard = TerminalGuard::enter()?;
        let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
        let mut previous: Option<(_, Snapshot)> = None;
        let mut dirty = true;
        loop {
            self.game.tick();
            let state = self.game.snapshot(self.review);
            let size = terminal.size()?;
            if let Some((old_size, old)) = &previous {
                dirty |= size != *old_size
                    || state.revision != old.revision
                    || state.analysis != old.analysis
                    || state.thinking != old.thinking
                    || state.error != old.error
                    || (state.timed
                        && state.clocks.map(|ms| ms.div_ceil(1000))
                            != old.clocks.map(|ms| ms.div_ceil(1000)));
            }
            if dirty {
                terminal.backend_mut().queue(BeginSynchronizedUpdate)?;
                let result = terminal
                    .draw(|frame| {
                        self.draw(frame, &state);
                        if self.monochrome {
                            for cell in &mut frame.buffer_mut().content {
                                cell.set_fg(Color::Reset).set_bg(Color::Reset);
                            }
                        }
                    })
                    .map(|_| ());
                terminal.backend_mut().execute(EndSynchronizedUpdate)?;
                result?;
                dirty = false;
            }
            if event::poll(Duration::from_millis(80))? {
                let input = event::read()?;
                dirty = match input {
                    Event::Key(key) => key.kind != KeyEventKind::Release,
                    Event::Mouse(mouse) => {
                        matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                    }
                    Event::Resize(..) => true,
                    _ => false,
                };
                if dirty && !self.handle(input, &state) {
                    break;
                }
            }
            previous = Some((size, state));
        }
        Ok(())
    }

    fn square(&self, x: u16, y: u16) -> u8 {
        if self.flipped {
            (8 * y + 7 - x) as u8
        } else {
            (8 * (7 - y) + x) as u8
        }
    }

    fn coordinates(&self, square: u8) -> (u16, u16) {
        let (file, rank) = ((square % 8) as u16, (square / 8) as u16);
        if self.flipped {
            (7 - file, rank)
        } else {
            (file, 7 - rank)
        }
    }

    fn act(&mut self, result: Result<(), String>) {
        self.message = result.err();
    }

    fn select(&mut self, state: &Snapshot) {
        if self.review.is_some() || !self.game.is_human_turn() || state.status.is_some() {
            return;
        }
        if let Some(from) = self.selected {
            let candidates: Vec<_> = state
                .legal
                .iter()
                .copied()
                .filter(|mv| mv.from == from && mv.to == self.cursor)
                .collect();
            if candidates.len() > 1 {
                self.promotion = candidates;
                return;
            }
            if let Some(mv) = candidates.first() {
                self.play(*mv);
                return;
            }
        }
        self.selected = (self.selected != Some(self.cursor)
            && state.legal.iter().any(|mv| mv.from == self.cursor))
        .then_some(self.cursor);
    }

    fn play(&mut self, mv: MoveInput) {
        let result = if self.claim_intended {
            self.game.claim(Some(mv))
        } else {
            self.game.play(mv)
        };
        self.act(result);
        self.selected = None;
        self.claim_intended = false;
        self.promotion.clear();
    }

    fn handle(&mut self, event: Event, state: &Snapshot) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    return false;
                }
                if !self.promotion.is_empty() {
                    match key.code {
                        KeyCode::Esc => self.promotion.clear(),
                        KeyCode::Enter => self.play(
                            self.promotion
                                .iter()
                                .find(|mv| mv.promotion == Some('q'))
                                .copied()
                                .unwrap_or(self.promotion[0]),
                        ),
                        KeyCode::Char(piece) => {
                            if let Some(mv) =
                                self.promotion.iter().find(|mv| mv.promotion == Some(piece))
                            {
                                self.play(*mv);
                            }
                        }
                        _ => {}
                    }
                    return true;
                }
                if self.help && matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
                    self.help = false;
                    return true;
                }
                match key.code {
                    KeyCode::Char('q') => return false,
                    KeyCode::Esc => {
                        self.selected = None;
                        self.claim_intended = false;
                        self.review = None;
                        self.message = None;
                    }
                    KeyCode::Char('?') => self.help = true,
                    KeyCode::Char('f') => self.flipped = !self.flipped,
                    KeyCode::Char('u') => {
                        self.game.undo();
                        self.review = None;
                        self.selected = None;
                        self.claim_intended = false;
                    }
                    KeyCode::Char('n' | 'r') => {
                        let result = self.game.restart();
                        self.act(result);
                        self.review = None;
                        self.selected = None;
                        self.claim_intended = false;
                        self.flipped = self.game.initial_flip();
                    }
                    KeyCode::Char('a') => {
                        let result = self.game.analyze(self.review);
                        self.act(result);
                    }
                    KeyCode::Char('d') if state.claim.is_some() => {
                        let result = self.game.claim(None);
                        self.act(result);
                    }
                    KeyCode::Char('d') if !state.claim_moves.is_empty() => {
                        self.claim_intended = !self.claim_intended
                    }
                    KeyCode::Char('[') | KeyCode::PageUp => {
                        self.review = Some(state.ply.saturating_sub(1));
                        self.selected = None;
                    }
                    KeyCode::Char(']') | KeyCode::PageDown => {
                        self.review =
                            (state.ply + 1 < state.history.len()).then_some(state.ply + 1);
                    }
                    KeyCode::Char('m') | KeyCode::End => self.review = None,
                    KeyCode::Home => self.review = Some(0),
                    KeyCode::Enter | KeyCode::Char(' ') => self.select(state),
                    KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Char('h' | 'j' | 'k' | 'l') => {
                        let (x, y) = self.coordinates(self.cursor);
                        let (x, y) = match key.code {
                            KeyCode::Up | KeyCode::Char('k') => (x, y.saturating_sub(1)),
                            KeyCode::Down | KeyCode::Char('j') => (x, (y + 1).min(7)),
                            KeyCode::Left | KeyCode::Char('h') => (x.saturating_sub(1), y),
                            _ => ((x + 1).min(7), y),
                        };
                        self.cursor = self.square(x, y);
                    }
                    _ => {}
                }
            }
            Event::Mouse(mouse)
                if !self.help
                    && self.promotion.is_empty()
                    && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                    && self.layout.board.contains((mouse.column, mouse.row).into()) =>
            {
                self.cursor = self.square(
                    (mouse.column - self.layout.board.x) / self.layout.cell_w,
                    (mouse.row - self.layout.board.y) / self.layout.cell_h,
                );
                self.select(state);
            }
            _ => {}
        }
        true
    }

    fn draw(&mut self, frame: &mut Frame, state: &Snapshot) {
        let area = frame.area();
        frame.render_widget(Block::default().style(Style::new().bg(BG).fg(TEXT)), area);
        self.layout = Layout::measure(area);
        if self.layout.cell_w == 0 {
            frame.render_widget(
                Paragraph::new("Chess needs 22 × 16 cells · Q Quit").style(Style::new().fg(TEXT)),
                area,
            );
            return;
        }
        let accent = term(&self.game.config.theme.accent);
        let title = Line::from(vec![
            Span::styled(" CHESS ", Style::new().fg(BG).bg(accent).bold()),
            Span::raw("   "),
            Span::styled(
                if self.game.config.timed {
                    format!(
                        "{}+{}",
                        self.game.config.minutes, self.game.config.increment
                    )
                } else {
                    "Untimed".into()
                },
                Style::new().fg(DIM),
            ),
            Span::styled(
                if state.chess960 {
                    "  /  Chess960"
                } else if state.human_white.is_some() {
                    "  /  Engine"
                } else {
                    "  /  Local game"
                },
                Style::new().fg(DIM),
            ),
        ]);
        frame.render_widget(Paragraph::new(title), Rect::new(1, 0, area.width - 2, 1));
        self.draw_board(frame, state);
        self.draw_panel(frame, state, accent);
        let status = if let Some(outcome) = &state.status {
            format!("{}  {}", outcome.result, outcome.reason)
        } else if self.review.is_some() {
            format!("Review  {}/{}", state.ply, state.history.len())
        } else if self.claim_intended {
            "Select the move for your draw claim".into()
        } else if state.thinking && !self.game.is_human_turn() {
            "Engine is thinking".into()
        } else {
            format!(
                "{} to move{}{}",
                if state.white { "White" } else { "Black" },
                if state.check.is_some() {
                    " · Check"
                } else {
                    ""
                },
                if state.claim.is_some() || !state.claim_moves.is_empty() {
                    " · D Claim draw"
                } else {
                    ""
                }
            )
        };
        let status = self
            .message
            .as_deref()
            .or(state.error.as_deref())
            .unwrap_or(&status);
        let legend = if area.width >= 70 {
            "Arrows Move  Space Select  F Flip  U Undo  N New  [ ] Review  ? Help  Q Quit"
        } else if area.width >= 48 {
            "Arrows · Space · F Flip · U Undo · ? Help · Q Quit"
        } else {
            "Space · ? Help · Q Quit"
        };
        frame.render_widget(
            Paragraph::new(status).style(Style::new().fg(accent).bold()),
            Rect::new(1, area.height - 2, area.width - 2, 1),
        );
        frame.render_widget(
            Paragraph::new(legend).style(Style::new().fg(DIM)),
            Rect::new(1, area.height - 1, area.width - 2, 1),
        );
        if self.help || !self.promotion.is_empty() {
            let width = area.width.saturating_sub(4).min(54);
            let height = if self.promotion.is_empty() { 10 } else { 4 };
            let modal = Rect::new(
                (area.width - width) / 2,
                (area.height - height) / 2,
                width,
                height,
            );
            frame.render_widget(Clear, modal);
            let (title, body) = if self.promotion.is_empty() {
                (" Controls ", "Arrows / HJKL   Move cursor\nSpace / Enter   Select or move\nEsc             Cancel / resume live\nF / U / N       Flip / undo / new\n[ / ]           Review previous / next\nA / D           Analyze / claim draw\nQ / Ctrl+C      Quit\n? / Esc         Close help".into())
            } else {
                let choices: Vec<_> = self
                    .promotion
                    .iter()
                    .filter_map(|mv| mv.promotion)
                    .collect();
                (
                    " Promote pawn ",
                    format!(
                        "{}  ·  Enter confirms",
                        choices
                            .iter()
                            .map(|piece| piece.to_ascii_uppercase().to_string())
                            .collect::<Vec<_>>()
                            .join(" / ")
                    ),
                )
            };
            frame.render_widget(
                Paragraph::new(body)
                    .block(
                        Block::bordered()
                            .title(title)
                            .border_style(Style::new().fg(accent)),
                    )
                    .style(Style::new().fg(TEXT).bg(PANEL)),
                modal,
            );
        }
    }

    fn draw_board(&self, frame: &mut Frame, state: &Snapshot) {
        let Layout {
            board,
            cell_w,
            cell_h,
            ..
        } = self.layout;
        let theme = &self.game.config.theme;
        for y in 0..8 {
            for x in 0..8 {
                let square = self.square(x, y);
                let mut background = term(if (x + y) % 2 == 0 {
                    &theme.light
                } else {
                    &theme.dark
                });
                let targets = if self.claim_intended {
                    &state.claim_moves
                } else {
                    &state.legal
                };
                let legal = self.selected.is_some_and(|from| {
                    targets.iter().any(|mv| mv.from == from && mv.to == square)
                });
                if state
                    .last
                    .is_some_and(|mv| mv.from == square || mv.to == square)
                {
                    background = term(&theme.last);
                }
                if self.selected == Some(square) {
                    background = term(&theme.selected);
                }
                if state.check == Some(square) {
                    background = term(&theme.check);
                }
                let rect = Rect::new(board.x + x * cell_w, board.y + y * cell_h, cell_w, cell_h);
                let reversed_square = self.monochrome && (x + y) % 2 == 0;
                let square_style = if reversed_square {
                    Style::new().bg(background).reversed()
                } else {
                    Style::new().bg(background)
                };
                frame.render_widget(Block::default().style(square_style), rect);
                let piece = state.squares[square as usize];
                let high_ink = square_ink(background);
                let glyph = piece
                    .map(|piece| {
                        if self.game.config.ascii {
                            piece
                        } else {
                            silhouette(piece)
                        }
                    })
                    .unwrap_or(if legal { '•' } else { ' ' });
                let row = rect.y + cell_h / 2;
                let highlight = square == self.cursor && self.review.is_none();
                let reverse = highlight ^ reversed_square;
                let mut style = Style::new().fg(high_ink).bg(background).bold();
                if reverse {
                    style = style.reversed();
                } else {
                    style = style.remove_modifier(Modifier::REVERSED);
                }
                let mark = if state.check == Some(square) && self.monochrome {
                    '!'
                } else if legal && piece.is_some() {
                    '×'
                } else if self.selected == Some(square) && self.monochrome {
                    '□'
                } else if highlight {
                    '›'
                } else {
                    ' '
                };
                let pixel_piece =
                    if !self.monochrome && !self.game.config.ascii && cell_w >= 7 && cell_h >= 3 {
                        piece
                    } else {
                        None
                    };
                if let Some(piece) = pixel_piece {
                    draw_piece(frame, rect, piece, background);
                    if mark != ' ' {
                        frame.render_widget(
                            Paragraph::new(mark.to_string()).style(style),
                            Rect::new(rect.x, row, 1, 1),
                        );
                    }
                } else {
                    let with_letter = piece.is_some() && !self.game.config.ascii && cell_w >= 3;
                    let label = if with_letter {
                        format!(
                            "{mark}{glyph}{}",
                            piece.unwrap_or_default().to_ascii_uppercase()
                        )
                    } else {
                        format!("{mark}{glyph}")
                    };
                    let label_width = if with_letter { 3 } else { 2 };
                    frame.render_widget(
                        Paragraph::new(label).style(style),
                        Rect::new(rect.x + (cell_w - label_width) / 2, row, label_width, 1),
                    );
                }
                if x == 0 {
                    frame.render_widget(
                        Paragraph::new(char::from(b'1' + square / 8).to_string())
                            .style(Style::new().fg(DIM)),
                        Rect::new(board.x - 2, row, 1, 1),
                    );
                }
                if y == 7 {
                    frame.render_widget(
                        Paragraph::new(char::from(b'a' + square % 8).to_string())
                            .style(Style::new().fg(DIM)),
                        Rect::new(rect.x + cell_w / 2, board.bottom(), 1, 1),
                    );
                }
            }
        }
    }

    fn draw_panel(&self, frame: &mut Frame, state: &Snapshot, accent: Color) {
        let panel = self.layout.panel;
        if panel.is_empty() {
            let line = if frame.area().width >= 26 {
                format!("White {}  Black {}", clock(state, 0), clock(state, 1))
            } else {
                format!("W {}  B {}", clock(state, 0), clock(state, 1))
            };
            frame.render_widget(
                Paragraph::new(line).style(Style::new().fg(TEXT)),
                Rect::new(2, 1, frame.area().width - 3, 1),
            );
            return;
        }
        let players = if self.flipped { [0, 1] } else { [1, 0] };
        let (first, last) = (players[0], players[1]);
        for (index, row) in [(first, panel.y), (last, panel.bottom() - 3)] {
            let white = index == 0;
            let turn = state.white == white && state.status.is_none();
            let name = if white { " White " } else { " Black " };
            let role = if state.human_white.is_some_and(|human| human != white) {
                "ENGINE"
            } else {
                "PLAYER"
            };
            let line = Line::from(vec![
                Span::styled(
                    clock(state, index),
                    Style::new().bold().fg(if turn { accent } else { TEXT }),
                ),
                Span::styled(format!("  {role}"), Style::new().fg(DIM)),
            ]);
            frame.render_widget(
                Paragraph::new(line).block(card(name, if turn { accent } else { BORDER })),
                Rect::new(panel.x, row, panel.width, 3),
            );
        }
        let gauge = Rect::new(panel.x, panel.y + 4, panel.width, 1);
        let analysis = state.analysis.as_ref().filter(|analysis| {
            analysis.ply == state.ply || (self.review.is_none() && analysis.ply + 1 == state.ply)
        });
        let cp = analysis.map_or(0, |analysis| analysis.score);
        let label = analysis.map_or_else(
            || "Evaluation  ·  A Analyze".into(),
            |analysis| {
                let score = analysis.mate.map_or_else(
                    || format!("{:+.2}", cp as f32 / 100.0),
                    |mate| format!("M{mate:+}"),
                );
                format!("{score}  ·  Depth {}", analysis.depth)
            },
        );
        frame.render_widget(
            Gauge::default()
                .ratio(0.5 + 0.47 * (cp as f64 / 450.0).tanh())
                .label(label)
                .gauge_style(Style::new().fg(accent).bg(PANEL)),
            gauge,
        );
        let history = Rect::new(
            panel.x,
            panel.y + 6,
            panel.width,
            panel.height.saturating_sub(10),
        );
        if history.height < 3 {
            return;
        }
        let mut lines: Vec<Line> = Vec::new();
        for (index, ply) in state.history.iter().enumerate() {
            let style = Style::new().fg(if index + 1 == state.ply { accent } else { TEXT });
            let san = Span::styled(format!("{:<9}", ply.san), style);
            if ply.white || lines.is_empty() {
                lines.push(Line::from(vec![
                    Span::styled(format!("{:>3}  ", ply.number), Style::new().fg(DIM)),
                    if ply.white {
                        san.clone()
                    } else {
                        Span::raw("···      ")
                    },
                ]));
            }
            if !ply.white
                && let Some(line) = lines.last_mut()
            {
                line.spans.push(san);
            }
        }
        if lines.is_empty() {
            lines.push(Line::styled("  Make the first move", Style::new().fg(DIM)));
        }
        let visible = history.height.saturating_sub(2) as usize;
        let active_row = state
            .history
            .iter()
            .take(state.ply)
            .filter(|ply| ply.white)
            .count()
            + usize::from(state.history.first().is_some_and(|ply| !ply.white));
        let scroll = active_row
            .saturating_sub(visible)
            .min(lines.len().saturating_sub(visible));
        frame.render_widget(
            Paragraph::new(lines)
                .scroll((scroll as u16, 0))
                .block(card(" Moves ", BORDER)),
            history,
        );
    }
}

impl Layout {
    fn measure(area: Rect) -> Self {
        if area.width < 22 || area.height < 16 {
            return Self::default();
        }
        let wide = area.width >= 68 && area.height >= 20;
        let cell_h = ((area.height - 5) / 8).clamp(1, 5);
        let budget = area.width - if wide { 31 } else { 5 };
        let cell_w = (budget / 8).min(cell_h * 2 + 1).max(2);
        let width = cell_w * 8;
        let x = if wide {
            ((area.width - width - 27) / 2).max(3)
        } else {
            (area.width - width).div_ceil(2).max(2)
        };
        let board = Rect::new(x, 2, width, cell_h * 8);
        let panel = if wide {
            Rect::new(
                board.right() + 2,
                board.y,
                (area.width - board.right() - 3).min(32),
                board.height,
            )
        } else {
            Rect::ZERO
        };
        Self {
            board,
            panel,
            cell_w,
            cell_h,
        }
    }
}

fn term(hex: &str) -> Color {
    let (r, g, b) = rgb(hex).expect("validated theme");
    Color::Rgb(r, g, b)
}

fn clock(state: &Snapshot, index: usize) -> String {
    if state.timed {
        format_clock(state.clocks[index])
    } else {
        "∞".into()
    }
}

fn card(title: &str, border: Color) -> Block<'_> {
    Block::new()
        .borders(Borders::ALL)
        .title(Line::styled(
            title,
            Style::new().fg(if border == BORDER { DIM } else { border }),
        ))
        .style(Style::new().fg(TEXT).bg(PANEL))
        .border_style(Style::new().fg(border))
}

fn square_ink(background: Color) -> Color {
    let Color::Rgb(red, green, blue) = background else {
        return TEXT;
    };
    // Relative luminance determines which ink meets the higher contrast ratio.
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
    if luminance > 0.179 {
        Color::Black
    } else {
        Color::White
    }
}

fn draw_piece(frame: &mut Frame, rect: Rect, piece: char, background: Color) {
    // Five columns and six pixel rows. Half-blocks preserve the proportions
    // in a terminal whose character cells are roughly twice as tall as wide.
    let shape: [u8; 6] = match piece.to_ascii_lowercase() {
        'p' => [0b00000, 0b00100, 0b01110, 0b00100, 0b01110, 0b11111],
        'n' => [0b01000, 0b11100, 0b11010, 0b00011, 0b00111, 0b11111],
        'b' => [0b00100, 0b01100, 0b01010, 0b01110, 0b00100, 0b11111],
        'r' => [0b10101, 0b11111, 0b01110, 0b01110, 0b01110, 0b01110],
        'q' => [0b10101, 0b11111, 0b01110, 0b00100, 0b01110, 0b11111],
        _ => [0b00100, 0b01110, 0b00100, 0b11111, 0b01110, 0b11111],
    };
    let white = piece.is_ascii_uppercase();
    let light_ink = square_ink(background) == Color::White;
    let (outline, fill) = match (white, light_ink) {
        (true, true) => (Color::Rgb(255, 224, 169), Color::Rgb(255, 249, 226)),
        (true, false) => (Color::Rgb(97, 52, 18), Color::Rgb(166, 100, 34)),
        (false, _) => (Color::Rgb(163, 195, 220), Color::Rgb(25, 38, 55)),
    };
    let width = (rect.width - 2).min(9);
    let rows = (rect.height - 1).clamp(3, 4);
    let ink = |column: u16, pixel_row: u16| {
        let x = (column * 2 + 1) * 5 / (width * 2);
        let y = pixel_row * 6 / (rows * 2);
        let mask = 1 << (4 - x);
        let bits = shape[usize::from(y)];
        if bits & mask == 0 {
            background
        } else if (bits & (mask << 1) != 0 && bits & (mask >> 1) != 0)
            || (y == 5 && (1..=3).contains(&x))
        {
            fill
        } else {
            outline
        }
    };
    let left = rect.x + (rect.width - width) / 2;
    let top = rect.y + (rect.height - rows) / 2;
    let buffer = frame.buffer_mut();
    for row in 0..rows {
        for column in 0..width {
            let upper = ink(column, row * 2);
            let lower = ink(column, row * 2 + 1);
            if upper != background || lower != background {
                buffer[(left + column, top + row)]
                    .set_char('▀')
                    .set_fg(upper)
                    .set_bg(lower);
            }
        }
    }
}

fn silhouette(piece: char) -> char {
    match piece {
        'P' => '♙',
        'R' => '♖',
        'N' => '♘',
        'B' => '♗',
        'Q' => '♕',
        'K' => '♔',
        'p' => '♟',
        'r' => '♜',
        'n' => '♞',
        'b' => '♝',
        'q' => '♛',
        _ => '♚',
    }
}
