//! Application state and input handling.

use std::{collections::HashMap, time::Duration};

use ratatui::{
    crossterm::event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind,
    },
    layout::{Position, Rect},
};
use sysinfo::Signal;

use crate::{
    config::{Config, MAX_INTERVAL_MS, MIN_INTERVAL_MS, Panel},
    history::History,
    metrics::{NetworkInfo, Snapshot, Target},
    process::{self, ProcessInfo, Row, SortKey, View},
    theme::Theme,
};

/// Signals offered by the signal menu.
pub const SIGNALS: [(Signal, &str); 9] = [
    (Signal::Term, "SIGTERM"),
    (Signal::Kill, "SIGKILL"),
    (Signal::Interrupt, "SIGINT"),
    (Signal::Hangup, "SIGHUP"),
    (Signal::Quit, "SIGQUIT"),
    (Signal::Stop, "SIGSTOP"),
    (Signal::Continue, "SIGCONT"),
    (Signal::User1, "SIGUSR1"),
    (Signal::User2, "SIGUSR2"),
];

const INTERVAL_STEP_MS: u64 = 250;
const WHEEL_STEP: isize = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    Normal,
    Filter,
    Help,
    /// Choosing a signal; holds the highlighted entry of `SIGNALS`.
    Menu(Target, usize),
    /// Waiting for a confirmation; holds the index in `SIGNALS`.
    Confirm(Target, usize),
}

/// Screen regions recorded while drawing, used to resolve mouse clicks.
#[derive(Debug, Default)]
pub struct HitAreas {
    pub rows: Rect,
    pub columns: Vec<(Rect, SortKey)>,
    pub network: Rect,
}

#[derive(Debug, Default)]
pub struct Traffic {
    pub down: History,
    pub up: History,
}

pub struct App {
    pub config: Config,
    pub theme: Theme,
    pub snapshot: Snapshot,
    pub cpu_history: History,
    pub memory_history: History,
    pub traffic: HashMap<String, Traffic>,
    pub interface: Option<String>,
    pub rows: Vec<Row>,
    pub selected: usize,
    /// First visible process row, maintained by the UI.
    pub offset: usize,
    pub filter: String,
    pub details: bool,
    pub paused: bool,
    pub mode: Mode,
    pub message: Option<String>,
    pub hits: HitAreas,
    pub quit: bool,
    /// Signal confirmed by the user, waiting to be sent.
    pub outbox: Option<(Target, usize)>,
    /// PID the selection sticks to once the user moved it.
    followed: Option<u32>,
}

impl App {
    pub fn new(config: Config) -> Self {
        Self {
            theme: Theme::new(config.theme, config.transparent),
            snapshot: Snapshot::default(),
            cpu_history: History::default(),
            memory_history: History::default(),
            traffic: HashMap::new(),
            interface: Some(config.interface.clone()).filter(|name| !name.is_empty()),
            rows: Vec::new(),
            selected: 0,
            offset: 0,
            filter: String::new(),
            details: false,
            paused: false,
            mode: Mode::Normal,
            message: None,
            hits: HitAreas::default(),
            quit: false,
            outbox: None,
            followed: None,
            config,
        }
    }

    pub fn interval(&self) -> Duration {
        Duration::from_millis(self.config.interval_ms)
    }

    pub fn shows(&self, panel: Panel) -> bool {
        self.config.panels.contains(&panel)
    }

    /// Stores a new snapshot and updates the histories.
    pub fn update(&mut self, snapshot: Snapshot) {
        self.cpu_history.push(snapshot.cpu.usage);
        let memory = &snapshot.memory;
        self.memory_history.push(crate::format::percent(memory.used, memory.total));
        self.traffic.retain(|name, _| snapshot.networks.iter().any(|n| &n.name == name));
        for network in &snapshot.networks {
            let traffic = self.traffic.entry(network.name.clone()).or_default();
            traffic.down.push(network.down_rate);
            traffic.up.push(network.up_rate);
        }
        self.snapshot = snapshot;
        self.rebuild_rows();
    }

