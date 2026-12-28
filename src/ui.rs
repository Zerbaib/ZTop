//! Screen layout and panel drawing.

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Widget},
};

use crate::{
    app::{App, HitAreas, Mode, SIGNALS},
    config::Panel,
    format,
    metrics::DiskInfo,
    process::SortKey,
    theme::Theme,
    widgets::{Graph, Meter},
};

const MIN_WIDTH: u16 = 50;
const MIN_HEIGHT: u16 = 16;
/// Below this width every panel is stacked in a single column.
const WIDE: u16 = 100;
/// The network graph never zooms in further than this rate.
const MIN_NETWORK_SCALE: f64 = 10.0 * 1024.0;

const HELP: [(&str, &str); 17] = [
    ("1 2 3 4", "Toggle CPU, memory, network, processes"),
    ("↑ ↓ PgUp PgDn", "Move the selection"),
    ("Home / End", "First / last process"),
    ("← →", "Change the sort column"),
    ("r", "Reverse the sort order"),
    ("e", "Toggle the process tree"),
    ("/ or f", "Filter processes"),
    ("Esc", "Close details, clear the filter"),
    ("Enter", "Toggle process details"),
    ("t / k", "Terminate / kill the process"),
    ("s", "Send another signal"),
    ("n / b", "Next / previous interface"),
    ("+ / -", "Slower / faster refresh"),
    ("Space", "Pause"),
    ("c", "Switch between dark and light"),
    ("? or h", "This help"),
    ("q", "Quit"),
];

pub fn draw(frame: &mut Frame, app: &mut App) {
    let theme = app.theme;
    let area = frame.area();
    let buf = frame.buffer_mut();
    app.hits = HitAreas::default();
    buf.set_style(area, Style::new().fg(theme.ink).bg(theme.bg));

    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let text = format!("Terminal too small\n{MIN_WIDTH}x{MIN_HEIGHT} required");
        Paragraph::new(text).centered().style(theme.warn).render(area, buf);
        return;
    }

    let [header, body, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)])
            .areas(area);
    draw_header(app, header, buf);
    draw_footer(app, footer, buf);
    for (panel, area) in arrange(app, body) {
        match panel {
            Panel::Cpu => draw_cpu(app, area, buf),
            Panel::Mem => draw_memory(app, area, buf),
            Panel::Net => draw_network(app, area, buf),
            Panel::Proc => draw_processes(app, area, buf),
        }
    }
    match &app.mode {
        Mode::Help => draw_help(&theme, area, buf),
        Mode::Menu(target, index) => {
            let title = format!("Signal {} ({})", target.name, target.pid);
            let lines = SIGNALS.iter().enumerate().map(|(i, (_, label))| {
                let style = if i == *index { selection(&theme) } else { theme.ink.into() };
                Line::styled(format!(" {label:<24}"), style)
            });
            popup(&theme, &title, lines.collect(), area, buf);
        }
        Mode::Confirm(target, index) => {
            let lines = vec![
                Line::from(format!("Send {} to", SIGNALS[*index].1)),
                Line::styled(format!("{} ({})", target.name, target.pid), theme.accent),
                Line::default(),
                Line::styled("y confirm   n cancel", theme.muted),
            ];
            popup(&theme, "Confirm", lines, area, buf);
        }
        Mode::Normal | Mode::Filter => {}
    }
}

/// Computes the area of every visible panel.
fn arrange(app: &App, body: Rect) -> Vec<(Panel, Rect)> {
    let mut placed = Vec::new();
    let mut rest = body;
    let side: Vec<Panel> = [Panel::Mem, Panel::Net].into_iter().filter(|p| app.shows(*p)).collect();
    let has_proc = app.shows(Panel::Proc);

    if app.shows(Panel::Cpu) {
        let alone = side.is_empty() && !has_proc;
        let height = if alone { body.height } else { (body.height * 3 / 10).max(6) };
        let [top, bottom] =
            Layout::vertical([Constraint::Length(height), Constraint::Fill(1)]).areas(body);
        placed.push((Panel::Cpu, top));
        rest = bottom;
    }
    if rest.width >= WIDE {
        let mut side_area = rest;
        if has_proc {
            let share = if side.is_empty() { 0 } else { 42 };
            let [left, right] =
                Layout::horizontal([Constraint::Percentage(share), Constraint::Fill(1)])
                    .areas(rest);
            placed.push((Panel::Proc, right));
            side_area = left;
        }
        let areas = Layout::vertical(side.iter().map(|_| Constraint::Fill(1))).split(side_area);
        placed.extend(side.into_iter().zip(areas.iter().copied()));
    } else {
        // Not everything fits on short terminals: processes go first.
        let mut stack = side;
        if has_proc {
            let room = (rest.height / 6).saturating_sub(1) as usize;
            stack.truncate(room);
            stack.push(Panel::Proc);
        }
        let constraints = stack.iter().map(|p| match p {
            Panel::Proc => Constraint::Fill(2),
            _ => Constraint::Fill(1),
        });
        let areas = Layout::vertical(constraints).split(rest);
        placed.extend(stack.into_iter().zip(areas.iter().copied()));
    }
    placed
}

