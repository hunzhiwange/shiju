use super::failure_kind;
use std::io::{Error, ErrorKind};

#[test]
fn connect_diagnostics_use_only_fixed_categories() {
    for (message, kind) in [
        ("dns error: private.example", "dns"),
        ("tunnel error: proxy authorization required", "proxy_auth"),
        ("tunnel error: unsuccessful", "proxy_tunnel"),
        ("invalid peer certificate: UnknownIssuer", "tls_certificate"),
        ("unknown failure at private.example", "other"),
    ] {
        assert_eq!(failure_kind(&Error::other(message)), kind);
    }
    assert_eq!(failure_kind(&Error::from(ErrorKind::ConnectionReset)), "reset");
}
