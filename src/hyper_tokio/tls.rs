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

/// With both provider features enabled, aws-lc-rs wins: it has post-quantum key exchange.
#[cfg(feature = "rustls-native-certs")]
fn bundled_crypto_provider() -> CryptoProvider {
    rustls::crypto::aws_lc_rs::default_provider()
}

// rustls deprecates ring for its lack of post-quantum key exchange, which choosing
// `rustls-native-certs-ring` accepts.
#[cfg(not(feature = "rustls-native-certs"))]
#[allow(deprecated)]
fn bundled_crypto_provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

#[cfg(all(test, feature = "rustls-native-certs"))]
mod tests {
    use super::*;
    use rustls::NamedGroup;

    #[test]
    fn post_quantum_key_exchange_is_preferred() {
        let config = native_roots_client_config().unwrap();

        let preferred_group = config
            .crypto_provider()
            .kx_groups
            .first()
            .map(|group| group.name());

        assert_eq!(preferred_group, Some(NamedGroup::X25519MLKEM768));
    }
}