fn selection(theme: &Theme) -> Style {
    Style::new().fg(theme.on_accent).bg(theme.accent).add_modifier(Modifier::BOLD)
}

/// Draws a panel frame and returns its inner area.
fn panel(theme: &Theme, title: &str, right: Line, area: Rect, buf: &mut Buffer) -> Rect {
    let title = Line::from(vec![
        Span::styled(" ◆ ", theme.accent),
        Span::styled(format!("{title} "), Style::new().fg(theme.ink).bold()),
    ]);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.line)
        .title(title)
        .title(right.right_aligned());
    let inner = block.inner(area);
    block.render(area, buf);
    inner.inner(Margin::new(1, 0))
}

fn popup(theme: &Theme, title: &str, lines: Vec<Line>, area: Rect, buf: &mut Buffer) {
    let content = lines.iter().map(Line::width).max().unwrap_or(0).max(title.chars().count() + 4);
    let area = area.centered(
        Constraint::Length(content as u16 + 4),
        Constraint::Length(lines.len() as u16 + 2),
    );
    Clear.render(area, buf);
    buf.set_style(area, Style::new().fg(theme.ink).bg(theme.bg));
    let inner = panel(theme, title, Line::default(), area, buf);
    Paragraph::new(lines).render(inner, buf);
}

fn draw_help(theme: &Theme, area: Rect, buf: &mut Buffer) {
    let lines = HELP.iter().map(|(keys, action)| {
        Line::from(vec![Span::styled(format!("{keys:<15}"), theme.accent), Span::raw(*action)])
    });
    popup(theme, "Help", lines.collect(), area, buf);
}

fn draw_header(app: &App, area: Rect, buf: &mut Buffer) {
    let (theme, snapshot) = (&app.theme, &app.snapshot);
    let left = Line::from(vec![
        Span::styled(" ◆ ZTOP ", selection(theme)),
        Span::styled(format!("  {}", snapshot.host), Style::new().fg(theme.ink).bold()),
        Span::styled(format!("  Linux {}", snapshot.kernel), theme.faint),
    ]);
    let (state, color) = if app.paused {
        ("paused".to_owned(), theme.warn)
    } else {
        (format!("{} ms", app.config.interval_ms), theme.accent)
    };
    let right = Line::from(vec![
        Span::styled(format!("up {}  ", format::duration(snapshot.uptime)), theme.muted),
        Span::styled(format!("{state} "), color),
    ]);
    split_line(left, right, area, buf);
}

fn draw_footer(app: &App, area: Rect, buf: &mut Buffer) {
    let theme = &app.theme;
    if app.mode == Mode::Filter {
        let line = Line::from(vec![
            Span::styled(" Filter: ", theme.accent),
            Span::raw(app.filter.as_str()),
            Span::styled("█", theme.accent),
        ]);
        return line.render(area, buf);
    }
    if let Some(message) = &app.message {
        return Line::styled(format!(" {message}"), theme.warn).render(area, buf);
    }
    let hints = [
        ("?", "help"),
        ("/", "filter"),
        ("←→", "sort"),
        ("e", "tree"),
        ("t", "term"),
        ("k", "kill"),
        ("c", "theme"),
        ("q", "quit"),
    ];
    let spans = hints.iter().flat_map(|(key, action)| {
        [
            Span::styled(format!(" {key}"), theme.accent),
            Span::styled(format!(" {action} "), theme.muted),
        ]
    });
    Line::from_iter(spans).render(area, buf);
}

