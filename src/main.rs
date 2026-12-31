use chess::{cli, game::Game, ui::App, web};

fn main() {
    match cli::parse(std::env::args().skip(1)) {
        Ok(cli::Action::Run { config, web }) => {
            let result = Game::new(*config).and_then(|game| {
                if web {
                    web::run(game)
                } else {
                    App::new(game).run().map_err(|error| error.to_string())
                }
            });
            if let Err(error) = result {
                eprintln!("chess: {error}");
                std::process::exit(1);
            }
        }
        Ok(cli::Action::Print(text)) => println!("{text}"),
        Err(error) => {
            eprintln!("chess: {error}\n\n{}", cli::help());
            std::process::exit(2);
        }
    }
}