    /// Interface shown in the network panel: the chosen one while it exists,
    /// otherwise the busiest one, the loopback being the last resort.
    pub fn network(&self) -> Option<&NetworkInfo> {
        let networks = &self.snapshot.networks;
        networks
            .iter()
            .find(|n| Some(&n.name) == self.interface.as_ref())
            .or_else(|| networks.iter().max_by_key(|n| (n.name != "lo", n.down_total + n.up_total)))
    }

    pub fn selected_process(&self) -> Option<&ProcessInfo> {
        self.snapshot.processes.get(self.rows.get(self.selected)?.index)
    }

    /// CPU usage of a process, in the unit chosen in the configuration.
    pub fn process_cpu(&self, process: &ProcessInfo) -> f64 {
        if self.config.per_core {
            process.cpu
        } else {
            process.cpu / self.snapshot.cpu.cores.len().max(1) as f64
        }
    }

    fn rebuild_rows(&mut self) {
        let view = View {
            sort: self.config.sort,
            reverse: self.config.reverse,
            tree: self.config.tree,
            filter: &self.filter,
        };
        self.rows = process::rows(&self.snapshot.processes, view);
        let followed = self.followed.and_then(|pid| {
            self.rows.iter().position(|r| self.snapshot.processes[r.index].pid == pid)
        });
        match followed {
            Some(position) => self.selected = position,
            None => {
                self.followed = None;
                self.selected = self.selected.min(self.rows.len().saturating_sub(1));
            }
        }
    }

    fn select(&mut self, index: usize) {
        self.selected = index.min(self.rows.len().saturating_sub(1));
        self.followed = self.selected_process().map(|p| p.pid);
    }

    fn move_selection(&mut self, offset: isize) {
        self.select(self.selected.saturating_add_signed(offset));
    }

