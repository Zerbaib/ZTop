//! ZTop: a btop-style system monitor in the Zerbaib theme.

pub mod app;
pub mod config;
pub mod format;
pub mod history;
pub mod metrics;
pub mod process;
pub mod runner;
pub mod theme;
pub mod ui;
pub mod widgets;

#[cfg(test)]
mod testing;
