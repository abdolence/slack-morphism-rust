# Intro and motivation

Slack Morphism is a modern client library for Slack Web/Events API/Sockets Mode and Block Kit.

## Type-safety 
All of the models, API and Block Kit support in Slack Morphism are well-typed.

## Easy to use
The library depends only on familiar for Rust developers principles and libraries like Serde, futures, hyper.

## Async
Using the latest Rust async/await language features and libraries, the library provides access to all of the functions 
in asynchronous manner.

## Modular design

Base crate to support frameworks-agnostic client and that doesn't have any dependency to any HTTP/async library itself, and you can implement binding to any library you want.
Includes also all type/models definitions that used for Slack Web/Events APIs.

This library provided the following features:
- `hyper`: Slack client support/binding for Hyper/Tokio/Tungstenite.
- `axum`:  Slack client support/binding for [axum framework](https://github.com/tokio-rs/axum) support.

### TLS-related configuration features
The `hyper` and `axum` features enable `rustls-native-certs`, which configures TLS for both the Web API client
and Socket Mode with:

- [rustls](https://github.com/rustls/rustls) with the [aws-lc-rs](https://github.com/aws/aws-lc-rs) crypto provider
  (the implementation of the cryptographic algorithms);
- the root certificates of the platform;
- X25519MLKEM768 as the preferred key exchange.

X25519MLKEM768 is a hybrid key exchange. It combines the classical X25519 with ML-KEM, a post-quantum algorithm for
agreeing on a shared secret, and the secret stays safe while either of the two holds. A connection that uses it is
protected against being recorded today and decrypted later with a quantum computer.

The limits:

- only the key exchange is post-quantum. Server certificates are still signed with classical algorithms;
- classical key exchange stays enabled as a fallback for peers without X25519MLKEM768, such as some TLS-inspecting
  proxies;
- a connector passed to `SlackClientHyperConnector::with_connector` brings its own TLS configuration for Web API calls,
  while Socket Mode keeps the one above;
- a [process default crypto provider](https://docs.rs/rustls/latest/rustls/crypto/struct.CryptoProvider.html),
  the one rustls keeps for the whole process, takes precedence over aws-lc-rs. The application or another library can
  install it.

### Other crates that enable ring
Another dependency can enable `rustls/ring`, which compiles both ring and aws-lc-rs into the application. rustls cannot
choose between them on its own, so code that calls `rustls::ClientConfig::builder()` without a process default provider
panics. Such an application must install one at startup, with
`rustls::crypto::aws_lc_rs::default_provider().install_default()`. Installing ring as the default turns post-quantum key
exchange off for Slack connections too.

That call needs `rustls` as a dependency of the application. Its default features would also enable TLS 1.2 for Slack
connections, so leave them off:

```toml
[dependencies]
rustls = { version = "0.23", default-features = false, features = ["std", "aws_lc_rs"] }
```

### Refusing classical key exchange
To fail a connection instead of falling back, add `rustls` as above and install a process default provider that offers
X25519MLKEM768 only, before creating the client:

```rust,noplaypen
let provider = rustls::crypto::CryptoProvider {
    kx_groups: vec![rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768],
    ..rustls::crypto::aws_lc_rs::default_provider()
};

provider
    .install_default()
    .map_err(|_| "a crypto provider is already installed")?;
```

This also restricts every other library in the application that uses the process default.

### Using the ring crypto provider
The [ring](https://github.com/briansmith/ring) provider has no post-quantum key exchange. It is for targets where
building `aws-lc-sys`, the native C library behind aws-lc-rs, is a problem. To use it instead of aws-lc-rs:

```toml
[dependencies]
slack-morphism = { version = "2", features = ["hyper-base", "rustls-native-certs-ring"] }
```

For axum, use `axum-base` in place of `hyper-base`. When both `rustls-native-certs` and `rustls-native-certs-ring` are
enabled, for example through another crate in the dependency tree, aws-lc-rs is used.

### Your own TLS configuration
`hyper-base` and `axum-base` alone include no TLS configuration. `SlackClientHyperConnector::new()` is not available,
so the client is created with `SlackClientHyperConnector::with_connector`. Socket Mode then needs:

- a TLS feature of `tokio-tungstenite` enabled by the application;
- with a rustls TLS feature, also exactly one of the `rustls` features `aws_lc_rs` and `ring`, or an installed process
  default provider. The `tokio-tungstenite` features enable no crypto provider, and without one Socket Mode panics and
  never connects.

With `rustls-native-certs` or `rustls-native-certs-ring` enabled, Socket Mode always uses rustls with the platform's root
certificates. TLS features the application enables on `tokio-tungstenite` have no effect, such as native-tls (the
platform's TLS library) or webpki roots (Mozilla's root certificates compiled into the binary). Applications that need
them, for example in a container without a CA bundle (the file of trusted root certificates), use `hyper-base` or
`axum-base` with their own TLS configuration.
