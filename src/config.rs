//! Command line arguments and TOML configuration.

use std::{env, fs, io, path::PathBuf};

use clap::Parser;
use serde::{Deserialize, Serialize};

use crate::{process::SortKey, theme::ThemeName};

pub const MIN_INTERVAL_MS: u64 = 250;
pub const MAX_INTERVAL_MS: u64 = 60_000;

#[derive(Debug, Default, Parser)]
#[command(version, about)]
pub struct Args {
    /// Configuration file [default: ~/.config/ztop/config.toml]
    #[arg(short, long)]
    pub config: Option<PathBuf>,
    /// Theme variant
    #[arg(short, long)]
    pub theme: Option<ThemeName>,
    /// Refresh interval in milliseconds
    #[arg(short, long, value_name = "MS")]
    pub interval: Option<u64>,
    /// Print the default configuration and exit
    #[arg(long)]
    pub print_config: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Cpu,
    Mem,
    Net,
    Proc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Theme variant: "dark" or "light".
    pub theme: ThemeName,
    /// Keep the terminal background instead of the theme one.
    pub transparent: bool,
    /// Refresh interval in milliseconds.
    pub interval_ms: u64,
    /// Visible panels: "cpu", "mem", "net", "proc".
    pub panels: Vec<Panel>,
    /// Process sort column: "pid", "name", "user", "io", "mem", "cpu".
    pub sort: SortKey,
    /// Reverse the sort order.
    pub reverse: bool,
    /// Show processes as a tree.
    pub tree: bool,
    /// Report process CPU usage relative to one core instead of the whole CPU.
    pub per_core: bool,
    /// Network interface to show first; empty picks the busiest one.
    pub interface: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemeName::Dark,
            transparent: false,
            interval_ms: 1000,
            panels: vec![Panel::Cpu, Panel::Mem, Panel::Net, Panel::Proc],
            sort: SortKey::Cpu,
            reverse: false,
            tree: false,
            per_core: false,
            interface: String::new(),
        }
    }
}

impl Config {
    /// Loads the configuration file, then applies the command line overrides.
    ///
    /// A missing file is only an error when it was explicitly requested.
    pub fn load(args: &Args) -> Result<Self, String> {
        let mut config = match args.config.clone().or_else(default_path) {
            Some(path) => match fs::read_to_string(&path) {
                Ok(text) => {
                    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound && args.config.is_none() => {
                    Self::default()
                }
                Err(e) => return Err(format!("{}: {e}", path.display())),
            },
            None => Self::default(),
        };
        config.theme = args.theme.unwrap_or(config.theme);
        config.interval_ms =
            args.interval.unwrap_or(config.interval_ms).clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);
        Ok(config)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("the configuration is always serializable")
    }
}

fn default_path() -> Option<PathBuf> {
    config_path(env::var_os("XDG_CONFIG_HOME").map(Into::into), env::home_dir())
}

fn config_path(xdg: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    // The XDG specification requires relative paths to be ignored.
    let base = xdg.filter(|p| p.is_absolute()).or_else(|| Some(home?.join(".config")))?;
    Some(base.join("ztop/config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str, args: Args) -> Result<Config, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, text).unwrap();
        Config::load(&Args { config: Some(path), ..args })
    }

    #[test]
    fn default_config_round_trips() {
        let config = Config::default();
        assert_eq!(load(&config.to_toml(), Args::default()).unwrap(), config);
    }

    #[test]
    fn file_values_and_overrides_are_applied() {
        let config = load(
            "theme = 'light'\npanels = ['cpu']\nsort = 'mem'\ninterval_ms = 5",
            Args::default(),
        )
        .unwrap();
        assert_eq!(config.theme, ThemeName::Light);
        assert_eq!(config.panels, [Panel::Cpu]);
        assert_eq!(config.sort, SortKey::Mem);
        assert_eq!(config.interval_ms, MIN_INTERVAL_MS);

        let args =
            Args { theme: Some(ThemeName::Dark), interval: Some(u64::MAX), ..Args::default() };
        let config = load("theme = 'light'", args).unwrap();
        assert_eq!(config.theme, ThemeName::Dark);
        assert_eq!(config.interval_ms, MAX_INTERVAL_MS);
    }

    #[test]
    fn invalid_files_are_reported() {
        assert!(load("colour = 1", Args::default()).unwrap_err().contains("colour"));
        let args = Args { config: Some("/nonexistent/ztop.toml".into()), ..Args::default() };
        assert!(Config::load(&args).unwrap_err().contains("/nonexistent/ztop.toml"));
    }

    #[test]
    fn resolves_the_default_path() {
        let home = Some(PathBuf::from("/home/z"));
        let expected = Some(PathBuf::from("/home/z/.config/ztop/config.toml"));
        assert_eq!(config_path(None, home.clone()), expected);
        assert_eq!(config_path(Some("relative".into()), home), expected);
        assert_eq!(config_path(Some("/x".into()), None), Some("/x/ztop/config.toml".into()));
        assert_eq!(config_path(None, None), None);
    }
}
