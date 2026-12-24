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
The `hyper` and `axum` features use [rustls](https://github.com/rustls/rustls) with the
[aws-lc-rs](https://github.com/aws/aws-lc-rs) crypto provider and the root certificates of the platform, for both
the Web API client and Socket Mode. Connections prefer X25519MLKEM768, a key exchange that combines a classical and a
post-quantum algorithm.

If `aws-lc-rs` is a problem to build for your target, use `hyper-base` or `axum-base` with `rustls-native-certs-ring`.
The [ring](https://github.com/briansmith/ring) provider has no post-quantum key exchange.

To have your own TLS configuration, use only `hyper-base` or `axum-base` and create the client with
`SlackClientHyperConnector::with_connector`. Socket Mode then needs a TLS feature of `tokio-tungstenite`, and a crypto
provider if that feature is a rustls one.
