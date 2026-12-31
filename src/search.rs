use crate::{
    config::Config,
    game::{MoveInput, chess960, legal_moves, movement},
};
use cozy_chess::{Board, Color, Move, Piece, util::display_uci_move};
use serde::Serialize;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use vendetta_chess_engine::{
    board::Board as VendettaBoard,
    moves::generate_legal_moves,
    search::{SearchEngine, SearchInfo, alphabeta::alpha_beta, elo_to_skill_level, format_score},
    utils::types::{Move as NativeMove, SCORE_MATE},
};

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Analysis {
    pub best: Option<MoveInput>,
    pub score: i32,
    pub mate: Option<i32>,
    pub depth: i32,
    pub nodes: u64,
    pub elapsed_ms: u64,
    pub source: &'static str,
    pub ply: usize,
}

pub struct SearchJob {
    pub board: Board,
    pub root: String,
    pub history: Vec<String>,
    pub fen: String,
    pub config: Config,
    pub budget: u64,
    pub play: bool,
    pub ply: usize,
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl SearchJob {
    fn uci_move(&self, mv: Move) -> String {
        if chess960(self.config.variant) {
            mv.to_string()
        } else {
            display_uci_move(&self.board, mv).to_string()
        }
    }

    pub fn run(&self) -> Result<Analysis, String> {
        let moves = legal_moves(&self.board, &self.config.rules);
        if moves.is_empty() {
            let mut analysis = self.analysis("Position");
            if !self.board.checkers().is_empty() {
                analysis.mate = Some(0);
                analysis.score = if self.board.side_to_move() == Color::White {
                    -30000
                } else {
                    30000
                };
            }
            return Ok(analysis);
        }
        let rules = &self.config.rules;
        if !rules.en_passant || rules.promotions.len() != 4 {
            return Ok(self.local(&moves));
        }
        if self.config.engine_path.is_some() {
            return self.uci(&moves);
        }
        if chess960(self.config.variant) {
            return Ok(self.local(&moves));
        }
        self.vendetta(&moves).or_else(|_| Ok(self.local(&moves)))
    }

    fn analysis(&self, source: &'static str) -> Analysis {
        Analysis {
            best: None,
            score: 0,
            mate: None,
            depth: 0,
            nodes: 0,
            elapsed_ms: 0,
            source,
            ply: self.ply,
        }
    }

    fn normalize(&self, analysis: &mut Analysis) {
        if self.board.side_to_move() == Color::Black {
            analysis.score = analysis.score.saturating_neg();
            analysis.mate = analysis.mate.map(i32::saturating_neg);
        }
    }

    fn best(&self, moves: &[Move], uci: &str) -> Option<MoveInput> {
        moves
            .iter()
            .find(|mv| self.uci_move(**mv) == uci)
            .map(|mv| movement(&self.board, *mv, self.config.variant))
    }

    fn vendetta(&self, moves: &[Move]) -> Result<Analysis, String> {
        // Vendetta treats the fifty-move threshold as terminal during search.
        let mut fields: Vec<_> = self.fen.split_whitespace().collect();
        fields[4] = "0";
        let mut board = VendettaBoard::from_fen(&fields.join(" "))?;
        let elo = if self.play { self.config.elo } else { 2600 };
        let mut engine = SearchEngine::new();
        let allowed: Vec<_> = moves.iter().map(|mv| self.uci_move(*mv)).collect();
        let mut roots = generate_legal_moves(&mut board);
        roots.retain(|mv| allowed.contains(&mv.to_uci()));
        let target = if elo < 1000 {
            3
        } else if elo < 1500 {
            2
        } else {
            1
        };
        let variations = roots.len().min(target);
        let max_depth = if elo < 2600 {
            1 + i32::from(elo_to_skill_level(elo)) / 6
        } else {
            64
        };
        let mut analysis = self.analysis("Vendetta");
        let started = Instant::now();
        for _ in 0..variations {
            let time = Duration::from_millis((self.budget / variations as u64).max(1));
            let mut info = SearchInfo::new(time);
            let mut chosen = None;
            let mut score = 0;
            let mut depth_reached = 0;
            engine.tt.new_search();
            for depth in 1..=max_depth {
                info.best_move = NativeMove::NULL;
                let candidate_score = alpha_beta(
                    &mut board,
                    depth,
                    -SCORE_MATE,
                    SCORE_MATE,
                    0,
                    &engine.tt,
                    &mut engine.killers,
                    &mut engine.history,
                    &mut engine.countermoves,
                    &mut engine.cont_history,
                    NativeMove::NULL,
                    &mut info,
                    NativeMove::NULL,
                    &roots,
                );
                if info.should_stop() || info.best_move.is_null() {
                    break;
                }
                chosen = Some(info.best_move);
                score = candidate_score;
                depth_reached = depth;
                if score.abs() > SCORE_MATE - 200 || info.elapsed_ms() >= time.as_millis() as u64 {
                    break;
                }
            }
            analysis.nodes += info.nodes;
            let Some(chosen) = chosen else {
                break;
            };
            let Some(best) = self.best(moves, &chosen.to_uci()) else {
                break;
            };
            analysis.best = Some(best);
            analysis.score = score;
            analysis.depth = depth_reached;
            roots.retain(|mv| *mv != chosen);
        }
        analysis.elapsed_ms = started.elapsed().as_millis() as u64;
        if analysis.best.is_none() {
            return Err("Vendetta returned no legal move".into());
        }
        analysis.mate = format_score(analysis.score)
            .strip_prefix("mate ")
            .and_then(|mate| mate.parse().ok());
        self.normalize(&mut analysis);
        Ok(analysis)
    }

    fn uci(&self, moves: &[Move]) -> Result<Analysis, String> {
        let path = self
            .config
            .engine_path
            .as_ref()
            .expect("external engine configured");
        let mut command = Command::new(path);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            let parent = std::process::id();
            // The child must exit even if the game receives SIGKILL during a search.
            // SAFETY: this pre-exec hook uses only async-signal-safe Linux syscalls.
            unsafe {
                command.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::getppid() as u32 != parent {
                        return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                    }
                    Ok(())
                });
            }
        }
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Cannot start UCI engine: {error}"))?;
        let mut child = ChildGuard(child);
        let mut stdin = child.0.stdin.take().expect("piped stdin");
        let stdout = child.0.stdout.take().expect("piped stdout");
        let (sender, receiver) = mpsc::sync_channel(64);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut send = |command: &str| {
            writeln!(stdin, "{command}").map_err(|error| format!("UCI write failed: {error}"))
        };
        let setup = Instant::now() + Duration::from_secs(2);
        send("uci")?;
        let mut elo_option = false;
        let mut skill_option = false;
        let mut chess960_option = false;
        loop {
            let line = next_line(&receiver, setup)?;
            if line == "uciok" {
                break;
            }
            elo_option |= line.starts_with("option name UCI_Elo ");
            skill_option |= line.starts_with("option name Skill Level ");
            chess960_option |= line.starts_with("option name UCI_Chess960 ");
        }
        if chess960(self.config.variant) {
            if !chess960_option {
                return Err("External engine does not advertise UCI_Chess960".into());
            }
            send("setoption name UCI_Chess960 value true")?;
        }
        if self.play && skill_option {
            let skill = (self.config.elo - 600) / 100;
            send(&format!("setoption name Skill Level value {skill}"))?;
        } else if self.play && elo_option && self.config.elo >= 1320 && self.config.elo < 2600 {
            send("setoption name UCI_LimitStrength value true")?;
            send(&format!("setoption name UCI_Elo value {}", self.config.elo))?;
        }
        send("isready")?;
        while next_line(&receiver, setup)? != "readyok" {}
        let suffix = if self.history.is_empty() {
            String::new()
        } else {
            format!(" moves {}", self.history.join(" "))
        };
        send(&format!("position fen {}{suffix}", self.root))?;
        let candidates: Vec<_> = moves.iter().map(|mv| self.uci_move(*mv)).collect();
        let started = Instant::now();
        send(&format!(
            "go movetime {} searchmoves {}",
            self.budget,
            candidates.join(" ")
        ))?;
        let deadline = started + Duration::from_millis(self.budget + 800);
        let mut analysis = self.analysis("UCI");
        loop {
            let line = next_line(&receiver, deadline)?;
            let words: Vec<_> = line.split_whitespace().collect();
            match words.as_slice() {
                ["bestmove", best, ..] => {
                    analysis.best = self.best(moves, best);
                    if analysis.best.is_none() {
                        return Err("UCI engine returned an illegal move".into());
                    }
                    break;
                }
                ["info", "string", ..] => {}
                ["info", ..] => {
                    for pair in words.windows(2) {
                        match pair {
                            ["depth", value] => {
                                analysis.depth = value.parse().unwrap_or(analysis.depth)
                            }
                            ["nodes", value] => {
                                analysis.nodes = value.parse().unwrap_or(analysis.nodes)
                            }
                            ["cp", value] if words.contains(&"score") => {
                                if let Ok(score) = value.parse() {
                                    analysis.score = score;
                                    analysis.mate = None;
                                }
                            }
                            ["mate", value] if words.contains(&"score") => {
                                if let Ok(mate) = value.parse::<i32>() {
                                    analysis.mate = Some(mate);
                                    analysis.score = mate.signum() * 30000;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        analysis.elapsed_ms = started.elapsed().as_millis() as u64;
        self.normalize(&mut analysis);
        Ok(analysis)
    }

    fn local(&self, moves: &[Move]) -> Analysis {
        let started = Instant::now();
        let mut search = LocalSearch {
            config: &self.config,
            deadline: started + Duration::from_millis(self.budget),
            nodes: 0,
        };
        let mut ranked: Vec<_> = moves
            .iter()
            .map(|mv| {
                let mut board = self.board.clone();
                board.play(*mv);
                (-evaluate(&board), *mv)
            })
            .collect();
        ranked.sort_by_key(|line| std::cmp::Reverse(line.0));
        let mut analysis = self.analysis("Native variant search");
        for depth in 1..=7 {
            let mut next = Vec::new();
            for (_, mv) in &ranked {
                let mut board = self.board.clone();
                board.play(*mv);
                let Some(score) = search.negamax(&board, depth - 1, -32000, 32000) else {
                    break;
                };
                next.push((-score, *mv));
            }
            if next.len() != ranked.len() {
                break;
            }
            next.sort_by_key(|line| std::cmp::Reverse(line.0));
            ranked = next;
            analysis.depth = depth;
        }
        let elo = if self.play { self.config.elo } else { 2600 };
        let index = if elo < 1000 {
            2
        } else if elo < 1500 {
            1
        } else {
            0
        };
        let (score, best) = ranked[index.min(ranked.len() - 1)];
        analysis.best = Some(movement(&self.board, best, self.config.variant));
        analysis.score = score;
        analysis.nodes = search.nodes;
        analysis.elapsed_ms = started.elapsed().as_millis() as u64;
        self.normalize(&mut analysis);
        analysis
    }
}

fn next_line(receiver: &Receiver<String>, deadline: Instant) -> Result<String, String> {
    receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|error| format!("UCI response failed: {error}"))
}

const VALUES: [i32; 6] = [100, 320, 330, 500, 900, 0];

fn evaluate(board: &Board) -> i32 {
    let side = board.side_to_move();
    let score = |color| -> i32 {
        Piece::ALL
            .into_iter()
            .map(|piece| {
                board
                    .colored_pieces(color, piece)
                    .into_iter()
                    .map(|square| {
                        let file = square.file() as i32;
                        let rank = square.rank() as i32;
                        let center = 14 - (2 * file - 7).abs() - (2 * rank - 7).abs();
                        let bonus = match piece {
                            Piece::Pawn => 7 * square.rank().relative_to(color) as i32 + center,
                            Piece::Knight | Piece::Bishop => 3 * center,
                            Piece::Rook | Piece::Queen => center,
                            Piece::King => -2 * center,
                        };
                        VALUES[piece as usize] + bonus
                    })
                    .sum::<i32>()
            })
            .sum()
    };
    score(side) - score(!side)
}

struct LocalSearch<'a> {
    config: &'a Config,
    deadline: Instant,
    nodes: u64,
}

impl LocalSearch<'_> {
    fn negamax(&mut self, board: &Board, depth: i32, mut alpha: i32, beta: i32) -> Option<i32> {
        self.nodes += 1;
        if Instant::now() >= self.deadline {
            return None;
        }
        let mut moves = legal_moves(board, &self.config.rules);
        if moves.is_empty() {
            return Some(if board.checkers().is_empty() {
                0
            } else {
                -30000 - depth
            });
        }
        if depth == 0 {
            return Some(evaluate(board));
        }
        moves.sort_unstable_by_key(|mv| {
            std::cmp::Reverse(
                board
                    .piece_on(mv.to)
                    .map_or(0, |piece| VALUES[piece as usize])
                    + mv.promotion.map_or(0, |piece| VALUES[piece as usize]),
            )
        });
        let mut best = -32000;
        for mv in moves {
            let mut next = board.clone();
            next.play(mv);
            let score = -self.negamax(&next, depth - 1, -beta, -alpha)?;
            best = best.max(score);
            alpha = alpha.max(best);
            if alpha >= beta {
                break;
            }
        }
        Some(best)
    }
}
