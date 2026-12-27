use crate::sample::Row;
use std::collections::{HashMap, HashSet};

pub type Identity = (u32, u64);

#[derive(Default)]
pub struct View {
    pub apps: bool,
    pub expanded: HashSet<String>,
    pub hide_idle: bool,
    pub hide_system: bool,
    pub favorites: HashSet<Identity>,
    pub tree: bool,
    pub query: String,
    pub collapsed: HashSet<Identity>,
    pub collapsed_users: HashSet<String>,
}

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub index: usize,
    pub depth: usize,
    pub branch: bool,
    pub members: usize,
}

#[derive(Debug, PartialEq)]
pub enum GroupedEntry {
    UserHeader {
        user: String,
        count: usize,
        cpu: f64,
        rss_kib: u64,
        collapsed: bool,
    },
    Process(Entry),
}

fn user_display_name(row: &Row) -> String {
    if row.user.is_empty() {
        row.uid.map_or_else(|| "unknown".into(), |u| u.to_string())
    } else {
        row.user.clone()
    }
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

    pub fn entries_grouped(
        &self,
        rows: &[Row],
        sorted: Vec<usize>,
        group_by_user: bool,
    ) -> Vec<GroupedEntry> {
        if !group_by_user {
            return self
                .entries(rows, sorted)
                .into_iter()
                .map(GroupedEntry::Process)
                .collect();
        }
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        let mut users = Vec::new();
        for i in sorted {
            let user = user_display_name(&rows[i]);
            let group = groups.entry(user.clone()).or_default();
            if group.is_empty() {
                users.push(user);
            }
            group.push(i);
        }
        let query = self.query.trim();
        let mut result = Vec::new();
        for user in users {
            let user_sorted = groups.remove(&user).unwrap_or_default();
            let raw_count = user_sorted.len();
            let raw_cpu: f64 = user_sorted.iter().map(|&i| rows[i].cpu.unwrap_or(0.)).sum();
            let raw_rss_kib: u64 = user_sorted
                .iter()
                .map(|&i| rows[i].rss_kib.unwrap_or(0))
                .sum();
            let group_entries = self.entries(rows, user_sorted);
            if !query.is_empty() && group_entries.is_empty() {
                continue;
            }
            let (count, cpu, rss_kib) = if query.is_empty() {
                (raw_count, raw_cpu, raw_rss_kib)
            } else {
                (
                    group_entries.len(),
                    group_entries
                        .iter()
                        .map(|e| rows[e.index].cpu.unwrap_or(0.))
                        .sum(),
                    group_entries
                        .iter()
                        .map(|e| rows[e.index].rss_kib.unwrap_or(0))
                        .sum(),
                )
            };
            let collapsed = query.is_empty() && self.collapsed_users.contains(&user);
            result.push(GroupedEntry::UserHeader {
                user,
                count,
                cpu,
                rss_kib,
                collapsed,
            });
            if !collapsed {
                result.extend(group_entries.into_iter().map(GroupedEntry::Process));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::ProcessBadges;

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
            uid: Some(1000),
            user: "alice".into(),
            is_system: false,
            state: 'S',
            badges: ProcessBadges::default(),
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

    #[test]
    fn entries_grouped_passthrough_collapse_and_search() {
        let mut rows = [row(1, 0), row(2, 1), row(3, 0), row(4, 0)];
        rows[0].user = "alice".into();
        rows[0].cpu = Some(10.0);
        rows[0].rss_kib = Some(100);
        rows[1].user = "alice".into();
        rows[1].cpu = Some(5.5);
        rows[1].rss_kib = Some(250);
        rows[2].user = "root".into();
        rows[2].uid = Some(0);
        rows[2].cpu = Some(2.0);
        rows[2].rss_kib = Some(400);
        rows[3].user = String::new();
        rows[3].uid = None;
        rows[3].cpu = None;
        rows[3].rss_kib = Some(50);

        let mut view = View {
            tree: true,
            ..View::default()
        };

        // Non-grouped passthrough wraps View::entries
        let flat = view.entries_grouped(&rows, vec![0, 1, 2, 3], false);
        assert_eq!(
            flat,
            vec![
                GroupedEntry::Process(Entry {
                    index: 0,
                    depth: 0,
                    branch: true,
                    members: 1,
                }),
                GroupedEntry::Process(Entry {
                    index: 1,
                    depth: 1,
                    branch: false,
                    members: 1,
                }),
                GroupedEntry::Process(Entry {
                    index: 2,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
                GroupedEntry::Process(Entry {
                    index: 3,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
            ]
        );

        // Grouped preserves appearance order and tree depth inside each group
        let grouped = view.entries_grouped(&rows, vec![2, 0, 1, 3], true);
        assert_eq!(
            grouped,
            vec![
                GroupedEntry::UserHeader {
                    user: "root".into(),
                    count: 1,
                    cpu: 2.0,
                    rss_kib: 400,
                    collapsed: false,
                },
                GroupedEntry::Process(Entry {
                    index: 2,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
                GroupedEntry::UserHeader {
                    user: "alice".into(),
                    count: 2,
                    cpu: 15.5,
                    rss_kib: 350,
                    collapsed: false,
                },
                GroupedEntry::Process(Entry {
                    index: 0,
                    depth: 0,
                    branch: true,
                    members: 1,
                }),
                GroupedEntry::Process(Entry {
                    index: 1,
                    depth: 1,
                    branch: false,
                    members: 1,
                }),
                GroupedEntry::UserHeader {
                    user: "unknown".into(),
                    count: 1,
                    cpu: 0.0,
                    rss_kib: 50,
                    collapsed: false,
                },
                GroupedEntry::Process(Entry {
                    index: 3,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
            ]
        );

        // Collapsing a user hides its Process entries while keeping its header
        view.collapsed_users.insert("alice".into());
        let collapsed = view.entries_grouped(&rows, vec![0, 1, 2], true);
        assert_eq!(
            collapsed,
            vec![
                GroupedEntry::UserHeader {
                    user: "alice".into(),
                    count: 2,
                    cpu: 15.5,
                    rss_kib: 350,
                    collapsed: true,
                },
                GroupedEntry::UserHeader {
                    user: "root".into(),
                    count: 1,
                    cpu: 2.0,
                    rss_kib: 400,
                    collapsed: false,
                },
                GroupedEntry::Process(Entry {
                    index: 2,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
            ]
        );

        // Search filtering skips user groups with 0 matches
        view.collapsed_users.clear();
        view.query = "App3".into();
        let filtered = view.entries_grouped(&rows, vec![0, 1, 2, 3], true);
        assert_eq!(
            filtered,
            vec![
                GroupedEntry::UserHeader {
                    user: "root".into(),
                    count: 1,
                    cpu: 2.0,
                    rss_kib: 400,
                    collapsed: false,
                },
                GroupedEntry::Process(Entry {
                    index: 2,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
            ]
        );

        // Search expands collapsed user groups and aggregates header stats from matches only
        view.collapsed_users.insert("alice".into());
        view.query = "App2".into();
        let filtered_collapsed = view.entries_grouped(&rows, vec![0, 1, 2, 3], true);
        assert_eq!(
            filtered_collapsed,
            vec![
                GroupedEntry::UserHeader {
                    user: "alice".into(),
                    count: 1,
                    cpu: 5.5,
                    rss_kib: 250,
                    collapsed: false,
                },
                GroupedEntry::Process(Entry {
                    index: 1,
                    depth: 0,
                    branch: false,
                    members: 1,
                }),
            ]
        );
    }
}
