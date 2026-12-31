use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opponent {
    Computer,
    Human,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    White,
    Black,
    Random,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Variant {
    Standard,
    Chess960 { index: u16 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub castling: bool,
    pub en_passant: bool,
    pub promotions: String,
    pub fifty_move: bool,
    pub repetition: bool,
    pub insufficient_material: bool,
    pub auto_claim: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            castling: true,
            en_passant: true,
            promotions: "qrbn".into(),
            fifty_move: true,
            repetition: true,
            insufficient_material: true,
            auto_claim: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub light: String,
    pub dark: String,
    pub last: String,
    pub selected: String,
    pub check: String,
    pub accent: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            light: "#ebd9b8".into(),
            dark: "#8c664c".into(),
            last: "#bfa052".into(),
            selected: "#6d8971".into(),
            check: "#c75d53".into(),
            accent: "#d4a15e".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub god_mode: bool,
    pub opponent: Opponent,
    pub side: Side,
    pub elo: u16,
    pub minutes: u64,
    pub increment: u64,
    pub timed: bool,
    pub search_ms: u64,
    pub engine_path: Option<PathBuf>,
    pub variant: Variant,
    pub initial_fen: Option<String>,
    pub rules: Rules,
    pub theme: Theme,
    pub ascii: bool,
    pub premoves: bool,
    pub web_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            god_mode: false,
            opponent: Opponent::Computer,
            side: Side::White,
            elo: 1600,
            minutes: 10,
            increment: 0,
            timed: true,
            search_ms: 750,
            engine_path: None,
            variant: Variant::Standard,
            initial_fen: None,
            rules: Rules::default(),
            theme: Theme::default(),
            ascii: false,
            premoves: true,
            web_port: 8765,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSettings {
    pub god_mode: bool,
    pub opponent: Opponent,
    pub side: Side,
    pub elo: u16,
    pub minutes: u64,
    pub increment: u64,
    pub timed: bool,
    pub variant: Variant,
    pub rules: Rules,
    pub premoves: bool,
}

impl From<&Config> for SessionSettings {
    fn from(config: &Config) -> Self {
        Self {
            god_mode: config.god_mode,
            opponent: config.opponent,
            side: config.side,
            elo: config.elo,
            minutes: config.minutes,
            increment: config.increment,
            timed: config.timed,
            variant: config.variant,
            rules: config.rules.clone(),
            premoves: config.premoves,
        }
    }
}

impl SessionSettings {
    pub fn apply(self, mut startup: Config) -> Config {
        if startup.variant != self.variant {
            startup.initial_fen = None;
        }
        startup.god_mode = self.god_mode;
        startup.opponent = self.opponent;
        startup.side = self.side;
        startup.elo = self.elo;
        startup.minutes = self.minutes;
        startup.increment = self.increment;
        startup.timed = self.timed;
        startup.variant = self.variant;
        startup.rules = self.rules;
        startup.premoves = self.premoves;
        startup
    }
}

pub fn rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if !(600..=2600).contains(&self.elo) {
            return Err("Elo must be between 600 and 2600".into());
        }
        if !(1..=180).contains(&self.minutes) || self.increment > 60 {
            return Err("Time must be 1..180 minutes with 0..60 seconds increment".into());
        }
        if !(30..=5000).contains(&self.search_ms) {
            return Err("Search time must be 30..5000 milliseconds".into());
        }
        if matches!(self.variant, Variant::Chess960 { index: 960.. }) {
            return Err("Chess960 index must be 0..959".into());
        }
        let promotions = &self.rules.promotions;
        if promotions.is_empty()
            || !promotions.bytes().all(|piece| b"qrbn".contains(&piece))
            || promotions
                .chars()
                .enumerate()
                .any(|(i, piece)| promotions[..i].contains(piece))
        {
            return Err("Promotion pieces must be a nonempty subset of qrbn".into());
        }
        for color in [
            &self.theme.light,
            &self.theme.dark,
            &self.theme.last,
            &self.theme.selected,
            &self.theme.check,
            &self.theme.accent,
        ] {
            if rgb(color).is_none() {
                return Err("Theme colors must be #RRGGBB".into());
            }
        }
        Ok(())
    }
}