/// Draws `right` against the right edge and `left` in the remaining space.
fn split_line(left: Line, right: Line, area: Rect, buf: &mut Buffer) {
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right.width() as u16)])
            .areas(area);
    left.render(left_area, buf);
    right.render(right_area, buf);
}

/// Draws `label ■■■■■■ value` on a single line.
fn labelled_meter(
    theme: &Theme,
    label: &str,
    percent: f64,
    color: Option<Color>,
    area: Rect,
    buf: &mut Buffer,
) {
    let [name, bar, value] = Layout::horizontal([
        Constraint::Length(label.chars().count() as u16 + 1),
        Constraint::Fill(1),
        Constraint::Length(5),
    ])
    .areas(area);
    Line::styled(label, theme.muted).render(name, buf);
    Meter { percent, color, theme }.render(bar, buf);
    Line::styled(format!("{percent:.0}%"), theme.level(percent)).right_aligned().render(value, buf);
}

/// Splits an area into single line rows.
fn lines(area: Rect) -> impl Iterator<Item = Rect> {
    area.rows()
}

fn draw_cpu(app: &App, area: Rect, buf: &mut Buffer) {
    let (theme, cpu) = (&app.theme, &app.snapshot.cpu);
    let mut status =
        vec![Span::styled(format!(" {:.1} GHz ", cpu.frequency_mhz as f64 / 1000.0), theme.muted)];
    if let Some(celsius) = cpu.temperature {
        status.push(Span::styled(format!(" {celsius:.0}°C "), theme.temperature(celsius)));
    }
    let inner = panel(theme, "CPU", Line::from(status), area, buf);

    // Two lines are used by the total and the load average.
    let core_rows = inner.height.saturating_sub(2).max(1);
    let wanted = (cpu.cores.len() as u16).div_ceil(core_rows).max(1);
    let columns = wanted.min((inner.width * 6 / 10 / 20).max(1));
    let [graph, _, info] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(2),
        Constraint::Length((columns * 20).max(30)),
    ])
    .areas(inner);
    Graph { history: &app.cpu_history, max: 100.0, inverted: false, theme }.render(graph, buf);
    // The brand sits on top of the graph, which rarely reaches it.
    buf.set_stringn(graph.x, graph.y, &cpu.brand, graph.width as usize, theme.faint);

    let [total, cores, load] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)])
            .areas(info);
    labelled_meter(theme, "Total", cpu.usage, None, total, buf);
    let grid = Layout::horizontal(vec![Constraint::Fill(1); columns as usize]).spacing(2);
    for (column, area) in grid.split(cores).iter().enumerate() {
        let first = column * cores.height as usize;
        let usages = cpu.cores.iter().enumerate().skip(first);
        for (row, (index, usage)) in lines(*area).zip(usages) {
            labelled_meter(theme, &format!("C{index:<2}"), *usage, None, row, buf);
        }
    }
    let [one, five, fifteen] = cpu.load;
    Line::from(vec![
        Span::styled("Load ", theme.muted),
        Span::raw(format!("{one:.2}  {five:.2}  {fifteen:.2}")),
    ])
    .render(load, buf);
}

fn draw_memory(app: &App, area: Rect, buf: &mut Buffer) {
    let (theme, memory) = (&app.theme, &app.snapshot.memory);
    let total = Line::styled(format!(" {} ", format::bytes(memory.total)), theme.muted);
    let inner = panel(theme, "MEMORY", total, area, buf);
    let [left, _, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(2), Constraint::Fill(1)])
            .areas(inner);

    let [stats, graph] = Layout::vertical([Constraint::Length(5), Constraint::Fill(1)]).areas(left);
    let mut rows = lines(stats);
    let mut next = || rows.next().unwrap_or_default();
    let value = |label: &str, bytes: u64, area: Rect, buf: &mut Buffer| {
        let label = Line::styled(label.to_owned(), theme.muted);
        split_line(label, Line::from(format::bytes(bytes)), area, buf);
    };
    value("Used", memory.used, next(), buf);
    let used = format::percent(memory.used, memory.total);
    labelled_meter(theme, "RAM ", used, None, next(), buf);
    value("Available", memory.available, next(), buf);
    if memory.swap_total > 0 {
        value("Swap used", memory.swap_used, next(), buf);
        let swap = format::percent(memory.swap_used, memory.swap_total);
        labelled_meter(theme, "Swap", swap, None, next(), buf);
    }
    Graph { history: &app.memory_history, max: 100.0, inverted: false, theme }.render(graph, buf);

    let mut rows = lines(right);
    for disk in &app.snapshot.disks {
        let (Some(title), Some(bar)) = (rows.next(), rows.next()) else { break };
        draw_disk(theme, disk, title, bar, rows.next().unwrap_or_default(), buf);
    }
}

