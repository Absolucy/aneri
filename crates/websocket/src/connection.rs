// SPDX-License-Identifier: MPL-2.0
use crate::event::{Closed, Event, Events};
use futures_util::{SinkExt, StreamExt};
use rustls::{ClientConfig, RootCertStore};
use std::{
	path::{Path, PathBuf},
	sync::{Arc, LazyLock},
	time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
	net::TcpStream,
	sync::mpsc::UnboundedReceiver,
	time::{Instant, interval_at, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{
	Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
	tungstenite::{
		Bytes, Message,
		client::IntoClientRequest,
		handshake::client::Request,
		http::{HeaderName, HeaderValue},
		protocol::{CloseFrame, WebSocketConfig, frame::coding::CloseCode},
	},
};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const MAX_MESSAGE_SIZE: usize = 16 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const PING_INTERVAL: Duration = Duration::from_secs(20);
const KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(45);
const BACKED_UP_POLL: Duration = Duration::from_millis(50);
const MIN_DELAY: Duration = Duration::from_secs(1);
const MAX_DELAY: Duration = Duration::from_secs(30);
const STABLE_AFTER: Duration = Duration::from_secs(30);

static TLS: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
	let roots = RootCertStore {
		roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
	};
	#[allow(deprecated)] // i can use rustls if i want
	let config =
		ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
			.with_safe_default_protocol_versions()
			.expect("ring supports the default TLS versions")
			.with_root_certificates(roots)
			.with_no_client_auth();
	Arc::new(config)
});

static FILE_PREFIX: LazyLock<u128> = LazyLock::new(|| {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |since| since.as_millis())
});

pub(crate) struct Options {
	pub url: String,
	pub headers: Vec<(String, String)>,
	pub reconnect: bool,
	pub binary_folder: Option<PathBuf>,
}

enum Ended {
	ByDm,
	Dropped(Closed),
	Fatal(Closed),
}

enum Step {
	Outgoing(Option<String>),
	Incoming(Option<Result<Message, tokio_tungstenite::tungstenite::Error>>),
	Ping,
	Silent,
	BackedUp,
}

struct Registration(u64);

impl Drop for Registration {
	fn drop(&mut self) {
		crate::SOCKETS.lock().remove(&self.0);
	}
}

pub(crate) async fn run(id: u64, options: Options, mut receiver: UnboundedReceiver<String>) {
	let _registration = Registration(id);
	let events = Events::new(id);
	let mut binary_count = 0_u64;
	let mut binary_folder_ready = false;
	let mut delay = MIN_DELAY;
	let mut announce_drop = true;
	loop {
		let request = match build_request(&options) {
			Ok(request) => request,
			Err(error) => {
				events.send(Event::Close(Closed::error(error)));
				return;
			}
		};
		let attempt = tokio::select! {
			() = wait_for_close(&mut receiver) => return,
			attempt = timeout(CONNECT_TIMEOUT, connect(request)) => attempt,
		};
		let ended = match attempt {
			Ok(Ok(mut socket)) => {
				events.send(Event::Open);
				announce_drop = true;
				let opened = Instant::now();
				let ended = session(
					&mut socket,
					&mut receiver,
					&events,
					&options,
					&mut binary_count,
					&mut binary_folder_ready,
				)
				.await;
				if opened.elapsed() >= STABLE_AFTER {
					delay = MIN_DELAY;
				}
				ended
			}
			Ok(Err(error)) => Ended::Dropped(Closed::error(error.to_string())),
			Err(_) => Ended::Dropped(Closed::error("timed out connecting after 10 seconds")),
		};
		let closed = match ended {
			Ended::ByDm => return,
			Ended::Fatal(closed) => {
				events.send(Event::Close(closed));
				return;
			}
			Ended::Dropped(closed) => closed,
		};
		if !options.reconnect {
			events.send(Event::Close(closed));
			return;
		}
		if announce_drop {
			events.send(Event::Disconnect(closed));
			announce_drop = false;
		}
		tokio::select! {
			() = wait_for_close(&mut receiver) => return,
			() = sleep(delay) => {}
		}
		delay = (delay * 2).min(MAX_DELAY);
	}
}

fn build_request(options: &Options) -> Result<Request, String> {
	let mut request = options
		.url
		.as_str()
		.into_client_request()
		.map_err(|err| format!("invalid url {}: {err}", options.url))?;
	if !matches!(request.uri().scheme_str(), Some("ws" | "wss")) {
		return Err(format!("not a ws:// or wss:// url: {}", options.url));
	}
	for (name, value) in &options.headers {
		let name = HeaderName::from_bytes(name.as_bytes())
			.map_err(|_| format!("invalid header name: {name}"))?;
		let value =
			HeaderValue::from_str(value).map_err(|_| format!("invalid value for header {name}"))?;
		request.headers_mut().append(name, value);
	}
	Ok(request)
}

async fn connect(request: Request) -> Result<Socket, tokio_tungstenite::tungstenite::Error> {
	let config = WebSocketConfig::default()
		.max_message_size(Some(MAX_MESSAGE_SIZE))
		.max_frame_size(Some(MAX_MESSAGE_SIZE));
	let connector = Connector::Rustls(Arc::clone(&TLS));
	let (socket, _) =
		connect_async_tls_with_config(request, Some(config), false, Some(connector)).await?;
	Ok(socket)
}

