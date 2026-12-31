use crate::config::SessionSettings;
use crate::game::{Game, MoveInput};
use serde::Deserialize;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::{
    io::{ErrorKind, Read},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response, Server};

const LIMIT: u64 = 256 * 1024;

#[derive(Deserialize)]
struct Change {
    revision: u64,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Action {
    Move { movement: MoveInput },
    Undo,
    Restart,
    Configure { settings: SessionSettings },
    Claim { movement: Option<MoveInput> },
    Analyze { ply: Option<usize> },
    Premove { movement: Option<MoveInput> },
    ImportFen { text: String },
    ImportPgn { text: String },
}

pub fn run(mut game: Game) -> Result<(), String> {
    let stopped = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        signal_hook::flag::register(signal, Arc::clone(&stopped))
            .map_err(|error| error.to_string())?;
    }
    let listener = TcpListener::bind(("127.0.0.1", game.config.web_port))
        .or_else(|error| match error.kind() {
            ErrorKind::AddrInUse if game.config.web_port != 0 => {
                TcpListener::bind(("127.0.0.1", 0))
            }
            _ => Err(error),
        })
        .map_err(|error| error.to_string())?;
    let server = Server::from_listener(listener, None).map_err(|error| error.to_string())?;
    let socket = server
        .server_addr()
        .to_ip()
        .ok_or("Missing listening address")?;
    println!("Chess listening at http://{socket}");
    let result = loop {
        if stopped.load(Ordering::Relaxed) {
            break Ok(());
        }
        game.tick();
        match server.recv_timeout(Duration::from_millis(40)) {
            Ok(Some(request)) => respond(&mut game, request, socket.port()),
            Ok(None) => {}
            Err(error) => break Err(error.to_string()),
        }
    };
    drop(server);
    game.stop_search();
    result
}

fn respond(game: &mut Game, mut request: Request, port: u16) {
    let (url, query) = request.url().split_once('?').unwrap_or((request.url(), ""));
    let host = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Host"))
        .map(|header| header.value.as_str());
    let loopback = format!("127.0.0.1:{port}");
    let localhost = format!("localhost:{port}");
    let valid_host = host.is_some_and(|name| {
        name == loopback
            || name == localhost
            || (port == 80 && matches!(name, "localhost" | "127.0.0.1"))
    });
    let origin = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Origin"));
    let valid_origin = origin.is_none_or(|value| {
        host.is_some_and(|host| value.value.as_str() == format!("http://{host}"))
    });
    let review = query
        .strip_prefix("ply=")
        .and_then(|value| value.parse::<usize>().ok());
    let (status, mime, body) = if !valid_host || !valid_origin {
        (403, "text/plain", b"Forbidden origin".to_vec())
    } else {
        match (request.method(), url) {
            (&Method::Get, "/") => asset(
                "text/html; charset=utf-8",
                include_bytes!("../web/index.html"),
            ),
            (&Method::Get, "/chess.css") => asset(
                "text/css; charset=utf-8",
                include_bytes!("../web/chess.css"),
            ),
            (&Method::Get, "/chess.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/chess.js"),
            ),
            (&Method::Get, "/controls.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/controls.js"),
            ),
            (&Method::Get, "/settings.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/settings.js"),
            ),
            (&Method::Get, "/theme.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/theme.js"),
            ),
            (&Method::Get, "/tokens.css") => asset(
                "text/css; charset=utf-8",
                include_bytes!("../web/tokens.css"),
            ),
            (&Method::Get, "/primitives.css") => asset(
                "text/css; charset=utf-8",
                include_bytes!("../web/primitives.css"),
            ),
            (&Method::Get, "/pi-shell.css") => asset(
                "text/css; charset=utf-8",
                include_bytes!("../web/pi-shell.css"),
            ),
            (&Method::Get, "/pi-field.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/pi-field.js"),
            ),
            (&Method::Get, "/pi-theme.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/pi-theme.js"),
            ),
            (&Method::Get, "/pi-shell.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/pi-shell.js"),
            ),
            (&Method::Get, "/pi-transition.js") => asset(
                "text/javascript; charset=utf-8",
                include_bytes!("../web/pi-transition.js"),
            ),
            (&Method::Get, "/knight.svg") => {
                asset("image/svg+xml", include_bytes!("../web/knight.svg"))
            }
            (&Method::Get, "/king.svg") => {
                asset("image/svg+xml", include_bytes!("../web/king.svg"))
            }
            (&Method::Get, "/pi.svg") => asset("image/svg+xml", include_bytes!("../web/pi.svg")),
            (&Method::Get, "/mark.svg") => {
                asset("image/svg+xml", include_bytes!("../web/mark.svg"))
            }
            (&Method::Get, "/inter.woff2") => {
                asset("font/woff2", include_bytes!("../web/inter.woff2"))
            }
            (&Method::Get, "/jetbrains-mono.woff2") => {
                asset("font/woff2", include_bytes!("../web/jetbrains-mono.woff2"))
            }
            (&Method::Get, "/api/state") => json(200, &game.snapshot(review)),
            (&Method::Get, "/api/config") => json(
                200,
                &serde_json::json!({
                    "theme": game.config.theme, "elo": game.config.elo, "minutes": game.config.minutes,
                    "increment": game.config.increment, "premoves": game.config.premoves,
                    "promotions": game.config.rules.promotions,
                }),
            ),
            (&Method::Get, "/api/pgn") => (
                200,
                "application/x-chess-pgn; charset=utf-8",
                game.pgn().into_bytes(),
            ),
            (&Method::Post, "/api/change") => {
                let accepted = request.headers().iter().any(|h| {
                    h.field.equiv("Content-Type") && h.value.as_str() == "application/json"
                });
                if !accepted {
                    json(415, &serde_json::json!({"error": "Expected JSON"}))
                } else {
                    mutate(game, &mut request)
                }
            }
            _ => (404, "text/plain", b"Not found".to_vec()),
        }
    };
    let mut response = Response::from_data(body).with_status_code(status);
    for (name, value) in [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        (
            "Content-Security-Policy",
            "default-src 'self'; style-src 'self' 'unsafe-inline'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    ] {
        response.add_header(Header::from_bytes(name, value).expect("valid HTTP header"));
    }
    let _ = request.respond(response);
}

