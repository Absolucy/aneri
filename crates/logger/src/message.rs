// SPDX-License-Identifier: MPL-2.0
use std::time::SystemTime;

/// A log message and optional timestamp of when it was logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogMessage {
	/// Present when the line should be formatted with a UTC timestamp.
	/// Kept as raw `SystemTime` so calendar conversion stays off BYOND's main thread.
	pub timestamp: Option<SystemTime>,
	/// Raw BYOND text, decoded on the writer thread to keep it off the main thread.
	pub message: Vec<u8>,
}

impl LogMessage {
	pub fn new(message: Vec<u8>, format: bool) -> Self {
		Self {
			timestamp: format.then(SystemTime::now),
			message,
		}
	}
}