fn draw_disk(theme: &Theme, disk: &DiskInfo, title: Rect, bar: Rect, io: Rect, buf: &mut Buffer) {
    let name = Line::styled(disk.mount.as_str(), Style::new().fg(theme.ink).bold());
    let size = format!(" {} / {}", format::bytes(disk.used), format::bytes(disk.total));
    split_line(name, Line::styled(size, theme.muted), title, buf);
    let used = format::percent(disk.used, disk.total);
    let alert = Some(theme.level(used)).filter(|c| *c != theme.ok);
    labelled_meter(theme, "Disk", used, alert, bar, buf);
    let rates = format!("R {}  W {}", format::rate(disk.read_rate), format::rate(disk.write_rate));
    Line::styled(rates, theme.faint).render(io, buf);
}

fn draw_network(app: &mut App, area: Rect, buf: &mut Buffer) {
    app.hits.network = area;
    let theme = &app.theme;
    let Some(network) = app.network() else {
        let inner = panel(theme, "NETWORK", Line::default(), area, buf);
        return Line::styled("No interface", theme.faint).render(inner, buf);
    };
    let name = Line::styled(format!(" ‹ {} › ", network.name), theme.accent);
    let inner = panel(theme, "NETWORK", name, area, buf);
    let [graph, _, stats] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(2), Constraint::Length(22)])
            .areas(inner);
    if let Some(traffic) = app.traffic.get(&network.name) {
        let [top, bottom] =
            Layout::vertical([Constraint::Fill(1), Constraint::Fill(1)]).areas(graph);
        let samples = graph.width as usize * 2;
        for (history, area, inverted) in [(&traffic.down, top, false), (&traffic.up, bottom, true)]
        {
            let max = history.peak(samples).max(MIN_NETWORK_SCALE);
            Graph { history, max, inverted, theme }.render(area, buf);
        }
    }
    let rows = [
        ("▼ Down", format::rate(network.down_rate), theme.accent),
        ("  Total", format::bytes(network.down_total), theme.muted),
        ("▲ Up", format::rate(network.up_rate), theme.accent),
        ("  Total", format::bytes(network.up_total), theme.muted),
        ("", network.address.clone(), theme.faint),
    ];
    for (area, (label, value, color)) in lines(stats).zip(rows) {
        split_line(Line::styled(label, theme.muted), Line::styled(value, color), area, buf);
    }
}

/// Columns of the process list that fit in `width`; `None` is the command.
fn process_columns(width: u16) -> Vec<(Option<SortKey>, Constraint)> {
    let mut columns = vec![
        (Some(SortKey::Pid), Constraint::Length(7)),
        (Some(SortKey::Name), Constraint::Fill(2)),
    ];
    if width >= 75 {
        columns.push((None, Constraint::Fill(3)));
    }
    columns.push((Some(SortKey::User), Constraint::Length(9)));
    if width >= 60 {
        columns.push((Some(SortKey::Io), Constraint::Length(12)));
    }
    columns.push((Some(SortKey::Mem), Constraint::Length(10)));
    columns.push((Some(SortKey::Cpu), Constraint::Length(6)));
    columns
}

