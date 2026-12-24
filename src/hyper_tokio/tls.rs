//! The rustls client configuration shared by the Web API connector and Socket Mode.

use std::sync::Arc;

use hyper_rustls::ConfigBuilderExt;
use rustls::crypto::CryptoProvider;
use rustls::ClientConfig;

/// A client configuration that trusts the platform's root certificates.
pub fn native_roots_client_config() -> std::io::Result<ClientConfig> {
    Ok(
        ClientConfig::builder_with_provider(default_crypto_provider())
            .with_safe_default_protocol_versions()
            .map_err(std::io::Error::other)?
            .with_native_roots()?
            .with_no_client_auth(),
    )
}

/// The provider the application installed for the process wins, so that it can choose another one
/// without building its own connector.
fn default_crypto_provider() -> Arc<CryptoProvider> {
    CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| Arc::new(bundled_crypto_provider()))
}

fn bundled_crypto_provider() -> CryptoProvider {
    // Deprecated for its lack of post-quantum key exchange.
    #[allow(deprecated)]
    let ring_provider = rustls::crypto::ring::default_provider;

    ring_provider()
}
