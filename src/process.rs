//! Process sorting, filtering and tree building.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub command: String,
    pub user: String,
    pub status: String,
    /// CPU usage in percent of a single core.
    pub cpu: f64,
    pub memory: u64,
    /// Disk throughput (read and written) in bytes per second.
    pub io: f64,
    pub start_time: u64,
    pub run_time: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    Pid,
    Name,
    User,
    Io,
    Mem,
    Cpu,
}

impl SortKey {
    pub const ALL: [Self; 6] = [Self::Pid, Self::Name, Self::User, Self::Io, Self::Mem, Self::Cpu];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Name => "NAME",
            Self::User => "USER",
            Self::Io => "DISK",
            Self::Mem => "MEM",
            Self::Cpu => "CPU%",
        }
    }

    /// Returns the key `offset` columns further, wrapping around.
    pub fn shifted(self, offset: isize) -> Self {
        let len = Self::ALL.len() as isize;
        Self::ALL[(self as isize + offset).rem_euclid(len) as usize]
    }

    /// Natural order: text and PIDs ascending, usage with the highest first.
    fn compare(self, a: &ProcessInfo, b: &ProcessInfo) -> Ordering {
        match self {
            Self::Pid => Ordering::Equal,
            Self::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            Self::User => a.user.cmp(&b.user),
            Self::Io => b.io.total_cmp(&a.io),
            Self::Mem => b.memory.cmp(&a.memory),
            Self::Cpu => b.cpu.total_cmp(&a.cpu),
        }
        .then(a.pid.cmp(&b.pid))
    }
}

/// A visible line of the process list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Index in the process slice the rows were built from.
    pub index: usize,
    /// Tree branches to draw before the name.
    pub prefix: String,
}

#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    pub sort: SortKey,
    pub reverse: bool,
    pub tree: bool,
    pub filter: &'a str,
}

/// Builds the ordered list of visible rows.
pub fn rows(processes: &[ProcessInfo], view: View) -> Vec<Row> {
    let mut order: Vec<usize> = (0..processes.len()).collect();
    order.sort_by(|&a, &b| {
        let ordering = view.sort.compare(&processes[a], &processes[b]);
        if view.reverse { ordering.reverse() } else { ordering }
    });

    let needle = view.filter.to_lowercase();
    let matches = |p: &ProcessInfo| {
        needle.is_empty()
            || p.name.to_lowercase().contains(&needle)
            || p.command.to_lowercase().contains(&needle)
            || p.user.to_lowercase().contains(&needle)
            || p.pid.to_string().contains(&needle)
    };

    if view.tree {
        tree_rows(processes, &order, matches)
    } else {
        order
            .into_iter()
            .filter(|&i| matches(&processes[i]))
            .map(|index| Row { index, prefix: String::new() })
            .collect()
    }
}