fn draw_processes(app: &mut App, area: Rect, buf: &mut Buffer) {
    let theme = app.theme;
    let position = if app.rows.is_empty() { 0 } else { app.selected + 1 };
    let mut status = vec![Span::styled(format!(" {position}/{} ", app.rows.len()), theme.muted)];
    if !app.filter.is_empty() {
        status.insert(0, Span::styled(format!(" /{} ", app.filter), theme.accent));
    }
    let mut inner = panel(&theme, "PROCESSES", Line::from(status), area, buf);
    if app.details && inner.height > 12 {
        let [top, rest] =
            Layout::vertical([Constraint::Length(5), Constraint::Fill(1)]).areas(inner);
        draw_details(app, top, buf);
        inner = rest;
    }

    let [header, body] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
    let (keys, widths): (Vec<_>, Vec<_>) = process_columns(inner.width).into_iter().unzip();
    let layout = Layout::horizontal(widths).spacing(1);
    let cells = layout.split(header);
    for (&key, &cell) in keys.iter().zip(cells.iter()) {
        let Some(key) = key else {
            Line::styled("COMMAND", theme.faint).render(cell, buf);
            continue;
        };
        let mut line = Line::styled(key.label(), theme.faint);
        if key == app.config.sort {
            let arrow = if app.config.reverse { "▲" } else { "▼" };
            line = Line::styled(format!("{}{arrow}", key.label()), theme.accent).bold();
        }
        if is_number(key) {
            line = line.right_aligned();
        }
        line.render(cell, buf);
        app.hits.columns.push((cell, key));
    }

    let height = body.height as usize;
    // Scroll just enough to keep the selection visible.
    app.offset = app
        .offset
        .clamp((app.selected + 1).saturating_sub(height), app.selected)
        .min(app.rows.len().saturating_sub(height));
    app.hits.rows = body;

    for (index, area) in (app.offset..app.rows.len()).zip(lines(body)) {
        let row = &app.rows[index];
        let process = &app.snapshot.processes[row.index];
        let selected = index == app.selected;
        if selected {
            buf.set_style(area, selection(&theme));
        }
        let cpu = app.process_cpu(process);
        for (&key, &cell) in keys.iter().zip(layout.split(area).iter()) {
            let (text, color) = match key {
                Some(SortKey::Pid) => (process.pid.to_string(), theme.faint),
                Some(SortKey::Name) => (format!("{}{}", row.prefix, process.name), theme.ink),
                None => (process.command.clone(), theme.faint),
                Some(SortKey::User) => (process.user.clone(), theme.muted),
                Some(SortKey::Io) if process.io < 1.0 => ("-".into(), theme.faint),
                Some(SortKey::Io) => (format::rate(process.io), theme.muted),
                Some(SortKey::Mem) => (format::bytes(process.memory), theme.muted),
                Some(SortKey::Cpu) if cpu < 0.05 => ("0.0".into(), theme.faint),
                Some(SortKey::Cpu) => (format!("{cpu:.1}"), theme.level(cpu)),
            };
            let style = if selected { selection(&theme) } else { color.into() };
            let mut line = Line::styled(text, style);
            if key.is_some_and(is_number) {
                line = line.right_aligned();
            }
            line.render(cell, buf);
        }
    }
}

fn is_number(key: SortKey) -> bool {
    !matches!(key, SortKey::Name | SortKey::User)
}

