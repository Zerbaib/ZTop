//! Braille graph and meter widgets.

use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};

use crate::{history::History, theme::Theme};

/// Braille dots of the left and right columns, from bottom to top.
const DOTS: [[u32; 4]; 2] = [[0x40, 0x04, 0x02, 0x01], [0x80, 0x20, 0x10, 0x08]];

/// Scrolling area graph, the latest sample being on the right.
pub struct Graph<'a> {
    pub history: &'a History,
    pub max: f64,
    /// Draws from the top down, to mirror another graph.
    pub inverted: bool,
    pub theme: &'a Theme,
}

impl Widget for Graph<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let dots = area.height as usize * 4;
        let level = |age: usize| -> usize {
            let value = self.history.back(age).unwrap_or(0.0);
            let ratio = if self.max > 0.0 { (value / self.max).clamp(0.0, 1.0) } else { 0.0 };
            let level = (ratio * dots as f64).round() as usize;
            // Keep a baseline so that an idle graph remains visible.
            if self.history.back(age).is_some() { level.max(1) } else { 0 }
        };
        for column in 0..area.width {
            let age = (area.width - 1 - column) as usize * 2;
            let levels = [level(age + 1), level(age)];
            for row in 0..area.height {
                // Distance in cells from the baseline of the graph.
                let depth = if self.inverted { row } else { area.height - 1 - row } as usize;
                let mut pattern = 0;
                for (side, &level) in levels.iter().enumerate() {
                    let filled = level.saturating_sub(depth * 4).min(4);
                    for dot in 0..filled {
                        pattern |= DOTS[side][if self.inverted { 3 - dot } else { dot }];
                    }
                }
                if pattern != 0 {
                    let position = (depth + 1) as f64 / area.height as f64;
                    let symbol = char::from_u32(0x2800 + pattern).unwrap_or(' ');
                    buf[(area.x + column, area.y + row)]
                        .set_char(symbol)
                        .set_fg(self.theme.gradient(position));
                }
            }
        }
    }
}

/// Single line usage bar.
pub struct Meter<'a> {
    pub percent: f64,
    /// Fixed fill color; defaults to the theme gradient.
    pub color: Option<Color>,
    pub theme: &'a Theme,
}

impl Widget for Meter<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let ratio = self.percent.clamp(0.0, 100.0) / 100.0;
        let filled = (ratio * area.width as f64).round() as u16;
        for column in 0..area.width {
            let color = if column < filled {
                let position = column as f64 / area.width as f64;
                self.color.unwrap_or_else(|| self.theme.gradient(position))
            } else {
                self.theme.surface
            };
            buf[(area.x + column, area.y)].set_char('■').set_fg(color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeName;

    fn draw(values: &[f64], max: f64, inverted: bool, area: Rect) -> Vec<String> {
        let theme = Theme::new(ThemeName::Dark, false);
        let mut history = History::default();
        values.iter().for_each(|v| history.push(*v));
        let mut buf = Buffer::empty(area);
        Graph { history: &history, max, inverted, theme: &theme }.render(area, &mut buf);
        (0..area.height).map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect()).collect()
    }

    #[test]
    fn graph_fills_from_the_baseline() {
        let area = Rect::new(0, 0, 2, 2);
        assert_eq!(draw(&[100.0, 50.0], 100.0, false, area), [" ⡇", " ⣿"]);
        assert_eq!(draw(&[100.0, 50.0], 100.0, true, area), [" ⣿", " ⡇"]);
    }

    #[test]
    fn idle_graph_keeps_a_baseline() {
        assert_eq!(draw(&[0.0, 0.0], 0.0, false, Rect::new(0, 0, 1, 1)), ["⣀"]);
        assert_eq!(draw(&[0.0, 0.0], 0.0, true, Rect::new(0, 0, 1, 1)), ["⠉"]);
    }

    #[test]
    fn meter_fills_proportionally() {
        let theme = Theme::new(ThemeName::Dark, false);
        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        Meter { percent: 50.0, color: Some(theme.ok), theme: &theme }.render(area, &mut buf);
        let colors: Vec<_> = (0..4).map(|x| buf[(x, 0)].fg).collect();
        assert_eq!(colors, [theme.ok, theme.ok, theme.surface, theme.surface]);

        Meter { percent: 200.0, color: None, theme: &theme }.render(area, &mut buf);
        assert_eq!(buf[(0, 0)].fg, theme.ramp[0]);
        Meter { percent: 1.0, color: None, theme: &theme }.render(Rect::ZERO, &mut buf);
    }
}
