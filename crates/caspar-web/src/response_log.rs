//! Port of `HttpResponseLog`: a process-wide log every HTTP GET/POST reply
//! (and the shell command item) reports to, and the HTTP log panel reads.
//! Qt's `responseReceived` signal becomes a channel per subscriber.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

/// One `responseReceived(method, url, statusCode, body)` emission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// HTTP method.
    pub method: String,
    /// URL.
    pub url: String,
    /// HTTP status code of the reply.
    pub status_code: i32,
    /// Body.
    pub body: String,
}

/// HTTP response log.
#[derive(Default)]
pub struct HttpResponseLog {
    subscribers: Mutex<Vec<Sender<HttpResponse>>>,
}

impl HttpResponseLog {
    /// `HttpResponseLog::getInstance()`.
    pub fn instance() -> &'static HttpResponseLog {
        static INSTANCE: OnceLock<HttpResponseLog> = OnceLock::new();
        INSTANCE.get_or_init(HttpResponseLog::default)
    }

    /// Connect to `responseReceived`. Every response logged from now on is
    /// delivered to the receiver, in order; dropping it disconnects.
    pub fn subscribe(&self) -> Receiver<HttpResponse> {
        let (tx, rx) = channel();
        self.subscribers.lock().unwrap().push(tx);
        rx
    }

    /// `HttpResponseLog::logResponse`.
    pub fn log_response(&self, method: &str, url: &str, status_code: i32, body: &str) {
        let response = HttpResponse {
            method: method.to_string(),
            url: url.to_string(),
            status_code,
            body: body.to_string(),
        };
        self.subscribers
            .lock()
            .unwrap()
            .retain(|tx| tx.send(response.clone()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_subscriber_gets_every_response_in_order() {
        let log = HttpResponseLog::default();
        let a = log.subscribe();
        let b = log.subscribe();
        log.log_response("GET", "http://h/", 200, "ok");
        log.log_response("SHELL", "cmd", -1, "failed");
        drop(b);
        log.log_response("POST", "http://h/p", 404, "nope");
        let got: Vec<_> = a.try_iter().map(|r| (r.method, r.status_code)).collect();
        assert_eq!(
            got,
            vec![
                ("GET".into(), 200),
                ("SHELL".into(), -1),
                ("POST".into(), 404)
            ]
        );
        assert_eq!(log.subscribers.lock().unwrap().len(), 1);
    }
}
