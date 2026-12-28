//! Shared fixtures for the unit tests.

use ratatui::crossterm::event::{Event, KeyCode};

use crate::{
    app::App,
    config::Config,
    metrics::{CpuInfo, DiskInfo, MemoryInfo, NetworkInfo, Snapshot},
    process::ProcessInfo,
};

pub const GIB: u64 = 1 << 30;

pub fn process(pid: u32, parent: Option<u32>, name: &str, cpu: f64, memory: u64) -> ProcessInfo {
    ProcessInfo { pid, parent, name: name.into(), cpu, memory, ..ProcessInfo::default() }
}

pub fn snapshot() -> Snapshot {
    let mut firefox = process(30, Some(20), "firefox", 200.0, 2 * GIB);
    firefox.command = "/usr/bin/firefox --new-window".into();
    firefox.user = "zerbaib".into();
    firefox.status = "Runnable".into();
    Snapshot {
        host: "castle".into(),
        kernel: "7.0.0".into(),
        uptime: 90_061,
        cpu: CpuInfo {
            brand: "Zerbaib CPU".into(),
            usage: 42.0,
            cores: vec![10.0, 50.0, 75.0, 95.0],
            frequency_mhz: 4200,
            temperature: Some(61.0),
            load: [1.5, 1.25, 1.0],
        },
        memory: MemoryInfo {
            total: 16 * GIB,
            used: 8 * GIB,
            available: 8 * GIB,
            swap_total: 4 * GIB,
            swap_used: GIB,
        },
        disks: vec![DiskInfo {
            device: "/dev/nvme0n1p2".into(),
            mount: "/".into(),
            total: 100 * GIB,
            used: 95 * GIB,
            read_rate: 2048.0,
            write_rate: 0.0,
        }],
        networks: vec![
            NetworkInfo {
                name: "eth0".into(),
                address: "192.0.2.10".into(),
                down_rate: 3.0 * 1024.0 * 1024.0,
                up_rate: 1024.0,
                down_total: 5 * GIB,
                up_total: GIB,
            },
            NetworkInfo { name: "lo".into(), down_total: 100 * GIB, ..NetworkInfo::default() },
        ],
        processes: vec![
            process(1, None, "systemd", 0.0, 1024),
            process(20, Some(1), "bash", 4.0, 2048),
            firefox,
        ],
    }
}

pub fn app() -> App {
    let mut app = App::new(Config::default());
    app.update(snapshot());
    app
}

pub fn key(app: &mut App, code: KeyCode) {
    app.handle(Event::Key(code.into()));
}

/// Types every character of `keys`.
pub fn press(app: &mut App, keys: &str) {
    keys.chars().for_each(|c| key(app, KeyCode::Char(c)));
}
