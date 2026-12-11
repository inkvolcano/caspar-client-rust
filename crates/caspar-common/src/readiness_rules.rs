//! `Common/ReadinessRules.h`: what stops a rundown from going to air as meant,
//! for Rundown > Check Before Going Live.
//!
//! The window gathers the rundown's items and the state of every server, and
//! these rules turn them into findings:
//!
//!   - an item for a server this client does not have;
//!   - a server that is not connected, once per server, with how many items
//!     use it;
//!   - an item aimed at a locked channel: a lock stops playout there, so that
//!     item will not play until the channel is unlocked.
//!
//! Missing media and templates come from the missing-media scanner, the same
//! check as the row warnings, and sheet sources from a read of each one; the
//! window adds those. Disabled items are left out - they do not fire anyway.

use std::collections::{HashMap, HashSet};

/// One row of the rundown, as the check sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The window's own index, to select the row.
    pub id: i32,
    /// Label shown in the rundown.
    pub label: String,
    /// Server (device) name.
    pub device: String,
    /// Channel on the server.
    pub channel: i32,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            id: -1,
            label: String::new(),
            device: String::new(),
            channel: 0,
            disabled: false,
        }
    }
}

/// What the client knows of one server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Server {
    /// Whether the server is in the client's settings.
    pub known: bool,
    /// Whether the server is connected.
    pub connected: bool,
    /// Channels locked against playout.
    pub locked_channels: HashSet<i32>,
}

/// What a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A server that is unknown or not connected.
    Server,
    /// A locked channel.
    Locked,
    /// Missing media.
    Media,
    /// The run sheet itself.
    Sheet,
}

/// One thing to look at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Kind.
    pub kind: Kind,
    /// The row it is about, or the first of several.
    pub item: i32,
    /// Text.
    pub text: String,
}