    /// Goes back to the top of the list and stops following a process.
    fn reset_selection(&mut self) {
        self.selected = 0;
        self.followed = None;
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.handle_key(key),
            Event::Mouse(mouse) if self.mode == Mode::Normal => self.handle_mouse(mouse),
            _ => {}
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit |= key.code == KeyCode::Char('c');
            return;
        }
        self.message = None;
        match self.mode.clone() {
            Mode::Normal => self.handle_normal(key.code),
            Mode::Filter => self.handle_filter(key.code),
            Mode::Help => self.mode = Mode::Normal,
            Mode::Menu(target, index) => self.handle_menu(key.code, target, index),
            Mode::Confirm(target, index) => match key.code {
                KeyCode::Char('y') | KeyCode::Enter => {
                    self.outbox = Some((target, index));
                    self.mode = Mode::Normal;
                }
                KeyCode::Char('n' | 'q') | KeyCode::Esc => self.mode = Mode::Normal,
                _ => {}
            },
        }
    }

    fn handle_normal(&mut self, code: KeyCode) {
        let page = self.hits.rows.height.max(1) as isize;
        match code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?' | 'h') | KeyCode::F(1) => self.mode = Mode::Help,
            KeyCode::Char('1') => self.toggle_panel(Panel::Cpu),
            KeyCode::Char('2') => self.toggle_panel(Panel::Mem),
            KeyCode::Char('3') => self.toggle_panel(Panel::Net),
            KeyCode::Char('4') => self.toggle_panel(Panel::Proc),
            KeyCode::Char('c') => {
                self.config.theme = self.config.theme.toggled();
                self.theme = Theme::new(self.config.theme, self.config.transparent);
            }
            KeyCode::Char('+' | '=') => self.change_interval(INTERVAL_STEP_MS as i64),
            KeyCode::Char('-') => self.change_interval(-(INTERVAL_STEP_MS as i64)),
            KeyCode::Char(' ') => self.paused = !self.paused,
            KeyCode::Char('n') => self.cycle_interface(1),
            KeyCode::Char('b') => self.cycle_interface(-1),
            _ if self.shows(Panel::Proc) => self.handle_process_key(code, page),
            _ => {}
        }
    }

    fn handle_process_key(&mut self, code: KeyCode, page: isize) {
        match code {
            KeyCode::Up => self.move_selection(-1),
            KeyCode::Down => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-page),
            KeyCode::PageDown => self.move_selection(page),
            KeyCode::Home => self.reset_selection(),
            KeyCode::End => self.select(usize::MAX),
            KeyCode::Left => self.sort_by(self.config.sort.shifted(-1)),
            KeyCode::Right => self.sort_by(self.config.sort.shifted(1)),
            KeyCode::Char('r') => {
                self.config.reverse = !self.config.reverse;
                self.rebuild_rows();
            }
            KeyCode::Char('e') => {
                self.config.tree = !self.config.tree;
                self.rebuild_rows();
            }
            KeyCode::Char('/' | 'f') => self.mode = Mode::Filter,
            KeyCode::Esc if self.details => self.details = false,
            KeyCode::Esc => {
                self.filter.clear();
                self.rebuild_rows();
            }
            KeyCode::Enter => self.details = !self.details,
            KeyCode::Char('t') => self.ask(|target| Mode::Confirm(target, 0)),
            KeyCode::Char('k') => self.ask(|target| Mode::Confirm(target, 1)),
            KeyCode::Char('s') => self.ask(|target| Mode::Menu(target, 0)),
            _ => {}
        }
    }

    fn handle_filter(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.mode = Mode::Normal,
            KeyCode::Esc => {
                self.filter.clear();
                self.mode = Mode::Normal;
            }
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c) => self.filter.push(c),
            _ => return,
        }
        self.rebuild_rows();
    }

    fn handle_menu(&mut self, code: KeyCode, target: Target, index: usize) {
        let len = SIGNALS.len();
        self.mode = match code {
            KeyCode::Up => Mode::Menu(target, (index + len - 1) % len),
            KeyCode::Down => Mode::Menu(target, (index + 1) % len),
            KeyCode::Enter => Mode::Confirm(target, index),
            KeyCode::Esc | KeyCode::Char('q') => Mode::Normal,
            _ => return,
        };
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        let position = Position::new(mouse.column, mouse.row);
        let in_rows = self.hits.rows.contains(position);
        match mouse.kind {
            MouseEventKind::ScrollDown if in_rows => self.move_selection(WHEEL_STEP),
            MouseEventKind::ScrollUp if in_rows => self.move_selection(-WHEEL_STEP),
            MouseEventKind::Down(MouseButton::Left) if in_rows => {
                let index = self.offset + (mouse.row - self.hits.rows.y) as usize;
                if index < self.rows.len() {
                    // A click on the selected row opens its details.
                    let again = index == self.selected && self.followed.is_some();
                    self.details = if again { !self.details } else { self.details };
                    self.select(index);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let column = self.hits.columns.iter().find(|(area, _)| area.contains(position));
                if let Some(&(_, key)) = column {
                    if key == self.config.sort {
                        self.config.reverse = !self.config.reverse;
                    }
                    self.sort_by(key);
                } else if self.hits.network.contains(position) {
                    self.cycle_interface(1);
                }
            }
            _ => {}
        }
    }

    fn sort_by(&mut self, key: SortKey) {
        self.config.sort = key;
        self.rebuild_rows();
    }

    fn toggle_panel(&mut self, panel: Panel) {
        if self.shows(panel) {
            self.config.panels.retain(|p| *p != panel);
        } else {
            self.config.panels.push(panel);
        }
    }

    fn change_interval(&mut self, step: i64) {
        self.config.interval_ms = self
            .config
            .interval_ms
            .saturating_add_signed(step)
            .clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);
    }

    fn cycle_interface(&mut self, step: isize) {
        let networks = &self.snapshot.networks;
        let current = self.network().map(|n| n.name.as_str());
        if let Some(index) = networks.iter().position(|n| Some(n.name.as_str()) == current) {
            let next = (index as isize + step).rem_euclid(networks.len() as isize) as usize;
            self.interface = Some(networks[next].name.clone());
        }
    }

    fn ask(&mut self, mode: impl FnOnce(Target) -> Mode) {
        let target = self.selected_process().map(|p| Target {
            pid: p.pid,
            start_time: p.start_time,
            name: p.name.clone(),
        });
        if let Some(target) = target {
            self.mode = mode(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        testing::{app, key, press, snapshot},
        theme::ThemeName,
    };

    fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
        let modifiers = KeyModifiers::NONE;
        app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers }));
    }

    fn selected_pid(app: &App) -> u32 {
        app.selected_process().unwrap().pid
    }

    #[test]
    fn quits() {
        let mut a = app();
        press(&mut a, "q");
        assert!(a.quit);

        let mut a = app();
        a.mode = Mode::Filter;
        let ctrl = |c| Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
        a.handle(ctrl('x'));
        assert!(!a.quit && a.filter.is_empty());
        a.handle(ctrl('c'));
        assert!(a.quit);
    }

    #[test]
    fn ignores_key_releases() {
        let mut a = app();
        let mut event = KeyEvent::from(KeyCode::Char('q'));
        event.kind = KeyEventKind::Release;
        a.handle(Event::Key(event));
        assert!(!a.quit);
    }

    #[test]
    fn toggles_panels_theme_and_pause() {
        let mut a = app();
        press(&mut a, "1234");
        assert!(a.config.panels.is_empty());
        // Process keys are inactive while the panel is hidden.
        press(&mut a, "k");
        assert_eq!(a.mode, Mode::Normal);
        press(&mut a, "4c ");
        assert_eq!(a.config.panels, [Panel::Proc]);
        assert_eq!(a.theme, Theme::new(ThemeName::Light, false));
        assert!(a.paused);
    }

    #[test]
    fn interval_stays_within_bounds() {
        let mut a = app();
        press(&mut a, "+");
        assert_eq!(a.interval(), Duration::from_millis(1250));
        press(&mut a, "----------");
        assert_eq!(a.config.interval_ms, MIN_INTERVAL_MS);
    }

    #[test]
    fn selection_follows_the_process() {
        let mut a = app();
        assert_eq!(selected_pid(&a), 30);
        key(&mut a, KeyCode::Down);
        assert_eq!(selected_pid(&a), 20);
        let mut next = snapshot();
        next.processes.iter_mut().find(|p| p.pid == 20).unwrap().cpu = 390.0;
        a.update(next);
        assert_eq!((a.selected, selected_pid(&a)), (0, 20));

        key(&mut a, KeyCode::End);
        assert_eq!(a.selected, a.rows.len() - 1);
        key(&mut a, KeyCode::PageUp);
        key(&mut a, KeyCode::Up);
        key(&mut a, KeyCode::PageDown);
        key(&mut a, KeyCode::Home);
        a.update(snapshot());
        assert_eq!((a.selected, selected_pid(&a)), (0, 30));
    }

    #[test]
    fn selection_survives_a_vanished_process() {
        let mut a = app();
        key(&mut a, KeyCode::End);
        let mut next = snapshot();
        next.processes.truncate(1);
        a.update(next);
        assert_eq!(a.selected, 0);
        a.update(Snapshot::default());
        assert!(a.selected_process().is_none());
        press(&mut a, "tn");
        key(&mut a, KeyCode::Down);
        assert_eq!(a.mode, Mode::Normal);
        assert!(a.network().is_none());
    }

    #[test]
    fn changes_sorting_and_tree() {
        let mut a = app();
        key(&mut a, KeyCode::Right);
        assert_eq!(a.config.sort, SortKey::Pid);
        assert_eq!(selected_pid(&a), 1);
        press(&mut a, "r");
        assert_eq!(selected_pid(&a), 30);
        key(&mut a, KeyCode::Left);
        assert_eq!(a.config.sort, SortKey::Cpu);
        press(&mut a, "e");
        assert!(a.rows.iter().any(|r| !r.prefix.is_empty()));
    }

    #[test]
    fn filters_processes() {
        let mut a = app();
        press(&mut a, "/firq");
        assert!(a.rows.is_empty() && !a.quit);
        key(&mut a, KeyCode::Backspace);
        key(&mut a, KeyCode::Tab);
        key(&mut a, KeyCode::Enter);
        assert_eq!((a.rows.len(), &a.mode), (1, &Mode::Normal));
        key(&mut a, KeyCode::Esc);
        assert_eq!(a.rows.len(), 3);
        press(&mut a, "fzzz");
        key(&mut a, KeyCode::Esc);
        assert_eq!((a.rows.len(), &a.mode), (3, &Mode::Normal));
    }

    #[test]
    fn signals_need_a_confirmation() {
        let mut a = app();
        press(&mut a, "k");
        assert!(matches!(&a.mode, Mode::Confirm(t, 1) if t.pid == 30));
        press(&mut a, "xn");
        assert!(a.outbox.is_none() && a.mode == Mode::Normal);
        press(&mut a, "ty");
        assert!(matches!(&a.outbox, Some((t, 0)) if t.pid == 30));
    }

    #[test]
    fn signal_menu_wraps_around() {
        let mut a = app();
        press(&mut a, "s");
        key(&mut a, KeyCode::Up);
        assert!(matches!(a.mode, Mode::Menu(_, 8)));
        key(&mut a, KeyCode::Down);
        key(&mut a, KeyCode::Down);
        press(&mut a, "x");
        key(&mut a, KeyCode::Enter);
        assert!(matches!(a.mode, Mode::Confirm(_, 1)));
        key(&mut a, KeyCode::Esc);
        press(&mut a, "sq");
        assert!(a.outbox.is_none() && a.mode == Mode::Normal && !a.quit);
    }

    #[test]
    fn help_closes_with_any_key() {
        let mut a = app();
        press(&mut a, "?q");
        assert!(a.mode == Mode::Normal && !a.quit);
    }

    #[test]
    fn details_toggle() {
        let mut a = app();
        key(&mut a, KeyCode::Enter);
        assert!(a.details);
        key(&mut a, KeyCode::Esc);
        assert!(!a.details);
    }

    #[test]
    fn cycles_interfaces() {
        let mut a = app();
        let name = |a: &App| a.network().unwrap().name.clone();
        assert_eq!(name(&a), "eth0");
        press(&mut a, "n");
        assert_eq!(name(&a), "lo");
        press(&mut a, "n");
        assert_eq!(name(&a), "eth0");
        press(&mut a, "b");
        assert_eq!(name(&a), "lo");
    }

    #[test]
    fn handles_the_mouse() {
        let click = MouseEventKind::Down(MouseButton::Left);
        let mut a = app();
        a.hits = HitAreas {
            rows: Rect::new(0, 5, 20, 5),
            columns: vec![(Rect::new(0, 4, 5, 1), SortKey::Pid)],
            network: Rect::new(30, 0, 5, 5),
        };
        mouse(&mut a, click, 1, 6);
        assert_eq!((a.selected, a.details), (1, false));
        mouse(&mut a, click, 1, 6);
        assert!(a.details);
        mouse(&mut a, click, 1, 9);
        assert_eq!(a.selected, 1);
        mouse(&mut a, MouseEventKind::ScrollDown, 1, 6);
        assert_eq!(a.selected, 2);
        mouse(&mut a, MouseEventKind::ScrollUp, 1, 6);
        assert_eq!(a.selected, 0);
        mouse(&mut a, MouseEventKind::Moved, 1, 6);

        mouse(&mut a, click, 1, 4);
        assert_eq!((a.config.sort, a.config.reverse), (SortKey::Pid, false));
        mouse(&mut a, click, 1, 4);
        assert!(a.config.reverse);
        mouse(&mut a, click, 31, 1);
        assert_eq!(a.network().unwrap().name, "lo");
        mouse(&mut a, click, 90, 90);
    }

    #[test]
    fn process_cpu_unit_is_configurable() {
        let mut a = app();
        let process = ProcessInfo { cpu: 200.0, ..ProcessInfo::default() };
        assert_eq!(a.process_cpu(&process), 50.0);
        a.config.per_core = true;
        assert_eq!(a.process_cpu(&process), 200.0);
    }
}