fn mutate(game: &mut Game, request: &mut Request) -> (u16, &'static str, Vec<u8>) {
    let mut body = Vec::new();
    if request.body_length().is_some_and(|len| len as u64 > LIMIT)
        || request
            .as_reader()
            .take(LIMIT + 1)
            .read_to_end(&mut body)
            .is_err()
        || body.len() as u64 > LIMIT
    {
        return json(
            413,
            &serde_json::json!({"error": "Request too large or unreadable"}),
        );
    }
    let Ok(change) = serde_json::from_slice::<Change>(&body) else {
        return json(400, &serde_json::json!({"error": "Invalid command"}));
    };
    if change.revision != game.snapshot(None).revision {
        return json(
            409,
            &serde_json::json!({"error": "The position changed. Try again."}),
        );
    }
    let result = match change.action {
        Action::Move { movement } => game.play(movement),
        Action::Undo => {
            game.undo();
            Ok(())
        }
        Action::Restart => game.restart(),
        Action::Configure { settings } => game.configure_session(settings),
        Action::Claim { movement } => game.claim(movement),
        Action::Analyze { ply } => game.analyze(ply),
        Action::Premove { movement } => game.queue_premove(movement),
        Action::ImportFen { text } => game.import_fen(&text),
        Action::ImportPgn { text } => game.import_pgn(&text),
    };
    match result {
        Ok(()) => json(200, &game.snapshot(None)),
        Err(error) => json(422, &serde_json::json!({ "error": error })),
    }
}

fn asset(mime: &'static str, bytes: &[u8]) -> (u16, &'static str, Vec<u8>) {
    (200, mime, bytes.to_vec())
}

fn json(status: u16, value: &impl serde::Serialize) -> (u16, &'static str, Vec<u8>) {
    (
        status,
        "application/json",
        serde_json::to_vec(value).expect("serializable response"),
    )
}
