# Different hyper connection types and proxy support

In some cases you may need to configure hyper connection types. 

Common examples:
- Need to use a proxy server
- Have different initialisation for certs/TLS

To do that there is additional initialisation method in `SlackClientHyperConnector`.

For example for proxy server config it might be used as:

```rust,noplaypen

    let proxy = {
        let https_connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_provider_and_native_roots(rustls::crypto::aws_lc_rs::default_provider())?
            .https_or_http()
            .enable_http1()
            .build();

        let proxy_uri = "http://proxy.unfortunate.world.example.net:3128"
            .parse()
            .unwrap();
        let proxy = Proxy::new(Intercept::Https, proxy_uri);
        ProxyConnector::from_proxy(https_connector, proxy).unwrap()
    };

    let _client = SlackClient::new(
        SlackClientHyperConnector::with_connector(proxy)
    );
    
```

The crypto provider in this snippet covers only TLS to an `https://` proxy, while TLS to Slack through the proxy is done
by `hyper-proxy2`, with native-tls (the platform's TLS library) by default and without the TLS settings of this library.

Please note that this configuration available only for Slack Client, and doesn't work for Socket Mode (WS) mode.
