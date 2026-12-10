//! Port of `HttpRequest`: what the HTTP GET and HTTP POST rundown items do
//! when they fire.
//!
//! As in the original, each item owns one `HttpRequest`, the network client
//! behind it is made on first use and kept for the item's life (so
//! connections are reused), and every reply is logged under the URL its own
//! request was sent to, even when several are in flight at once.

use std::sync::{Arc, OnceLock};

use crate::client::{Client, Reply};
use crate::http::Method;
use crate::response_log::HttpResponseLog;
use qtcompat::url::query::UrlQuery;
use qtcompat::url::QUrl;

/// HTTP request.
#[derive(Default)]
pub struct HttpRequest {
    client: OnceLock<Arc<Client>>,
}

impl HttpRequest {
    /// Creates a `HttpRequest` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Use a given client (tests pass one with a fixed Accept-Language).
    pub fn with_client(client: Client) -> Self {
        let r = Self::default();
        let _ = r.client.set(Arc::new(client));
        r
    }

    fn manager(&self) -> Arc<Client> {
        self.client.get_or_init(|| Arc::new(Client::new())).clone()
    }

    /// The URL `sendGet` requests and logs: `QUrl(url)` with its query
    /// replaced by `query` (an empty query removes one typed into the URL,
    /// as in the original).
    pub fn get_url(url: &str, query: &UrlQuery) -> QUrl {
        let mut request = QUrl::parse(url);
        request.set_url_query(query);
        request
    }

    /// `HttpRequest::sendGet`. Returns once the request is under way; the
    /// reply goes to `HttpResponseLog`. The returned handle resolves to the
    /// reply too. Must be called inside a tokio runtime.
    pub fn send_get(&self, url: &str, query: &UrlQuery) -> tokio::task::JoinHandle<Reply> {
        let request = Self::get_url(url, query);
        let sent_url = request.to_qstring();
        log::debug!("HttpRequest::sendGet {sent_url}");
        let client = self.manager();
        tokio::spawn(async move {
            let reply = client.execute(Method::Get, request, None).await;
            log_reply("GET", &sent_url, &reply);
            reply
        })
    }

    /// `HttpRequest::sendPost`: the query items go in the body,
    /// form-urlencoded; the URL is used (and logged) as typed.
    pub fn send_post(&self, url: &str, query: &UrlQuery) -> tokio::task::JoinHandle<Reply> {
        let body = query.to_string_encoded();
        log::debug!("HttpRequest::sendPost {url}, {body}");
        let request = QUrl::parse(url);
        let logged_url = url.to_string();
        let client = self.manager();
        tokio::spawn(async move {
            let reply = client
                .execute(Method::Post, request, Some(body.into_bytes()))
                .await;
            log_reply("POST", &logged_url, &reply);
            reply
        })
    }
}

/// `HttpRequest::logReply`.
fn log_reply(method: &str, url: &str, reply: &Reply) {
    log::debug!(
        "HttpRequest::send{}Finished {} {}",
        if method == "GET" { "Get" } else { "Post" },
        reply.status,
        reply.body
    );
    HttpResponseLog::instance().log_response(method, url, reply.status, &reply.body);
}
