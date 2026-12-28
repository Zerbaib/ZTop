//! System metrics collection.

use std::{collections::HashSet, thread, time::Instant};

use sysinfo::{
    Components, CpuRefreshKind, Disks, MINIMUM_CPU_UPDATE_INTERVAL, Networks, Pid,
    ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind, Users,
};

use crate::process::ProcessInfo;

/// Everything displayed for a single tick.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub host: String,
    pub kernel: String,
    pub uptime: u64,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub networks: Vec<NetworkInfo>,
    pub processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct CpuInfo {
    pub brand: String,
    pub usage: f64,
    pub cores: Vec<f64>,
    pub frequency_mhz: u64,
    pub temperature: Option<f64>,
    pub load: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct MemoryInfo {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DiskInfo {
    pub device: String,
    pub mount: String,
    pub total: u64,
    pub used: u64,
    pub read_rate: f64,
    pub write_rate: f64,
}

#[derive(Debug, Clone, Default)]
pub struct NetworkInfo {
    pub name: String,
    pub address: String,
    pub down_rate: f64,
    pub up_rate: f64,
    pub down_total: u64,
    pub up_total: u64,
}

/// Identifies a process even if its PID gets reused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub pid: u32,
    pub start_time: u64,
    pub name: String,
}

/// Where the application gets its data from.
pub trait Source {
    fn sample(&mut self) -> Snapshot;
    fn signal(&mut self, target: &Target, signal: Signal) -> Result<(), String>;
}

/// Live metrics of the local machine.
pub struct Collector {
    system: System,
    disks: Disks,
    networks: Networks,
    components: Components,
    users: Users,
    last: Instant,
}

impl Collector {
    pub fn new() -> Result<Self, sysinfo::Error> {
        let mut collector = Self {
            system: System::new()?,
            disks: Disks::new_with_refreshed_list()?,
            networks: Networks::new_with_refreshed_list()?,
            components: Components::new_with_refreshed_list()?,
            users: Users::new_with_refreshed_list()?,
            last: Instant::now(),
        };
        // CPU usage is computed between two refreshes.
        collector.refresh();
        thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
        Ok(collector)
    }

    /// Refreshes everything and returns the seconds elapsed since last time.
    fn refresh(&mut self) -> f64 {
        self.system.refresh_cpu_specifics(CpuRefreshKind::everything());
        self.system.refresh_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );
        self.disks.refresh(true);
        self.networks.refresh(true);
        self.components.refresh(true);
        let elapsed = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = Instant::now();
        elapsed
    }

    fn cpu(&self) -> CpuInfo {
        let cpus = self.system.cpus();
        let load = System::load_average().map(|l| [l.one, l.five, l.fifteen]);
        CpuInfo {
            brand: cpus.first().map(|c| c.brand().trim().to_owned()).unwrap_or_default(),
            usage: self.system.global_cpu_usage() as f64,
            cores: cpus.iter().map(|c| c.usage() as f64).collect(),
            frequency_mhz: cpus.iter().map(|c| c.frequency()).max().unwrap_or(0),
            temperature: cpu_temperature(
                self.components.iter().filter_map(|c| Some((c.label(), c.temperature()? as f64))),
            ),
            load: load.unwrap_or_default(),
        }
    }

    fn disks(&self, elapsed: f64) -> Vec<DiskInfo> {
        let disks = self.disks.iter().map(|disk| {
            let usage = disk.usage();
            DiskInfo {
                device: disk.name().to_string_lossy().into_owned(),
                mount: disk.mount_point().to_string_lossy().into_owned(),
                total: disk.total_space(),
                used: disk.total_space().saturating_sub(disk.available_space()),
                read_rate: usage.read_bytes as f64 / elapsed,
                write_rate: usage.written_bytes as f64 / elapsed,
            }
        });
        unique_disks(disks.collect())
    }

    fn networks(&self, elapsed: f64) -> Vec<NetworkInfo> {
        let mut networks: Vec<_> = self
            .networks
            .iter()
            .map(|(name, data)| {
                let addresses = data.ip_networks();
                let address = addresses.iter().find(|n| n.addr.is_ipv4()).or(addresses.first());
                NetworkInfo {
                    name: name.to_string_lossy().into_owned(),
                    address: address.map(|n| n.addr.to_string()).unwrap_or_default(),
                    down_rate: data.received() as f64 / elapsed,
                    up_rate: data.transmitted() as f64 / elapsed,
                    down_total: data.total_received(),
                    up_total: data.total_transmitted(),
                }
            })
            .collect();
        networks.sort_by(|a, b| a.name.cmp(&b.name));
        networks
    }

    fn processes(&self, elapsed: f64) -> Vec<ProcessInfo> {
        let user_name = |uid| {
            let user = self.users.get_user_by_id(uid);
            user.map_or_else(|| uid.to_string(), |u| u.name().to_owned())
        };
        self.system
            .processes()
            .values()
            .map(|p| {
                let io = p.disk_usage();
                let command: Vec<_> = p.cmd().iter().map(|s| s.to_string_lossy()).collect();
                ProcessInfo {
                    pid: p.pid().as_u32(),
                    parent: p.parent().map(Pid::as_u32),
                    name: p.name().to_string_lossy().into_owned(),
                    command: command.join(" "),
                    user: p.user_id().map(user_name).unwrap_or_default(),
                    status: p.status().to_string(),
                    cpu: p.cpu_usage() as f64,
                    memory: p.memory(),
                    io: (io.read_bytes + io.written_bytes) as f64 / elapsed,
                    start_time: p.start_time(),
                    run_time: p.run_time(),
                }
            })
            .collect()
    }
}

