use crate::api::SlackApiAppsConnectionOpenRequest;
use crate::errors::*;
#[cfg(feature = "__rustls-native-roots")]
use crate::hyper_tokio::tls::native_roots_client_config;
use crate::listener::SlackClientEventsListenerEnvironment;
use crate::*;
use futures_util::{SinkExt, StreamExt};
use rvstruct::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::RwLock;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::handshake::client::Response;
use tokio_tungstenite::tungstenite::Utf8Bytes;
use tokio_tungstenite::*;
use tracing::*;

type SlackWssHandshake = (WebSocketStream<MaybeTlsStream<TcpStream>>, Response);

#[derive(Clone)]
pub struct SlackTungsteniteWssClientIdentity {
    pub id: SlackSocketModeWssClientId,
    pub token: SlackApiToken,
    pub client_listener: Arc<dyn SlackSocketModeClientListener + Sync + Send>,
    pub config: SlackClientSocketModeConfig,
}

#[derive(Clone)]
pub struct SlackTungsteniteWssClient<SCHC>
where
    SCHC: SlackClientHttpConnector + Send + Sync,
{
    pub identity: SlackTungsteniteWssClientIdentity,
    command_writer: Arc<RwLock<UnboundedSender<SlackTungsteniteWssClientCommand>>>,
    command_reader: Arc<RwLock<Option<UnboundedReceiver<SlackTungsteniteWssClientCommand>>>>,
    destroyed: Arc<AtomicBool>,
    listener_environment: Arc<SlackClientEventsListenerEnvironment<SCHC>>,
}

#[derive(Clone, Debug)]
enum SlackTungsteniteWssClientCommand {
    Message(String),
    Exit,
}

