//! HTTPS client shared by the usage statistics and add-ons.

use std::time::Duration;

/// HTTPS client with rustls and its standard provider ring (static build in a container
/// with C toolchain); status codes are not errors.
// ring is marked deprecated in rustls 0.23.49 only for lacking post-quantum key exchange
#[allow(deprecated)]
pub fn tls_agent(timeout: Duration, max_redirects: u32) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(max_redirects)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .user_agent("MBP")
        .build()
        .into()
}
