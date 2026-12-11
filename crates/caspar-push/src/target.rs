//! `PushTarget` from `src/Push/PushWindow.h`: somewhere a pack can be sent.
//!
//! One of three, told apart by how the address was typed:
//!
//! ```text
//!   10.0.0.5:3000                  a client
//!   https://host/relay/relay.php   a relay
//!   github:owner/repo[@branch]     a repository, packs at its root
//! ```
//!
//! All three speak different dialects of the same conversation, so every URL and
//! every header comes from here rather than from the call sites.

/// `QUrl::toPercentEncoding(value, keep)`: everything but the unreserved set and
/// `keep` becomes `%XX` of its UTF-8 bytes, in upper case.
pub fn encoded(value: &str, keep: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved || (byte.is_ascii() && keep.as_bytes().contains(&byte)) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `<url>?action=X`, whichever way the operator wrote the relay address.
pub fn relay_query(url: &str, action: &str) -> String {
    format!(
        "{url}{}{action}",
        if url.contains('?') {
            "&action="
        } else {
            "?action="
        }
    )
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.is_char_boundary(prefix.len())
        && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Where a push goes: a client, a relay or a GitHub repository, parsed from what the operator typed.
pub struct PushTarget {
    /// The operator's name for it.
    pub name: String,
    /// Host for a client; the whole URL for a relay; the raw address for GitHub.
    pub host: String,
    /// The client's port (relay and GitHub ignore it).
    pub port: i32,
    /// The push token sent with every request.
    pub token: String,
    /// A relay that clients pull from.
    pub relay: bool,
    /// A GitHub repository that clients pull from.
    pub github: bool,

    /// Only for GitHub. An empty branch means the repository's own default, and
    /// an empty api means github.com rather than a GitHub Enterprise Server.
    pub owner_repo: String,
    /// Only for GitHub: the branch to write to.
    pub branch: String,
    /// Only for GitHub: the API root.
    pub api: String,
}

impl Default for PushTarget {
    fn default() -> Self {
        Self {
            name: String::new(),
            host: String::new(),
            port: 3000,
            token: String::new(),
            relay: false,
            github: false,
            owner_repo: String::new(),
            branch: String::new(),
            api: String::new(),
        }
    }
}

impl PushTarget {
    /// A target read from an address, with nothing else set.
    pub fn from_address(address: &str) -> Self {
        let mut target = Self::default();
        target.read_address(address);
        target
    }

    /// Fill relay/github/owner_repo/branch/host/port from what the operator typed.
    pub fn read_address(&mut self, address: &str) {
        let trimmed = address.trim();

        self.github = starts_with_ignore_case(trimmed, "github:");
        if self.github {
            self.host = trimmed.to_string();

            let mut rest = trimmed["github:".len()..].trim().to_string();

            // "github:https://github.example.com/api/v3/owner/repo" for an
            // Enterprise Server. Everything before the last two path segments is
            // the API address.
            if starts_with_ignore_case(&rest, "http://")
                || starts_with_ignore_case(&rest, "https://")
            {
                let last_slash = rest.rfind('/');
                let owner_slash = match last_slash {
                    Some(last) if last > 0 => rest[..last].rfind('/'),
                    _ => None,
                };
                if let Some(owner) = owner_slash.filter(|owner| *owner > 0) {
                    self.api = rest[..owner].to_string();
                    rest = rest[owner + 1..].to_string();
                }
            }

            if let Some(at) = rest.find('@') {
                self.branch = rest[at + 1..].trim().to_string();
                rest.truncate(at);
            }

            while rest.ends_with('/') {
                rest.pop();
            }

            self.owner_repo = rest;
            return;
        }

        // A scheme means a relay. Splitting a URL on its last colon would read
        // "https" as the host.
        self.relay = trimmed.contains("://");
        if self.relay {
            self.host = trimmed.to_string();
            return;
        }

        match trimmed.rfind(':') {
            Some(colon) if colon > 0 => {
                self.host = trimmed[..colon].to_string();
                self.port = qtcompat::to_int(&trimmed[colon + 1..]).unwrap_or(0);
            }
            _ => {
                self.host = trimmed.to_string();
                self.port = 3000;
            }
        }
    }

    /// The URL every request starts from.
    pub fn base(&self) -> String {
        if self.github {
            let host = if self.api.is_empty() {
                "https://api.github.com"
            } else {
                self.api.as_str()
            };
            return format!("{host}/repos/{}", self.owner_repo);
        }

        if self.relay {
            self.host.clone()
        } else {
            format!("http://{}:{}", self.host, self.port)
        }
    }

    /// How the log and the dialogs name the target: its name, else its address.
    pub fn label(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }

        if self.github {
            return format!("github.com/{}", self.owner_repo);
        }

        if self.relay {
            format!("relay {}", self.host)
        } else {
            self.base()
        }
    }

    /// "Who are you", writing nothing.
    pub fn info_url(&self) -> String {
        if self.github {
            // The repository itself answers "does this token open you".
            return self.base();
        }

        if self.relay {
            relay_query(&self.host, "ping")
        } else {
            format!("{}/templates/info", self.base())
        }
    }

    /// What is already there, with a digest per file.
    pub fn manifest_url(&self, pack: &str) -> String {
        if self.github {
            // One call lists the whole repository with a digest per file; the
            // caller keeps only the pack it asked about.
            let reference = if self.branch.is_empty() {
                "HEAD"
            } else {
                self.branch.as_str()
            };
            return format!(
                "{}/git/trees/{}?recursive=1",
                self.base(),
                encoded(reference, "")
            );
        }

        if self.relay {
            return format!(
                "{}&pack={}",
                relay_query(&self.host, "manifest"),
                encoded(pack, "")
            );
        }

        format!("{}/templates/{}", self.base(), pack)
    }

    /// Where one file goes.
    pub fn upload_url(&self, pack: &str, relative_path: &str) -> String {
        if self.github {
            return format!(
                "{}/contents/{}/{}",
                self.base(),
                encoded(pack, ""),
                encoded(relative_path, "/")
            );
        }

        if self.relay {
            return format!(
                "{}&pack={}&path={}",
                relay_query(&self.host, "upload"),
                encoded(pack, ""),
                encoded(relative_path, "/")
            );
        }

        format!(
            "{}/templates/{}/{}",
            self.base(),
            pack,
            encoded(relative_path, "/")
        )
    }

    /// Where a file is taken away again. Relays and repositories only.
    pub fn remove_url(&self, pack: &str, relative_path: &str) -> String {
        if self.github {
            return format!(
                "{}/contents/{}/{}",
                self.base(),
                encoded(pack, ""),
                encoded(relative_path, "/")
            );
        }

        format!(
            "{}&pack={}&path={}",
            relay_query(&self.host, "remove"),
            encoded(pack, ""),
            encoded(relative_path, "/")
        )
    }

    /// The headers that authenticate a request, in the order they are set.
    ///
    /// Each kind authenticates differently, and deliberately with a different
    /// token: a relay's upload token is not any client's push token, and neither
    /// is a GitHub personal access token.
    pub fn auth_headers(&self) -> Vec<(&'static str, String)> {
        if self.github {
            // GitHub refuses a request with no user agent.
            return vec![
                ("Authorization", format!("Bearer {}", self.token)),
                ("Accept", "application/vnd.github+json".to_string()),
                ("X-GitHub-Api-Version", "2022-11-28".to_string()),
                ("User-Agent", "CasparCG-Template-Push".to_string()),
            ];
        }

        vec![(
            if self.relay {
                "X-Relay-Token"
            } else {
                "X-Template-Token"
            },
            self.token.clone(),
        )]
    }

    /// Whether files can be taken off this target at all. A client cannot:
    /// removing a template from a machine that may be on air is not a decision
    /// to make from another network.
    pub fn can_remove(&self) -> bool {
        self.relay || self.github
    }
}

#[cfg(test)]
mod tests {
    //! tools/test-target.cpp

    use super::*;

    fn read(address: &str) -> PushTarget {
        let mut target = PushTarget {
            token: "the-token".to_string(),
            ..Default::default()
        };
        target.read_address(address);
        target
    }

    fn header(target: &PushTarget, name: &str) -> String {
        target
            .auth_headers()
            .into_iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
            .unwrap_or_default()
    }

    #[test]
    fn a_client() {
        let t = read("10.0.0.5:3000");
        assert!(!t.relay && !t.github, "host:port is a client");
        assert_eq!(t.host, "10.0.0.5", "the host");
        assert_eq!(t.port.to_string(), "3000", "the port");
        assert_eq!(t.base(), "http://10.0.0.5:3000", "the base address");
        assert_eq!(
            t.info_url(),
            "http://10.0.0.5:3000/templates/info",
            "identify"
        );
        assert_eq!(
            t.manifest_url("SEVILLE"),
            "http://10.0.0.5:3000/templates/SEVILLE",
            "compare"
        );
        assert_eq!(
            t.upload_url("SEVILLE", "css/site.css"),
            "http://10.0.0.5:3000/templates/SEVILLE/css/site.css",
            "upload"
        );
        assert!(!t.can_remove(), "a client cannot be removed from");

        let bare = read("10.0.0.5");
        assert_eq!(bare.port.to_string(), "3000", "a missing port means 3000");
    }

    #[test]
    fn a_relay() {
        let t = read("https://example.com/relay/relay.php");
        assert!(t.relay && !t.github, "an address with a scheme is a relay");
        assert_eq!(
            t.host, "https://example.com/relay/relay.php",
            "the whole URL is kept"
        );
        assert_eq!(
            t.info_url(),
            "https://example.com/relay/relay.php?action=ping",
            "ping"
        );
        assert_eq!(
            t.manifest_url("SEVILLE"),
            "https://example.com/relay/relay.php?action=manifest&pack=SEVILLE",
            "manifest"
        );
        assert_eq!(
            t.upload_url("SEVILLE", "css/site.css"),
            "https://example.com/relay/relay.php?action=upload&pack=SEVILLE&path=css/site.css",
            "upload keeps the slashes in a path"
        );
        assert_eq!(
            t.remove_url("SEVILLE", "old.html"),
            "https://example.com/relay/relay.php?action=remove&pack=SEVILLE&path=old.html",
            "remove"
        );
        assert!(t.can_remove(), "a relay can be removed from");

        let ported = read("http://192.168.1.9:8080/relay.php");
        assert!(ported.relay, "a URL with a port is still a relay");
        assert_eq!(
            ported.host, "http://192.168.1.9:8080/relay.php",
            "and keeps its port in the URL"
        );

        let query = read("https://example.com/r.php?site=north");
        assert_eq!(
            query.info_url(),
            "https://example.com/r.php?site=north&action=ping",
            "an existing query is extended rather than replaced"
        );
    }

    #[test]
    fn a_repository() {
        let t = read("github:acme/templates");
        assert!(t.github && !t.relay, "a github: address is a repository");
        assert_eq!(t.owner_repo, "acme/templates", "the owner and repository");
        assert_eq!(t.branch, "", "no branch means the default one");
        assert_eq!(
            t.base(),
            "https://api.github.com/repos/acme/templates",
            "the base address"
        );
        assert_eq!(
            t.manifest_url("SEVILLE"),
            "https://api.github.com/repos/acme/templates/git/trees/HEAD?recursive=1",
            "the tree, which is the whole repository rather than one pack"
        );
        assert_eq!(
            t.upload_url("SEVILLE", "css/site.css"),
            "https://api.github.com/repos/acme/templates/contents/SEVILLE/css/site.css",
            "contents"
        );
        assert!(t.can_remove(), "a repository can be removed from");

        let branch = read("github:acme/templates@rehearsal");
        assert_eq!(
            branch.owner_repo, "acme/templates",
            "a branch does not disturb the repository"
        );
        assert_eq!(branch.branch, "rehearsal", "the branch is read out");
        assert_eq!(
            branch.manifest_url("X"),
            "https://api.github.com/repos/acme/templates/git/trees/rehearsal?recursive=1",
            "and the tree is asked for on it"
        );

        let slash = read("github:acme/templates/");
        assert_eq!(
            slash.owner_repo, "acme/templates",
            "a trailing slash is dropped"
        );
    }

    #[test]
    fn a_repository_on_an_enterprise_server() {
        let t = read("github:https://github.acme.com/api/v3/acme/templates");
        assert!(t.github, "still a repository");
        assert_eq!(
            t.api, "https://github.acme.com/api/v3",
            "the server address"
        );
        assert_eq!(
            t.owner_repo, "acme/templates",
            "and the repository after it"
        );
        assert_eq!(
            t.base(),
            "https://github.acme.com/api/v3/repos/acme/templates",
            "the base address"
        );
        assert_eq!(
            t.upload_url("SEVILLE", "a.html"),
            "https://github.acme.com/api/v3/repos/acme/templates/contents/SEVILLE/a.html",
            "contents"
        );

        let branch = read("github:https://github.acme.com/api/v3/acme/templates@dev");
        assert_eq!(
            branch.api, "https://github.acme.com/api/v3",
            "the server address, with a branch after it"
        );
        assert_eq!(branch.owner_repo, "acme/templates", "the repository");
        assert_eq!(branch.branch, "dev", "and the branch");

        let plain = read("github:acme/templates");
        assert_eq!(plain.api, "", "an ordinary address names no server");
    }

    #[test]
    fn encoding() {
        let relay = read("https://example.com/relay.php");
        assert_eq!(
            relay.upload_url("SEVILLE", "images/team away.png"),
            "https://example.com/relay.php?action=upload&pack=SEVILLE&path=images/team%20away.png",
            "a space is encoded and the separators are not"
        );

        let client = read("10.0.0.5:3000");
        assert_eq!(
            client.upload_url("SEVILLE", "images/team away.png"),
            "http://10.0.0.5:3000/templates/SEVILLE/images/team%20away.png",
            "the same on a client"
        );

        let hub = read("github:acme/templates");
        assert_eq!(
            hub.upload_url("SEVILLE", "a b/c d.html"),
            "https://api.github.com/repos/acme/templates/contents/SEVILLE/a%20b/c%20d.html",
            "and on a repository"
        );
    }

    #[test]
    fn which_token_goes_where() {
        let client = read("10.0.0.5:3000");
        assert_eq!(
            header(&client, "X-Template-Token"),
            "the-token",
            "a client gets its own header"
        );
        assert!(
            header(&client, "Authorization").is_empty(),
            "and no bearer token"
        );

        let relay = read("https://example.com/relay.php");
        assert_eq!(
            header(&relay, "X-Relay-Token"),
            "the-token",
            "a relay gets its own header"
        );
        assert!(
            header(&relay, "X-Template-Token").is_empty(),
            "and not a client's"
        );

        let hub = read("github:acme/templates");
        assert_eq!(
            header(&hub, "Authorization"),
            "Bearer the-token",
            "a repository gets a bearer token"
        );
        assert!(
            !header(&hub, "User-Agent").is_empty(),
            "and a user agent, which GitHub insists on"
        );
        assert!(
            header(&hub, "X-Relay-Token").is_empty(),
            "and not a relay's header"
        );
    }

    #[test]
    fn what_a_row_is_called() {
        let mut named = read("10.0.0.5:3000");
        named.name = "Studio A".to_string();
        assert_eq!(
            named.label(),
            "Studio A",
            "a name is used when there is one"
        );

        assert_eq!(
            read("10.0.0.5:3000").label(),
            "http://10.0.0.5:3000",
            "otherwise a client shows its address"
        );
        assert_eq!(
            read("github:acme/templates").label(),
            "github.com/acme/templates",
            "a repository shows its name"
        );
        assert!(
            read("https://example.com/relay.php")
                .label()
                .starts_with("relay "),
            "and a relay says it is one"
        );
    }
}
