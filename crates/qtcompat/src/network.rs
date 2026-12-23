//! `QNetworkReply::errorString()` for transfers that failed below HTTP, and
//! `QNetworkAccessManager`'s redirect rules.
//!
//! Every text here was read off Qt 6.4.2 (`oracle/network/probe.cpp` against
//! the local servers in `oracle/network/servers.py`; the table is
//! `oracle/network/qt-6.4.2.txt`). The client shows these strings to the
//! operator ("Could not reach it: SSL handshake failed: The certificate has
//! expired"), so a Rust error type's own wording is not good enough: a TLS
//! failure used to read "Connection refused".
//!
//! With the `tls` feature, [`client_config`] gives a rustls configuration that
//! trusts what the operating system trusts (as Qt does) and, when a
//! certificate is refused, names the reason as `QSslError::errorString()`
//! words it. [`error_string`] then finds that reason, or the I/O failure,
//! anywhere in an error's chain.

/// `QNetworkReply::ConnectionRefusedError`.
pub const CONNECTION_REFUSED: &str = "Connection refused";
/// `QNetworkReply::RemoteHostClosedError`: the server closed or reset the
/// connection, before the reply, in the middle of the body, or in the TLS
/// handshake; also an answer that is not HTTP at all.
pub const CONNECTION_CLOSED: &str = "Connection closed";
/// `QNetworkReply::OperationCanceledError`: what a transfer timeout
/// (`setTransferTimeout`) ends with.
pub const OPERATION_CANCELED: &str = "Operation canceled";
/// `QNetworkReply::TooManyRedirectsError`.
pub const TOO_MANY_REDIRECTS: &str = "Too many redirects";
/// A redirect status without a `Location`: Qt's ProtocolUnknownError text
/// from the HTTP layer (`QHttpNetworkConnectionPrivate::errorDetail`).
pub const UNKNOWN_PROTOCOL_SPECIFIED: &str = "Unknown protocol specified";
/// `QNetworkReply::InsecureRedirectError`: an `https` URL redirected to `http`
/// under Qt 6's default `NoLessSafeRedirectPolicy`.
pub const INSECURE_REDIRECT: &str = "Insecure redirect";
/// `QNetworkRequest::maximumRedirectsAllowed()` by default: the 50th redirect
/// is followed, the 51st fails with [`TOO_MANY_REDIRECTS`].
pub const MAX_REDIRECTS: usize = 50;
/// The prefix of every `QNetworkReply::SslHandshakeFailedError`.
pub const SSL_HANDSHAKE_FAILED: &str = "SSL handshake failed";

/// `QNetworkReply::HostNotFoundError` for `host`.
pub fn host_not_found(host: &str) -> String {
    format!("Host {host} not found")
}

/// `QNetworkReply::ProtocolUnknownError` for a URL with scheme `scheme`.
pub fn protocol_unknown(scheme: &str) -> String {
    format!("Protocol \"{scheme}\" is unknown")
}

/// Whether Qt follows a reply with this status as a redirect
/// (`QHttpNetworkReply::isHttpRedirect`).
pub fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 305 | 307 | 308)
}

/// The method Qt sends to the redirect target
/// (`QNetworkReplyHttpImplPrivate::getRedirectOperation`): 307 and 308 keep
/// the method, anything else becomes `GET` (`HEAD` stays `HEAD`). The body
/// goes with the method only when it is kept.
pub fn redirect_method(method: &str, status: u16) -> &str {
    if status == 307 || status == 308 || method.eq_ignore_ascii_case("HEAD") {
        method
    } else {
        "GET"
    }
}

/// `NoLessSafeRedirectPolicy`: the failure, if any, of following a redirect
/// from `from_scheme` to `to_scheme` after `followed` redirects already.
pub fn redirect_refused(
    followed: usize,
    from_scheme: &str,
    to_scheme: &str,
) -> Option<&'static str> {
    if followed >= MAX_REDIRECTS {
        return Some(TOO_MANY_REDIRECTS);
    }
    (from_scheme.eq_ignore_ascii_case("https") && to_scheme.eq_ignore_ascii_case("http"))
        .then_some(INSECURE_REDIRECT)
}