async fn wait_for_close(receiver: &mut UnboundedReceiver<String>) {
	while receiver.recv().await.is_some() {}
}

async fn session(
	socket: &mut Socket,
	receiver: &mut UnboundedReceiver<String>,
	events: &Events,
	options: &Options,
	binary_count: &mut u64,
	binary_folder_ready: &mut bool,
) -> Ended {
	let mut ping = interval_at(Instant::now() + PING_INTERVAL, PING_INTERVAL);
	let mut last_heard = Instant::now();
	loop {
		let backed_up = events.backed_up();
		let step = tokio::select! {
			text = receiver.recv() => Step::Outgoing(text),
			frame = socket.next(), if !backed_up => Step::Incoming(frame),
			_ = ping.tick() => Step::Ping,
			() = sleep_until(last_heard + KEEPALIVE_TIMEOUT), if !backed_up => Step::Silent,
			() = sleep(BACKED_UP_POLL), if backed_up => Step::BackedUp,
		};
		match step {
			Step::Outgoing(Some(text)) => {
				if let Err(error) = write(socket, Message::Text(text.into())).await {
					return Ended::Dropped(Closed::error(error));
				}
			}
			Step::Outgoing(None) => {
				close(socket, CloseCode::Normal, "").await;
				return Ended::ByDm;
			}
			Step::Incoming(None) => return Ended::Dropped(Closed::error("connection lost")),
			Step::Incoming(Some(Err(error))) => {
				return Ended::Dropped(Closed::error(error.to_string()));
			}
			Step::Incoming(Some(Ok(message))) => {
				last_heard = Instant::now();
				match message {
					Message::Text(text) => events.send(Event::Message(text)),
					Message::Binary(bytes) => {
						let Some(folder) = &options.binary_folder else {
							let reason = "binary messages are not supported";
							close(socket, CloseCode::Unsupported, reason).await;
							return Ended::Dropped(Closed {
								code: Some(CloseCode::Unsupported.into()),
								reason: Some(reason.to_owned()),
								error: None,
							});
						};
						*binary_count += 1;
						let name = format!("{}-{}-{binary_count}.bin", *FILE_PREFIX, events.id());
						match save_binary(folder, name, &bytes, binary_folder_ready).await {
							Ok(path) => events.send(Event::Binary(path)),
							Err(error) => {
								close(socket, CloseCode::Error, "").await;
								return Ended::Fatal(Closed::error(error));
							}
						}
					}
					Message::Close(frame) => {
						finish_close(socket).await;
						return Ended::Dropped(match frame {
							Some(frame) => Closed {
								code: Some(frame.code.into()),
								reason: Some(frame.reason.as_str().to_owned())
									.filter(|reason| !reason.is_empty()),
								error: None,
							},
							None => Closed {
								code: None,
								reason: None,
								error: None,
							},
						});
					}
					Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
				}
			}
			Step::Ping => {
				if let Err(error) = write(socket, Message::Ping(Bytes::new())).await {
					return Ended::Dropped(Closed::error(error));
				}
			}
			Step::Silent => return Ended::Dropped(Closed::error("keepalive timeout")),
			Step::BackedUp => last_heard = Instant::now(),
		}
	}
}

async fn write(socket: &mut Socket, message: Message) -> Result<(), String> {
	match timeout(WRITE_TIMEOUT, socket.send(message)).await {
		Ok(Ok(())) => Ok(()),
		Ok(Err(error)) => Err(error.to_string()),
		Err(_) => Err("timed out sending after 10 seconds".to_owned()),
	}
}

async fn close(socket: &mut Socket, code: CloseCode, reason: &str) {
	let frame = CloseFrame {
		code,
		reason: reason.into(),
	};
	let _ = timeout(CLOSE_TIMEOUT, async {
		if socket.send(Message::Close(Some(frame))).await.is_ok() {
			while socket.next().await.is_some() {}
		}
	})
	.await;
}

async fn finish_close(socket: &mut Socket) {
	let _ = timeout(CLOSE_TIMEOUT, async {
		while socket.next().await.is_some() {}
	})
	.await;
}

async fn save_binary(
	folder: &Path,
	name: String,
	bytes: &[u8],
	folder_ready: &mut bool,
) -> Result<String, String> {
	if !*folder_ready {
		tokio::fs::create_dir_all(folder)
			.await
			.map_err(|err| format!("failed to create {}: {err}", folder.display()))?;
		*folder_ready = true;
	}
	let path = folder.join(name);
	if let Err(err) = tokio::fs::write(&path, bytes).await {
		if err.kind() == std::io::ErrorKind::NotFound {
			tokio::fs::create_dir_all(folder)
				.await
				.map_err(|err| format!("failed to create {}: {err}", folder.display()))?;
			tokio::fs::write(&path, bytes)
				.await
				.map_err(|err| format!("failed to write {}: {err}", path.display()))?;
		} else {
			return Err(format!("failed to write {}: {err}", path.display()));
		}
	}
	Ok(path.to_string_lossy().into_owned())
}