fn draw_details(app: &App, area: Rect, buf: &mut Buffer) {
    let theme = &app.theme;
    let Some(process) = app.selected_process() else { return };
    let field = |label: &str, value: String| {
        [
            Span::styled(format!("{label} "), theme.faint),
            Span::styled(format!("{value}  "), theme.ink),
        ]
    };
    let parent = process.parent.map_or("-".into(), |pid| pid.to_string());
    let state = [
        field("Status", process.status.clone()),
        field("Parent", parent),
        field("Running", format::duration(process.run_time)),
    ];
    let usage = [
        field("CPU", format!("{:.1}%", app.process_cpu(process))),
        field("Memory", format::bytes(process.memory)),
        field("Disk", format::rate(process.io)),
    ];
    let title = format!("{} ({})", process.name, process.pid);
    Paragraph::new(vec![
        Line::styled(title, Style::new().fg(theme.accent).bold()),
        Line::from_iter(state.into_iter().flatten()),
        Line::from_iter(usage.into_iter().flatten()),
        Line::from_iter(field("Command", process.command.clone())),
        Line::styled("─".repeat(area.width as usize), theme.line),
    ])
    .render(area, buf);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend, crossterm::event::KeyCode};

    use super::*;
    use crate::{
        metrics::Snapshot,
        testing::{app, key, press, process, snapshot},
    };

    fn render(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn shows_every_panel() {
        let screen = render(&mut app(), 140, 45);
        for text in [
            "◆ ZTOP",
            "castle",
            "up 1d 01:01:01",
            "1000 ms",
            "◆ CPU",
            "Zerbaib CPU",
            "4.2 GHz",
            "61°C",
            "C3",
            "1.50  1.25  1.00",
            "◆ MEMORY",
            "8.0 GiB",
            "Swap",
            "95.0 GiB / 100.0 GiB",
            "R 2.0 KiB/s",
            "◆ NETWORK",
            "‹ eth0 ›",
            "3.0 MiB/s",
            "192.0.2.10",
            "◆ PROCESSES",
            "CPU%▼",
            "firefox",
            "/usr/bin/firefox",
            "50.0",
            "? help",
        ] {
            assert!(screen.contains(text), "missing {text:?} in\n{screen}");
        }
    }

    #[test]
    fn hidden_panels_leave_their_space() {
        let mut a = app();
        press(&mut a, "23");
        let screen = render(&mut a, 140, 45);
        assert!(!screen.contains("MEMORY") && !screen.contains("NETWORK"));
        assert_eq!(a.hits.rows.width, 140 - 4);

        press(&mut a, "4");
        assert_eq!(arrange(&a, Rect::new(0, 0, 140, 40)), [(Panel::Cpu, Rect::new(0, 0, 140, 40))]);
        press(&mut a, "123");
        let areas = arrange(&a, Rect::new(0, 0, 140, 40));
        assert_eq!(areas[0], (Panel::Mem, Rect::new(0, 0, 140, 20)));
        assert_eq!(areas.len(), 2);
    }

    #[test]
    fn narrow_terminals_stack_the_panels() {
        let screen = render(&mut app(), 70, 50);
        for text in ["CPU", "MEMORY", "NETWORK", "PROCESSES"] {
            assert!(screen.contains(text), "missing {text:?}");
        }
        // The process list always survives on short terminals.
        let screen = render(&mut app(), 60, 16);
        assert!(screen.contains("firefox") && !screen.contains("NETWORK"));
        assert!(render(&mut app(), 40, 10).contains("too small"));
    }

    #[test]
    fn never_panics_whatever_the_size() {
        let mut a = app();
        a.details = true;
        for mode in ["", "?", "s", "k"] {
            press(&mut a, mode);
            for (width, height) in [(1, 1), (50, 16), (99, 17), (100, 16), (300, 20), (51, 90)] {
                render(&mut a, width, height);
            }
            a.mode = Mode::Normal;
        }
    }

    #[test]
    fn empty_snapshots_are_supported() {
        let mut a = app();
        a.details = true;
        a.update(Snapshot::default());
        let screen = render(&mut a, 140, 45);
        assert!(screen.contains("No interface") && screen.contains("0/0"));
    }

    #[test]
    fn shows_popups() {
        let mut a = app();
        press(&mut a, "?");
        assert!(render(&mut a, 120, 40).contains("Toggle the process tree"));
        press(&mut a, "xs");
        assert!(render(&mut a, 120, 40).contains("SIGUSR2"));
        key(&mut a, KeyCode::Enter);
        let screen = render(&mut a, 120, 40);
        assert!(screen.contains("Send SIGTERM to") && screen.contains("firefox (30)"));
    }

    #[test]
    fn footer_reflects_the_state() {
        let mut a = app();
        press(&mut a, "/fire");
        let screen = render(&mut a, 120, 40);
        assert!(screen.contains("Filter: fire█") && screen.contains("1/1"));
        key(&mut a, KeyCode::Enter);
        press(&mut a, " r");
        a.message = Some("SIGTERM sent".into());
        let screen = render(&mut a, 120, 40);
        assert!(screen.contains("SIGTERM sent") && screen.contains("paused"));
        assert!(screen.contains("CPU%▲") && screen.contains("/fire"));
    }

    #[test]
    fn shows_process_details() {
        let mut a = app();
        key(&mut a, KeyCode::Enter);
        let screen = render(&mut a, 140, 45);
        for text in ["firefox (30)", "Status Runnable", "Parent 20", "Memory 2.0 GiB"] {
            assert!(screen.contains(text), "missing {text:?}");
        }
    }

    #[test]
    fn scrolls_to_the_selection() {
        let mut a = app();
        let mut many = snapshot();
        many.processes = (1..=200).map(|pid| process(pid, None, "worker", 0.0, 0)).collect();
        many.processes[0].io = 4096.0;
        a.update(many);
        assert!(render(&mut a, 140, 45).contains("4.0 KiB/s"));
        assert_eq!(a.offset, 0);
        key(&mut a, KeyCode::End);
        render(&mut a, 140, 45);
        assert_eq!(a.offset, 200 - a.hits.rows.height as usize);
        key(&mut a, KeyCode::Home);
        render(&mut a, 140, 45);
        assert_eq!(a.offset, 0);
    }
}