/// Qt's text for a failed socket operation of this kind, where Qt words it
/// differently from the operating system.
pub fn io_error_string(kind: std::io::ErrorKind) -> Option<&'static str> {
    use std::io::ErrorKind::*;
    Some(match kind {
        ConnectionRefused => CONNECTION_REFUSED,
        ConnectionReset | ConnectionAborted | UnexpectedEof | BrokenPipe | NotConnected => {
            CONNECTION_CLOSED
        }
        TimedOut | WouldBlock => OPERATION_CANCELED,
        _ => return None,
    })
}

/// The text a [`QtSslError`] stands for in `QNetworkReply::errorString()`.
fn handshake_failed(reason: &str) -> String {
    format!("{SSL_HANDSHAKE_FAILED}: {reason}")
}

/// Qt's `errorString()` for the first failure in `error`'s chain it has its
/// own words for: a refused certificate or TLS handshake, or a socket that
/// was refused, closed or timed out. `None` when nothing in the chain is one
/// of those (the caller words DNS, HTTP and URL failures itself).
pub fn error_string(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    let mut io_text = None;
    let found = find(error, &mut io_text);
    found.or(io_text.map(str::to_string))
}

/// Looks through `error` and what it wraps for a TLS failure, noting the
/// first socket failure Qt has words for on the way.
fn find(
    error: &(dyn std::error::Error + 'static),
    io_text: &mut Option<&'static str>,
) -> Option<String> {
    if let Some(text) = tls_text(error) {
        return Some(text);
    }
    if let Some(io) = error.downcast_ref::<std::io::Error>() {
        if io_text.is_none() {
            *io_text = io_error_string(io.kind());
        }
        // io::Error::source() skips the error it wraps: look inside instead.
        if let Some(inner) = io.get_ref() {
            return find(inner, io_text);
        }
        return None;
    }
    find(error.source()?, io_text)
}

#[cfg(feature = "tls")]
fn tls_text(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    if let Some(QtSslError(reason)) = error.downcast_ref() {
        return Some(handshake_failed(reason));
    }
    error.downcast_ref::<rustls::Error>().map(tls::describe)
}

#[cfg(not(feature = "tls"))]
fn tls_text(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    error
        .downcast_ref::<QtSslError>()
        .map(|QtSslError(reason)| handshake_failed(reason))
}

/// A refused certificate, holding `QSslError::errorString()` of the error Qt
/// would report first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QtSslError(pub String);

impl std::fmt::Display for QtSslError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for QtSslError {}

/// `QSslError::errorString()` texts (Qt 6.4.2, `qsslerror.cpp`).
pub mod ssl_error {
    /// `QSslError::HostNameMismatch`.
    pub const HOST_NAME_MISMATCH: &str =
        "The host name did not match any of the valid hosts for this certificate";
    /// `QSslError::SelfSignedCertificate`.
    pub const SELF_SIGNED: &str = "The certificate is self-signed, and untrusted";
    /// `QSslError::SelfSignedCertificateInChain`.
    pub const SELF_SIGNED_IN_CHAIN: &str =
        "The root certificate of the certificate chain is self-signed, and untrusted";
    /// `QSslError::UnableToGetLocalIssuerCertificate`: signed by a CA the
    /// system does not trust, and the server did not send that CA.
    pub const LOCAL_ISSUER_NOT_FOUND: &str =
        "The issuer certificate of a locally looked up certificate could not be found";
    /// `QSslError::CertificateExpired`.
    pub const EXPIRED: &str = "The certificate has expired";
    /// `QSslError::CertificateNotYetValid`.
    pub const NOT_YET_VALID: &str = "The certificate is not yet valid";
    /// `QSslError::CertificateSignatureFailed`.
    pub const SIGNATURE_INVALID: &str = "The signature of the certificate is invalid";
    /// `QSslError::InvalidPurpose`.
    pub const INVALID_PURPOSE: &str = "The supplied certificate is unsuitable for this purpose";
    /// `QSslError::InvalidCaCertificate`.
    pub const INVALID_CA: &str = "One of the CA certificates is invalid";
    /// `QSslError::NoPeerCertificate`.
    pub const NO_PEER_CERTIFICATE: &str = "The peer did not present any certificate";
    /// Any error Qt 6.4.2 has no text for, `QSslError::CertificateRevoked`
    /// among them.
    pub const UNKNOWN: &str = "Unknown error";
    /// The OpenSSL backend's wrapper for a handshake that failed for any
    /// reason other than the certificate. OpenSSL's own text follows it.
    pub const DURING_HANDSHAKE: &str = "Error during SSL handshake";
}

#[cfg(feature = "tls")]
pub use rustls::ClientConfig;
#[cfg(feature = "tls")]
pub use tls::{
    client_config, client_config_or_untrusting, client_config_with_roots, untrusting_config,
};

#[cfg(feature = "tls-testing")]
#[doc(hidden)]
pub mod testing;

#[cfg(feature = "tls")]
mod tls {
    use super::{handshake_failed, ssl_error, QtSslError};
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{
        CertificateError, DigitallySignedStruct, DistinguishedName, OtherError, SignatureScheme,
    };
    use std::sync::Arc;

    /// A rustls configuration for `https` that trusts what the operating
    /// system trusts, as Qt does, and words a refused certificate as Qt does
    /// (read it back with [`super::error_string`]).
    pub fn client_config() -> Result<rustls::ClientConfig, rustls::Error> {
        client_config_with_roots(Vec::new())
    }

    /// [`client_config`], or, when the system's store cannot be loaded (no
    /// certificates installed), a configuration that trusts nothing, with the
    /// reason. `QNetworkAccessManager` never fails to build for an empty
    /// store: only an `https` request fails, naming its certificate.
    pub fn client_config_or_untrusting() -> (rustls::ClientConfig, Option<rustls::Error>) {
        match client_config() {
            Ok(config) => (config, None),
            Err(error) => (untrusting_config(), Some(error)),
        }
    }

    /// A configuration whose trust store is empty: every certificate is
    /// refused with the reason OpenSSL gives for an unknown issuer.
    pub fn untrusting_config() -> rustls::ClientConfig {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let inner = Arc::new(TrustsNothing {
            algorithms: provider.signature_verification_algorithms,
        });
        rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("aws-lc-rs supports the default protocol versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(QtVerifier::new(inner)))
            .with_no_client_auth()
    }

    /// An empty trust store.
    #[derive(Debug)]
    struct TrustsNothing {
        algorithms: rustls::crypto::WebPkiSupportedAlgorithms,
    }

    impl ServerCertVerifier for TrustsNothing {
        fn verify_server_cert(
            &self,
            _end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _server_name: &ServerName<'_>,
            _ocsp_response: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            Err(rustls::Error::InvalidCertificate(
                CertificateError::UnknownIssuer,
            ))
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.algorithms.supported_schemes()
        }
    }

    /// [`client_config`], also trusting `extra` (tests, or a venue's own CA).
    pub fn client_config_with_roots(
        extra: Vec<CertificateDer<'static>>,
    ) -> Result<rustls::ClientConfig, rustls::Error> {
        // aws-lc-rs, the provider reqwest and caspar-web build in, so the
        // client carries one crypto provider.
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let inner = if extra.is_empty() {
            rustls_platform_verifier::Verifier::new(provider.clone())?
        } else {
            rustls_platform_verifier::Verifier::new_with_extra_roots(extra, provider.clone())?
        };
        Ok(rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(QtVerifier::new(Arc::new(inner))))
            .with_no_client_auth())
    }

    /// Wraps a verifier so a refusal carries Qt's reason.
    #[derive(Debug)]
    pub(crate) struct QtVerifier {
        inner: Arc<dyn ServerCertVerifier>,
    }

    impl QtVerifier {
        pub(crate) fn new(inner: Arc<dyn ServerCertVerifier>) -> Self {
            Self { inner }
        }
    }

    impl ServerCertVerifier for QtVerifier {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            intermediates: &[CertificateDer<'_>],
            server_name: &ServerName<'_>,
            ocsp_response: &[u8],
            now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            let result = self.inner.verify_server_cert(
                end_entity,
                intermediates,
                server_name,
                ocsp_response,
                now,
            );
            let Err(rustls::Error::InvalidCertificate(error)) = result else {
                return result;
            };
            // OpenSSL reports an untrusted chain before an expired one; webpki
            // the other way round. Look at the chain again at a time the
            // certificate was valid to see which Qt would name.
            let mut error = in_rustls_words(error, end_entity, now);
            if is_time_error(&error) {
                if let Some(valid_at) = der::validity(end_entity).map(|(from, _)| from) {
                    if let Err(rustls::Error::InvalidCertificate(again)) =
                        self.inner.verify_server_cert(
                            end_entity,
                            intermediates,
                            server_name,
                            ocsp_response,
                            UnixTime::since_unix_epoch(std::time::Duration::from_secs(valid_at)),
                        )
                    {
                        let again = in_rustls_words(again, end_entity, now);
                        if !is_time_error(&again) {
                            error = again;
                        }
                    }
                }
            }
            let reason = qt_reason(&error, end_entity, intermediates, server_name);
            Err(rustls::Error::InvalidCertificate(CertificateError::Other(
                OtherError(Arc::new(QtSslError(reason.to_string()))),
            )))
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            self.inner.verify_tls12_signature(message, cert, dss)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            self.inner.verify_tls13_signature(message, cert, dss)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.inner.supported_verify_schemes()
        }

        fn requires_raw_public_keys(&self) -> bool {
            self.inner.requires_raw_public_keys()
        }

        fn root_hint_subjects(&self) -> Option<&[DistinguishedName]> {
            self.inner.root_hint_subjects()
        }
    }

    /// The operating system's refusal as rustls's own error. macOS's verifier
    /// gives the `OSStatus` of most refusals only as text ("...: -67818"), and
    /// Windows calls a certificate that is not valid yet expired.
    fn in_rustls_words(
        error: CertificateError,
        end_entity: &CertificateDer<'_>,
        now: UnixTime,
    ) -> CertificateError {
        let error = match &error {
            CertificateError::Other(OtherError(text)) => os_status(&text.to_string())
                .and_then(from_os_status)
                .unwrap_or(error),
            _ => error,
        };
        let early = || der::validity(end_entity).is_some_and(|(from, _)| now.as_secs() < from);
        if is_time_error(&error) && early() {
            return CertificateError::NotValidYet;
        }
        error
    }

    /// The code at the end of the macOS verifier's text.
    pub(crate) fn os_status(text: &str) -> Option<i32> {
        text.rsplit(": ").next()?.trim_end_matches(')').parse().ok()
    }

    /// The `errSec...` codes (Security/SecBase.h) Qt has words for.
    pub(crate) fn from_os_status(code: i32) -> Option<CertificateError> {
        Some(match code {
            -67818 => CertificateError::Expired,
            -67819 => CertificateError::NotValidYet,
            // errSecNotTrusted, errSecCreateChainFailed
            -67843 | -25318 => CertificateError::UnknownIssuer,
            -67602 => CertificateError::NotValidForName,
            _ => return None,
        })
    }

    fn is_time_error(error: &CertificateError) -> bool {
        matches!(
            error,
            CertificateError::Expired
                | CertificateError::ExpiredContext { .. }
                | CertificateError::NotValidYet
                | CertificateError::NotValidYetContext { .. }
        )
    }

    fn is_name_error(error: &CertificateError) -> bool {
        matches!(
            error,
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
        )
    }

    /// The error Qt names first: a host name mismatch comes before anything
    /// wrong with the chain.
    pub(crate) fn qt_reason(
        error: &CertificateError,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
    ) -> &'static str {
        if !is_name_error(error) {
            let name_ok = rustls::server::ParsedCertificate::try_from(end_entity)
                .and_then(|cert| rustls::client::verify_server_name(&cert, server_name));
            if let Err(rustls::Error::InvalidCertificate(e)) = name_ok {
                if is_name_error(&e) {
                    return ssl_error::HOST_NAME_MISMATCH;
                }
            }
        }
        // webpki can call a self-signed certificate's signature bad rather
        // than its issuer unknown; OpenSSL looks at the names first.
        if !is_time_error(error) && der::self_signed(end_entity) {
            return ssl_error::SELF_SIGNED;
        }
        if matches!(error, CertificateError::UnknownIssuer) {
            return if intermediates.iter().any(|c| der::self_signed(c)) {
                ssl_error::SELF_SIGNED_IN_CHAIN
            } else {
                ssl_error::LOCAL_ISSUER_NOT_FOUND
            };
        }
        reason(error)
    }

    /// The reason for a certificate error alone, without the certificate.
    fn reason(error: &CertificateError) -> &'static str {
        use CertificateError::*;
        match error {
            NotValidForName | NotValidForNameContext { .. } => ssl_error::HOST_NAME_MISMATCH,
            UnknownIssuer => ssl_error::LOCAL_ISSUER_NOT_FOUND,
            Expired | ExpiredContext { .. } => ssl_error::EXPIRED,
            NotValidYet | NotValidYetContext { .. } => ssl_error::NOT_YET_VALID,
            BadSignature
            | UnsupportedSignatureAlgorithmContext { .. }
            | UnsupportedSignatureAlgorithmForPublicKeyContext { .. } => {
                ssl_error::SIGNATURE_INVALID
            }
            InvalidPurpose | InvalidPurposeContext { .. } => ssl_error::INVALID_PURPOSE,
            BadEncoding => ssl_error::INVALID_CA,
            _ => ssl_error::UNKNOWN,
        }
    }

    /// `errorString()` for a rustls error anywhere in a failed transfer.
    pub(crate) fn describe(error: &rustls::Error) -> String {
        match error {
            rustls::Error::InvalidCertificate(CertificateError::Other(OtherError(other))) => {
                match other.downcast_ref::<QtSslError>() {
                    Some(QtSslError(reason)) => handshake_failed(reason),
                    None => handshake_failed(ssl_error::UNKNOWN),
                }
            }
            rustls::Error::InvalidCertificate(error) => handshake_failed(reason(error)),
            rustls::Error::NoCertificatesPresented => {
                handshake_failed(ssl_error::NO_PEER_CERTIFICATE)
            }
            // OpenSSL words the rest ("error:0A00010B:SSL routines::wrong
            // version number"); rustls's own text stands in for it.
            other => handshake_failed(&format!("{}: {other}", ssl_error::DURING_HANDSHAKE)),
        }
    }

    /// Just enough DER to read a certificate's names and validity.
    pub(crate) mod der {
        /// One TLV: (tag, contents, rest).
        fn tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
            let (&tag, rest) = input.split_first()?;
            let (&first, rest) = rest.split_first()?;
            let (len, rest) = if first < 0x80 {
                (first as usize, rest)
            } else {
                let count = (first & 0x7f) as usize;
                if count == 0 || count > 4 || rest.len() < count {
                    return None;
                }
                let len = rest[..count]
                    .iter()
                    .fold(0usize, |n, &b| (n << 8) | b as usize);
                (len, &rest[count..])
            };
            (rest.len() >= len).then(|| (tag, &rest[..len], &rest[len..]))
        }

        /// The issuer, validity and subject fields of `tbsCertificate`.
        fn fields(cert: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
            let (_, certificate, _) = tlv(cert)?;
            let (_, tbs, _) = tlv(certificate)?;
            let (tag, _, mut rest) = tlv(tbs)?;
            if tag == 0xa0 {
                rest = tlv(rest)?.2; // version, then serialNumber
            }
            let (_, _, rest) = tlv(rest)?; // signature
            let (_, issuer, rest) = tlv(rest)?;
            let (_, validity, rest) = tlv(rest)?;
            let (_, subject, _) = tlv(rest)?;
            Some((issuer, validity, subject))
        }

        /// Whether the certificate names itself as its issuer.
        pub(crate) fn self_signed(cert: &[u8]) -> bool {
            fields(cert).is_some_and(|(issuer, _, subject)| issuer == subject)
        }

        /// notBefore and notAfter, in seconds since 1970.
        pub(crate) fn validity(cert: &[u8]) -> Option<(u64, u64)> {
            let (_, validity, _) = fields(cert)?;
            let (tag_a, a, rest) = tlv(validity)?;
            let (tag_b, b, _) = tlv(rest)?;
            Some((time(tag_a, a)?, time(tag_b, b)?))
        }

        /// UTCTime (0x17) or GeneralizedTime (0x18), "Z" only.
        fn time(tag: u8, text: &[u8]) -> Option<u64> {
            let text = std::str::from_utf8(text).ok()?.strip_suffix('Z')?;
            let (year, rest) = match tag {
                0x17 => {
                    let yy: i64 = text.get(..2)?.parse().ok()?;
                    (if yy >= 50 { 1900 + yy } else { 2000 + yy }, &text[2..])
                }
                0x18 => (text.get(..4)?.parse().ok()?, &text[4..]),
                _ => return None,
            };
            let field = |i: usize| -> Option<i64> { rest.get(i..i + 2)?.parse().ok() };
            let (month, day) = (field(0)?, field(2)?);
            let (hour, minute, second) = (field(4)?, field(6)?, field(8).unwrap_or(0));
            // Days from civil (Howard Hinnant).
            let y = if month <= 2 { year - 1 } else { year };
            let era = y.div_euclid(400);
            let yoe = y - era * 400;
            let mp = (month + 9) % 12;
            let doy = (153 * mp + 2) / 5 + day - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            let days = era * 146_097 + doe - 719_468;
            u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_rules_are_qts() {
        assert_eq!(redirect_refused(49, "https", "https"), None);
        assert_eq!(
            redirect_refused(50, "https", "https"),
            Some(TOO_MANY_REDIRECTS)
        );
        assert_eq!(
            redirect_refused(0, "https", "http"),
            Some(INSECURE_REDIRECT)
        );
        assert_eq!(redirect_refused(0, "http", "https"), None);
        assert_eq!(redirect_method("POST", 302), "GET");
        assert_eq!(redirect_method("PUT", 301), "GET");
        assert_eq!(redirect_method("POST", 307), "POST");
        assert_eq!(redirect_method("HEAD", 303), "HEAD");
        assert!(is_redirect_status(305) && !is_redirect_status(304));
    }

    #[cfg(feature = "tls")]
    #[test]
    fn a_macos_refusal_is_read_from_its_code() {
        use rustls::CertificateError;
        let read = |text: &str| tls::os_status(text).and_then(tls::from_os_status);
        assert_eq!(
            read("\u{201c}localhost\u{201d} certificate is expired: -67818"),
            Some(CertificateError::Expired)
        );
        assert_eq!(
            read("\u{201c}localhost\u{201d} certificate is not trusted: -67843"),
            Some(CertificateError::UnknownIssuer)
        );
        assert_eq!(read("not standards compliant: -67901"), None);
        assert_eq!(read("no code"), None);
    }

    #[test]
    fn io_failures_in_a_chain() {
        let reset = std::io::Error::from(std::io::ErrorKind::ConnectionReset);
        assert_eq!(error_string(&reset).as_deref(), Some(CONNECTION_CLOSED));
        let wrapped = std::io::Error::other(QtSslError(ssl_error::EXPIRED.into()));
        assert_eq!(
            error_string(&wrapped).as_deref(),
            Some("SSL handshake failed: The certificate has expired")
        );
        let other = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(error_string(&other), None);
    }
}