impl Source for Collector {
    fn sample(&mut self) -> Snapshot {
        let elapsed = self.refresh();
        let memory = MemoryInfo {
            total: self.system.total_memory(),
            used: self.system.used_memory(),
            available: self.system.available_memory(),
            swap_total: self.system.total_swap(),
            swap_used: self.system.used_swap(),
        };
        Snapshot {
            host: System::host_name().unwrap_or_default(),
            kernel: System::kernel_version().unwrap_or_default(),
            uptime: System::uptime().unwrap_or_default(),
            cpu: self.cpu(),
            memory,
            disks: self.disks(elapsed),
            networks: self.networks(elapsed),
            processes: self.processes(elapsed),
        }
    }

    fn signal(&mut self, target: &Target, signal: Signal) -> Result<(), String> {
        let pid = Pid::from_u32(target.pid);
        // A throwaway view, so that the CPU deltas of the main one are kept.
        let mut system = System::new().map_err(|e| e.to_string())?;
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        // The PID may have been reused while the confirmation was open.
        let process = system
            .process(pid)
            .filter(|p| p.start_time() == target.start_time)
            .ok_or("process no longer exists")?;
        match process.kill_with(signal) {
            Some(true) => Ok(()),
            Some(false) => Err("permission denied or process gone".into()),
            None => Err("signal not supported on this platform".into()),
        }
    }
}

/// Picks the most relevant CPU sensor among `(label, celsius)` pairs.
fn cpu_temperature<'a>(sensors: impl Iterator<Item = (&'a str, f64)>) -> Option<f64> {
    const LABELS: [&str; 7] =
        ["k10temp tctl", "zenpower", "package id", "coretemp", "k10temp", "cpu", "acpitz"];
    sensors
        .filter_map(|(label, value)| {
            let label = label.to_lowercase();
            Some((LABELS.iter().position(|l| label.contains(l))?, value))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, value)| value)
}

/// Hides pseudo file systems, loop devices and repeated mounts of a device.
fn unique_disks(mut disks: Vec<DiskInfo>) -> Vec<DiskInfo> {
    disks.sort_by(|a, b| a.mount.len().cmp(&b.mount.len()).then(a.mount.cmp(&b.mount)));
    let mut seen = HashSet::new();
    disks.retain(|d| {
        d.total > 0 && !d.device.starts_with("/dev/loop") && seen.insert(d.device.clone())
    });
    disks
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn collects_live_metrics() {
        let mut collector = Collector::new().unwrap();
        let snapshot = collector.sample();
        assert!(!snapshot.cpu.cores.is_empty());
        assert!(snapshot.memory.total >= snapshot.memory.used);
        assert!(snapshot.memory.used > 0);
        let own = snapshot.processes.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(own.memory > 0);
        assert!(!own.user.is_empty());
    }

    #[test]
    fn signals_only_the_expected_process() {
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let mut collector = Collector::new().unwrap();
        let processes = collector.sample().processes;
        let info = processes.iter().find(|p| p.pid == child.id()).unwrap();
        let target = Target { pid: info.pid, start_time: info.start_time, name: info.name.clone() };

        let reused = Target { start_time: target.start_time + 1, ..target.clone() };
        assert!(collector.signal(&reused, Signal::Kill).is_err());
        assert!(child.try_wait().unwrap().is_none());

        assert_eq!(collector.signal(&target, Signal::Kill), Ok(()));
        assert!(!child.wait().unwrap().success());
        assert!(collector.signal(&target, Signal::Kill).is_err());
    }

    #[test]
    fn prefers_the_package_sensor() {
        let sensors = [("nvme Composite", 40.0), ("acpitz temp1", 50.0), ("k10temp Tctl", 60.0)];
        assert_eq!(cpu_temperature(sensors.into_iter()), Some(60.0));
        assert_eq!(cpu_temperature(sensors.into_iter().take(1)), None);
    }

    #[test]
    fn hides_duplicate_and_virtual_disks() {
        let disk = |device: &str, mount: &str, total| DiskInfo {
            device: device.into(),
            mount: mount.into(),
            total,
            ..DiskInfo::default()
        };
        let disks = unique_disks(vec![
            disk("/dev/sda1", "/var/lib/data", 10),
            disk("/dev/sda1", "/", 10),
            disk("/dev/loop3", "/snap/core", 10),
            disk("overlay", "/merged", 0),
            disk("/dev/sdb1", "/home", 10),
        ]);
        let mounts: Vec<_> = disks.iter().map(|d| d.mount.as_str()).collect();
        assert_eq!(mounts, ["/", "/home"]);
    }
}
