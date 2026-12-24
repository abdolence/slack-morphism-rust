use slack_morphism::prelude::*;

use hyper_proxy2::{Intercept, Proxy, ProxyConnector};

async fn test_proxy_client() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let proxy = {
        let https_connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_provider_and_native_roots(rustls::crypto::aws_lc_rs::default_provider())?
            .https_or_http()
            .enable_http2()
            .build();

        let proxy_uri = "http://proxy.domain.unfortunate.world.example.net:3128"
            .parse()
            .unwrap();
        let proxy = Proxy::new(Intercept::Https, proxy_uri);
        ProxyConnector::from_proxy(https_connector, proxy).unwrap()
    };

    let _client = SlackClient::new(SlackClientHyperConnector::with_connector(proxy));

    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    test_proxy_client().await?;

    Ok(())
}
