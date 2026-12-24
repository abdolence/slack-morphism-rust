//! # Slack Morphism models for Rust
//! This library contains the client implementation for Hyper/Tokio.
//! Please follow to the official website: https://slack-rust.abdolence.dev for details.

#![allow(clippy::new_without_default)]

pub use crate::hyper_tokio::connector::SlackClientHyperConnector;
pub use crate::hyper_tokio::connector::SlackClientHyperHttpsConnector;
use crate::SlackClient;
use std::convert::Infallible;

use crate::*;

pub mod connector;
pub mod hyper_errors;
pub(crate) mod hyper_ext;
pub mod listener;
mod ratectl;
pub mod scroller_ext;
mod socket_mode;
#[cfg(feature = "__rustls-native-roots")]
mod tls;

use crate::listener::SlackClientEventsListenerEnvironment;
pub use listener::chain_service_routes_fn;
pub use listener::SlackClientEventsHyperListener;
pub use scroller_ext::SlackApiResponseScrollerExt;
pub use socket_mode::*;

pub type SlackHyperClient = SlackClient<SlackClientHyperHttpsConnector>;

pub type SlackHyperListenerEnvironment =
    SlackClientEventsListenerEnvironment<SlackClientHyperHttpsConnector>;

pub type SlackHyperHttpsConnector =
    hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>;

pub(crate) type Body = http_body_util::combinators::BoxBody<bytes::Bytes, Infallible>;
