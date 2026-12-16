// SPDX-License-Identifier: MPL-2.0
mod connection;
mod event;

use aneri_core::job;
use connection::Options;
use meowtonin::{ByondValue, byond_fn};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::{path::PathBuf, sync::LazyLock};
use tokio::sync::mpsc::{self, UnboundedSender};

static SOCKETS: LazyLock<Mutex<FxHashMap<u64, UnboundedSender<String>>>> =
	LazyLock::new(Mutex::default);

pub fn cleanup() {
	SOCKETS.lock().clear();
}

/// Opens a websocket in the background and returns its id.
/// Events are passed to `/proc/__aneri_websocket_event`.
#[byond_fn(name = "aneri_raw_websocket_connect")]
pub fn websocket_connect(
	/// A `ws://` or `wss://` URL.
	url: String,
	/// Assoc list of header name to value, sent with the handshake.
	/// Values must be text.
	headers: Option<Vec<(String, String)>>,
	/// Reconnect with backoff when the connection drops, until closed.
	reconnect: Option<bool>,
	/// Folder to save binary messages to. Without one, a binary message closes the connection.
	binary_folder: Option<PathBuf>,
) -> ByondValue {
	let options = Options {
		url,
		headers: headers.unwrap_or_default(),
		reconnect: reconnect.unwrap_or(false),
		binary_folder,
	};
	ByondValue::from_display(job::spawn(|id| {
		let (sender, receiver) = mpsc::unbounded_channel();
		SOCKETS.lock().insert(id, sender);
		connection::run(id, options, receiver)
	}))
}

/// Sends a text message on an open websocket.
/// Returns false if the id is unknown or the socket is closed.
#[byond_fn(name = "aneri_raw_websocket_send")]
pub fn websocket_send(id: &str, text: String) -> bool {
	let Ok(id) = id.parse::<u64>() else {
		return false;
	};
	SOCKETS
		.lock()
		.get(&id)
		.is_some_and(|sender| sender.send(text).is_ok())
}

/// Closes a websocket. Messages already sent still go out first.
/// No more events arrive for it.
/// Returns false if it was already closed.
#[byond_fn(name = "aneri_raw_websocket_close")]
pub fn websocket_close(id: &str) -> bool {
	id.parse::<u64>()
		.is_ok_and(|id| SOCKETS.lock().remove(&id).is_some())
}