impl<SCHC> SlackTungsteniteWssClient<SCHC>
where
    SCHC: SlackClientHttpConnector + Send + Sync + 'static,
{
    pub fn new(
        id: SlackSocketModeWssClientId,
        client_listener: Arc<dyn SlackSocketModeClientListener + Sync + Send>,
        token: &SlackApiToken,
        config: &SlackClientSocketModeConfig,
        listener_environment: Arc<SlackClientEventsListenerEnvironment<SCHC>>,
    ) -> Self {
        let identity = SlackTungsteniteWssClientIdentity {
            id,
            client_listener,
            token: token.clone(),
            config: config.clone(),
        };

        let (tx, rx): (
            UnboundedSender<SlackTungsteniteWssClientCommand>,
            UnboundedReceiver<SlackTungsteniteWssClientCommand>,
        ) = tokio::sync::mpsc::unbounded_channel();

        SlackTungsteniteWssClient {
            identity,
            command_writer: Arc::new(RwLock::new(tx)),
            command_reader: Arc::new(RwLock::new(Some(rx))),
            destroyed: Arc::new(AtomicBool::new(false)),
            listener_environment,
        }
    }

    async fn try_to_connect(
        identity: &SlackTungsteniteWssClientIdentity,
        listener_environment: Arc<SlackClientEventsListenerEnvironment<SCHC>>,
    ) -> Option<WebSocketStream<MaybeTlsStream<TcpStream>>> {
        let session = listener_environment.client.open_session(&identity.token);

        trace!(
            "[{}] Receiving WSS URL to connect through Slack app.connections.open()",
            identity.id.to_string()
        );

        match session
            .apps_connections_open(&SlackApiAppsConnectionOpenRequest::new())
            .await
        {
            Ok(open_connection_res) => {
                let open_connection_res_url = if identity.config.debug_connections {
                    open_connection_res.url.to_debug_url()
                } else {
                    open_connection_res.url
                };

                trace!(
                    "[{}] Connecting to: {}",
                    identity.id.to_string(),
                    open_connection_res_url.value()
                );

                let url_to_connect = open_connection_res_url.value().to_string();

                match Self::connect_websocket(&url_to_connect).await {
                    Ok((_, response))
                        if !response.status().is_success()
                            && !response.status().is_informational() =>
                    {
                        error!(
                            slack_wss_client_id = identity.id.to_string().as_str(),
                            "[{}] Unable to connect {}: {}",
                            identity.id.to_string(),
                            url_to_connect,
                            response.status()
                        );

                        None
                    }
                    Err(err) => {
                        error!(
                            slack_wss_client_id = identity.id.to_string().as_str(),
                            "[{}] Unable to connect {}: {:?}",
                            identity.id.to_string(),
                            url_to_connect,
                            err
                        );

                        None
                    }
                    Ok((wss_stream, _)) => {
                        debug!(
                            slack_wss_client_id = identity.id.to_string().as_str(),
                            "[{}] Connected to {}",
                            identity.id.to_string(),
                            url_to_connect
                        );
                        Some(wss_stream)
                    }
                }
            }
            Err(err) => {
                error!(
                    "[{}] Unable to create WSS url: {}",
                    identity.id.to_string(),
                    err
                );
                None
            }
        }
    }

    /// Passes the TLS configuration explicitly: `connect_async` leaves the choice of crypto
    /// provider to rustls, which panics when more than one is compiled in.
    #[cfg(feature = "__rustls-native-roots")]
    async fn connect_websocket(url: &str) -> tungstenite::Result<SlackWssHandshake> {
        let tls_config = native_roots_client_config()?;

        connect_async_tls_with_config(
            url,
            None,
            false,
            Some(Connector::Rustls(Arc::new(tls_config))),
        )
        .await
    }

    #[cfg(not(feature = "__rustls-native-roots"))]
    async fn connect_websocket(url: &str) -> tungstenite::Result<SlackWssHandshake> {
        connect_async(url).await
    }

    async fn connect_with_reconnections(
        identity: &SlackTungsteniteWssClientIdentity,
        listener_environment: Arc<SlackClientEventsListenerEnvironment<SCHC>>,
        destroyed: Arc<AtomicBool>,
    ) -> ClientResult<WebSocketStream<MaybeTlsStream<TcpStream>>> {
        let mut maybe_stream = Self::try_to_connect(identity, listener_environment.clone()).await;
        loop {
            if let Some(wss_stream) = maybe_stream {
                return Ok(wss_stream);
            } else if !destroyed.load(Ordering::Relaxed) {
                if identity.config.reconnect_timeout_in_seconds > 0 {
                    trace!(
                        slack_wss_client_id = identity.id.to_string().as_str(),
                        "[{}] Reconnecting after {} seconds...",
                        identity.id.to_string(),
                        identity.config.reconnect_timeout_in_seconds
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(
                        identity.config.reconnect_timeout_in_seconds,
                    ))
                    .await;
                }

                maybe_stream = Self::try_to_connect(identity, listener_environment.clone()).await;
            } else {
                return Err(SlackClientError::EndOfStream(
                    SlackClientEndOfStreamError::new(),
                ));
            }
        }
    }

    async fn connect_spawn(
        mut rx: UnboundedReceiver<SlackTungsteniteWssClientCommand>,
        tx: UnboundedSender<SlackTungsteniteWssClientCommand>,
        identity: SlackTungsteniteWssClientIdentity,
        listener_environment: Arc<SlackClientEventsListenerEnvironment<SCHC>>,
        destroyed: Arc<AtomicBool>,
        initial_wait_timeout: u64,
    ) -> ClientResult<()> {
        if initial_wait_timeout > 0 {
            trace!(
                slack_wss_client_id = identity.id.to_string().as_str(),
                "[{}] Postponed connection for {} seconds (backoff timeout for multiple connections)",
                identity.id.to_string(),
                initial_wait_timeout
            );
            let mut interval =
                tokio::time::interval(std::time::Duration::from_secs(initial_wait_timeout));

            interval.tick().await;
            interval.tick().await;
        }

        let wss_stream =
            Self::connect_with_reconnections(&identity, listener_environment, destroyed.clone())
                .await?;

        let (mut writer, mut reader) = wss_stream.split();

        struct PongState {
            time: Instant,
        }
        let last_time_pong_received: Arc<RwLock<PongState>> = Arc::new(RwLock::new(PongState {
            time: Instant::now(),
        }));

        {
            let thread_identity = identity.clone();
            let thread_last_time_pong_received = last_time_pong_received.clone();
            let thread_destroyed = destroyed.clone();

            tokio::spawn(async move {
                let mut ping_interval = tokio::time::interval(std::time::Duration::from_secs(
                    thread_identity.config.ping_interval_in_seconds,
                ));
                ping_interval.tick().await;

                loop {
                    if thread_destroyed.load(Ordering::Relaxed) {
                        break;
                    }
                    tokio::select! {
                        Some(message) = rx.recv() => {
                            match message {
                                SlackTungsteniteWssClientCommand::Message(body) => {
                                    if writer
                                        .send(tokio_tungstenite::tungstenite::Message::Text(body.into()))
                                        .await
                                        .is_err()
                                    {
                                        rx.close()
                                    }
                                }
                                SlackTungsteniteWssClientCommand::Exit => {
                                    writer.close().await.unwrap_or(());
                                    rx.close();
                                    trace!(
                                        slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                        "[{}] WSS client command channel has been closed",
                                        thread_identity.id.to_string()
                                    );
                                    break;
                                }
                            }
                        }
                        _ = ping_interval.tick() => {
                            let body: [u8; 5] = rand::random();
                            trace!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Ping to Slack: {:?}",
                                thread_identity.id.to_string(),
                                &body
                            );

                            let seen_pong_time_in_secs = {
                                let last_pong = thread_last_time_pong_received.read().await;

                                last_pong.time.elapsed().as_secs()
                            };

                            if seen_pong_time_in_secs
                                > thread_identity.config.ping_interval_in_seconds
                                    * thread_identity.config.ping_failure_threshold_times
                            {
                                warn!(
                                    slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                    "[{}] Haven't seen any pong from Slack since {} seconds ago",
                                    thread_identity.id.to_string(),
                                    seen_pong_time_in_secs
                                );
                                rx.close();
                                writer.close().await.unwrap_or(());
                                thread_identity
                                    .client_listener
                                    .on_disconnect(&thread_identity.id)
                                    .await;
                                break;
                            } else if let Err(err) = writer
                                .send(tokio_tungstenite::tungstenite::Message::Ping(
                                    body.to_vec().into(),
                                ))
                                .await
                            {
                                warn!(
                                    slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                    "[{}] Ping slack failed with: {:?}",
                                    thread_identity.id.to_string(),
                                    err
                                );
                                rx.close();
                                writer.close().await.unwrap_or(());
                                thread_identity
                                    .client_listener
                                    .on_disconnect(&thread_identity.id)
                                    .await;
                                break;
                            }
                        }
                        else => {
                            break;
                        }
                    }
                }
            });
        }

        {
            let thread_identity = identity.clone();
            let thread_last_time_pong_received = last_time_pong_received;
            let thread_destroyed = destroyed.clone();

            tokio::spawn(async move {
                while let Some(message) = reader.next().await {
                    if thread_destroyed.load(Ordering::Relaxed) {
                        break;
                    }
                    match message {
                        Ok(tokio_tungstenite::tungstenite::Message::Text(body)) => {
                            trace!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Received from Slack: {}",
                                thread_identity.id.to_string(),
                                body
                            );
                            if let Some(reply) = thread_identity
                                .client_listener
                                .on_message(&thread_identity.id, body.as_str().into())
                                .await
                            {
                                trace!(
                                    slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                    "[{}] Sending reply to Slack: {:?}",
                                    thread_identity.id.to_string(),
                                    reply
                                );
                                tx.send(SlackTungsteniteWssClientCommand::Message(reply))
                                    .unwrap_or(());
                            }
                        }
                        Ok(tokio_tungstenite::tungstenite::Message::Ping(body)) => {
                            trace!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Ping from Slack: {:?}",
                                thread_identity.id.to_string(),
                                &body
                            );
                        }
                        Ok(tokio_tungstenite::tungstenite::Message::Pong(body)) => {
                            trace!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Pong from Slack: {:?}",
                                thread_identity.id.to_string(),
                                &body
                            );
                            let mut last_pong = thread_last_time_pong_received.write().await;
                            last_pong.time = Instant::now();
                        }
                        Ok(tokio_tungstenite::tungstenite::Message::Binary(body)) => {
                            warn!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Unexpected binary received from Slack: {:?}",
                                thread_identity.id.to_string(),
                                body
                            );
                            thread_identity
                                .client_listener
                                .on_error(Box::new(SlackClientError::SocketModeProtocolError(
                                    SlackClientSocketModeProtocolError::new(format!(
                                        "Unexpected binary received from Slack: {body:?}"
                                    )),
                                )))
                                .await;
                        }
                        Ok(tokio_tungstenite::tungstenite::Message::Close(body)) => {
                            debug!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Shutting down WSS channel: {:?}",
                                thread_identity.id.to_string(),
                                body
                            );
                            thread_identity
                                .client_listener
                                .on_disconnect(&thread_identity.id)
                                .await;
                            break;
                        }
                        Ok(tokio_tungstenite::tungstenite::Message::Frame(frame)) => {
                            trace!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] Ignored frame/incomplete message from Slack: {:?}",
                                thread_identity.id.to_string(),
                                frame
                            );
                        }
                        Err(err) => {
                            debug!(
                                slack_wss_client_id = thread_identity.id.to_string().as_str(),
                                "[{}] WSS channel failed, reconnecting: {:?}",
                                thread_identity.id.to_string(),
                                err
                            );
                            thread_identity
                                .client_listener
                                .on_error(Box::new(SlackClientError::SocketModeProtocolError(
                                    SlackClientSocketModeProtocolError::new(format!(
                                        "Slack WSS error: {err:?}"
                                    )),
                                )))
                                .await;
                            thread_identity
                                .client_listener
                                .on_disconnect(&thread_identity.id)
                                .await;
                            break;
                        }
                    }
                }
            });
        }

        Ok(())
    }

    pub async fn connect(&self, initial_wait_timeout: u64) -> ClientResult<()> {
        let maybe_rx = {
            let mut rx_writer = self.command_reader.write().await;
            rx_writer.take()
        };

        match maybe_rx {
            Some(rx) => {
                let tx = {
                    let tx_writer = self.command_writer.write().await;
                    (*tx_writer).clone()
                };

                tokio::spawn(Self::connect_spawn(
                    rx,
                    tx,
                    self.identity.clone(),
                    self.listener_environment.clone(),
                    self.destroyed.clone(),
                    initial_wait_timeout,
                ));
                Ok(())
            }
            None => Err(SlackClientError::EndOfStream(
                SlackClientEndOfStreamError::new(),
            )),
        }
    }

    pub async fn shutdown_channel(&mut self) {
        debug!(
            slack_wss_client_id = self.identity.id.to_string().as_str(),
            "[{}] Destroying WSS client",
            self.identity.id.to_string()
        );
        self.destroyed.store(true, Ordering::Relaxed);

        let sender = {
            let commands_writer = self.command_writer.write().await;
            (*commands_writer).clone()
        };

        sender
            .send(SlackTungsteniteWssClientCommand::Exit)
            .unwrap_or(());

        debug!(
            slack_wss_client_id = self.identity.id.to_string().as_str(),
            "[{}] WSS client has been destroyed",
            self.identity.id.to_string()
        );
    }

    pub async fn start(&self, initial_wait_timeout: u64) {
        self.connect(initial_wait_timeout).await.unwrap_or(());
    }
}
