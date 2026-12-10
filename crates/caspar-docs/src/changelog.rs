//! Every feature the fork added is described in the changelog. Port of
//! `tools/check-changelog.py`.
//!
//! `CHANGES.html` is what the What's New dialog shows, so a feature missing
//! from it is a feature nobody is told about. The check is deliberately crude:
//! each entry names a commit, what a user gets from it, and words that would
//! only appear in the changelog if that thing is actually described. It cannot
//! tell a good description from a bad one, only that something is there.
//!
//! The question is asked two ways. [`FEATURES`] comes from commit subjects; the
//! panels, item types and settings tabs come from the client itself. Two
//! methods that disagree would mean one of them has a hole.
//!
//! Add an entry to [`FEATURES`] whenever a change gives somebody something they
//! could notice.

/// One feature: the commit that added it (in the C++ client, or here), what a
/// user gets from it, and words that would only appear in the changelog if it
/// is described.
pub type Feature = (&'static str, &'static str, &'static [&'static str]);

/// The features, from commit subjects. The C++ client's list, unchanged.
pub const FEATURES: &[Feature] = &[
    (
        "20b009a0",
        "nestable groups",
        &["nestable group", "inner group"],
    ),
    ("20b009a0", "cross-tab search", &["search bar", "cross-tab"]),
    ("20b009a0", "undo/redo", &["undo"]),
    ("20b009a0", "split view", &["split view"]),
    ("541dd8ec", "inspector gateway/transform", &["transform"]),
    ("541dd8ec", "invoke editing", &["invoke"]),
    ("ff4e8607", "OSC subscriptions", &["osc"]),
    ("ff4e8607", "HTTP logging", &["http log", "httplog"]),
    ("3fc72de5", "NDI panel", &["ndi"]),
    ("3fc72de5", "panel system / spanning", &["span"]),
    ("3fc72de5", "trigger banks", &["trigger bank"]),
    ("0175dbc1", "UI themes", &["theme", "channel badge"]),
    ("c74e40f5", "timed locks", &["timed lock", "locked channel"]),
    ("c74e40f5", "template autoplay", &["autoplay"]),
    ("9e3fd4ca", "per-item auto-loop", &["auto-loop", "autoloop"]),
    ("9e3fd4ca", "Stop All Auto-Loops", &["stop all auto"]),
    (
        "6f1fb262",
        "Google Sheets panel",
        &["sheets panel", "google sheets"],
    ),
    ("2e8b8a7a", "Simple Mode grid", &["simple mode"]),
    (
        "51042d6a",
        "client-hosted sheet cache",
        &["host the cache", "sheet cache", "cache in this client"],
    ),
    ("51042d6a", "strain measuring", &["strain"]),
    (
        "fc4dde3f",
        "expected-result box",
        &["expected-result", "expected result"],
    ),
    (
        "50f9895b",
        "cache stoplight",
        &["stoplight", "cache light", "server status"],
    ),
    (
        "34a82d7e",
        "NDI source restore",
        &["ndi source", "source it had last"],
    ),
    (
        "04a2f614",
        "per-key budgets",
        &["per key", "budget", "keyid"],
    ),
    ("2d14f1ca", "the PHP relay", &["relay"]),
    (
        "29998ad7",
        "push packs to a client",
        &["template push", "push packs"],
    ),
    (
        "ff730501",
        "pull from a relay",
        &["pull packs", "pull route", "pulling from"],
    ),
    ("4ccf5728", "retries", &["retry", "retrying"]),
    ("13d96b9d", "drift / only there", &["only there", "drift"]),
    ("902d3813", "GitHub as a source", &["github"]),
    (
        "902d3813",
        "relay check-ins",
        &["check in", "check-in", "checked in"],
    ),
    ("638f3d39", "relay self-test", &["selftest", "self-test"]),
    (
        "a7b12d00",
        "venue says why it is stuck",
        &["why it is stuck", "failing"],
    ),
    ("0af8f27a", "GitHub Enterprise", &["enterprise"]),
    (
        "a0b00c0f",
        "window taller than screen",
        &["taller than the screen"],
    ),
    (
        "667f966e",
        "NDI one spelling",
        &["two names for one setting", "ndi panel had two names"],
    ),
    (
        "005c5b4f",
        "settings spacing",
        &["squashed together", "room under", "group title"],
    ),
    (
        "005c5b4f",
        "GitHub token help",
        &["where a github token comes from", "token comes from"],
    ),
    ("80b3b4b7", "central assignments", &["assignment"]),
    (
        "d9ab0e47",
        "assignments grid",
        &["grid for it", "machines down the side"],
    ),
    (
        "186a4d22",
        "setup walkthrough",
        &["setup.md", "walkthrough"],
    ),
    ("4eff80fc", "getting started", &["getting started"]),
    (
        "164cfafb",
        "published PHP",
        &["sheet_cache", "strain_collector", "tools/php"],
    ),
    // Added with the Rust client.
    ("rust", "the Rust client", &["rewritten in rust"]),
];

