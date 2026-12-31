use crate::config::{Config, Opponent, Side};

pub enum Action {
    Run { config: Box<Config>, web: bool },
    Print(String),
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<Action, String> {
    let mut args = args.collect::<Vec<_>>();
    let mut config = Config::default();
    if let Some(index) = args.iter().position(|arg| arg == "--config") {
        let path = args.get(index + 1).ok_or("--config requires a path")?;
        config = serde_json::from_slice(&std::fs::read(path).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        args.drain(index..=index + 1);
    }
    let mut web = false;
    let mut args = args.into_iter();
    while let Some(argument) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("{argument} requires a value"))
        };
        match argument.as_str() {
            "-h" | "--help" => return Ok(Action::Print(help())),
            "-V" | "--version" => {
                return Ok(Action::Print(format!(
                    "chess {}",
                    env!("CARGO_PKG_VERSION")
                )));
            }
            "--print-config" => {
                return serde_json::to_string_pretty(&Config::default())
                    .map(Action::Print)
                    .map_err(|error| error.to_string());
            }
            "web" | "--web" => web = true,
            "--port" => config.web_port = value()?.parse().map_err(|_| "invalid port")?,
            "--fen" => config.initial_fen = Some(value()?),
            "--uci" => config.engine_path = Some(value()?.into()),
            "--ascii" => config.ascii = true,
            "--vs" => {
                config.opponent = match value()?.as_str() {
                    "human" => Opponent::Human,
                    "computer" => Opponent::Computer,
                    _ => return Err("--vs must be computer or human".into()),
                }
            }
            "--side" => {
                config.side = match value()?.as_str() {
                    "white" => Side::White,
                    "black" => Side::Black,
                    "random" => Side::Random,
                    _ => return Err("--side must be white, black, or random".into()),
                }
            }
            "--elo" => config.elo = value()?.parse().map_err(|_| "invalid Elo")?,
            "--time" => {
                let time = value()?;
                if time == "off" {
                    config.timed = false;
                    continue;
                }
                let (minutes, increment) = time.split_once('+').unwrap_or((&time, "0"));
                config.minutes = minutes.parse().map_err(|_| "invalid minutes")?;
                config.increment = increment.parse().map_err(|_| "invalid increment")?;
                config.timed = true;
            }
            unknown => return Err(format!("unknown option: {unknown}")),
        }
    }
    config.validate()?;
    Ok(Action::Run {
        config: Box::new(config),
        web,
    })
}

pub fn help() -> String {
    format!(
        "chess {}\n\nUSAGE\n  chess [OPTIONS]\n  chess web [OPTIONS]\n\nOPTIONS\n  --config <FILE>   Load session defaults from JSON\n  --print-config    Print the default JSON\n  --vs <OPPONENT>   computer or human\n  --elo <RATING>    Engine target profile from 600 to 2600\n  --side <COLOR>    white, black, or random\n  --time <M+I|off> Minutes plus increment seconds, or untimed\n  --fen <FEN>       Start from a position\n  --uci <PATH>      Use an external UCI executable\n  --port <PORT>     Loopback web port\n  --ascii           Use letters for terminal pieces\n  -h, --help        Print help\n  -V, --version     Print version",
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_engine_game() {
        let args = ["--elo", "2200", "--side", "black", "--time", "15+10"];
        let Action::Run { config, web } = parse(args.into_iter().map(str::to_string)).unwrap()
        else {
            panic!("expected game");
        };
        assert!(!web);
        assert_eq!(config.elo, 2200);
        assert_eq!((config.minutes, config.increment), (15, 10));
        assert_eq!(config.side, Side::Black);
    }
    #[test]
    fn rejects_fake_elo() {
        let args = ["--elo", "3000"];
        assert!(parse(args.into_iter().map(str::to_string)).is_err());
    }
}
