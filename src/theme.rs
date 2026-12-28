//! The Zerbaib palette, taken from the zerbaib.github.io design tokens.

use ratatui::style::Color;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum ThemeName {
    Dark,
    Light,
}

impl ThemeName {
    pub fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub line: Color,
    pub ink: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub ok: Color,
    pub warn: Color,
    pub critical: Color,
    /// Low, middle and high stops of the graph gradient.
    pub ramp: [Color; 3],
}

const fn hex(value: u32) -> Color {
    Color::Rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

impl Theme {
    pub fn new(name: ThemeName, transparent: bool) -> Self {
        let mut theme = match name {
            ThemeName::Dark => Self {
                bg: hex(0x0a1322),
                surface: hex(0x142440),
                line: hex(0x33495f),
                ink: hex(0xeef4f9),
                muted: hex(0x9aabbf),
                faint: hex(0x6c7f96),
                accent: hex(0x9bdbf5),
                on_accent: hex(0x0a1322),
                ok: hex(0x57c99a),
                warn: hex(0xf2c46d),
                critical: hex(0xf0787f),
                ramp: [hex(0x5fb3d9), hex(0x9bdbf5), hex(0xc4ebfa)],
            },
            ThemeName::Light => Self {
                bg: hex(0xf7f9fc),
                surface: hex(0xe3edf5),
                line: hex(0xb9cedb),
                ink: hex(0x0e1b2c),
                muted: hex(0x4d5f74),
                faint: hex(0x7a8a9c),
                accent: hex(0x2e7fa6),
                on_accent: hex(0xffffff),
                ok: hex(0x1f8a5f),
                warn: hex(0xa86a00),
                critical: hex(0xc0392b),
                ramp: [hex(0x5fb3d9), hex(0x2e7fa6), hex(0x1f6487)],
            },
        };
        if transparent {
            theme.bg = Color::Reset;
        }
        theme
    }

    /// Color of the graph gradient at `position`, between 0 and 1.
    pub fn gradient(&self, position: f64) -> Color {
        let scaled = position.clamp(0.0, 1.0) * 2.0;
        if scaled < 1.0 {
            mix(self.ramp[0], self.ramp[1], scaled)
        } else {
            mix(self.ramp[1], self.ramp[2], scaled - 1.0)
        }
    }

    /// Status color of a usage percentage.
    pub fn level(&self, percent: f64) -> Color {
        self.threshold(percent, 70.0, 90.0)
    }

    /// Status color of a temperature in degrees Celsius.
    pub fn temperature(&self, celsius: f64) -> Color {
        self.threshold(celsius, 75.0, 90.0)
    }

    fn threshold(&self, value: f64, warn: f64, critical: f64) -> Color {
        if value >= critical {
            self.critical
        } else if value >= warn {
            self.warn
        } else {
            self.ok
        }
    }
}

fn mix(from: Color, to: Color, ratio: f64) -> Color {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (from, to) else {
        return from;
    };
    let channel = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * ratio).round() as u8;
    Color::Rgb(channel(r1, r2), channel(g1, g2), channel(b1, b2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_theme_uses_the_brand_colors() {
        let theme = Theme::new(ThemeName::Dark, false);
        assert_eq!(theme.bg, Color::Rgb(0x0a, 0x13, 0x22));
        assert_eq!(theme.accent, Color::Rgb(0x9b, 0xdb, 0xf5));
    }

    #[test]
    fn transparent_keeps_the_terminal_background() {
        assert_eq!(Theme::new(ThemeName::Light, true).bg, Color::Reset);
    }

    #[test]
    fn toggles_between_variants() {
        assert_eq!(ThemeName::Dark.toggled(), ThemeName::Light);
        assert_eq!(ThemeName::Light.toggled(), ThemeName::Dark);
    }

    #[test]
    fn gradient_hits_every_stop() {
        let theme = Theme::new(ThemeName::Dark, false);
        assert_eq!(theme.gradient(-1.0), theme.ramp[0]);
        assert_eq!(theme.gradient(0.5), theme.ramp[1]);
        assert_eq!(theme.gradient(2.0), theme.ramp[2]);
        assert_eq!(mix(Color::Reset, Color::Red, 0.5), Color::Reset);
    }

    #[test]
    fn levels_follow_thresholds() {
        let theme = Theme::new(ThemeName::Dark, false);
        assert_eq!(theme.level(10.0), theme.ok);
        assert_eq!(theme.level(70.0), theme.warn);
        assert_eq!(theme.level(95.0), theme.critical);
        assert_eq!(theme.temperature(74.0), theme.ok);
        assert_eq!(theme.temperature(80.0), theme.warn);
    }
}
