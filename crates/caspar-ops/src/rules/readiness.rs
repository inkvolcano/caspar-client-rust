//! `src/Common/ReadinessRules.h`: what stops a rundown from going to air.

use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// The window's own index, to select the row.
    pub id: i32,
    pub label: String,
    pub device: String,
    pub channel: i32,
    pub disabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Server {
    pub known: bool,
    pub connected: bool,
    pub locked_channels: HashSet<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Server,
    Locked,
    Media,
    Sheet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: Kind,
    /// The row it is about, or the first of several; -1 for none.
    pub item: i32,
    pub text: String,
}

/// `QMap<QString, ..>` iterates keys in `QString` (UTF-16) order.
#[derive(PartialEq, Eq)]
struct QKey(String);
impl PartialOrd for QKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for QKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        qtcompat::compare_utf16(&self.0, &other.0)
    }
}

pub fn check(items: &[Item], server_named: &mut dyn FnMut(&str) -> Server) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut by_server: BTreeMap<QKey, Vec<i32>> = BTreeMap::new();
    let mut servers: BTreeMap<QKey, Server> = BTreeMap::new();
    for item in items {
        if item.disabled || item.device.is_empty() {
            continue;
        }
        if !servers.contains_key(&QKey(item.device.clone())) {
            servers.insert(QKey(item.device.clone()), server_named(&item.device));
        }
        by_server.entry(QKey(item.device.clone())).or_default().push(item.id);
    }
    for (name, ids) in &by_server {
        let server = servers.get(name).cloned().unwrap_or_default();
        let count = ids.len();
        let uses = if count == 1 { "1 item uses it".to_string() } else { format!("{count} items use it") };
        if !server.known {
            findings.push(Finding {
                kind: Kind::Server,
                item: ids[0],
                text: format!("Server '{}' is not set up in this client - {}.", name.0, uses),
            });
        } else if !server.connected {
            findings.push(Finding {
                kind: Kind::Server,
                item: ids[0],
                text: format!("Server '{}' is not connected - {}.", name.0, uses),
            });
        }
    }
    for item in items {
        if item.disabled || item.device.is_empty() || item.channel <= 0 {
            continue;
        }
        let server = servers.get(&QKey(item.device.clone())).cloned().unwrap_or_default();
        if server.known && server.locked_channels.contains(&item.channel) {
            findings.push(Finding {
                kind: Kind::Locked,
                item: item.id,
                text: format!(
                    "'{}' goes to channel {} on {}, which is locked: it will not play until it is unlocked.",
                    item.label, item.channel, item.device
                ),
            });
        }
    }
    findings
}

pub fn summary(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "Ready: nothing found that would stop this rundown.".to_string();
    }
    let n = |k: Kind| findings.iter().filter(|f| f.kind == k).count();
    let (servers, locked, media, sheets) = (n(Kind::Server), n(Kind::Locked), n(Kind::Media), n(Kind::Sheet));
    let s = |c: usize| if c == 1 { "" } else { "s" };
    let mut parts = Vec::new();
    if media > 0 {
        parts.push(format!("{media} missing media or template{}", s(media)));
    }
    if servers > 0 {
        parts.push(format!("{servers} server{}", s(servers)));
    }
    if locked > 0 {
        parts.push(format!("{locked} item{} on a locked channel", s(locked)));
    }
    if sheets > 0 {
        parts.push(format!("{sheets} sheet source{} not answering", s(sheets)));
    }
    let things = if findings.len() == 1 { "1 thing".to_string() } else { format!("{} things", findings.len()) };
    format!("{things} to look at: {}.", parts.join(", "))
}
