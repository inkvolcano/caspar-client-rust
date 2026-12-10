//! `Common/CheckInTarget.h`: where a client reports what it holds.
//!
//! A venue pulling from a PHP relay checks in to that relay: same host, same
//! token, nothing to configure. A venue pulling from a private GitHub
//! repository checked in nowhere, and that was on purpose - a client's GitHub
//! token is read-only by design, and writing a check-in file into the
//! templates repository would mean every venue holding a token that can push
//! templates to every other venue. The report is not worth that.
//!
//! The way out is that "where do templates come from" and "where does this
//! machine report" only looked joined because the relay answers both.
//! Separating them costs one setting and gives a GitHub venue its check-ins
//! back, with no token upgrade anywhere: it reports to a relay - or to
//! anything that accepts the same POST - while still pulling its templates
//! from GitHub. A relay used only for this holds no packs and needs no upload
//! token. It is a few lines of PHP acting as a logbook.

/// Whether and where to check in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    /// Whether a check-in is sent.
    pub send: bool,
    /// The base URL to post the check-in to.
    pub url: String,
    /// The token to send with it.
    pub token: String,
    /// Why nothing is sent, when nothing is.
    pub reason: String,
}

/// `source_url` / `source_token` are what the client pulls templates from.
/// `check_in_url` / `check_in_token` are the optional override.
///
/// `source_is_github` decides what the default is: a relay is its own
/// logbook, a GitHub repository is not one at all.
pub fn decide(
    source_is_github: bool,
    source_url: &str,
    source_token: &str,
    check_in_url: &str,
    check_in_token: &str,
) -> Decision {
    let mut decision = Decision::default();

    let override_url = check_in_url.trim();

    if !override_url.is_empty() {
        // An explicit destination wins whatever the templates come from. The
        // token falls back to the source's, because a relay venue reporting to
        // a relay has one already and being made to type it twice is a way to
        // get it wrong once.
        //
        // It never falls back across routes. A GitHub client's source token is
        // a GitHub credential, and sending it as X-Relay-Token to whatever
        // host is in the check-in field would hand a repository token to a
        // third party because somebody left a box empty.
        let explicit_token = check_in_token.trim();

        decision.token = if explicit_token.is_empty() && !source_is_github {
            source_token.trim().to_string()
        } else {
            explicit_token.to_string()
        };

        if decision.token.is_empty() {
            decision.reason = if source_is_github {
                "A check-in address is set but no check-in token. The GitHub token is \
                 not used here, so this needs the relay's own token."
            } else {
                "A check-in address is set but there is no token to send with it."
            }
            .to_string();
            return decision;
        }

        decision.send = true;
        decision.url = override_url.to_string();

        return decision;
    }

    // No override. A GitHub source has nowhere to report that does not cost a
    // writable token, so it reports nowhere and says so.
    if source_is_github {
        decision.reason = "Templates come from GitHub, which has no check-in. \
                           Set a check-in address to report to a relay instead."
            .to_string();
        return decision;
    }

    if source_url.trim().is_empty() || source_token.trim().is_empty() {
        decision.reason = "No relay is configured, so there is nothing to report to.".to_string();
        return decision;
    }

    decision.send = true;
    decision.url = source_url.trim().to_string();
    decision.token = source_token.trim().to_string();

    decision
}

/// Whether this poll has anything worth reporting.
///
/// A check-in used to go out on every poll, which for a machine that is
/// simply up to date is the same few hundred bytes saying the same thing four
/// times an hour forever. The body carries no timestamp - the collector stamps
/// arrival - so two idle polls produce byte-identical reports, and "has this
/// changed" is a digest comparison.
///
/// Two questions are being answered, and only one of them changes when an
/// update lands: what this venue holds (changes on install, and on a failure)
/// and whether it is reachable (changes never, and must therefore be said on a
/// timer or it is not being said at all). So both - on change, and on a slow
/// heartbeat that keeps the timestamp meaningful.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    /// Nothing to report.
    Nothing,
    /// The state differs from what was last accepted.
    Changed,
    /// Unchanged, but quiet for long enough to be worth confirming.
    Heartbeat,
}

