//! The Google Sheets data subsystem of the client, ported from `src/Widgets` of
//! the C++ client: SheetsProjectRegistry, SheetDataResolver, SheetCacheServer,
//! RelayClient, RunSheet, LiveRunSheet, and the Sheets panel with its actions
//! dialog.
//!
//! Everything below the panel is UI-free and testable without a window. What it
//! writes to a wire or a disk is checked against the compiled original by
//! `oracle/sheets` (golden files in `tests/golden`).
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod actions_dialog;
pub mod cache_server;
pub mod connection;
pub mod live_run_sheet;
pub mod net_error;
pub mod panel;
pub mod panel_ui;
pub mod pdf;
mod pdf_font;
mod pdf_metrics;
pub mod project;
pub mod relay;
pub mod resolver;
pub mod rows;
pub mod run_sheet;
pub mod settings;
pub mod template_packs;

pub use settings::{Device, MemorySettings, Settings};
pub use template_packs::{InstallerPacks, TemplatePacks};

/// The socket options `QNetworkAccessManager` gives its connections (the
/// original's relay and Sheets reads go through one), in place of
/// reqwest's: keepalive on with the system's two-hour idle time, Nagle on,
/// no user timeout. The same as `caspar_updater::http::qnam_sockets`.
pub(crate) fn qnam_sockets(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    let builder = builder
        .tcp_nodelay(false)
        .tcp_keepalive(std::time::Duration::from_secs(7200))
        .tcp_keepalive_interval(None)
        .tcp_keepalive_retries(None);
    // reqwest has (and sets) the user timeout only on these systems.
    #[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
    let builder = builder.tcp_user_timeout(None);
    builder.redirect(qt_redirect_policy())
}

/// Qt 6's default `NoLessSafeRedirectPolicy`, in place of reqwest's (ten
/// redirects, `https` to `http` allowed): at most 50, only to `http` or
/// `https`, and never from `https` to `http`, which would send the relay's
/// `X-Relay-Token` in clear. The same as `caspar_updater::http`'s policy.
pub(crate) fn qt_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        // previous() holds the first URL and every redirect so far.
        let followed = attempt.previous().len().saturating_sub(1);
        let from = attempt.previous().last().map(|u| u.scheme().to_string());
        // parseRedirectResponse: only an http or https target is followed.
        if !matches!(attempt.url().scheme(), "http" | "https") {
            return attempt.error(RedirectRefused(
                qtcompat::network::UNKNOWN_PROTOCOL_SPECIFIED,
            ));
        }
        match qtcompat::network::redirect_refused(
            followed,
            from.as_deref().unwrap_or(""),
            attempt.url().scheme(),
        ) {
            Some(text) => attempt.error(RedirectRefused(text)),
            None => attempt.follow(),
        }
    })
}

/// A redirect Qt would not follow, worded as Qt words it.
#[derive(Debug)]
pub(crate) struct RedirectRefused(pub(crate) &'static str);

impl std::fmt::Display for RedirectRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for RedirectRefused {}

/// The client `make` describes, without panicking where the system's CA
/// certificates can't be loaded: then the same client trusting no certificate
/// authority. The same as `caspar_updater::http::build_client`.
pub(crate) fn build_client(
    what: &str,
    make: impl Fn() -> reqwest::ClientBuilder,
) -> reqwest::Client {
    match make().build() {
        Ok(client) => client,
        Err(error) => {
            log::warn!("{what}: no CA certificates ({error}); HTTPS servers cannot be verified");
            make().tls_certs_only([]).build().unwrap_or_else(|error| {
                log::warn!("{what}: HTTP client settings refused ({error}); using the defaults");
                // Reads no system state (no certificate store, no proxy), so
                // it can't fail the way the two above did.
                reqwest::Client::builder()
                    .redirect(qt_redirect_policy())
                    .tls_certs_only([])
                    .build()
                    .expect("an HTTP client trusting no certificate authority")
            })
        }
    }
}

/// Qt 6's system proxy for each request (`qtcompat::proxy`), in place of
/// reqwest's own reading of the environment: the original's
/// `QNetworkAccessManager` asked the system, and on Linux libproxy reads the
/// variables differently from reqwest (an `https` URL falls back to
/// `http_proxy`, `no_proxy` entries are not trimmed). SOCKS proxies are
/// not used here (reqwest is built without SOCKS).
pub fn qt_system_proxy() -> reqwest::Proxy {
    reqwest::Proxy::custom(|url| {
        qtcompat::proxy::system_proxy_for_url(url.as_str())
            .filter(|p| p.kind == qtcompat::proxy::ProxyKind::Http)
            .map(|p| p.url())
    })
}