/// The findings for a rundown. `server_named` is asked once for each server
/// the enabled items use, in the order they first appear.
///
/// Server findings come in the order of the servers' names as `QMap` sorts
/// `QString` keys (UTF-16 code units), then locked-channel findings in row
/// order.
pub fn check(items: &[Item], mut server_named: impl FnMut(&str) -> Server) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut by_server: Vec<(&str, Vec<i32>)> = Vec::new();
    let mut servers: HashMap<&str, Server> = HashMap::new();

    for item in items {
        if item.disabled || item.device.is_empty() {
            continue;
        }
        let device = item.device.as_str();
        if !servers.contains_key(device) {
            servers.insert(device, server_named(device));
        }
        match by_server.iter_mut().find(|(name, _)| *name == device) {
            Some((_, ids)) => ids.push(item.id),
            None => by_server.push((device, vec![item.id])),
        }
    }
    by_server.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));

    for (name, ids) in &by_server {
        let server = &servers[name];
        let count = ids.len();
        let uses = if count == 1 {
            "1 item uses it".to_string()
        } else {
            format!("{count} items use it")
        };
        if !server.known {
            findings.push(Finding {
                kind: Kind::Server,
                item: ids[0],
                text: format!("Server '{name}' is not set up in this client - {uses}."),
            });
        } else if !server.connected {
            findings.push(Finding {
                kind: Kind::Server,
                item: ids[0],
                text: format!("Server '{name}' is not connected - {uses}."),
            });
        }
    }

    for item in items {
        if item.disabled || item.device.is_empty() || item.channel <= 0 {
            continue;
        }
        let Some(server) = servers.get(item.device.as_str()) else {
            continue;
        };
        if server.known && server.locked_channels.contains(&item.channel) {
            // The original chains QString::arg, which would also substitute a
            // "%2" or "%3" inside the label; this does not (PORTING.md,
            // "Deliberate differences").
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

/// `"Ready: nothing found..."` or `"4 things to look at: 2 missing media or
/// templates, 1 server, 1 item on a locked channel."`
pub fn summary(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "Ready: nothing found that would stop this rundown.".to_string();
    }

    let count_of = |kind: Kind| {
        findings
            .iter()
            .filter(|finding| finding.kind == kind)
            .count()
    };
    let (servers, locked, media, sheets) = (
        count_of(Kind::Server),
        count_of(Kind::Locked),
        count_of(Kind::Media),
        count_of(Kind::Sheet),
    );
    let plural = |n: usize| if n == 1 { "" } else { "s" };

    let mut parts = Vec::new();
    if media > 0 {
        parts.push(format!(
            "{media} missing media or template{}",
            plural(media)
        ));
    }
    if servers > 0 {
        parts.push(format!("{servers} server{}", plural(servers)));
    }
    if locked > 0 {
        parts.push(format!(
            "{locked} item{} on a locked channel",
            plural(locked)
        ));
    }
    if sheets > 0 {
        parts.push(format!(
            "{sheets} sheet source{} not answering",
            plural(sheets)
        ));
    }

    let things = if findings.len() == 1 {
        "1 thing".to_string()
    } else {
        format!("{} things", findings.len())
    };
    format!("{things} to look at: {}.", parts.join(", "))
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-readiness.cpp`: servers that are missing or not
    //! connected, items aimed at a locked channel, and the summary line.

    use super::*;

    fn item(id: i32, label: &str, device: &str, channel: i32, disabled: bool) -> Item {
        Item {
            id,
            label: label.into(),
            device: device.into(),
            channel,
            disabled,
        }
    }

    fn servers(name: &str) -> Server {
        let mut server = Server::default();
        if name == "Main" {
            server.known = true;
            server.connected = true;
            server.locked_channels.insert(2);
        } else if name == "Backup" {
            server.known = true;
            server.connected = false;
        }
        server
    }

    #[test]
    fn readiness() {
        let items = [
            item(0, "Opener", "Main", 1, false),
            item(1, "Lower third", "Main", 2, false),
            item(2, "Logo", "Backup", 1, false),
            item(3, "Clock", "Backup", 1, false),
            item(4, "Old sting", "Gone", 1, false),
            item(5, "Spare", "Main", 2, true),
            item(6, "Separator", "", 0, false),
        ];

        let findings = check(&items, servers);
        assert!(findings.len() == 3, "three findings: {}", findings.len());

        let (mut backup, mut gone, mut locked) = (false, false, false);
        for finding in &findings {
            if finding.kind == Kind::Server
                && finding
                    .text
                    .contains("'Backup' is not connected - 2 items use it")
                && finding.item == 2
            {
                backup = true;
            }
            if finding.kind == Kind::Server
                && finding.text.contains("'Gone' is not set up")
                && finding.text.contains("1 item uses it")
            {
                gone = true;
            }
            if finding.kind == Kind::Locked
                && finding.item == 1
                && finding.text.contains("channel 2 on Main")
            {
                locked = true;
            }
        }
        assert!(backup, "a server not connected is said once, with how many items use it, pointing at the first");
        assert!(gone, "a server this client does not have is said");
        assert!(
            locked,
            "an item aimed at a locked channel will not play, and says so"
        );
        for finding in &findings {
            assert!(
                finding.item != 5 && finding.item != 6,
                "a disabled item, and one with no server, are left out"
            );
        }

        assert!(
            summary(&[]).starts_with("Ready"),
            "nothing found reads as ready"
        );
        let mut mixed = findings.clone();
        for (kind, item, text) in [
            (Kind::Media, 0, "x"),
            (Kind::Media, 3, "y"),
            (Kind::Sheet, 0, "z"),
        ] {
            mixed.push(Finding {
                kind,
                item,
                text: text.into(),
            });
        }
        assert!(
            summary(&mixed)
                == "6 things to look at: 2 missing media or templates, 2 servers, 1 item on a locked channel, 1 sheet source not answering.",
            "the summary counts each kind: {}",
            summary(&mixed)
        );
    }

    #[test]
    fn servers_are_asked_once_in_row_order() {
        let items = [
            item(0, "a", "Zed", 1, false),
            item(1, "b", "Alpha", 1, false),
            item(2, "c", "Zed", 1, false),
        ];
        let mut asked = Vec::new();
        let findings = check(&items, |name| {
            asked.push(name.to_string());
            Server::default()
        });
        assert_eq!(asked, ["Zed", "Alpha"]);
        // Findings follow the servers' names, as the original's QMap does.
        assert_eq!(findings[0].item, 1);
        assert_eq!(findings[1].item, 0);
    }
}
