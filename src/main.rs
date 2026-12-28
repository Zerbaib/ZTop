use std::{io, panic, process::ExitCode};

use clap::Parser;
use ratatui::crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
};
use ztop::{
    app::App,
    config::{Args, Config},
    metrics::Collector,
    runner::{self, TerminalEvents},
};

fn main() -> ExitCode {
    let args = Args::parse();
    if args.print_config {
        print!("{}", Config::default().to_toml());
        return ExitCode::SUCCESS;
    }
    match start(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ztop: {error}");
            ExitCode::FAILURE
        }
    }
}

fn start(args: &Args) -> Result<(), String> {
    let mut app = App::new(Config::load(args)?);
    let mut collector = Collector::new().map_err(|e| e.to_string())?;
    let mut terminal = ratatui::try_init().map_err(|e| e.to_string())?;
    // Ratatui restores the terminal on panic, but not the mouse capture.
    let hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        hook(info);
    }));
    let _ = execute!(io::stdout(), EnableMouseCapture);
    let result = runner::run(&mut terminal, &mut app, &mut collector, &mut TerminalEvents);
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result.map_err(|e| e.to_string())
}