/// Panels offered in the layout editor.
pub const PANELS: &[&str] = &[
    "Activity",
    "Clock",
    "Http Log",
    "Inspector",
    "Live",
    "NDI",
    "Performance",
    "ServerStatus",
    "Sheets",
    "Simple Inspector",
    "Trigger Banks",
    "AudioLevels",
    "Preview",
    "Library",
    "StatusBar",
];

/// Rundown item types the fork added, with the words that describe each.
///
/// The original enumerates 17 item types and skips those whose widget existed
/// upstream before the fork (`git cat-file -e f22a0de5~1:...`). That answer
/// does not change, so it is written down here: these are the three that
/// were not upstream.
pub const FORK_ITEMS: &[(&str, &[&str])] = &[
    ("StopAutoLoops", &["stop all auto"]),
    ("ShellCommand", &["shell command"]),
    ("NdiInput", &["ndi input"]),
];

/// Settings tabs.
pub const SETTINGS_TABS: &[&str] = &[
    "Layout",
    "Simple Mode",
    "Sheets",
    "Templates",
    "Hotkeys",
    "Live Stream",
    "GPI",
    "OSC",
];

/// What the check found missing. Empty when everything is described.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Gaps {
    /// Features from [`FEATURES`] not described in both files:
    /// `(commit, what, where it was found)`, the last being `md only`,
    /// `html only` or `NEITHER`.
    pub features: Vec<(String, String, String)>,
    /// Panels, item types and settings tabs not in both files, written
    /// `panel: X`, `item: X`, `settings: X` as the original prints them.
    pub enumerated: Vec<String>,
}

impl Gaps {
    /// True when nothing is missing.
    pub fn is_empty(&self) -> bool {
        self.features.is_empty() && self.enumerated.is_empty()
    }
}

/// Runs the check over the text of `CHANGES.md` and `CHANGES.html`. Matching is
/// on lower-cased text, as in the original.
pub fn check(md: &str, html: &str) -> Gaps {
    let md = md.to_lowercase();
    let html = html.to_lowercase();
    let mut gaps = Gaps::default();

    for (commit, what, keys) in FEATURES {
        let in_md = keys.iter().any(|k| md.contains(k));
        let in_html = keys.iter().any(|k| html.contains(k));
        if !(in_md && in_html) {
            let mark = if in_md {
                "md only"
            } else if in_html {
                "html only"
            } else {
                "NEITHER"
            };
            gaps.features
                .push((commit.to_string(), what.to_string(), mark.to_string()));
        }
    }

    for panel in PANELS {
        let key = panel.to_lowercase();
        let mut ok = md.contains(&key) && html.contains(&key);
        if !ok {
            // try the squashed spelling too
            let alt = key.replace(' ', "");
            ok = md.contains(&alt) && html.contains(&alt);
        }
        if !ok {
            gaps.enumerated.push(format!("panel: {panel}"));
        }
    }

    for (name, words) in FORK_ITEMS {
        let ok = words.iter().any(|w| md.contains(w)) && words.iter().any(|w| html.contains(w));
        if !ok {
            gaps.enumerated.push(format!("item: {name}"));
        }
    }

    for tab in SETTINGS_TABS {
        let key = tab.to_lowercase();
        if !(md.contains(&key) && html.contains(&key)) {
            gaps.enumerated.push(format!("settings: {tab}"));
        }
    }

    gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_changelogs_miss_everything() {
        let gaps = check("", "");
        assert_eq!(gaps.features.len(), FEATURES.len());
        assert!(gaps.features.iter().all(|(_, _, m)| m == "NEITHER"));
        assert_eq!(
            gaps.enumerated.len(),
            PANELS.len() + FORK_ITEMS.len() + SETTINGS_TABS.len()
        );
    }

    #[test]
    fn says_which_file_lacks_it() {
        let gaps = check("Trigger Banks", "");
        let banks = gaps
            .features
            .iter()
            .find(|(_, what, _)| what == "trigger banks")
            .unwrap();
        assert_eq!(banks.2, "md only");
        let gaps = check("", "<b>trigger bank</b>");
        let banks = gaps
            .features
            .iter()
            .find(|(_, what, _)| what == "trigger banks")
            .unwrap();
        assert_eq!(banks.2, "html only");
    }

    #[test]
    fn squashed_panel_spelling_counts() {
        let gaps = check("httplog", "httplog");
        assert!(!gaps.enumerated.contains(&"panel: Http Log".to_string()));
    }
}
