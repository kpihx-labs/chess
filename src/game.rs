use crate::{
    config::{Config, Opponent, Rules, SessionSettings, Side, Variant},
    notation::{escape, read_pgn},
    search::{Analysis, SearchJob},
};
use cozy_chess::{
    Board, Color, File, Move, Piece, Square,
    util::{display_san_move, display_uci_move, parse_san_move},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveInput {
    pub from: u8,
    pub to: u8,
    #[serde(default)]
    pub promotion: Option<char>,
}

#[derive(Clone, Serialize)]
pub struct Ply {
    pub san: String,
    pub number: u16,
    pub white: bool,
    pub movement: MoveInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub result: &'static str,
    pub reason: &'static str,
}

#[derive(Clone)]
struct Position {
    board: Board,
    halfmoves: u32,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub revision: u64,
    pub settings: SessionSettings,
    pub squares: Vec<Option<char>>,
    pub white: bool,
    pub human_white: Option<bool>,
    pub chess960: bool,
    pub legal: Vec<MoveInput>,
    pub check: Option<u8>,
    pub history: Vec<Ply>,
    pub last: Option<MoveInput>,
    pub clocks: [u64; 2],
    pub timed: bool,
    pub started: bool,
    pub fen: String,
    pub status: Option<Outcome>,
    pub claim: Option<&'static str>,
    pub claim_moves: Vec<MoveInput>,
    pub analysis: Option<Analysis>,
    pub thinking: bool,
    pub error: Option<String>,
    pub ply: usize,
    pub premove: Option<MoveInput>,
}

type WorkerResult = (u64, Result<Analysis, String>);

pub struct Game {
    pub config: Config,
    launch_config: Config,
    human: Option<Color>,
    positions: Vec<Position>,
    history: Vec<Ply>,
    played: Vec<Move>,
    tags: BTreeMap<String, String>,
    clock_history: Vec<[Duration; 2]>,
    remaining: [Duration; 2],
    started: Option<Instant>,
    outcome: Option<Outcome>,
    revision: u64,
    analysis: Option<Analysis>,
    worker: Option<(bool, Receiver<WorkerResult>, std::thread::JoinHandle<()>)>,
    engine_error: Option<String>,
    premove: Option<MoveInput>,
}

impl Position {
    fn from_fen(fen: &str, chess960: bool, rules: &Rules) -> Result<Self, String> {
        let mut fields: Vec<_> = fen.split_whitespace().collect();
        if fields.len() != 6 {
            return Err("FEN requires six fields".into());
        }
        let halfmoves: u32 = fields[4]
            .parse()
            .map_err(|_| "Invalid FEN halfmove count")?;
        fields[4] = "0";
        let board = Board::from_fen(&fields.join(" "), chess960)
            .or_else(|error| {
                if chess960 {
                    Board::from_fen(&fields.join(" "), false)
                } else {
                    Err(error)
                }
            })
            .map_err(|error| format!("Invalid FEN: {error}"))?;
        if !rules.castling {
            fields[2] = "-";
        }
        if !rules.en_passant {
            fields[3] = "-";
        }
        let board = if !rules.castling || !rules.en_passant {
            Board::from_fen(&fields.join(" "), chess960)
                .or_else(|_| Board::from_fen(&fields.join(" "), false))
                .map_err(|error| format!("Invalid FEN: {error}"))?
        } else {
            board
        };
        Ok(Self { board, halfmoves })
    }

    fn fen(&self, chess960: bool, en_passant: bool) -> String {
        let fen = if chess960 {
            format!("{:#}", self.board)
        } else {
            self.board.to_string()
        };
        let mut fields: Vec<_> = fen.split_whitespace().collect();
        let halfmoves = self.halfmoves.to_string();
        fields[4] = &halfmoves;
        if !en_passant {
            fields[3] = "-";
        }
        fields.join(" ")
    }

    fn after(&self, mv: Move) -> Self {
        let reset = self.board.piece_on(mv.from) == Some(Piece::Pawn)
            || self.board.color_on(mv.to) == Some(!self.board.side_to_move());
        let mut board = self.board.clone();
        board.set_halfmove_clock(0);
        // FEN can contain the highest representable fullmove number.
        if board.fullmove_number() == u16::MAX {
            board.set_fullmove_number(u16::MAX - 1);
        }
        board.play(mv);
        Self {
            board,
            halfmoves: if reset {
                0
            } else {
                self.halfmoves.saturating_add(1)
            },
        }
    }
}

pub fn chess960(variant: Variant) -> bool {
    matches!(variant, Variant::Chess960 { .. })
}

pub fn legal_moves(board: &Board, rules: &Rules) -> Vec<Move> {
    let mut moves = Vec::new();
    board.generate_moves(|batch| {
        moves.extend(batch.into_iter().filter(|mv| {
            (rules.castling || !is_castle(board, *mv))
                && (rules.en_passant || !is_en_passant(board, *mv))
                && mv
                    .promotion
                    .is_none_or(|piece| rules.promotions.contains(piece_char(piece)))
        }));
        false
    });
    moves
}

fn is_castle(board: &Board, mv: Move) -> bool {
    board.piece_on(mv.from) == Some(Piece::King)
        && board.color_on(mv.to) == Some(board.side_to_move())
}

fn is_en_passant(board: &Board, mv: Move) -> bool {
    board.piece_on(mv.from) == Some(Piece::Pawn)
        && mv.from.file() != mv.to.file()
        && board.piece_on(mv.to).is_none()
}

pub(crate) fn movement(board: &Board, mv: Move, variant: Variant) -> MoveInput {
    let to = if is_castle(board, mv) && !chess960(variant) {
        let file = if mv.to.file() > mv.from.file() {
            File::G
        } else {
            File::C
        };
        Square::new(file, mv.from.rank())
    } else {
        mv.to
    };
    MoveInput {
        from: mv.from as u8,
        to: to as u8,
        promotion: mv.promotion.map(piece_char),
    }
}

pub fn piece_char(piece: Piece) -> char {
    match piece {
        Piece::Pawn => 'p',
        Piece::Knight => 'n',
        Piece::Bishop => 'b',
        Piece::Rook => 'r',
        Piece::Queen => 'q',
        Piece::King => 'k',
    }
}

fn display_piece(board: &Board, square: Square) -> Option<char> {
    let piece = piece_char(board.piece_on(square)?);
    Some(if board.color_on(square) == Some(Color::White) {
        piece.to_ascii_uppercase()
    } else {
        piece
    })
}

fn win(color: Color, reason: &'static str) -> Outcome {
    Outcome {
        result: if color == Color::White { "1-0" } else { "0-1" },
        reason,
    }
}

fn draw(reason: &'static str) -> Outcome {
    Outcome {
        result: "1/2-1/2",
        reason,
    }
}

fn no_mating_material(board: &Board, color: Color) -> bool {
    let own = board.colors(color);
    if !(own & (board.pieces(Piece::Pawn) | board.pieces(Piece::Rook) | board.pieces(Piece::Queen)))
        .is_empty()
    {
        return false;
    }
    if !(own & board.pieces(Piece::Knight)).is_empty() {
        return own.len() == 2
            && (board.colors(!color) - (board.pieces(Piece::King) | board.pieces(Piece::Queen)))
                .is_empty();
    }
    let bishops = board.pieces(Piece::Bishop);
    if (own & bishops).is_empty() {
        return true;
    }
    let same_complex = (bishops & cozy_chess::BitBoard::DARK_SQUARES).is_empty()
        || (bishops & cozy_chess::BitBoard::LIGHT_SQUARES).is_empty();
    same_complex && (board.pieces(Piece::Pawn) | board.pieces(Piece::Knight)).is_empty()
}

impl Game {
    pub fn new(mut config: Config) -> Result<Self, String> {
        let launch_config = config.clone();
        if config.god_mode {
            config.opponent = Opponent::Human;
            config.timed = false;
        }
        config.validate()?;
        let variant = config.variant;
        let fen = config.initial_fen.clone().unwrap_or_else(|| match variant {
            Variant::Standard => Board::startpos().to_string(),
            Variant::Chess960 { index } => format!("{:#}", Board::chess960_startpos(index.into())),
        });
        let position = Position::from_fen(&fen, chess960(variant), &config.rules)?;
        let human = match (config.opponent, config.side) {
            (Opponent::Human, _) => None,
            (_, Side::White) => Some(Color::White),
            (_, Side::Black) => Some(Color::Black),
            (_, Side::Random) => Some(if rand::random() {
                Color::White
            } else {
                Color::Black
            }),
        };
        let base = Duration::from_secs(config.minutes * 60);
        let mut game = Self {
            launch_config,
            config,
            human,
            positions: vec![position],
            history: Vec::new(),
            played: Vec::new(),
            tags: BTreeMap::new(),
            clock_history: Vec::new(),
            remaining: [base; 2],
            started: None,
            outcome: None,
            revision: 0,
            analysis: None,
            worker: None,
            engine_error: None,
            premove: None,
        };
        game.refresh_outcome();
        Ok(game)
    }

    fn position(&self) -> &Position {
        self.positions.last().expect("initial position")
    }

    pub fn initial_flip(&self) -> bool {
        self.human == Some(Color::Black)
    }

    pub fn is_human_turn(&self) -> bool {
        self.human
            .is_none_or(|color| color == self.position().board.side_to_move())
    }

    fn moves(&self) -> Vec<Move> {
        legal_moves(&self.position().board, &self.config.rules)
    }

    fn repetition(&self, position: &Position, include: bool) -> usize {
        let rules = &self.config.rules;
        let board = &position.board;
        let ep = |board: &Board| {
            rules.en_passant
                && board.en_passant().is_some()
                && legal_moves(board, rules)
                    .into_iter()
                    .any(|mv| is_en_passant(board, mv))
        };
        let target_ep = ep(board);
        self.positions
            .iter()
            .filter(|prior| {
                board.hash_without_ep() == prior.board.hash_without_ep()
                    && (if target_ep {
                        board.en_passant() == prior.board.en_passant() && ep(&prior.board)
                    } else {
                        !ep(&prior.board)
                    })
            })
            .count()
            + usize::from(include)
    }

    fn claim_reason(&self, position: &Position, include: bool) -> Option<&'static str> {
        if self.config.rules.fifty_move && position.halfmoves >= 100 {
            return Some("Fifty-move rule");
        }
        if self.config.rules.repetition && self.repetition(position, include) >= 3 {
            return Some("Threefold repetition");
        }
        None
    }

    fn refresh_outcome(&mut self) {
        let p = self.position();
        let board = &p.board;
        let rules = &self.config.rules;
        self.outcome = if self.moves().is_empty() {
            Some(if board.checkers().is_empty() {
                draw("Stalemate")
            } else {
                win(!board.side_to_move(), "Checkmate")
            })
        } else if rules.insufficient_material
            && Color::ALL
                .into_iter()
                .all(|color| no_mating_material(board, color))
        {
            Some(draw("Insufficient material"))
        } else if rules.fifty_move && p.halfmoves >= 150 {
            Some(draw("Seventy-five-move rule"))
        } else if rules.repetition && self.repetition(p, false) >= 5 {
            Some(draw("Fivefold repetition"))
        } else if rules.auto_claim {
            self.claim_reason(p, false).map(draw)
        } else {
            None
        };
    }

    fn clock(&self, color: Color) -> Duration {
        let stored = self.remaining[color as usize];
        if self.config.timed
            && self.outcome.is_none()
            && self.position().board.side_to_move() == color
        {
            stored.saturating_sub(self.started.map_or(Duration::ZERO, |start| start.elapsed()))
        } else {
            stored
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        let side = self.position().board.side_to_move();
        self.remaining[side as usize] = self.clock(side);
        self.outcome = Some(outcome);
        self.premove = None;
        self.revision += 1;
    }

    pub fn claim(&mut self, intended: Option<MoveInput>) -> Result<(), String> {
        self.tick_clock();
        if self.outcome.is_some() || !self.is_human_turn() {
            return Err("The draw cannot be claimed now".into());
        }
        let reason = if let Some(input) = intended {
            let mv = self.resolve(input)?;
            self.claim_reason(&self.position().after(mv), true)
        } else {
            self.claim_reason(self.position(), false)
        };
        self.finish(draw(reason.ok_or("No draw claim is available")?));
        Ok(())
    }

    fn tick_clock(&mut self) {
        let board = &self.position().board;
        let side = board.side_to_move();
        if self.outcome.is_none() && self.config.timed && self.clock(side).is_zero() {
            let outcome =
                if self.config.rules.insufficient_material && no_mating_material(board, !side) {
                    draw("Flag fall with no possible mate")
                } else {
                    win(!side, "Time expired")
                };
            self.finish(outcome);
        }
    }

    fn resolve(&self, input: MoveInput) -> Result<Move, String> {
        self.moves()
            .into_iter()
            .find(|mv| movement(&self.position().board, *mv, self.config.variant) == input)
            .ok_or_else(|| "Illegal move".into())
    }

    pub fn play(&mut self, input: MoveInput) -> Result<(), String> {
        self.tick_clock();
        if self.outcome.is_some() || !self.is_human_turn() {
            return Err("Moves are unavailable now".into());
        }
        let mv = self.resolve(input)?;
        self.commit(mv, true)
    }

    fn commit(&mut self, mv: Move, live: bool) -> Result<(), String> {
        let p = self.position();
        let board = &p.board;
        let side = board.side_to_move();
        let white = side == Color::White;
        let next = p.after(mv);
        let mut san = display_san_move(board, mv).to_string();
        if !next.board.checkers().is_empty()
            && legal_moves(&next.board, &self.config.rules).is_empty()
        {
            san.truncate(san.trim_end_matches(['+', '#']).len());
            san.push('#');
        }
        let ply = Ply {
            san,
            number: board.fullmove_number(),
            white,
            movement: movement(board, mv, self.config.variant),
        };
        let remaining = self.clock(side);
        if live && self.config.timed && remaining.is_zero() {
            self.tick_clock();
            return Err("Time expired".into());
        }
        self.clock_history.push(self.remaining);
        if live && self.config.timed {
            self.remaining[side as usize] = remaining + Duration::from_secs(self.config.increment);
        }
        self.positions.push(next);
        self.played.push(mv);
        self.history.push(ply);
        self.started = (live && self.config.timed).then(Instant::now);
        self.analysis = None;
        self.revision += 1;
        self.refresh_outcome();
        Ok(())
    }

    pub fn undo(&mut self) {
        let count = if self.human.is_some() && self.is_human_turn() {
            2
        } else {
            1
        };
        for _ in 0..count {
            let Some(clocks) = self.clock_history.pop() else {
                break;
            };
            if self.human.is_some()
                && self.history.len() == 1
                && self.initial_flip()
                && self.positions[0].board.side_to_move() == Color::White
            {
                self.clock_history.push(clocks);
                break;
            }
            self.positions.pop();
            self.history.pop();
            self.played.pop();
            self.remaining = clocks;
        }
        self.started = (self.config.timed && !self.history.is_empty()).then(Instant::now);
        self.analysis = None;
        self.engine_error = None;
        self.premove = None;
        self.revision += 1;
        self.refresh_outcome();
    }

    pub fn restart(&mut self) -> Result<(), String> {
        self.replace(Self::new(self.launch_config.clone())?);
        Ok(())
    }

    pub(crate) fn session_settings(&self) -> SessionSettings {
        SessionSettings::from(&self.launch_config)
    }

    pub(crate) fn configure_session(&mut self, settings: SessionSettings) -> Result<(), String> {
        let config = settings.apply(self.launch_config.clone());
        let next = Self::new(config.clone())?;
        self.launch_config = config;
        self.replace(next);
        Ok(())
    }

    fn replace(&mut self, mut other: Self) {
        other.launch_config = self.launch_config.clone();
        other.revision = self.revision + 1;
        other.worker = self.worker.take();
        *self = other;
    }

    pub fn import_fen(&mut self, input: &str) -> Result<(), String> {
        let mut config = self.config.clone();
        config.initial_fen = Some(input.trim().into());
        self.replace(Self::new(config)?);
        Ok(())
    }

    pub fn import_pgn(&mut self, input: &str) -> Result<(), String> {
        let pgn = read_pgn(input)?;
        let mut config = self.config.clone();
        config.initial_fen = pgn.tags.get("FEN").cloned();
        config.variant = match pgn.tags.get("Variant").map(String::as_str) {
            Some("Chess960" | "Fischerandom") => match config.variant {
                variant @ Variant::Chess960 { .. } => variant,
                _ if config.initial_fen.is_some() => Variant::Chess960 { index: 518 },
                _ => return Err("Chess960 PGN requires a starting FEN".into()),
            },
            Some("Standard" | "Chess") | None => Variant::Standard,
            Some(variant) => return Err(format!("Unsupported PGN variant: {variant}")),
        };
        let mut game = Self::new(config)?;
        for san in &pgn.moves {
            if game.outcome.is_some() {
                return Err(format!("PGN continues after game end at {san}"));
            }
            let mv = parse_san_move(&game.position().board, san)
                .ok()
                .filter(|mv| game.moves().contains(mv))
                .ok_or_else(|| {
                    format!("Illegal PGN move at ply {}: {san}", game.history.len() + 1)
                })?;
            game.commit(mv, false)?;
        }
        if pgn.result != "*" {
            let result = match pgn.result.as_str() {
                "1-0" => "1-0",
                "0-1" => "0-1",
                _ => "1/2-1/2",
            };
            if game
                .outcome
                .as_ref()
                .is_some_and(|outcome| outcome.result != result)
            {
                return Err("PGN result conflicts with the final position".into());
            }
            if game.outcome.is_none() {
                game.outcome = Some(Outcome {
                    result,
                    reason: "Imported result",
                });
            }
        }
        game.tags = pgn.tags;
        self.replace(game);
        Ok(())
    }

    pub fn pgn(&self) -> String {
        let mut tags = self.tags.clone();
        let result = self.outcome.as_ref().map_or("*", |value| value.result);
        tags.insert("Result".into(), result.into());
        let fen =
            self.positions[0].fen(chess960(self.config.variant), self.config.rules.en_passant);
        if fen != Board::startpos().to_string() {
            tags.insert("SetUp".into(), "1".into());
            tags.insert("FEN".into(), fen);
        }
        if chess960(self.config.variant) {
            tags.insert("Variant".into(), "Chess960".into());
        }
        let mut output = String::new();
        for (name, default) in [
            ("Event", "Local game"),
            ("Site", "?"),
            ("Date", "????.??.??"),
            ("Round", "?"),
            ("White", "White"),
            ("Black", "Black"),
            ("Result", "*"),
        ] {
            let value = tags.remove(name).unwrap_or_else(|| default.into());
            output.push_str(&format!("[{name} \"{}\"]\n", escape(&value)));
        }
        for (name, value) in tags {
            output.push_str(&format!("[{name} \"{}\"]\n", escape(&value)));
        }
        output.push('\n');
        let mut width = 0;
        for token in self
            .history
            .iter()
            .enumerate()
            .flat_map(|(i, ply)| {
                let number = if ply.white {
                    Some(format!("{}.", ply.number))
                } else if i == 0 {
                    Some(format!("{}...", ply.number))
                } else {
                    None
                };
                number.into_iter().chain(std::iter::once(ply.san.clone()))
            })
            .chain(std::iter::once(result.into()))
        {
            if width > 0 {
                if width + 1 + token.len() > 79 {
                    output.push('\n');
                    width = 0;
                } else {
                    output.push(' ');
                    width += 1;
                }
            }
            output.push_str(&token);
            width += token.len();
        }
        output.push('\n');
        output
    }

    pub fn queue_premove(&mut self, input: Option<MoveInput>) -> Result<(), String> {
        if input.is_none() {
            self.premove = None;
            return Ok(());
        }
        if !self.config.premoves || self.is_human_turn() || self.outcome.is_some() {
            return Err("Premoves are unavailable now".into());
        }
        let mv = input.unwrap();
        let from = Square::try_index(mv.from as usize).ok_or("Invalid square")?;
        if mv.from == mv.to || mv.to >= 64 || self.position().board.color_on(from) != self.human {
            return Err("Invalid premove".into());
        }
        self.premove = input;
        Ok(())
    }

    pub fn snapshot(&self, review: Option<usize>) -> Snapshot {
        let ply = review.unwrap_or(self.history.len()).min(self.history.len());
        let position = &self.positions[ply];
        let board = &position.board;
        let live = review.is_none();
        let moves = if live && self.outcome.is_none() {
            self.moves()
        } else {
            Vec::new()
        };
        let claim = (live && self.outcome.is_none() && self.is_human_turn())
            .then(|| self.claim_reason(position, false))
            .flatten();
        let claim_moves = if live
            && self.outcome.is_none()
            && self.is_human_turn()
            && claim.is_none()
            && (position.halfmoves >= 99 || self.positions.len() >= 8)
        {
            moves
                .iter()
                .filter(|mv| self.claim_reason(&position.after(**mv), true).is_some())
                .map(|mv| movement(board, *mv, self.config.variant))
                .collect()
        } else {
            Vec::new()
        };
        Snapshot {
            revision: self.revision,
            settings: self.session_settings(),
            squares: Square::ALL
                .into_iter()
                .map(|square| display_piece(board, square))
                .collect(),
            white: board.side_to_move() == Color::White,
            human_white: self.human.map(|color| color == Color::White),
            chess960: chess960(self.config.variant),
            legal: moves
                .into_iter()
                .map(|mv| movement(board, mv, self.config.variant))
                .collect(),
            check: (!board.checkers().is_empty()).then(|| board.king(board.side_to_move()) as u8),
            history: self.history.clone(),
            last: ply.checked_sub(1).map(|i| self.history[i].movement),
            clocks: Color::ALL.map(|color| self.clock(color).as_millis() as u64),
            timed: self.config.timed,
            started: self.started.is_some(),
            fen: position.fen(chess960(self.config.variant), self.config.rules.en_passant),
            status: self.outcome.clone(),
            claim,
            claim_moves,
            analysis: self.analysis.clone(),
            thinking: self.worker.is_some(),
            error: self.engine_error.clone(),
            ply,
            premove: self.premove,
        }
    }

    pub fn analyze(&mut self, review: Option<usize>) -> Result<(), String> {
        if self.worker.is_some() {
            return Err("Search already running".into());
        }
        if !self.is_human_turn() && self.outcome.is_none() {
            return Err("Wait for the engine move".into());
        }
        self.engine_error = None;
        self.start_search(review.unwrap_or(self.history.len()), false);
        Ok(())
    }

    fn start_search(&mut self, ply: usize, play: bool) {
        let ply = ply.min(self.history.len());
        let position = &self.positions[ply];
        let budget = if play && self.config.timed {
            let available = self.clock(position.board.side_to_move()).as_millis() as u64;
            (available / 30)
                .max(15)
                .min(available.saturating_sub(10).max(1))
                .min(self.config.search_ms)
        } else {
            self.config.search_ms
        };
        let variant = self.config.variant;
        let root = self.positions[0].fen(chess960(variant), self.config.rules.en_passant);
        let history = self
            .played
            .iter()
            .enumerate()
            .take(ply)
            .map(|(i, mv)| {
                if chess960(variant) {
                    mv.to_string()
                } else {
                    display_uci_move(&self.positions[i].board, *mv).to_string()
                }
            })
            .collect();
        let search = SearchJob {
            board: position.board.clone(),
            root,
            history,
            fen: position.fen(chess960(variant), self.config.rules.en_passant),
            config: self.config.clone(),
            budget,
            play,
            ply,
        };
        let revision = self.revision;
        let (sender, receiver) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("chess-search".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let _ = sender.send((revision, search.run()));
            });
        match worker {
            Ok(handle) => self.worker = Some((play, receiver, handle)),
            Err(error) => self.engine_error = Some(format!("Cannot start search worker: {error}")),
        }
    }

    pub(crate) fn stop_search(&mut self) {
        if let Some((_, _, handle)) = self.worker.take() {
            let _ = handle.join();
        }
    }

    pub fn tick(&mut self) {
        self.tick_clock();
        if let Some((play, receiver, _)) = &self.worker {
            let play = *play;
            match receiver.try_recv() {
                Ok((revision, result)) => {
                    self.worker = None;
                    if revision == self.revision {
                        match result {
                            Ok(analysis) => {
                                if play {
                                    let mv =
                                        analysis.best.and_then(|input| self.resolve(input).ok());
                                    if let Some(mv) = mv {
                                        if self.commit(mv, true).is_ok()
                                            && let Some(input) = self.premove.take()
                                        {
                                            let _ = self.play(input);
                                        }
                                    } else {
                                        self.engine_error =
                                            Some("Engine returned no legal move".into());
                                    }
                                }
                                self.analysis = Some(analysis);
                            }
                            Err(error) => {
                                self.premove = None;
                                self.engine_error = Some(error);
                            }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.engine_error = Some("Engine worker exited unexpectedly".into());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.outcome.is_none()
            && self.worker.is_none()
            && !self.is_human_turn()
            && self.engine_error.is_none()
        {
            if self.config.timed && self.started.is_none() {
                self.started = Some(Instant::now());
            }
            self.start_search(self.history.len(), true);
        }
    }
}

pub fn format_clock(ms: u64) -> String {
    let seconds = ms.div_ceil(1000);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozy_chess::Square;

    fn local() -> Config {
        Config {
            opponent: Opponent::Human,
            timed: false,
            ..Config::default()
        }
    }

    fn input(text: &str) -> MoveInput {
        let mv = text.parse::<Move>().unwrap();
        MoveInput {
            from: mv.from as u8,
            to: mv.to as u8,
            promotion: mv.promotion.map(piece_char),
        }
    }

    fn play(game: &mut Game, moves: &[&str]) {
        for text in moves {
            game.play(input(text))
                .unwrap_or_else(|error| panic!("{text}: {error}"));
        }
    }

    #[test]
    fn standard_move_count_and_pgn_round_trip() {
        let mut game = Game::new(local()).unwrap();
        assert_eq!(game.snapshot(None).legal.len(), 20);
        game.import_pgn("[Event \"Ruy Lopez\"]\n\n1.e4 {main line} e5 (1... c5 (1... c6)) 2.Nf3 Nc6 3.Bb5 a6 4.Ba4 Nf6 5.0-0 *").unwrap();
        assert_eq!(game.history.last().unwrap().san, "O-O");
        assert_eq!(game.snapshot(None).squares[Square::G1 as usize], Some('K'));
        assert_eq!(game.snapshot(None).squares[Square::F1 as usize], Some('R'));
        let mut restored = Game::new(local()).unwrap();
        restored.import_pgn(&game.pgn()).unwrap();
        assert_eq!(restored.snapshot(None).fen, game.snapshot(None).fen);
        assert!(restored.pgn().contains("Ruy Lopez"));
        let before = restored.snapshot(None).fen;
        assert!(restored.import_pgn("1. e4 e5 2. Qg8 *").is_err());
        assert_eq!(restored.snapshot(None).fen, before);
    }

    #[test]
    fn en_passant_promotion_and_rule_toggles() {
        let mut game = Game::new(local()).unwrap();
        play(&mut game, &["e2e4", "a7a6", "e4e5", "d7d5", "e5d6"]);
        assert_eq!(game.history.last().unwrap().san, "exd6");
        assert_eq!(game.snapshot(None).squares[Square::D5 as usize], None);
        let mut config = local();
        config.rules.en_passant = false;
        let mut game = Game::new(config).unwrap();
        play(&mut game, &["e2e4", "a7a6", "e4e5", "d7d5"]);
        assert!(game.play(input("e5d6")).is_err());
        assert_eq!(game.snapshot(None).fen.split_whitespace().nth(3), Some("-"));
        game.import_fen("7k/P7/8/8/8/8/8/7K w - - 0 1").unwrap();
        assert_eq!(
            game.snapshot(None)
                .legal
                .iter()
                .filter(|mv| mv.from == Square::A7 as u8)
                .count(),
            4
        );
        play(&mut game, &["a7a8n"]);
        assert_eq!(game.history.last().unwrap().san, "a8=N");
        assert_eq!(
            game.snapshot(None).status.unwrap().reason,
            "Insufficient material"
        );
    }

    #[test]
    fn fifty_and_repetition_are_claimed_or_automatic_at_fide_thresholds() {
        let mut game = Game::new(local()).unwrap();
        game.import_fen("7k/8/8/8/8/8/8/KR6 w - - 99 1").unwrap();
        let mv = input("b1b2");
        assert!(game.snapshot(None).claim_moves.contains(&mv));
        game.claim(Some(mv)).unwrap();
        assert!(game.history.is_empty());
        assert_eq!(
            game.snapshot(None).status.unwrap().reason,
            "Fifty-move rule"
        );
        game.import_fen("7k/8/8/8/8/8/8/KR6 w - - 149 1").unwrap();
        play(&mut game, &["b1b2"]);
        assert_eq!(
            game.snapshot(None).status.unwrap().reason,
            "Seventy-five-move rule"
        );
        game.import_fen(&Board::startpos().to_string()).unwrap();
        for index in 0..4 {
            play(&mut game, &["g1f3", "g8f6", "f3g1", "f6g8"]);
            if index == 1 {
                assert_eq!(game.snapshot(None).claim, Some("Threefold repetition"));
                assert!(game.snapshot(None).status.is_none());
            }
        }
        assert_eq!(
            game.snapshot(None).status.unwrap().reason,
            "Fivefold repetition"
        );
    }

    #[test]
    fn mate_precedes_seventy_five_move_draw() {
        let mut game = Game::new(local()).unwrap();
        game.import_fen("7k/8/5KQ1/8/8/8/8/8 w - - 149 1").unwrap();
        play(&mut game, &["g6g7"]);
        assert_eq!(game.snapshot(None).status.unwrap().reason, "Checkmate");
        assert_eq!(game.history[0].san, "Qg7#");
    }

    #[test]
    fn chess960_castling_and_pgn_use_the_same_move() {
        let mut config = local();
        config.variant = Variant::Chess960 { index: 0 };
        let mut game = Game::new(config).unwrap();
        game.import_fen("4k3/8/8/8/8/8/8/RK4R1 w GA - 0 1").unwrap();
        assert!(game.snapshot(None).legal.contains(&input("b1g1")));
        play(&mut game, &["b1g1"]);
        assert_eq!(game.history[0].san, "O-O");
        assert_eq!(game.snapshot(None).squares[Square::G1 as usize], Some('K'));
        let mut restored = Game::new(local()).unwrap();
        restored.import_pgn(&game.pgn()).unwrap();
        assert_eq!(restored.snapshot(None).fen, game.snapshot(None).fen);
    }

    #[test]
    fn time_can_draw_and_undo_restores_both_clocks() {
        let mut config = local();
        config.timed = true;
        config.minutes = 1;
        config.increment = 2;
        let mut game = Game::new(config).unwrap();
        play(&mut game, &["e2e4"]);
        assert_eq!(game.snapshot(None).clocks[0], 62_000);
        game.undo();
        assert_eq!(game.snapshot(None).clocks, [60_000, 60_000]);
        game.import_fen("7k/8/8/8/8/8/8/KR6 w - - 0 1").unwrap();
        game.started = Some(Instant::now() - Duration::from_secs(61));
        game.tick();
        let snapshot = game.snapshot(None);
        assert_eq!(snapshot.status.unwrap().result, "1/2-1/2");
        assert_eq!(snapshot.clocks, [0, 60_000]);
    }

    #[test]
    fn asynchronous_native_engine_answers_and_applies_premove() {
        let config = Config {
            timed: false,
            search_ms: 220,
            elo: 2000,
            ..Config::default()
        };
        let mut game = Game::new(config).unwrap();
        play(&mut game, &["e2e4"]);
        game.queue_premove(Some(input("g1f3"))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        while game.history.len() < 3 && Instant::now() < deadline {
            game.tick();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            game.history.len(),
            3,
            "worker: {}, error: {:?}",
            game.worker.is_some(),
            game.engine_error
        );
        assert_eq!(game.history[2].san, "Nf3");
        assert_eq!(game.analysis.unwrap().source, "Vendetta");
    }
}