fn tree_rows(
    processes: &[ProcessInfo],
    order: &[usize],
    matches: impl Fn(&ProcessInfo) -> bool,
) -> Vec<Row> {
    let by_pid: HashMap<u32, usize> =
        processes.iter().enumerate().map(|(i, p)| (p.pid, i)).collect();
    let parent = |i: usize| processes[i].parent.and_then(|pid| by_pid.get(&pid).copied());

    // Keep the ancestors of every match so that branches stay connected.
    let mut kept = HashSet::new();
    for &index in order.iter().filter(|&&i| matches(&processes[i])) {
        let mut current = Some(index);
        while let Some(i) = current.filter(|&i| kept.insert(i)) {
            current = parent(i);
        }
    }

    let mut roots = Vec::new();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    for &index in order.iter().filter(|i| kept.contains(i)) {
        match parent(index) {
            Some(p) => children.entry(p).or_default().push(index),
            None => roots.push(index),
        }
    }

    let mut rows = Vec::with_capacity(kept.len());
    // Explicit stack: process trees can be deep enough to overflow recursion.
    let mut stack: Vec<(usize, String, String)> =
        roots.into_iter().rev().map(|i| (i, String::new(), String::new())).collect();
    while let Some((index, prefix, indent)) = stack.pop() {
        rows.push(Row { index, prefix });
        let siblings = children.remove(&index).unwrap_or_default();
        for (position, &child) in siblings.iter().rev().enumerate() {
            let (branch, below) =
                if position == 0 { ("└─ ", "   ") } else { ("├─ ", "│  ") };
            stack.push((child, format!("{indent}{branch}"), format!("{indent}{below}")));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::process;

    fn view(sort: SortKey) -> View<'static> {
        View { sort, reverse: false, tree: false, filter: "" }
    }

    fn pids(processes: &[ProcessInfo], view: View) -> Vec<u32> {
        rows(processes, view).iter().map(|r| processes[r.index].pid).collect()
    }

    fn sample() -> Vec<ProcessInfo> {
        vec![
            ProcessInfo { user: "root".into(), io: 5.0, ..process(1, None, "init", 1.0, 30) },
            ProcessInfo { user: "zed".into(), io: 9.0, ..process(2, Some(1), "Bash", 5.0, 10) },
            ProcessInfo { user: "amy".into(), io: 1.0, ..process(3, Some(2), "vim", 3.0, 20) },
            ProcessInfo { user: "bob".into(), io: 0.0, ..process(4, Some(1), "cron", 0.0, 5) },
        ]
    }

    #[test]
    fn sorts_by_every_key() {
        let list = sample();
        assert_eq!(pids(&list, view(SortKey::Pid)), [1, 2, 3, 4]);
        assert_eq!(pids(&list, view(SortKey::Name)), [2, 4, 1, 3]);
        assert_eq!(pids(&list, view(SortKey::User)), [3, 4, 1, 2]);
        assert_eq!(pids(&list, view(SortKey::Io)), [2, 1, 3, 4]);
        assert_eq!(pids(&list, view(SortKey::Mem)), [1, 3, 2, 4]);
        assert_eq!(pids(&list, view(SortKey::Cpu)), [2, 3, 1, 4]);
        let reversed = View { reverse: true, ..view(SortKey::Cpu) };
        assert_eq!(pids(&list, reversed), [4, 1, 3, 2]);
    }

    #[test]
    fn filters_on_name_user_command_and_pid() {
        let mut list = sample();
        list[3].command = "/usr/sbin/cron -f".into();
        let filtered = |filter| pids(&list, View { filter, ..view(SortKey::Pid) });
        assert_eq!(filtered("BASH"), [2]);
        assert_eq!(filtered("amy"), [3]);
        assert_eq!(filtered("sbin"), [4]);
        assert_eq!(filtered("1"), [1]);
        assert!(filtered("nothing").is_empty());
    }

    #[test]
    fn builds_a_tree() {
        let list = sample();
        let tree = View { tree: true, ..view(SortKey::Pid) };
        let lines: Vec<String> = rows(&list, tree)
            .iter()
            .map(|r| format!("{}{}", r.prefix, list[r.index].name))
            .collect();
        assert_eq!(lines, ["init", "├─ Bash", "│  └─ vim", "└─ cron"]);
    }

    #[test]
    fn filtered_tree_keeps_ancestors() {
        let list = sample();
        let tree = View { tree: true, filter: "vim", ..view(SortKey::Pid) };
        assert_eq!(pids(&list, tree), [1, 2, 3]);
    }

    #[test]
    fn processes_with_an_unknown_parent_are_roots() {
        let list = [process(7, Some(99), "orphan", 0.0, 0)];
        let tree = View { tree: true, ..view(SortKey::Pid) };
        assert_eq!(pids(&list, tree), [7]);
    }

    #[test]
    fn sort_keys_wrap_around() {
        assert_eq!(SortKey::Cpu.shifted(1), SortKey::Pid);
        assert_eq!(SortKey::Pid.shifted(-1), SortKey::Cpu);
        assert!(SortKey::ALL.iter().all(|k| !k.label().is_empty()));
    }
}
