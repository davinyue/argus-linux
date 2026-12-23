use crate::sample::Row;
use std::collections::{HashMap, HashSet};

pub type Identity = (u32, u64);

#[derive(Default)]
pub struct View {
    pub apps: bool,
    pub expanded: HashSet<String>,
    pub hide_idle: bool,
    pub favorites: HashSet<Identity>,
    pub tree: bool,
    pub query: String,
    pub collapsed: HashSet<Identity>,
}

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub index: usize,
    pub depth: usize,
    pub branch: bool,
    pub members: usize,
}

impl View {
    pub fn entries(&self, rows: &[Row], sorted: Vec<usize>) -> Vec<Entry> {
        let query = self.query.trim().to_lowercase();
        if self.apps && query.is_empty() {
            let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
            let mut names = Vec::new();
            for i in sorted {
                let name = rows[i].name.as_str();
                let group = groups.entry(name).or_default();
                if group.is_empty() {
                    names.push(name);
                }
                group.push(i);
            }
            let mut result = Vec::new();
            for name in names {
                let group = &groups[name];
                result.push(Entry {
                    index: group[0],
                    depth: 0,
                    branch: group.len() > 1,
                    members: group.len(),
                });
                if self.expanded.contains(name) {
                    result.extend(group.iter().skip(1).map(|&index| Entry {
                        index,
                        depth: 1,
                        branch: false,
                        members: 1,
                    }));
                }
            }
            return result;
        }
        // Search all processes, including descendants of collapsed branches.
        if !self.tree || !query.is_empty() {
            return sorted
                .into_iter()
                .filter(|&i| {
                    query.is_empty()
                        || rows[i].name.to_lowercase().contains(&query)
                        || rows[i].executable.to_lowercase().contains(&query)
                        || rows[i].service.to_lowercase().contains(&query)
                        || rows[i].pid.to_string().contains(&query)
                })
                .map(|index| Entry {
                    index,
                    depth: 0,
                    branch: false,
                    members: 1,
                })
                .collect();
        }
        let by_pid: HashMap<_, _> = sorted.iter().map(|&i| (rows[i].pid as u64, i)).collect();
        let mut children = vec![vec![]; rows.len()];
        let mut roots = vec![];
        for &i in &sorted {
            let r = &rows[i];
            if let Some(parent) = r.parent.and_then(|pid| by_pid.get(&pid)).copied()
                && parent != i
                && rows[parent].start <= r.start
            {
                children[parent].push(i);
            } else {
                roots.push(i);
            }
        }
        let mut seen = vec![false; rows.len()];
        let mut result = Vec::new();
        // A procfs snapshot can span a reparenting or PID reuse. Visit each row once.
        for root in roots.into_iter().chain(sorted) {
            if seen[root] {
                continue;
            }
            let mut stack = vec![(root, 0, false)];
            while let Some((index, depth, hidden)) = stack.pop() {
                if std::mem::replace(&mut seen[index], true) {
                    continue;
                }
                let row = &rows[index];
                if !hidden {
                    result.push(Entry {
                        index,
                        depth,
                        branch: !children[index].is_empty(),
                        members: 1,
                    });
                }
                let hide = hidden || self.collapsed.contains(&(row.pid, row.start));
                stack.extend(
                    children[index]
                        .iter()
                        .rev()
                        .map(|&child| (child, depth + 1, hide)),
                );
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(pid: u32, parent: u64) -> Row {
        Row {
            io: [None; 3],
            fds: None,
            executable: String::new(),
            service: String::new(),
            pid,
            parent: Some(parent),
            start: 1,
            name: format!("App{pid}"),
            cpu: None,
            gpu: None,
            rss_kib: None,
            threads: None,
        }
    }
    #[test]
    fn applications_and_service_search() {
        let mut rows = [row(1, 0), row(2, 0)];
        rows[1].name = rows[0].name.clone();
        rows[1].service = "worker.service".into();
        let mut view = View {
            apps: true,
            ..View::default()
        };
        assert_eq!(view.entries(&rows, vec![0, 1]).len(), 1);
        assert_eq!(view.entries(&rows, vec![0, 1])[0].members, 2);
        assert_eq!(view.entries(&rows, vec![0])[0].members, 1);
        view.expanded.insert(rows[0].name.clone());
        assert_eq!(view.entries(&rows, vec![0, 1]).len(), 2);
        view.query = "WORKER".into();
        assert_eq!(view.entries(&rows, vec![0, 1])[0].index, 1);
    }
    #[test]
    fn tree_search_and_reuse() {
        let mut rows = [row(1, 0), row(2, 1), row(3, 1), row(4, 2)];
        let mut view = View {
            tree: true,
            ..View::default()
        };
        let entries = |view: &View, rows: &[Row]| {
            view.entries(rows, vec![3, 2, 1, 0])
                .into_iter()
                .map(|e| (e.index, e.depth))
                .collect::<Vec<_>>()
        };
        assert_eq!(entries(&view, &rows), [(0, 0), (2, 1), (1, 1), (3, 2)]);
        view.collapsed.insert((2, 1));
        assert_eq!(entries(&view, &rows).len(), 3);
        view.query = "aPP4".into();
        assert_eq!(entries(&view, &rows), [(3, 0)]);
        view.query.clear();
        rows[1].start = 2;
        assert_eq!(entries(&view, &rows).len(), 4);
    }
    #[test]
    fn cycle_and_orphan() {
        let rows = [row(1, 2), row(2, 1), row(3, 99)];
        let view = View {
            tree: true,
            ..View::default()
        };
        assert_eq!(view.entries(&rows, vec![0, 1, 2]).len(), 3);
    }
}
