//! `Common/StandingFailures.h`: the server refusals the Server Status panel is
//! showing, per server, in the order they happened, and what to ask each
//! server again so they clear on their own.
//!
//! Build 224 cleared a refusal when the same listing next succeeded. Two
//! things were still wrong with it:
//!   - It only re-checked when something else refreshed the library -
//!     startup, a reconnect, Ctrl+R, or the auto-refresh, which is off by
//!     default - so a message stayed up long after the server was fine again.
//!   - Refusals were not kept per server, so one server's good listing cleared
//!     another server's message while that server was still failing. And they
//!     were held in a map ordered by command name, so "the newest" the banner
//!     meant to show was really the alphabetically last.

/// The commands a server lists with. A refusal of anything else is filed as
/// `"*"` for that server.
pub fn listings() -> [&'static str; 4] {
    ["CLS", "TLS", "DATA LIST", "THUMBNAIL LIST"]
}

/// A refusal, from its response line: `"501 CLS FAILED"` -> `"CLS"`.
pub fn command_of(line: &str) -> String {
    let upper = line.trim().to_uppercase();
    let mut words: Vec<&str> = upper.split(' ').filter(|word| !word.is_empty()).collect();
    if words
        .first()
        .is_some_and(|first| qtcompat::to_int(first).unwrap_or(0) > 0)
    {
        words.remove(0);
    }
    if words
        .last()
        .is_some_and(|last| *last == "FAILED" || *last == "ERROR")
    {
        words.pop();
    }

    let command = words.join(" ");
    if listings().contains(&command.as_str()) {
        command
    } else {
        "*".to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    server: String,
    command: String,
    text: String,
}

/// The refusals standing, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StandingFailures {
    entries: Vec<Entry>,
}

impl StandingFailures {
    /// Creates a `StandingFailures` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// A server refused a command. The same server and command replaces the
    /// earlier one and becomes the newest.
    pub fn record(&mut self, server: &str, command: &str, text: &str) {
        self.forget(server, command);
        self.entries.push(Entry {
            server: server.to_string(),
            command: command.to_string(),
            text: text.to_string(),
        });
    }

    /// A server answered a listing: its refusal of that command is over, and
    /// so is any other refusal from that server, since it is answering again.
    /// Other servers' refusals stay. Returns whether anything cleared.
    pub fn listing_succeeded(&mut self, server: &str, command: &str) -> bool {
        let before = self.entries.len();
        self.forget(server, command);
        self.forget(server, "*");
        self.entries.len() != before
    }

    /// A server that is no longer configured takes its refusals with it.
    pub fn keep_only<S: AsRef<str>>(&mut self, servers: &[S]) {
        self.entries
            .retain(|entry| servers.iter().any(|server| server.as_ref() == entry.server));
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The count.
    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// What to ask again, once per server and command: the refused listing
    /// itself, or the media list for a refusal of anything else - a server
    /// that answers it is answering, which is what clears such a refusal.
    pub fn to_recheck(&self) -> Vec<(String, String)> {
        let mut checks: Vec<(String, String)> = Vec::new();
        for entry in &self.entries {
            let command = if entry.command == "*" {
                "CLS"
            } else {
                entry.command.as_str()
            };
            let check = (entry.server.clone(), command.to_string());
            if !checks.contains(&check) {
                checks.push(check);
            }
        }
        checks
    }

    /// The banner shows the newest refusal. The server is named when there is
    /// more than one to tell apart.
    pub fn banner(&self, name_servers: bool) -> String {
        self.entries
            .last()
            .map(|entry| Self::line(entry, name_servers))
            .unwrap_or_default()
    }

    /// The tooltip lists them all, oldest first.
    pub fn tooltip(&self, name_servers: bool) -> String {
        self.entries
            .iter()
            .map(|entry| Self::line(entry, name_servers))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn forget(&mut self, server: &str, command: &str) {
        self.entries
            .retain(|entry| !(entry.server == server && entry.command == command));
    }

    fn line(entry: &Entry, name_servers: bool) -> String {
        if name_servers {
            format!("{}: {}", entry.server, entry.text)
        } else {
            entry.text.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-standingfailures.cpp`.

    use super::*;

    #[test]
    fn standing_failures() {
        assert!(
            command_of("501 CLS FAILED") == "CLS",
            "501 CLS FAILED is a CLS refusal"
        );
        assert!(
            command_of("501 THUMBNAIL LIST FAILED") == "THUMBNAIL LIST",
            "and THUMBNAIL LIST is its own"
        );
        assert!(
            command_of("404 PLAY FAILED") == "*",
            "a refusal of anything else is filed as *"
        );

        let mut f = StandingFailures::new();
        f.record("Server A", "CLS", "501 CLS FAILED");
        f.record("Server B", "CLS", "501 CLS FAILED on B");
        assert!(
            f.count() == 2,
            "the same command refused by two servers is two refusals"
        );
        assert!(
            f.listing_succeeded("Server A", "CLS"),
            "Server A listing again clears something"
        );
        assert!(
            f.count() == 1 && f.banner(false) == "501 CLS FAILED on B",
            "and only Server A's - Server B is still failing"
        );
        assert!(
            !f.listing_succeeded("Server A", "TLS"),
            "a listing from a server with nothing standing clears nothing"
        );
        assert!(f.count() == 1, "not another server's refusal either");

        f.record("Server B", "*", "404 PLAY FAILED");
        assert!(
            f.banner(false) == "404 PLAY FAILED",
            "the banner shows the newest refusal, not the alphabetically last"
        );
        f.record("Server B", "CLS", "501 CLS FAILED again");
        assert!(
            f.count() == 2 && f.banner(false) == "501 CLS FAILED again",
            "refused again, a command moves to newest and is not doubled"
        );

        let rechecks = f.to_recheck();
        assert!(
            rechecks.len() == 1 && rechecks[0].0 == "Server B" && rechecks[0].1 == "CLS",
            "a * refusal is re-checked with the media list, and CLS once, not twice"
        );

        f.record("Server A", "TLS", "501 TLS FAILED");
        let both = f.to_recheck();
        assert!(
            both.len() == 2 && both.contains(&("Server A".to_string(), "TLS".to_string())),
            "each server is asked for its own refused list"
        );
        assert!(
            f.banner(true) == "Server A: 501 TLS FAILED",
            "with more than one server the banner names it"
        );
        assert!(
            f.tooltip(true).split('\n').count() == 3,
            "and the tooltip lists every refusal"
        );

        assert!(
            f.listing_succeeded("Server B", "CLS") && f.count() == 1,
            "Server B's media list clears its CLS and its * refusal together"
        );
        f.keep_only(&["Server B"]);
        assert!(
            f.is_empty() && f.to_recheck().is_empty(),
            "a server that is removed takes its refusals with it, so nothing is re-checked"
        );
        assert!(
            f.banner(true).is_empty() && f.tooltip(true).is_empty(),
            "and the banner is empty"
        );
    }
}