/// `seconds_since_last_send` is negative when nothing has been sent yet this
/// run. `heartbeat_minutes` of zero or less turns the heartbeat off, leaving
/// changes only.
pub fn report_for(
    digest: &str,
    last_digest: &str,
    seconds_since_last_send: i64,
    heartbeat_minutes: i32,
) -> Report {
    // Nothing accepted yet, so there is no record to be consistent with. This
    // covers a restarted client and a collector that was redeployed
    // underneath one: both need the record put back rather than assumed.
    if seconds_since_last_send < 0 || last_digest.is_empty() {
        return Report::Changed;
    }

    if digest != last_digest {
        return Report::Changed;
    }

    if heartbeat_minutes <= 0 {
        return Report::Nothing;
    }

    if seconds_since_last_send >= i64::from(heartbeat_minutes) * 60 {
        Report::Heartbeat
    } else {
        Report::Nothing
    }
}

/// The relay speaks one URL shape, and a check-in collector is a relay
/// whether or not it holds any packs.
pub fn endpoint_for(base: &str) -> String {
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let query = if trimmed.contains('?') {
        "&action=checkin"
    } else {
        "?action=checkin"
    };
    format!("{trimmed}{query}")
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-checkin.cpp`.

    use super::*;

    fn same(actual: &str, wanted: &str, what: &str) {
        assert!(
            actual == wanted,
            "{what}  (wanted \"{wanted}\", got \"{actual}\")"
        );
    }

    #[test]
    fn a_relay_venue_still_reports_to_its_relay() {
        // Nothing configured beyond the relay: exactly as before this existed.
        let d = decide(false, "https://host/relay.php", "dl-token", "", "");
        assert!(d.send, "a relay venue reports");
        same(
            &d.url,
            "https://host/relay.php",
            "to the relay it pulls from",
        );
        same(&d.token, "dl-token", "with the token it pulls with");
    }

    #[test]
    fn a_github_venue_reports_nowhere_until_it_is_told() {
        // The old behaviour, and still the default: no writable token is invented.
        let d = decide(
            true,
            "https://api.github.com/repos/me/templates",
            "ghp_readonly",
            "",
            "",
        );
        assert!(!d.send, "a GitHub venue reports nowhere by default");
        assert!(!d.reason.is_empty(), "and says why");
        assert!(d.reason.contains("GitHub"), "naming the reason");
        // The thing that must never happen: a destination being invented for a
        // source whose token is deliberately read-only.
        assert!(d.url.is_empty(), "and no destination is invented");
    }

    #[test]
    fn a_github_venue_with_a_check_in_address_reports() {
        // The fix. Templates still come from GitHub with a read-only token; the
        // report goes to a relay that holds no packs.
        let d = decide(
            true,
            "https://api.github.com/repos/me/templates",
            "ghp_readonly",
            "https://host/logbook.php",
            "relay-dl-token",
        );
        assert!(d.send, "a GitHub venue with an address reports");
        same(&d.url, "https://host/logbook.php", "to that address");
        same(&d.token, "relay-dl-token", "with that address's own token");
        assert!(d.token != "ghp_readonly", "and never with the GitHub token");
    }

    #[test]
    fn the_address_wins_over_the_relay_too() {
        // A relay venue can report somewhere else - one collector for an estate
        // that pulls from several relays.
        let d = decide(
            false,
            "https://packs.example/relay.php",
            "pack-token",
            "https://logbook.example/relay.php",
            "log-token",
        );
        assert!(d.send, "an explicit address is used");
        same(
            &d.url,
            "https://logbook.example/relay.php",
            "rather than the pull address",
        );
        same(&d.token, "log-token", "with its own token");
    }

    #[test]
    fn the_token_falls_back_rather_than_being_typed_twice() {
        let d = decide(
            false,
            "https://host/relay.php",
            "dl-token",
            "https://host/relay.php",
            "",
        );
        assert!(d.send, "an address with no token of its own still reports");
        same(&d.token, "dl-token", "falling back to the source token");
    }

    #[test]
    fn a_github_token_is_never_sent_to_a_relay() {
        // The fallback above is right for a relay reporting to itself and
        // wrong across routes: it would have posted a repository credential as
        // X-Relay-Token to whatever host was in the check-in field.
        let d = decide(
            true,
            "https://api.github.com/repos/me/templates",
            "github_pat_secret",
            "https://someone-elses-host/logbook.php",
            "",
        );
        assert!(
            !d.send,
            "a GitHub venue with no check-in token of its own sends nothing"
        );
        assert!(
            d.token != "github_pat_secret",
            "and the GitHub token is not the one it would have sent"
        );
        assert!(
            d.reason.contains("GitHub token is not used here"),
            "the reason says the GitHub token is not the answer"
        );

        // Spelled out, it reports, and with its own token rather than the other one.
        let told = decide(
            true,
            "https://api.github.com/repos/me/templates",
            "github_pat_secret",
            "https://host/logbook.php",
            "relay-token",
        );
        assert!(told.send, "given the relay's own token it reports");
        same(&told.token, "relay-token", "and sends that one");
    }

    #[test]
    fn an_address_with_no_token_anywhere_is_refused() {
        let d = decide(
            true,
            "https://api.github.com/repos/me/templates",
            "",
            "https://host/logbook.php",
            "",
        );
        assert!(!d.send, "no token anywhere means no report");
        assert!(d.reason.contains("token"), "and the reason names the token");
    }

    #[test]
    fn nothing_configured_reports_nothing() {
        let d = decide(false, "", "", "", "");
        assert!(!d.send, "a client with no source at all reports nothing");
        assert!(!d.reason.is_empty(), "and says so");
        assert!(
            !decide(false, "https://host/relay.php", "", "", "").send,
            "a relay with no token reports nothing"
        );
    }

    #[test]
    fn surrounding_space_does_not_change_the_answer() {
        // These come out of text fields somebody pasted into.
        let d = decide(
            true,
            " https://api.github.com/x ",
            " ghp ",
            "  https://host/logbook.php  ",
            "  log-token  ",
        );
        assert!(d.send, "a pasted address still works");
        same(&d.url, "https://host/logbook.php", "and is trimmed");
        same(&d.token, "log-token", "and so is the token");
        assert!(
            !decide(true, "https://api.github.com/x", "ghp", "   ", "").send,
            "an address of only spaces is no address"
        );
    }

    #[test]
    fn an_unchanged_venue_stops_repeating_itself() {
        assert!(
            report_for("abc", "abc", 60, 720) == Report::Nothing,
            "nothing changed and the heartbeat is not due, so nothing is said"
        );
        assert!(
            report_for("def", "abc", 60, 720) == Report::Changed,
            "a different state reports at once"
        );
    }

    #[test]
    fn a_failure_is_a_change_and_reports_immediately() {
        assert!(
            report_for("ok-2-installed", "ok-idle", 5, 720) == Report::Changed,
            "a venue that just started failing is heard on the next poll"
        );
    }

    #[test]
    fn the_first_report_of_a_run_always_goes_out() {
        assert!(
            report_for("abc", "", -1, 720) == Report::Changed,
            "a client that has sent nothing yet reports"
        );
        assert!(
            report_for("abc", "", 90000, 720) == Report::Changed,
            "an empty last digest reports even if the clock says otherwise"
        );
        assert!(
            report_for("abc", "abc", -1, 720) == Report::Changed,
            "and so does a matching digest that was never actually accepted"
        );
    }

    #[test]
    fn the_heartbeat_keeps_the_timestamp_meaningful() {
        assert!(
            report_for("abc", "abc", 719 * 60, 720) == Report::Nothing,
            "a minute short of due says nothing"
        );
        assert!(
            report_for("abc", "abc", 720 * 60, 720) == Report::Heartbeat,
            "exactly due sends the heartbeat"
        );
        assert!(
            report_for("abc", "abc", 5000 * 60, 720) == Report::Heartbeat,
            "and long overdue still only sends one"
        );
    }

    #[test]
    fn the_heartbeat_can_be_turned_off() {
        assert!(
            report_for("abc", "abc", 99999, 0) == Report::Nothing,
            "zero minutes means changes only"
        );
        assert!(
            report_for("abc", "abc", 99999, -5) == Report::Nothing,
            "and so does a negative, rather than meaning always"
        );
        assert!(
            report_for("def", "abc", 1, 0) == Report::Changed,
            "a change still reports with no heartbeat"
        );
    }

    #[test]
    fn the_endpoint_keeps_the_relay_shape() {
        same(
            &endpoint_for("https://host/relay.php"),
            "https://host/relay.php?action=checkin",
            "a plain URL gets its query",
        );
        same(
            &endpoint_for("https://host/relay.php?venue=north"),
            "https://host/relay.php?venue=north&action=checkin",
            "an existing query is appended to",
        );
        same(
            &endpoint_for("  https://host/relay.php  "),
            "https://host/relay.php?action=checkin",
            "and it is trimmed first",
        );
        assert!(endpoint_for("").is_empty(), "nothing makes nothing");
        assert!(endpoint_for("   ").is_empty(), "and so does only space");
    }
}
