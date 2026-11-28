// SPDX-License-Identifier: MPL-2.0
use aneri_core::main_thread;
use meowtonin::{ByondResult, ByondValue, ToByond};
use std::sync::{
	Arc,
	atomic::{AtomicUsize, Ordering},
};

const MAX_PENDING: usize = 1024;

pub(crate) struct Closed {
	pub code: Option<u16>,
	pub reason: Option<String>,
	pub error: Option<String>,
}

impl Closed {
	pub fn error(error: impl Into<String>) -> Self {
		Self {
			code: None,
			reason: None,
			error: Some(error.into()),
		}
	}
}

pub(crate) enum Event {
	Open,
	Message(String),
	Binary(String),
	Disconnect(Closed),
	Close(Closed),
}

pub(crate) struct Events {
	id: u64,
	pending: Arc<AtomicUsize>,
}

impl Events {
	pub fn new(id: u64) -> Self {
		Self {
			id,
			pending: Arc::default(),
		}
	}

	pub fn send(&self, event: Event) {
		self.pending.fetch_add(1, Ordering::Relaxed);
		let pending = Arc::clone(&self.pending);
		let id = self.id;
		main_thread::queue(move || {
			pending.fetch_sub(1, Ordering::Relaxed);
			deliver(id, event);
		});
	}

	pub fn id(&self) -> u64 {
		self.id
	}

	pub fn backed_up(&self) -> bool {
		self.pending.load(Ordering::Relaxed) >= MAX_PENDING
	}
}

fn deliver(id: u64, event: Event) {
	let Ok(args) = event_args(id, event) else {
		return;
	};
	let _ = meowtonin::call_global::<_, _, _, ByondValue>("__aneri_websocket_event", args);
}

fn event_args(id: u64, event: Event) -> ByondResult<[ByondValue; 5]> {
	let id = id.to_string().to_byond()?;
	let (name, a, b, c) = match event {
		Event::Open => ("open", ByondValue::NULL, ByondValue::NULL, ByondValue::NULL),
		Event::Message(text) => (
			"message",
			text.to_byond()?,
			ByondValue::NULL,
			ByondValue::NULL,
		),
		Event::Binary(path) => (
			"binary",
			path.to_byond()?,
			ByondValue::NULL,
			ByondValue::NULL,
		),
		Event::Disconnect(closed) => (
			"disconnect",
			closed.code.to_byond()?,
			closed.reason.to_byond()?,
			closed.error.to_byond()?,
		),
		Event::Close(closed) => (
			"close",
			closed.code.to_byond()?,
			closed.reason.to_byond()?,
			closed.error.to_byond()?,
		),
	};
	Ok([id, name.to_byond()?, a, b, c])
}
