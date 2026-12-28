//! Main loop.

use std::{
    io,
    time::{Duration, Instant},
};

use ratatui::{
    Terminal,
    backend::Backend,
    crossterm::event::{self, Event},
};

use crate::{
    app::{App, SIGNALS},
    metrics::Source,
    ui,
};

pub trait Events {
    /// Waits for the next event, up to `timeout`.
    fn next(&mut self, timeout: Duration) -> io::Result<Option<Event>>;
}

/// Events coming from the real terminal.
pub struct TerminalEvents;

impl Events for TerminalEvents {
    fn next(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
        if event::poll(timeout)? { event::read().map(Some) } else { Ok(None) }
    }
}

/// Runs the application until the user quits.
pub fn run<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    source: &mut dyn Source,
    events: &mut dyn Events,
) -> io::Result<()> {
    app.update(source.sample());
    let mut last = Instant::now();
    while !app.quit {
        terminal.draw(|frame| ui::draw(frame, app)).map_err(|e| io::Error::other(e.to_string()))?;

        let timeout = app.interval().saturating_sub(last.elapsed());
        // While paused there is nothing to refresh, so only wait for input.
        let timeout = if app.paused { app.interval() } else { timeout };
        if let Some(event) = events.next(timeout)? {
            app.handle(event);
        }
        if let Some((target, index)) = app.outbox.take() {
            let (signal, label) = SIGNALS[index];
            let name = format!("{} ({})", target.name, target.pid);
            app.message = Some(match source.signal(&target, signal) {
                Ok(()) => format!("{label} sent to {name}"),
                Err(e) => format!("{label} to {name} failed: {e}"),
            });
        }
        if !app.paused && last.elapsed() >= app.interval() {
            app.update(source.sample());
            last = Instant::now();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, thread};

    use ratatui::{backend::TestBackend, crossterm::event::KeyCode};
    use sysinfo::Signal;

    use super::*;
    use crate::{
        config::Config,
        metrics::{Snapshot, Target},
        testing::snapshot,
    };

    #[derive(Default)]
    struct FakeSource {
        samples: usize,
        signals: Vec<(u32, Signal)>,
        fails: bool,
    }

    impl Source for FakeSource {
        fn sample(&mut self) -> Snapshot {
            self.samples += 1;
            snapshot()
        }

        fn signal(&mut self, target: &Target, signal: Signal) -> Result<(), String> {
            self.signals.push((target.pid, signal));
            if self.fails { Err("denied".into()) } else { Ok(()) }
        }
    }

    /// Replays events, `None` standing for a timeout; fails once exhausted.
    struct Script(VecDeque<Option<char>>);

    impl Events for Script {
        fn next(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
            match self.0.pop_front().ok_or(io::ErrorKind::UnexpectedEof)? {
                Some(c) => Ok(Some(Event::Key(KeyCode::Char(c).into()))),
                None => {
                    thread::sleep(timeout);
                    Ok(None)
                }
            }
        }
    }

    fn play(source: &mut FakeSource, script: &[Option<char>]) -> (App, io::Result<()>) {
        let config = Config { interval_ms: 20, ..Config::default() };
        let mut app = App::new(config);
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let mut events = Script(script.iter().copied().collect());
        let result = run(&mut terminal, &mut app, source, &mut events);
        (app, result)
    }

    #[test]
    fn samples_on_every_tick_unless_paused() {
        let mut source = FakeSource::default();
        play(&mut source, &[None, None, Some(' '), None, None, Some('q')]).1.unwrap();
        assert_eq!(source.samples, 3);
    }

    #[test]
    fn sends_confirmed_signals() {
        let mut source = FakeSource::default();
        let (app, _) = play(&mut source, &[Some('t'), Some('y')]);
        assert_eq!(source.signals, [(30, Signal::Term)]);
        assert_eq!(app.message.unwrap(), "SIGTERM sent to firefox (30)");

        let mut source = FakeSource { fails: true, ..FakeSource::default() };
        let (app, _) = play(&mut source, &[Some('k'), Some('y')]);
        assert_eq!(app.message.unwrap(), "SIGKILL to firefox (30) failed: denied");
    }

    #[test]
    fn event_errors_stop_the_loop() {
        assert!(play(&mut FakeSource::default(), &[]).1.is_err());
    }
}
